//! The world that is open, generated or flat: its two files, the fields that show them, and what they make.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use toml::{Table, Value};
use triphibian_sim::{EndlessWorld, FlatWorld, WorldFile};

use super::document::Document;
use super::pair::{Kind, Pair, Refusal};
use crate::fields::table::{self, Step};
use crate::fields::{Fields, Place, meaning};
use crate::files::library;
use crate::files::world_look::{CONCRETE, WorldLook};

/// What a new world begins with: everything is as usual.
const NEW_LAND: &str = "\
# A generated world. What is not said here is as in endless.toml, which lists every key.

kind = \"generated\"
";
const NEW_FLAT: &str = "\
# A flat world: a meadow, until something is added. See proving.toml for every key.

kind = \"flat\"
";

/// What holds in a flat world for the keys that it leaves out, but for the friction.
const USUAL_FLAT: &str = "\
base = \"grass\"
[start]
x = 0.0
z = 0.0
heading = 0.0
";
/// The same for an obstacle.
const USUAL_OBSTACLE: &str = "\
heading = 0.0
count = 1
step = [0.0, 0.0, 0.0]
";
/// The order in which the keys of flat worlds are shown.
const ORDER: [&str; 5] = ["base", "start", "patches", "obstacles", "friction"];
const ORDER_OBSTACLE: [&str; 11] = [
    "name", "at", "size", "length", "width", "angle", "heading", "surface", "friction", "count",
    "step",
];

/// Which of the two files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// What the physics reads.
    World,
    /// How it is drawn.
    Look,
}

/// A generated world as described by its files, to be looked at.
pub struct Land {
    pub world: EndlessWorld,
    pub look: WorldLook,
}

/// The same for a flat world.
pub struct Flat {
    pub world: FlatWorld,
    pub look: WorldLook,
}

/// What the files describe.
#[derive(Clone)]
pub enum Made {
    Land(Arc<Land>),
    Flat(Arc<Flat>),
}

pub struct Desk {
    assets: PathBuf,
    pub name: String,
    pub pair: Pair,
    fields: [Fields; 2],
    /// Why the files would be refused, when no row is to blame.
    pub wrong: Option<String>,
    seed: u64,
    /// The last version that was not refused.
    made: Made,
}

impl Desk {
    /// Opens the world of this name or path.
    pub fn open(name: &str, seed: u64, assets: &Path) -> Result<Self, String> {
        let pair = Pair::open(Kind::World, name, assets)?;
        // Of a path, the name of the file.
        let path = pair.saved().path();
        let stem = path
            .and_then(Path::file_stem)
            .and_then(|name| name.to_str());
        let name = stem.unwrap_or(name).to_owned();
        Self::with(&name, pair, seed, assets)
    }

    /// Begins a world with this name.
    pub fn new(name: &str, flat: bool, seed: u64, assets: &Path) -> Result<Self, Refusal> {
        let text = if flat { NEW_FLAT } else { NEW_LAND };
        let pair = Pair::new(Kind::World, name, text, assets)?;
        Self::with(name, pair, seed, assets).map_err(Refusal::Wrong)
    }

    fn with(name: &str, pair: Pair, seed: u64, assets: &Path) -> Result<Self, String> {
        let made = make(&pair, seed)?;
        let [world, look] = tables(&pair, made.is_flat());
        Ok(Self {
            assets: assets.to_owned(),
            name: name.to_owned(),
            pair,
            fields: [
                Fields::over(world.usual, world.now, &meaning::WORLD),
                Fields::over(look.usual, look.now, &meaning::WORLD_LOOK),
            ],
            wrong: None,
            seed,
            made,
        })
    }

    pub fn fields(&mut self, side: Side) -> &mut Fields {
        &mut self.fields[side as usize]
    }

