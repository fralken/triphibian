//! What the numbers of a file are called, their units and what they do, as written in `assets/docs/`:
//! one list for each kind of file, as the same key can mean different things.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;
use toml::{Table, Value};

use super::table::{GENERAL, Group, Step};

/// What the file says of a table or of a row.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meaning {
    pub name: String,
    pub text: String,
    /// The unit of the number, or of all the numbers of a row.
    pub unit: Option<String>,
    /// The units of the numbers of a row, if they differ.
    #[serde(default)]
    pub units: Vec<String>,
    /// The names of the numbers of a row.
    #[serde(default)]
    pub each: Vec<String>,
    /// The words there are to choose from.
    #[serde(default)]
    pub one_of: Vec<String>,
    /// The words are the names in this table of the file.
    pub key_of: Option<String>,
    /// It is a word of one's own.
    #[serde(default)]
    pub written: bool,
    /// The least that a number may be, if not as far below zero as above it.
    pub least: Option<f64>,
    /// The furthest from zero that a number may go, and how far it goes for each point the mouse is
    /// dragged, if that does not follow from the number in the file.
    pub most: Option<f64>,
    pub drag: Option<f64>,
    /// The numbers are red, green and blue.
    pub colour: Option<Space>,
}

/// What the numbers of a colour stand for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Space {
    /// As in pictures.
    Srgb,
    /// Amounts of light.
    Linear,
}

/// Tables that are shown together.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub name: String,
    pub text: String,
    /// Their keys, or [`GENERAL`] for what is outside any table.
    pub of: Vec<String>,
}

/// What a file of one kind can say, by key, such as `engine.max_rpm`, and the sections it is shown in,
/// if there are any.
pub struct Meanings {
    all: HashMap<String, Meaning>,
    pub sections: Vec<Section>,
}

impl Meanings {
    fn read(text: &str) -> Self {
        let mut all = HashMap::new();
        let mut file: Table = toml::from_str(text).expect("the shipped file is valid");
        let sections = file.remove("sections").map(Value::try_into);
        let sections = sections.transpose().expect("the sections are valid");
        gather("", file, &mut all);
        Self {
            all,
            sections: sections.unwrap_or_default(),
        }
    }

    /// What a table or a row is. What is inside a table within a table, such as a spring, is written
    /// without the outer one. A key that whoever writes the file has made up is explained as `*`.
    pub fn of(&self, path: &[Step]) -> Option<&Meaning> {
        let keys = keys(path);
        match keys[..] {
            [table] => self.all.get(table),
            [ref outer @ .., _] => (0..outer.len())
                .find_map(|from| self.all.get(keys[from..].join(".").as_str()))
                .or_else(|| self.all.get(&format!("{}.*", outer.join("."))))
                .or_else(|| self.all.get(&format!("{}.*.{}", outer[0], keys.last()?))),
            [] => None,
        }
    }
}

impl Section {
    /// Whether a group is shown in it.
    pub fn has(&self, group: &Group) -> bool {
        let key = match group.path.first() {
            Some(Step::Key(key)) => key,
            _ => GENERAL,
        };
        self.of.iter().any(|of| of == key)
    }
}

