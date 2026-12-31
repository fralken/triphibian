//! The world or the vehicle that is open: its two files, the fields that show them, and what they make.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use toml::{Table, Value};
use triphibian_sim::{EndlessWorld, FlatWorld, WorldFile};

use super::document::Document;
use super::pair::{Kind, Pair, Refusal};
use super::proportions::number;
use super::vehicle::{self, Built, Offer};
use crate::fields::table::{self, PAINTS, Step};
use crate::fields::{Fields, Place, meaning};
use crate::files::library::{self, Files};
use crate::files::vehicle_look::VehicleLook;
use crate::files::world_look::{CONCRETE, WorldLook};

/// What a new world begins with: everything is as usual.
const NEW_LAND: &str = "\
# A generated world. What is not said here has its default value: endless.toml lists every key.

kind = \"generated\"
";
const NEW_FLAT: &str = "\
# A flat world: a meadow, until something is added. See proving.toml for every key.

kind = \"flat\"
";

const NEW_WATER: &str = "\
# A flat world covered with water. See regatta.toml for what can be in it.

kind = \"flat\"
base = \"sand\"

[water]
depth = 8.0
waves = 0.3
";

/// What a new world can begin as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blank {
    Land,
    Flat,
    Water,
}

/// What holds in a flat world for the keys that it leaves out, but for the friction.
const USUAL_FLAT: &str = "\
base = \"grass\"
[start]
x = 0.0
z = 0.0
heading = 0.0
";
/// The same for a road.
const USUAL_ROAD: &str = "closed = false";
/// The same for an obstacle.
const USUAL_OBSTACLE: &str = "\
heading = 0.0
count = 1
step = [0.0, 0.0, 0.0]
";
/// The same for the water, if there is any.
const USUAL_WATER: &str = "\
depth = 8.0
waves = 0.3
from = 300.0
";
/// The order in which the keys of flat worlds are shown.
const ORDER: [&str; 7] = [
    "base",
    "start",
    "water",
    "roads",
    "patches",
    "obstacles",
    "friction",
];
const ORDER_ROAD: [&str; 4] = ["surface", "width", "closed", "points"];
const ORDER_OBSTACLE: [&str; 16] = [
    "name", "kind", "at", "size", "radius", "height", "length", "width", "angle", "mass", "moored",
    "heading", "surface", "friction", "count", "step",
];

/// Which of the two files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// What the physics reads.
    Physics,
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
    Vehicle(Arc<Built>),
}

pub struct Desk {
    assets: PathBuf,
    pub name: String,
    pub pair: Pair,
    fields: [Fields; 2],
    /// What holds for the keys that each file leaves out.
    usual: [Table; 2],
    /// Why the files would be refused, when no row is to blame.
    pub wrong: Option<String>,
    seed: u64,
    /// The last version that was not refused.
    made: Made,
}

impl Desk {
    /// Opens the world or the vehicle of this name or path.
    pub fn open(kind: Kind, name: &str, seed: u64, assets: &Path) -> Result<Self, String> {
        let mut pair = Pair::open(kind, name, assets)?;
        if kind == Kind::Vehicle && pair.saved().look_text().is_none() {
            // It was drawn with the look shipped for its kind: from now on with one of its own.
            let (config, _) = pair.files().vehicle()?;
            let text = VehicleLook::shipped(&config);
            pair.attempt(|_, look| *look = Document::new(text).expect("a shipped look"))?;
        }
        // Of a path, the name of the file.
        let path = pair.saved().path();
        let stem = path
            .and_then(Path::file_stem)
            .and_then(|name| name.to_str());
        let name = stem.unwrap_or(name).to_owned();
        Self::with(&name, pair, seed, assets)
    }