    /// The world as it is now, or as it was when it was last accepted. It is another one after each change.
    pub fn made(&self) -> &Made {
        &self.made
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn set_seed(&mut self, seed: u64) {
        if seed != self.seed {
            self.seed = seed;
            self.refresh(None);
        }
    }

    /// Writes into the file the row at `place`, whose field has been changed; `going` while the mouse is still
    /// at it.
    pub fn change(&mut self, side: Side, place: Place, going: bool) {
        let fields = &self.fields[side as usize];
        let Some(row) = fields.row(place) else {
            return;
        };
        let value = |path: &[Step]| table::value(&fields.now, path);
        // A file without a list of numbers has to be given all of it.
        let numbers = |path: &[Step]| {
            let list = value(path).and_then(Value::as_array);
            list.is_some_and(|list| !list.iter().all(Value::is_table))
        };
        let inside = (1..row.path.len()).find(|&to| numbers(&row.path[..to]));
        let whole = &row.path[..inside.unwrap_or(row.path.len())];
        let (Some(now), Some(all)) = (value(&row.path), value(whole)) else {
            return;
        };
        let saved = match side {
            Side::World => Some(self.pair.saved().text()),
            Side::Look => self.pair.saved().look_text(),
        };
        let saved = parse(saved);
        // As usual again: there is no need to say so, unless the file already did.
        let needless =
            Some(all) == table::value(&fields.file, whole) && table::value(&saved, whole).is_none();
        self.pair.change(going, |world, look| {
            let document = match side {
                Side::World => &mut *world,
                Side::Look => &mut *look,
            };
            if needless {
                document.take_out(whole);
            } else if !document.set(&row.path, now) {
                document.set(whole, all);
            }
            if side == Side::World {
                follow(world, look, now.as_str());
            }
        });
        self.refresh(Some((side, place)));
    }

    /// Writes values into the file of the world; `going` while the mouse is still at them.
    pub fn put(&mut self, changes: &[(Vec<Step>, Value)], going: bool) {
        self.pair.change(going, |world, _| {
            for (path, value) in changes {
                world.set(path, value);
            }
        });
        self.refresh(None);
    }

    /// Adds what `text` says to a list of the world, at its beginning or at its end. Gives its place there.
    pub fn add(&mut self, list: &str, text: &str, first: bool) -> usize {
        let last = self.count(list);
        let to = if first { 0 } else { last };
        self.pair.change(false, |world, _| {
            world.add(list, text);
            world.shift(list, last, to);
        });
        self.refresh(None);
        to
    }

    /// Repeats one of a list, and writes `changes` into the copy, which comes right after it.
    pub fn copy(&mut self, list: &str, at: usize, changes: &[(Vec<Step>, Value)]) {
        self.pair.change(false, |world, _| {
            world.copy(list, at);
            for (path, value) in changes {
                world.set(path, value);
            }
        });
        self.refresh(None);
    }

    pub fn remove(&mut self, list: &str, at: usize) {
        self.pair.change(false, |world, look| {
            world.remove(list, at);
            follow(world, look, None);
        });
        self.refresh(None);
    }

    /// Gives one of a list another place in it.
    pub fn shift(&mut self, list: &str, from: usize, to: usize) {
        self.pair
            .change(false, |world, _| world.shift(list, from, to));
        self.refresh(None);
    }

    /// How many there are in a list of the world.
    pub fn count(&self, list: &str) -> usize {
        let list = self.fields[0].now.get(list).and_then(Value::as_array);
        list.map_or(0, Vec::len)
    }

    pub fn undo(&mut self) {
        self.pair.undo();
        self.refresh(None);
    }

    pub fn redo(&mut self) {
        self.pair.redo();
        self.refresh(None);
    }

    pub fn save_as(&mut self, name: &str, over: bool) -> Result<(), Refusal> {
        self.pair.save_as(name, &self.assets, over)?;
        self.name = name.to_owned();
        Ok(())
    }

    /// Reads the files as they are now, of which the row at a place was changed last.
    fn refresh(&mut self, last: Option<(Side, Place)>) {
        let tables = tables(&self.pair, self.made.is_flat());
        for (fields, Shown { usual, now }) in self.fields.iter_mut().zip(tables) {
            fields.renew(usual, now);
        }
        self.wrong = None;
        match make(&self.pair, self.seed) {
            Ok(made) => {
                self.made = made;
                self.fields
                    .iter_mut()
                    .for_each(|fields| fields.wrong = None);
            }
            Err(why) => match last {
                Some((side, place)) => self.fields[side as usize].refuse(place, why),
                None => self.wrong = Some(why),
            },
        }
    }
}

impl Made {
    pub fn is_flat(&self) -> bool {
        matches!(self, Self::Flat(_))
    }
}

/// The world has been changed: colours of obstacles that there are no longer go away, as the game would
/// refuse them. Those of the last one of a name go to its `new` name.
fn follow(world: &Document, look: &mut Document, new: Option<&str>) {
    let now = parse(Some(&world.text()));
    let all = now.get("obstacles").and_then(Value::as_array);
    let is_there = |name: &str| {
        let called = |one: &Value| one.get("name").and_then(Value::as_str) == Some(name);
        all.is_some_and(|all| all.iter().any(called))
    };
    let colours = parse(Some(&look.text()));
    let Some(Value::Table(colours)) = colours.get("obstacles") else {
        return;
    };
    let path = |name: &str| ["obstacles", name].map(|key| Step::Key(key.into()));
    for (name, colour) in colours.iter().filter(|(name, _)| !is_there(name)) {
        if let Some(new) = new.filter(|new| is_there(new) && !colours.contains_key(*new)) {
            look.set(&path(new), colour);
        }
        look.take_out(&path(name));
    }
}

/// What the files describe.
fn make(pair: &Pair, seed: u64) -> Result<Made, String> {
    pair.check()?;
    let (world, look) = pair.files().world()?;
    Ok(match world {
        WorldFile::Generated(config) => Made::Land(Arc::new(Land {
            world: EndlessWorld::from_config(seed, &config),
            look,
        })),
        WorldFile::Flat(config) => Made::Flat(Arc::new(Flat {
            world: FlatWorld::new(config),
            look,
        })),
    })
}

fn parse(text: Option<&str>) -> Table {
    text.and_then(|text| toml::from_str(text).ok())
        .unwrap_or_default()
}

/// A file as its fields show it: what holds for the keys that may be left out, and what holds now.
struct Shown {
    usual: Table,
    now: Table,
}

/// The two files as they are now, without what is not to be changed: what the world is, and the shapes of
/// obstacles.
fn tables(pair: &Pair, flat: bool) -> [Shown; 2] {
    let files = pair.files();
    let mut now = [parse(Some(files.text())), parse(files.look_text())];
    let usual = library::usual_world();
    let mut usual = [parse(Some(usual.text())), parse(usual.look_text())];
    now[0].remove("kind");
    usual[0].remove("kind");
    if flat {
        usual = usual_flat(&mut now, usual);
    }
    let [world, look] = usual;
    let [now, now_look] = now;
    let shown = |usual: Table, now: &Table| Shown {
        now: laid(usual.clone(), now),
        usual,
    };
    let (mut world, look) = (shown(world, &now), shown(look, &now_look));
    if flat {
        world.now = ordered(std::mem::take(&mut world.now), &ORDER);
        for one in obstacles(&mut world.now) {
            *one = ordered(std::mem::take(one), &ORDER_OBSTACLE);
        }
    }
    [world, look]
}

fn obstacles(world: &mut Table) -> impl Iterator<Item = &mut Table> {
    let all = world.get_mut("obstacles").and_then(Value::as_array_mut);
    all.into_iter().flatten().filter_map(Value::as_table_mut)
}

/// What holds for what a flat world leaves out, given that for a generated one: `now` says how many obstacles
/// there are, and of what.
fn usual_flat(now: &mut [Table; 2], [land, mut look]: [Table; 2]) -> [Table; 2] {
    let mut world = parse(Some(USUAL_FLAT));
    let grip = land.get("friction").cloned();
    let own = now[0].get("friction").and_then(Value::as_table).cloned();
    let grips = match (&grip, own) {
        (Some(Value::Table(usual)), Some(own)) => laid(usual.clone(), &own),
        (Some(Value::Table(usual)), None) => usual.clone(),
        _ => Table::new(),
    };
    world.extend(grip.map(|grip| ("friction".to_owned(), grip)));

    let mut colours = Table::new();
    let grey = Value::Array(CONCRETE.map(|part| Value::Float(short(part))).to_vec());
    let mut each = Vec::new();
    for one in obstacles(&mut now[0]) {
        one.remove("kind");
        let word = |key| one.get(key).and_then(Value::as_str);
        if let Some(name) = word("name") {
            colours.insert(name.to_owned(), grey.clone());
        }
        let mut usual = parse(Some(USUAL_OBSTACLE));
        let grip = word("surface").and_then(|surface| grips.get(surface));
        usual.extend(grip.map(|grip| ("friction".to_owned(), grip.clone())));
        each.push(Value::Table(usual));
    }
    if !each.is_empty() {
        world.insert("obstacles".into(), Value::Array(each));
    }

    // It has no water.
    look.remove("sea");
    if let Some(Value::Table(ground)) = look.get_mut("ground") {
        ground.remove("sea_bed");
    }
    if !colours.is_empty() {
        look.insert("obstacles".into(), Value::Table(colours));
    }
    [world, look]
}

/// A number of a colour as it is written in files.
fn short(part: f32) -> f64 {
    (f64::from(part) * 1e4).round() / 1e4
}

/// The keys of a table in this order, and then the others.
fn ordered(mut table: Table, order: &[&str]) -> Table {
    let first: Vec<_> = order
        .iter()
        .filter_map(|key| table.remove_entry(*key))
        .collect();
    first.into_iter().chain(table).collect()
}

/// `usual` with everything that `now` says, table by table.
fn laid(mut usual: Table, now: &Table) -> Table {
    for (key, value) in now {
        match (usual.get_mut(key), value) {
            (Some(Value::Table(usual)), Value::Table(now)) => {
                *usual = laid(std::mem::take(usual), now);
            }
            (Some(Value::Array(usual)), Value::Array(now))
                if usual.len() == now.len() && now.iter().all(Value::is_table) =>
            {
                for (usual, now) in usual.iter_mut().zip(now) {
                    if let (Value::Table(usual), Value::Table(now)) = (usual, now) {
                        *usual = laid(std::mem::take(usual), now);
                    }
                }
            }
            _ => {
                usual.insert(key.clone(), value.clone());
            }
        }
    }
    usual
}

#[cfg(test)]
mod tests {
    use super::*;
    use triphibian_sim::{Environment, SurfaceKind};

    fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    /// Changes a row as its field does.
    fn give(desk: &mut Desk, side: Side, path: &[&str], at: Option<usize>, value: Value) {
        let path: Vec<Step> = path.iter().map(|key| Step::Key((*key).into())).collect();
        let path = [path, at.map(Step::At).into_iter().collect()].concat();
        let fields = desk.fields(side);
        let find = |g: usize| {
            Some((
                g,
                fields.groups[g].rows.iter().position(|r| r.path == path)?,
            ))
        };
        let place = (0..fields.groups.len())
            .find_map(find)
            .expect("there is such a row");
        *table::value_mut(&mut fields.now, &path).unwrap() = value;
        desk.change(side, place, false);
    }

    fn land(desk: &Desk) -> &Arc<Land> {
        match desk.made() {
            Made::Land(land) => land,
            Made::Flat(_) => panic!("it is flat"),
        }
    }

    fn texts(desk: &Desk) -> (String, Option<String>) {
        let files = desk.pair.files();
        (
            files.text().to_owned(),
            files.look_text().map(str::to_owned),
        )
    }

    #[test]
    fn every_world_opens_and_a_generated_one_with_a_field_for_every_key() {
        for name in library::worlds(&assets()) {
            let mut desk = Desk::open(&name, 42, &assets()).unwrap();
            assert!(!desk.pair.differs());
            if desk.made().is_flat() {
                continue;
            }
            let rows = |fields: &Fields| fields.groups.iter().map(|g| g.rows.len()).sum::<usize>();
            assert_eq!(rows(desk.fields(Side::World)), 38, "{name}");
            // Two colours for each of seven materials, the sea and the hour.
            assert_eq!(rows(desk.fields(Side::Look)), 20, "{name}");
        }
    }