macro_rules! meanings {
    ($($(#[$about:meta])* $name:ident: $file:literal,)+) => {$(
        $(#[$about])*
        pub static $name: LazyLock<Meanings> = LazyLock::new(|| {
            Meanings::read(include_str!(concat!("../../../../assets/docs/", $file)))
        });
    )+};
}

meanings! {
    /// What the physics reads of a vehicle.
    VEHICLE: "parameters.toml",
    /// How a vehicle is drawn.
    VEHICLE_LOOK: "vehicle-look.toml",
    /// What a world is made from.
    WORLD: "world.toml",
    /// How a world is drawn.
    WORLD_LOOK: "world-look.toml",
}

/// Adds what a table says of the key it is named after, and what the tables in it say.
fn gather(key: &str, table: Table, all: &mut HashMap<String, Meaning>) {
    let (inner, own): (Table, Table) = table.into_iter().partition(|(_, value)| value.is_table());
    if !own.is_empty() {
        let meaning = own.try_into().unwrap_or_else(|why| panic!("{key}: {why}"));
        all.insert(key.to_owned(), meaning);
    }
    for (name, value) in inner {
        if let Value::Table(table) = value {
            let dot = if key.is_empty() { "" } else { "." };
            gather(&format!("{key}{dot}{name}"), table, all);
        }
    }
}

/// The keys on the way to a value, without the places in lists.
pub fn keys(path: &[Step]) -> Vec<&str> {
    path.iter()
        .filter_map(|step| match step {
            Step::Key(key) => Some(key.as_str()),
            Step::At(_) => None,
        })
        .collect()
}

/// Which of several alike an axle, a leg, a surface, a drawn part, a patch or an obstacle is, from what the
/// file says of it.
pub fn which(table: &Value) -> Option<String> {
    let number = |value: &Value| value.as_float();
    let end = |z: f64, front: &str, back: &str| if z < 0.0 { front } else { back }.to_owned();
    let word = |key| table.get(key).and_then(Value::as_str);
    if let (Some(name), Some(_)) = (word("name"), table.get("at")) {
        return Some(match table.get("count").and_then(Value::as_integer) {
            Some(count) if count > 1 => format!("{name}, {count} in a row"),
            _ => name.to_owned(),
        });
    }
    if let (Some(surface), Some(_)) = (word("surface"), table.get("x")) {
        return Some(surface.to_owned());
    }
    if let (Some(shape), Some(paint)) = (word("shape"), word("paint")) {
        // The blades of a propeller are what a propeller is looked for by.
        return Some(match (shape, word("mount")) {
            ("blades", _) => format!("propeller blades, {paint}"),
            (_, Some(on @ ("engine" | "propeller" | "wing"))) => {
                format!("{shape} on the {on}, {paint}")
            }
            _ => format!("{shape}, {paint}"),
        });
    }
    let position = table.get("position")?;
    if let Some(z) = number(position) {
        return Some(end(z, "front", "rear"));
    }
    let (x, z) = (number(position.get(0)?)?, number(position.get(2)?)?);
    if table.get("suspension").is_some() {
        return Some(match x {
            x if x < -0.1 => "left".into(),
            x if x > 0.1 => "right".into(),
            _ => end(z, "nose", "tail"),
        });
    }
    let upright = table.get("dihedral").and_then(number)? > 60.0;
    match table.get("control").and_then(Value::as_str) {
        Some("aileron") => Some("wing with aileron".into()),
        Some(control) => Some(control.into()),
        None if upright => Some("fin".into()),
        None if z > 1.0 => Some("tail".into()),
        None => Some(format!("wing, {} m out", x.abs())),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::fields::table;
    use crate::files::library;

    /// Every number of these files is explained, and nothing else is.
    fn explains(meanings: &Meanings, files: Vec<(String, toml::Table)>) {
        let mut used = std::collections::HashSet::new();
        for (from, file) in files {
            for group in table::groups(&file) {
                if !group.path.is_empty() {
                    let about = meanings.of(&group.path);
                    used.insert(
                        &about
                            .unwrap_or_else(|| panic!("{} is missing", group.name))
                            .text,
                    );
                }
                for row in group.rows {
                    let what = format!("{from}: {}, {}", group.name, row.name);
                    let about = meanings.of(&row.path);
                    let about = about.unwrap_or_else(|| panic!("{what} is missing"));
                    used.insert(&about.text);
                    let numbers = match table::value(&file, &row.path) {
                        Some(Value::Array(list)) => list.len(),
                        _ => 1,
                    };
                    let whole = match table::value(&file, &row.path) {
                        Some(Value::Array(list)) => list.iter().any(Value::is_integer),
                        value => value.is_some_and(Value::is_integer),
                    };
                    // They count something: below zero the file could not even be read.
                    assert!(!whole || about.least >= Some(0.0), "{what} needs a least");
                    let (each, units) = (about.each.len(), about.units.len());
                    assert!(each == 0 || each == numbers, "{what}: {about:?}");
                    assert!(units == 0 || units == numbers, "{what}: {about:?}");
                    assert!(about.colour.is_none() || numbers == 3, "{what}");
                    let word = table::value(&file, &row.path).and_then(Value::as_str);
                    if let Some(word) = word.filter(|_| !about.one_of.is_empty()) {
                        assert!(about.one_of.iter().any(|one| one == word), "{what}: {word}");
                    }
                }
            }
        }
        for key in meanings.all.keys().filter(|key| !key.contains('.')) {
            // Those that are not tables are in the group of what is outside them.
            let table = Group {
                name: String::new(),
                path: vec![Step::Key(key.clone())],
                rows: Vec::new(),
            };
            let in_it = meanings.sections.iter().filter(|s| s.has(&table)).count();
            let loose = ["base", "drawn_for", "hour"].contains(&key.as_str());
            let wanted = usize::from(!loose && !meanings.sections.is_empty());
            assert_eq!(in_it, wanted, "{key} is in {in_it} sections");
        }
        for (key, about) in &meanings.all {
            assert!(used.contains(&about.text), "no file has {key}");
            assert!(about.name.len() <= 24, "{key}: too long a name");
            assert!(about.text.len() <= 190, "{key}: too long to be shown");
        }
    }

    #[test]
    fn every_number_of_every_vehicle_is_explained_and_nothing_else() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let (mut vehicles, mut looks) = (Vec::new(), Vec::new());
        for name in library::vehicles(&assets) {
            let files = library::vehicle_files(&name, &assets).unwrap();
            vehicles.push((name.clone(), toml::from_str(files.text()).unwrap()));
            let look = files.look_text().expect("it has one");
            looks.push((name, toml::from_str(look).unwrap()));
        }
        explains(&VEHICLE, vehicles);
        explains(&VEHICLE_LOOK, looks);
    }

    #[test]
    fn every_number_of_every_world_is_explained_and_nothing_else() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let (mut worlds, mut looks) = (Vec::new(), Vec::new());
        for name in library::worlds(&assets) {
            let files = library::world_files(&name, &assets).unwrap();
            // What it is, and the shape of an obstacle, are not to be changed.
            let mut world: toml::Table = toml::from_str(files.text()).unwrap();
            world.remove("kind");
            let obstacles = world.get_mut("obstacles").and_then(Value::as_array_mut);
            for obstacle in obstacles.into_iter().flatten() {
                obstacle.as_table_mut().unwrap().remove("kind");
            }
            looks.extend(
                files
                    .look_text()
                    .map(|text| (name.clone(), toml::from_str(text).unwrap())),
            );
            worlds.push((name, world));
        }
        // No shipped world has things that move yet.
        let round = "[[obstacles]]\nname = \"barrel\"\nradius = 0.29\nheight = 0.88\nmass = 20.0\n";
        worlds.push(("round".to_owned(), toml::from_str(round).unwrap()));
        explains(&WORLD, worlds);
        explains(&WORLD_LOOK, looks);
    }

    #[test]
    fn several_alike_are_told_apart() {
        let which = |text: &str| which(&Value::Table(toml::from_str(text).unwrap()));
        let told = [
            (
                "name = \"post\"\nat = [0.0, 0.0, 1.0]\ncount = 3",
                "post, 3 in a row",
            ),
            ("surface = \"sand\"\nx = [0.0, 1.0]", "sand"),
            ("shape = \"box\"\npaint = \"red\"", "box, red"),
            (
                "shape = \"blades\"\npaint = \"dark\"\nmount = \"propeller\"",
                "propeller blades, dark",
            ),
            (
                "shape = \"cone\"\npaint = \"grey\"\nmount = \"engine\"",
                "cone on the engine, grey",
            ),
            ("position = -1.3", "front"),
            ("position = 1.3", "rear"),
            ("position = [0.0, -0.5, -3.6]\n[suspension]", "nose"),
            ("position = [-1.4, -0.5, 0.6]\n[suspension]", "left"),
            (
                "position = [1.3, 0.0, 0.0]\ndihedral = 3.0",
                "wing, 1.3 m out",
            ),
            ("position = [0.0, 1.0, 4.0]\ndihedral = 90.0", "fin"),
            (
                "position = [0.0, 1.0, 4.0]\ndihedral = 0.0\ncontrol = \"elevator\"",
                "elevator",
            ),
        ];
        for (text, wanted) in told {
            assert_eq!(which(text).as_deref(), Some(wanted), "{text}");
        }
        assert_eq!(which("mass = 1.0"), None);
    }
}