    /// Begins a world with this name.
    pub fn new(name: &str, blank: Blank, seed: u64, assets: &Path) -> Result<Self, Refusal> {
        let text = match blank {
            Blank::Land => NEW_LAND,
            Blank::Flat => NEW_FLAT,
            Blank::Water => NEW_WATER,
        };
        let pair = Pair::new(Kind::World, name, text, None, assets)?;
        Self::with(name, pair, seed, assets).map_err(Refusal::Wrong)
    }

    /// Begins a vehicle with this name: the one called `from` with other half sizes and another mass.
    pub fn resized(
        name: &str,
        from: &str,
        (half, mass): ([f64; 3], f64),
        seed: u64,
        assets: &Path,
    ) -> Result<Self, Refusal> {
        let files = library::vehicle_files(from, assets).map_err(Refusal::Wrong)?;
        let text = vehicle::resized(files.text(), from, half, mass).map_err(Refusal::Wrong)?;
        let look = match files.look_text() {
            Some(look) => look.to_owned(),
            None => {
                let (config, _) = files.vehicle().map_err(Refusal::Wrong)?;
                VehicleLook::shipped(&config).to_owned()
            }
        };
        let pair = Pair::new(Kind::Vehicle, name, &text, Some(look), assets)?;
        Self::with(name, pair, seed, assets).map_err(Refusal::Wrong)
    }

    fn with(name: &str, pair: Pair, seed: u64, assets: &Path) -> Result<Self, String> {
        let made = make(&pair, seed)?;
        let meanings = match pair.kind {
            Kind::World => [&meaning::WORLD, &meaning::WORLD_LOOK],
            Kind::Vehicle => [&meaning::VEHICLE, &meaning::VEHICLE_LOOK],
        };
        let mut desk = Self {
            assets: assets.to_owned(),
            name: name.to_owned(),
            pair,
            fields: meanings.map(|meanings| Fields::new(Table::new(), meanings)),
            usual: Default::default(),
            wrong: None,
            seed,
            made,
        };
        desk.lay_out();
        Ok(desk)
    }

    pub fn fields(&mut self, side: Side) -> &mut Fields {
        &mut self.fields[side as usize]
    }