    #[test]
    fn a_file_says_only_what_is_not_as_usual() {
        let mut desk = Desk::open("alps", 42, &assets()).unwrap();
        let was = texts(&desk);
        let path = ["bumps", "height"];
        give(&mut desk, Side::World, &path, None, 0.2.into());
        assert_eq!(
            texts(&desk).0,
            format!("{}\n[bumps]\nheight = 0.2\n", was.0)
        );
        let mut config = triphibian_sim::WorldConfig::from_toml(&was.0).unwrap();
        config.bumps.height = 0.2;
        let same = EndlessWorld::from_config(42, &config);
        for at in [(0.0, 0.0), (310.5, -77.0), (-4000.0, 2500.0)] {
            assert_eq!(
                land(&desk).world.height(at.0, at.1),
                same.height(at.0, at.1)
            );
        }
        give(&mut desk, Side::World, &path, None, 0.12.into());
        assert_eq!(texts(&desk), was, "as usual again");
        // What the file said already it goes on saying.
        give(
            &mut desk,
            Side::World,
            &["hills", "height"],
            None,
            18.0.into(),
        );
        assert_eq!(
            texts(&desk).0,
            was.0.replace("height = 30.0", "height = 18.0")
        );

        // One colour of two, in a look that has neither.
        let mut desk = Desk::new("new", false, 42, &assets()).unwrap();
        let blue = Value::Array([0.1, 0.2, 0.9].map(Value::Float).to_vec());
        give(
            &mut desk,
            Side::Look,
            &["ground", "grass"],
            Some(1),
            blue.clone(),
        );
        let look = texts(&desk).1.unwrap();
        assert_eq!(
            look,
            "[ground]\ngrass = [[0.33, 0.5, 0.19], [0.1, 0.2, 0.9]]\n"
        );
        assert_eq!(land(&desk).look.ground.grass[1], [0.1, 0.2, 0.9]);
    }

