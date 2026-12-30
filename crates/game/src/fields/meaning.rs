//! What the numbers of a vehicle file are called, their units and what they do, as written in
//! `assets/docs/parameters.toml`.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;
use toml::{Table, Value};

use super::table::Step;

const FILE: &str = include_str!("../../../../assets/docs/parameters.toml");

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
}

/// By key, such as `engine.max_rpm`.
static MEANINGS: LazyLock<HashMap<String, Meaning>> = LazyLock::new(|| {
    let mut all = HashMap::new();
    let file = toml::from_str(FILE).expect("the shipped file is valid");
    gather("", file, &mut all);
    all
});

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

/// What a table or a row is. What is inside a table within a table, such as a spring, is written
/// without the outer one.
pub fn of(path: &[Step]) -> Option<&'static Meaning> {
    let keys = keys(path);
    match keys[..] {
        [table] => MEANINGS.get(table),
        _ => (0..keys.len().saturating_sub(1))
            .find_map(|from| MEANINGS.get(keys[from..].join(".").as_str())),
    }
}

/// Which of several alike an axle, a leg or a surface is, from what the file says of it.
pub fn which(table: &Value) -> Option<String> {
    let number = |value: &Value| value.as_float();
    let end = |z: f64, front: &str, back: &str| if z < 0.0 { front } else { back }.to_owned();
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

    #[test]
    fn the_file_explains_every_number_of_every_vehicle_and_nothing_else() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut used = std::collections::HashSet::new();
        for vehicle in library::vehicles(&assets) {
            let (.., files) = library::vehicle(&vehicle, &assets).unwrap();
            let file: toml::Table = toml::from_str(files.text()).unwrap();
            for group in table::groups(&file) {
                let about = of(&group.path).unwrap_or_else(|| panic!("{} is missing", group.name));
                used.insert(&about.text);
                for row in group.rows {
                    let what = format!("{vehicle}: {}, {}", group.name, row.name);
                    let about = of(&row.path).unwrap_or_else(|| panic!("{what} is missing"));
                    used.insert(&about.text);
                    let numbers = match table::value(&file, &row.path) {
                        Some(Value::Array(list)) => list.len(),
                        _ => 1,
                    };
                    let (each, units) = (about.each.len(), about.units.len());
                    assert!(each == 0 || each == numbers, "{what}: {about:?}");
                    assert!(units == 0 || units == numbers, "{what}: {about:?}");
                }
            }
        }
        for (key, about) in &*MEANINGS {
            assert!(used.contains(&about.text), "no vehicle has {key}");
            assert!(about.name.len() <= 24, "{key}: too long a name");
            assert!(about.text.len() <= 190, "{key}: too long to be shown");
        }
    }

    #[test]
    fn several_alike_are_told_apart() {
        let which = |text: &str| which(&Value::Table(toml::from_str(text).unwrap()));
        let told = [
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