    /// What is described now, or was when it was last accepted. It is another one after each change.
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
            Side::Physics => Some(self.pair.saved().text()),
            Side::Look => self.pair.saved().look_text(),
        };
        let saved = parse(saved);
        // The default again: there is no need to say so, unless the file already did.
        let usual = table::value(&self.usual[side as usize], whole);
        let needless = Some(all) == usual && table::value(&saved, whole).is_none();
        let kind = self.pair.kind;
        self.pair.change(going, |world, look| {
            let document = match side {
                Side::Physics => &mut *world,
                Side::Look => &mut *look,
            };
            if needless {
                document.take_out(whole);
            } else if !document.set(&row.path, now) {
                document.set(whole, all);
            }
            if side == Side::Physics && kind == Kind::World {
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

    /// Adds what `text` says to a list, at its beginning or at its end. Gives its place there.
    pub fn add(
        &mut self,
        side: Side,
        list: &str,
        text: &str,
        first: bool,
    ) -> Result<usize, String> {
        let last = self.count(side, list);
        let to = if first { 0 } else { last };
        self.attempt(side, |file, _| {
            file.add(list, text);
            file.shift(list, last, to);
        })?;
        Ok(to)
    }

    /// Repeats one of a list, and writes `changes` into the copy, which comes right after it.
    pub fn copy(
        &mut self,
        side: Side,
        list: &str,
        at: usize,
        changes: &[(Vec<Step>, Value)],
    ) -> Result<(), String> {
        self.attempt(side, |file, _| {
            file.copy(list, at);
            for (path, value) in changes {
                file.set(path, value);
            }
        })
    }

    pub fn remove(&mut self, side: Side, list: &str, at: usize) -> Result<(), String> {
        let world = self.pair.kind == Kind::World;
        self.attempt(side, |file, look| {
            file.remove(list, at);
            if world && side == Side::Physics {
                follow(file, look, None);
            }
        })
    }

    /// Puts a point into a road of the world, and writes `changes`.
    pub fn add_point(
        &mut self,
        [road, at]: [usize; 2],
        point: &Value,
        changes: &[(Vec<Step>, Value)],
    ) -> Result<(), String> {
        self.attempt(Side::Physics, |world, _| {
            for (path, value) in changes {
                world.set(path, value);
            }
            world.insert(&points(road), at, point);
        })
    }

    pub fn remove_point(&mut self, [road, at]: [usize; 2]) -> Result<(), String> {
        self.attempt(Side::Physics, |world, _| world.pull(&points(road), at))
    }

    /// Gives one of a list another place in it.
    pub fn shift(&mut self, side: Side, list: &str, from: usize, to: usize) -> Result<(), String> {
        self.attempt(side, |file, _| file.shift(list, from, to))
    }

    /// Changes the file of one side, or both of them, unless the game would then refuse them. The first that
    /// `change` is given is that of `side`.
    fn attempt(
        &mut self,
        side: Side,
        change: impl FnOnce(&mut Document, &mut Document),
    ) -> Result<(), String> {
        let done = self.pair.attempt(|physics, look| match side {
            Side::Physics => change(physics, look),
            Side::Look => change(look, physics),
        });
        self.refresh(None);
        done
    }

    /// How many there are in a list.
    pub fn count(&self, side: Side, list: &str) -> usize {
        let list = self.fields[side as usize]
            .now
            .get(list)
            .and_then(Value::as_array);
        list.map_or(0, Vec::len)
    }

    /// Adds a paint like another, or a grey one.
    pub fn add_paint(&mut self, name: &str, like: Option<&str>) -> Result<(), String> {
        let good = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if name.is_empty() || !name.chars().all(good) {
            return Err("a name has letters, digits, - and _".into());
        }
        let paints = &self.fields[1].now[PAINTS];
        if paints.get(name).is_some() {
            return Err(format!("there is a paint {name} already"));
        }
        let saved = parse(self.pair.files().look_text());
        let like = like.and_then(|like| saved.get(PAINTS)?.get(like)?.as_table().cloned());
        let paint = like.unwrap_or_else(vehicle::grey);
        self.attempt(Side::Look, |look, _| {
            for (key, value) in &paint {
                let path = [PAINTS, name, key].map(|key| Step::Key(key.into()));
                look.set(&path, value);
            }
        })
    }

    /// What other vehicles of this kind have, and this one could have too.
    pub fn offers(&self) -> Vec<Offer> {
        vehicle::offers(&self.pair.files(), &self.assets)
    }

    pub fn accept(&mut self, offer: &Offer) -> Result<(), String> {
        let from = vehicle::documents(&library::vehicle_files(&offer.from, &self.assets)?)?;
        self.attempt(Side::Physics, |physics, look| {
            vehicle::graft([physics, look], &from, &offer.keys);
        })
    }

    /// Takes a whole table away, or a paint, and what cannot be without it.
    pub fn take_out(&mut self, side: Side, path: &[Step]) -> Result<(), String> {
        let alone = self.attempt(side, |file, _| file.take_out(path));
        let ([Step::Key(key)], Err(_)) = (path, &alone) else {
            return alone;
        };
        let itself = [key.as_str()];
        let sets = [&itself[..]].into_iter().chain(
            vehicle::TOGETHER
                .into_iter()
                .map(|(_, set)| set)
                .filter(|set| set.contains(&key.as_str())),
        );
        for set in sets {
            if self
                .attempt(Side::Physics, |physics, look| {
                    vehicle::strip([physics, look], set)
                })
                .is_ok()
            {
                return Ok(());
            }
        }
        alone
    }

    pub fn undo(&mut self) {
        self.pair.undo();
        self.refresh(None);
    }

    pub fn redo(&mut self) {
        self.pair.redo();
        self.refresh(None);
    }

    pub fn save(&mut self, over: bool) -> Result<(), Refusal> {
        self.pair.save(over)?;
        self.lay_out();
        Ok(())
    }

    pub fn save_as(&mut self, name: &str, over: bool) -> Result<(), Refusal> {
        self.pair.save_as(name, &self.assets, over)?;
        self.name = name.to_owned();
        self.lay_out();
        Ok(())
    }

    /// Gives the fields what the files say now, and what they said when they were saved.
    fn lay_out(&mut self) {
        let tables = tables(&self.pair, self.made.is_flat());
        for (which, shown) in tables.into_iter().enumerate() {
            self.fields[which].renew(shown.against, shown.now, shown.usual.clone());
            self.usual[which] = shown.usual;
        }
    }

    /// Reads the files as they are now, of which the row at a place was changed last.
    fn refresh(&mut self, last: Option<(Side, Place)>) {
        self.lay_out();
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
    /// Whether it is a flat world without water, in which nothing floats.
    pub fn is_dry(&self) -> bool {
        self.is_flat() && self.depth().is_none()
    }

    /// How deep the water of a flat world is, if it has any, in metres.
    pub fn depth(&self) -> Option<f64> {
        match self {
            Self::Flat(flat) => flat.world.config().water.map(|water| water.depth),
            _ => None,
        }
    }

    pub fn is_flat(&self) -> bool {
        matches!(self, Self::Flat(_))
    }
}

/// Where the file has the points of a road.
pub fn points(road: usize) -> Vec<Step> {
    vec![
        Step::Key("roads".into()),
        Step::At(road),
        Step::Key("points".into()),
    ]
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
    if pair.kind == Kind::Vehicle {
        let (vehicle, look) = pair.files().vehicle()?;
        return Ok(Made::Vehicle(Arc::new(Built { vehicle, look })));
    }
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

pub fn parse(text: Option<&str>) -> Table {
    text.and_then(|text| toml::from_str(text).ok())
        .unwrap_or_default()
}

/// A file as its fields show it.
pub struct Shown {
    /// What holds for the keys that may be left out.
    pub usual: Table,
    /// What the rows are compared with, and can be put back to.
    pub against: Table,
    /// What holds now.
    pub now: Table,
}

/// The two files as they are now, compared with those on the disk.
fn tables(pair: &Pair, flat: bool) -> [Shown; 2] {
    if pair.kind == Kind::Vehicle {
        return vehicle::tables(&pair.files(), pair.saved());
    }
    let [world, look] = world_tables(&pair.files(), flat);
    let [was, look_was] = world_tables(pair.saved(), flat);
    let shown = |[usual, now]: [Table; 2], [_, was]: [Table; 2]| Shown {
        against: comparable(was, &now),
        usual,
        now,
    };
    [shown(world, was), shown(look, look_was)]
}

/// `was` without the lists that are not as long as they are `now`, such as the points of a road: which one
/// is which is not known.
pub fn comparable(mut was: Table, now: &Table) -> Table {
    let long = |value: Option<&Value>| value.and_then(Value::as_array).map(Vec::len);
    was.retain(|key, value| !value.is_array() || long(Some(value)) == long(now.get(key)));
    for (key, value) in &mut was {
        let (Value::Array(was), Some(Value::Array(now))) = (value, now.get(key)) else {
            continue;
        };
        for (was, now) in was.iter_mut().zip(now) {
            if let (Value::Table(was), Value::Table(now)) = (was, now) {
                *was = comparable(std::mem::take(was), now);
            }
        }
    }
    was
}

/// For each file of a world what holds for the keys that may be left out, and all that holds. Without what the world
/// is, which is not to be changed.
fn world_tables(files: &Files, flat: bool) -> [[Table; 2]; 2] {
    let mut now = [parse(Some(files.text())), parse(files.look_text())];
    let usual = library::usual_world();
    let mut usual = [parse(Some(usual.text())), parse(usual.look_text())];
    now[0].remove("kind");
    usual[0].remove("kind");
    if flat {
        usual = usual_flat(&mut now, usual);
    }
    let [world, look] = usual;
    let [mut now, now_look] = [laid(world.clone(), &now[0]), laid(look.clone(), &now[1])];
    if flat {
        now = ordered(now, &ORDER);
        for (list, order) in [("roads", &ORDER_ROAD[..]), ("obstacles", &ORDER_OBSTACLE)] {
            for one in each(&mut now, list) {
                *one = ordered(std::mem::take(one), order);
            }
        }
    }
    [[world, now], [look, now_look]]
}

/// The tables of a list.
fn each<'a>(world: &'a mut Table, list: &str) -> impl Iterator<Item = &'a mut Table> {
    let all = world.get_mut(list).and_then(Value::as_array_mut);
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
    let wet = now[0].contains_key("water");
    if wet {
        world.insert("water".into(), Value::Table(parse(Some(USUAL_WATER))));
    }
    let roads = each(&mut now[0], "roads").map(|_| Value::Table(parse(Some(USUAL_ROAD))));
    let roads: Vec<_> = roads.collect();
    if !roads.is_empty() {
        world.insert("roads".into(), Value::Array(roads));
    }
    let mut obstacles = Vec::new();
    for one in each(&mut now[0], "obstacles") {
        let ramp = one
            .get("kind")
            .is_some_and(|kind| kind.as_str() == Some("ramp"));
        let word = |key| one.get(key).and_then(Value::as_str);
        if let Some(name) = word("name") {
            colours.insert(name.to_owned(), grey.clone());
        }
        let mut usual = parse(Some(USUAL_OBSTACLE));
        // A ramp cannot move.
        if !ramp {
            usual.insert("mass".to_owned(), Value::Float(0.0));
        }
        let mass = one.get("mass").and_then(number);
        if wet && mass.is_some_and(|mass| mass > 0.0) {
            usual.insert("moored".to_owned(), Value::Float(0.0));
        }
        let grip = word("surface").and_then(|surface| grips.get(surface));
        usual.extend(grip.map(|grip| ("friction".to_owned(), grip.clone())));
        obstacles.push(Value::Table(usual));
    }
    if !obstacles.is_empty() {
        world.insert("obstacles".into(), Value::Array(obstacles));
    }

    if !wet {
        look.remove("sea");
        if let Some(Value::Table(ground)) = look.get_mut("ground") {
            ground.remove("sea_bed");
        }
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
pub fn ordered(mut table: Table, order: &[&str]) -> Table {
    let first: Vec<_> = order
        .iter()
        .filter_map(|key| table.remove_entry(*key))
        .collect();
    first.into_iter().chain(table).collect()
}

/// `usual` with everything that `now` says, table by table.
pub fn laid(mut usual: Table, now: &Table) -> Table {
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
    use super::super::pair::tests::Folder;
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
            Made::Flat(_) | Made::Vehicle(_) => panic!("it is not land"),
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
            let mut desk = Desk::open(Kind::World, &name, 42, &assets()).unwrap();
            assert!(!desk.pair.differs());
            if desk.made().is_flat() {
                continue;
            }
            let rows = |fields: &Fields| fields.groups.iter().map(|g| g.rows.len()).sum::<usize>();
            assert_eq!(rows(desk.fields(Side::Physics)), 40, "{name}");
            // Two colours for each of seven materials, the sea and the hour.
            assert_eq!(rows(desk.fields(Side::Look)), 20, "{name}");
        }
    }

    #[test]
    fn a_file_says_only_what_is_not_as_usual() {
        let mut desk = Desk::open(Kind::World, "alps", 42, &assets()).unwrap();
        let was = texts(&desk);
        let path = ["bumps", "height"];
        give(&mut desk, Side::Physics, &path, None, 0.2.into());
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
        give(&mut desk, Side::Physics, &path, None, 0.12.into());
        assert_eq!(texts(&desk), was, "the default again");
        // What the file said already it goes on saying.
        give(
            &mut desk,
            Side::Physics,
            &["hills", "height"],
            None,
            18.0.into(),
        );
        assert_eq!(
            texts(&desk).0,
            was.0.replace("height = 30.0", "height = 18.0")
        );

        // One colour of two, in a look that has neither.
        let mut desk = Desk::new("new", Blank::Land, 42, &assets()).unwrap();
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
    fn worlds_and_vehicles_are_compared_with_their_own_file_as_it_was_saved() {
        let height = [key("mountains"), key("height")];
        let of = |fields: &Fields| {
            [&fields.file, &fields.now].map(|all| table::value(all, &height).cloned())
        };
        for name in library::worlds(&assets()) {
            let mut desk = Desk::open(Kind::World, &name, 42, &assets()).unwrap();
            for side in [Side::Physics, Side::Look] {
                let fields = desk.fields(side);
                assert_eq!(fields.now, fields.file, "{name}");
            }
        }
        let folder = Folder::new("compared");
        let mut desk = Desk::open(Kind::World, "alps", 42, &folder.0).unwrap();
        let [Some(was), _] = of(desk.fields(Side::Physics)) else {
            panic!("it says how high they are");
        };
        let path = ["mountains", "height"];
        let higher = Value::Float(was.as_float().unwrap() + 5.0);
        give(&mut desk, Side::Physics, &path, None, higher.clone());
        let changed = [Some(was), Some(higher.clone())];
        assert_eq!(of(desk.fields(Side::Physics)), changed);
        let made = land(&desk).clone();
        desk.save(false).unwrap();
        let saved = [Some(higher.clone()), Some(higher)];
        assert_eq!(of(desk.fields(Side::Physics)), saved);
        assert!(Arc::ptr_eq(&made, land(&desk)), "it is still the same land");
        desk.undo();
        assert_eq!(of(desk.fields(Side::Physics)), {
            let [was, higher] = changed;
            [higher, was]
        });

        let mut desk = Desk::open(Kind::Vehicle, "van", 42, &folder.0).unwrap();
        give(
            &mut desk,
            Side::Physics,
            &["body", "mass"],
            None,
            2222.0.into(),
        );
        let fields = desk.fields(Side::Physics);
        assert_ne!(fields.now, fields.file);
        desk.save(false).unwrap();
        let fields = desk.fields(Side::Physics);
        assert_eq!(fields.now, fields.file);
    }

    #[test]
    fn a_refused_number_is_told_at_its_row_and_the_world_stays() {
        let mut desk = Desk::open(Kind::World, "endless", 42, &assets()).unwrap();
        let before = land(&desk).clone();
        give(
            &mut desk,
            Side::Physics,
            &["hills", "height"],
            None,
            500.0.into(),
        );
        assert!(Arc::ptr_eq(&before, land(&desk)));
        let (_, why) = desk.fields(Side::Physics).wrong.clone().expect("refused");
        assert!(why.starts_with("invalid world: hills"), "{why}");
        assert!(matches!(desk.save_as("x", true), Err(Refusal::Wrong(_))));
        desk.undo();
        assert!(desk.fields(Side::Physics).wrong.is_none() && desk.wrong.is_none());
        let fields = desk.fields(Side::Physics);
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
        let fields = desk.fields(Side::Physics);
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
        desk.change(Side::Physics, place, false);
    }

    #[test]
    fn a_flat_world_shows_what_its_file_leaves_out() {
        let mut desk = Desk::open(Kind::World, "proving", 42, &assets()).unwrap();
        let fields = desk.fields(Side::Physics);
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
        // Its heading says what it is.
        let one = table::value(&fields.now, &[key("obstacles"), Step::At(3)]);
        let heading = one.and_then(meaning::which);
        assert_eq!(heading.as_deref(), Some("crate (box)"));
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
            (Some(0.6), Some(0.6))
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
        let mut desk = Desk::open(Kind::World, "proving", 42, &assets()).unwrap();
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
        let mut desk = Desk::open(Kind::World, "proving", 42, &assets()).unwrap();
        let was = texts(&desk);
        let colours = |desk: &Desk| texts(desk).1.unwrap();
        give_obstacle(&mut desk, 6, "name", "fence".into());
        assert!(desk.wrong.is_none() && desk.fields(Side::Physics).wrong.is_none());
        assert!(colours(&desk).contains("fence = [0.55, 0.54, 0.5]"));
        assert!(!colours(&desk).contains("wall ="));
        desk.undo();
        assert_eq!(texts(&desk), was, "in one step");
        // There are other crates.
        give_obstacle(&mut desk, 3, "name", "chest".into());
        assert_eq!(texts(&desk).1, was.1);
        desk.remove(Side::Physics, "obstacles", 0).unwrap();
        assert!(!colours(&desk).contains("ramp =") && desk.wrong.is_none());
    }

    #[test]
    fn a_world_of_water_shows_what_belongs_to_water() {
        let shown = |desk: &mut Desk, side, path: &[Step]| {
            table::value(&desk.fields(side).now, path).cloned()
        };
        let mut desk = Desk::new("new", Blank::Water, 42, &assets()).unwrap();
        assert_eq!(desk.made().depth(), Some(8.0));
        // Left out of the file.
        let from = shown(&mut desk, Side::Physics, &[key("water"), key("from")]);
        assert_eq!(from, Some(300.0.into()));
        assert!(shown(&mut desk, Side::Look, &[key("sea")]).is_some());
        for (mass, chain) in [("", None), ("mass = 9.0\n", Some(Value::Float(0.0)))] {
            let one = format!(
                "name = \"ball\"\nkind = \"ball\"\nradius = 0.5\nat = [0.0, 0.0, 0.0]\nsurface = \"rubber\"\n{mass}"
            );
            let at = desk.add(Side::Physics, "obstacles", &one, false).unwrap();
            let moored = [key("obstacles"), Step::At(at), key("moored")];
            assert_eq!(shown(&mut desk, Side::Physics, &moored), chain);
        }

        let mut dry = Desk::new("new", Blank::Flat, 42, &assets()).unwrap();
        assert!(dry.made().is_dry());
        assert!(shown(&mut dry, Side::Physics, &[key("water")]).is_none());
        assert!(shown(&mut dry, Side::Look, &[key("sea")]).is_none());
    }

    #[test]
    fn a_new_flat_world_is_filled_piece_by_piece() {
        let mut desk = Desk::new("new", Blank::Flat, 42, &assets()).unwrap();
        let bare = texts(&desk).0;
        let one = "name = \"box\"\nkind = \"box\"\nsize = [1.0, 1.0, 1.0]\nat = [0.0, 0.0, -5.0]\nsurface = \"metal\"\n";
        assert_eq!(desk.add(Side::Physics, "obstacles", one, false), Ok(0));
        for surface in ["sand", "snow"] {
            let patch = format!("surface = \"{surface}\"\nx = [0.0, 9.0]\nz = [0.0, 9.0]\n");
            assert_eq!(desk.add(Side::Physics, "patches", &patch, true), Ok(0));
        }
        let x = [key("obstacles"), Step::At(1), key("at"), Step::At(0)];
        desk.copy(Side::Physics, "obstacles", 0, &[(x.to_vec(), 2.0.into())])
            .unwrap();
        assert!(desk.wrong.is_none(), "{:?}", desk.wrong);
        assert_eq!(
            (
                desk.count(Side::Physics, "obstacles"),
                desk.count(Side::Physics, "patches")
            ),
            (2, 2)
        );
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