    #[test]
    fn a_refused_number_is_told_at_its_row_and_the_world_stays() {
        let mut desk = Desk::open("endless", 42, &assets()).unwrap();
        let before = land(&desk).clone();
        give(
            &mut desk,
            Side::World,
            &["hills", "height"],
            None,
            500.0.into(),
        );
        assert!(Arc::ptr_eq(&before, land(&desk)));
        let (_, why) = desk.fields(Side::World).wrong.clone().expect("refused");
        assert!(why.starts_with("invalid world: hills"), "{why}");
        assert!(matches!(desk.save_as("x", true), Err(Refusal::Wrong(_))));
        desk.undo();
        assert!(desk.fields(Side::World).wrong.is_none() && desk.wrong.is_none());
        let fields = desk.fields(Side::World);
        assert_eq!(fields.now, fields.file);
        desk.redo();
        assert!(desk.wrong.is_some(), "nobody has touched a row");
        desk.undo();
        desk.set_seed(7);
        assert_eq!(land(&desk).world.seed(), 7);
        assert!(!desk.pair.differs(), "the seed is not in the file");
    }

    fn key(key: &str) -> Step {
        Step::Key(key.into())
    }

    /// Changes a row of an obstacle as its field does.
    fn give_obstacle(desk: &mut Desk, at: usize, name: &str, value: Value) {
        let path = [key("obstacles"), Step::At(at), key(name)];
        let fields = desk.fields(Side::World);
        let find = |g: usize| {
            Some((
                g,
                fields.groups[g].rows.iter().position(|r| r.path == path)?,
            ))
        };
        let place = (0..fields.groups.len())
            .find_map(find)
            .expect("there is such a row");
        *table::value_mut(&mut fields.now, &path).unwrap() = value;
        desk.change(Side::World, place, false);
    }

    #[test]
    fn a_flat_world_shows_what_its_file_leaves_out() {
        let mut desk = Desk::open("proving", 42, &assets()).unwrap();
        let fields = desk.fields(Side::World);
        let names: Vec<_> = fields.groups.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names[..3], ["general", "start", "patches 1"]);
        assert_eq!(names[names.len() - 2..], ["obstacles 7", "friction"]);
        let rows: Vec<_> = fields.groups[5]
            .rows
            .iter()
            .map(|r| r.name.as_str())
            .collect();
        let ramp = [
            "name", "at", "length", "width", "angle", "heading", "surface",
        ];
        assert_eq!(rows, [&ramp[..], &["friction", "count", "step"]].concat());
        // The speed bumps are as slippery as asphalt, and the crates have a friction of their own.
        let grip = |at, all: &Table| {
            let path = [key("obstacles"), Step::At(at), key("friction")];
            table::value(all, &path).and_then(Value::as_float)
        };
        assert_eq!(
            (grip(2, &fields.now), grip(2, &fields.file)),
            (Some(1.0), Some(1.0))
        );
        assert_eq!(
            (grip(3, &fields.now), grip(3, &fields.file)),
            (Some(0.6), Some(0.8))
        );
        let look = desk.fields(Side::Look);
        let groups: Vec<_> = look
            .groups
            .iter()
            .map(|g| (&*g.name, g.rows.len()))
            .collect();
        assert_eq!(groups, [("general", 1), ("ground", 12), ("obstacles", 5)]);
    }

    #[test]
    fn an_obstacle_is_given_only_what_is_not_as_usual() {
        let mut desk = Desk::open("proving", 42, &assets()).unwrap();
        let was = texts(&desk);
        give_obstacle(&mut desk, 1, "heading", 45.0.into());
        let turned = texts(&desk).0;
        assert_eq!(turned.lines().count(), was.0.lines().count() + 1);
        assert!(
            turned.contains("step = [0.0, 0.0, -12.0]\nheading = 45.0\n"),
            "{turned}"
        );
        give_obstacle(&mut desk, 1, "heading", 0.0.into());
        assert_eq!(texts(&desk), was);
        assert!(!desk.pair.differs());
    }

    #[test]
    fn colours_follow_the_names_of_obstacles() {
        let mut desk = Desk::open("proving", 42, &assets()).unwrap();
        let was = texts(&desk);
        let colours = |desk: &Desk| texts(desk).1.unwrap();
        give_obstacle(&mut desk, 6, "name", "fence".into());
        assert!(desk.wrong.is_none() && desk.fields(Side::World).wrong.is_none());
        assert!(colours(&desk).contains("fence = [0.55, 0.54, 0.5]"));
        assert!(!colours(&desk).contains("wall ="));
        desk.undo();
        assert_eq!(texts(&desk), was, "in one step");
        // There are other crates.
        give_obstacle(&mut desk, 3, "name", "chest".into());
        assert_eq!(texts(&desk).1, was.1);
        desk.remove("obstacles", 0);
        assert!(!colours(&desk).contains("ramp =") && desk.wrong.is_none());
    }

    #[test]
    fn a_new_flat_world_is_filled_piece_by_piece() {
        let mut desk = Desk::new("new", true, 42, &assets()).unwrap();
        let bare = texts(&desk).0;
        let one = "name = \"box\"\nkind = \"box\"\nsize = [1.0, 1.0, 1.0]\nat = [0.0, 0.0, -5.0]\nsurface = \"metal\"\n";
        assert_eq!(desk.add("obstacles", one, false), 0);
        for surface in ["sand", "snow"] {
            let patch = format!("surface = \"{surface}\"\nx = [0.0, 9.0]\nz = [0.0, 9.0]\n");
            assert_eq!(desk.add("patches", &patch, true), 0);
        }
        let x = [key("obstacles"), Step::At(1), key("at"), Step::At(0)];
        desk.copy("obstacles", 0, &[(x.to_vec(), 2.0.into())]);
        assert!(desk.wrong.is_none(), "{:?}", desk.wrong);
        assert_eq!((desk.count("obstacles"), desk.count("patches")), (2, 2));
        let Made::Flat(flat) = desk.made() else {
            panic!("it is flat");
        };
        let config = flat.world.config();
        assert_eq!(
            config.patches[0].surface,
            SurfaceKind::Snow,
            "the new one is seen"
        );
        assert_eq!(config.obstacles[1].at.x, 2.0);
        assert_eq!(
            flat.look.obstacle("box"),
            WorldLook::default().obstacle("x")
        );
        println!("{}", texts(&desk).0);
        for _ in 0..4 {
            desk.undo();
        }
        assert_eq!(texts(&desk).0, bare);
    }
}
