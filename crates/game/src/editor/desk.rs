//! The world that is open: its two files, the fields that show them, and what they make.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use toml::{Table, Value};
use triphibian_sim::{EndlessWorld, WorldFile};

use super::pair::{Kind, Pair, Refusal};
use crate::fields::table::{self, Step};
use crate::fields::{Fields, Place, meaning};
use crate::files::library;
use crate::files::world_look::WorldLook;

/// What a new world begins with: everything is as usual.
const NEW: &str = "\
# A generated world. What is not said here is as in endless.toml, which lists every key.

kind = \"generated\"
";

/// Which of the two files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// What the physics reads.
    World,
    /// How it is drawn.
    Look,
}

/// A generated world as described by its files, to be looked at.
pub struct Made {
    pub world: EndlessWorld,
    pub look: WorldLook,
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
    made: Arc<Made>,
}

impl Desk {
    /// Opens the generated world of this name or path.
    pub fn open(name: &str, seed: u64, assets: &Path) -> Result<Self, String> {
        let pair = Pair::open(Kind::World, name, assets)?;
        let made = make(&pair, seed)?
            .ok_or_else(|| format!("{name} is a flat world: only generated ones can be opened"))?;
        // Of a path, the name of the file.
        let path = pair.saved().path();
        let stem = path
            .and_then(Path::file_stem)
            .and_then(|name| name.to_str());
        let name = stem.unwrap_or(name).to_owned();
        Ok(Self::with(&name, pair, made, seed, assets))
    }

    /// Begins a world with this name.
    pub fn new(name: &str, seed: u64, assets: &Path) -> Result<Self, Refusal> {
        let pair = Pair::new(Kind::World, name, NEW, assets)?;
        let made = make(&pair, seed).map_err(Refusal::Wrong)?;
        let made = made.expect("it says that it is generated");
        Ok(Self::with(name, pair, made, seed, assets))
    }

    fn with(name: &str, pair: Pair, made: Made, seed: u64, assets: &Path) -> Self {
        let meanings = [&*meaning::WORLD, &*meaning::WORLD_LOOK];
        let [usual, now] = [usual(), read(&pair)];
        let [(world, look), (now, now_look)] = [usual, now].map(|[a, b]| (a, b));
        let over = |usual: Table, now: Table, meanings| {
            Fields::over(usual.clone(), laid(usual, &now), meanings)
        };
        Self {
            assets: assets.to_owned(),
            name: name.to_owned(),
            pair,
            fields: [
                over(world, now, meanings[0]),
                over(look, now_look, meanings[1]),
            ],
            wrong: None,
            seed,
            made: made.into(),
        }
    }

    pub fn fields(&mut self, side: Side) -> &mut Fields {
        &mut self.fields[side as usize]
    }

    /// The world as it is now, or as it was when it was last accepted. It is another one after each change.
    pub fn made(&self) -> &Arc<Made> {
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
        // A file without a list has to be given all of it.
        let inside = row.path.iter().position(|step| matches!(step, Step::At(_)));
        let whole = &row.path[..inside.unwrap_or(row.path.len())];
        let value = |path: &[Step]| table::value(&fields.now, path);
        let (Some(now), Some(all)) = (value(&row.path), value(whole)) else {
            return;
        };
        let saved = match side {
            Side::World => Some(self.pair.saved().text()),
            Side::Look => self.pair.saved().look_text(),
        };
        let saved: Table = saved
            .and_then(|text| toml::from_str(text).ok())
            .unwrap_or_default();
        // As usual again: there is no need to say so, unless the file already did.
        let needless =
            Some(all) == table::value(&fields.file, whole) && table::value(&saved, whole).is_none();
        self.pair.change(going, |world, look| {
            let document = match side {
                Side::World => world,
                Side::Look => look,
            };
            if needless {
                document.take_out(whole);
            } else if !document.set(&row.path, now) {
                document.set(whole, all);
            }
        });
        self.refresh(Some((side, place)));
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
        for ((fields, usual), now) in self.fields.iter_mut().zip(usual()).zip(read(&self.pair)) {
            fields.renew(laid(usual, &now));
        }
        self.wrong = None;
        match make(&self.pair, self.seed) {
            Ok(Some(made)) => {
                self.made = made.into();
                self.fields
                    .iter_mut()
                    .for_each(|fields| fields.wrong = None);
            }
            Ok(None) => self.wrong = Some("this is not a generated world any more".into()),
            Err(why) => match last {
                Some((side, place)) => self.fields[side as usize].refuse(place, why),
                None => self.wrong = Some(why),
            },
        }
    }
}

/// What the files describe, unless it is a flat world.
fn make(pair: &Pair, seed: u64) -> Result<Option<Made>, String> {
    pair.check()?;
    let (world, look) = pair.files().world()?;
    Ok(match world {
        WorldFile::Generated(config) => Some(Made {
            world: EndlessWorld::from_config(seed, &config),
            look,
        }),
        WorldFile::Flat(_) => None,
    })
}

fn table(text: Option<&str>) -> Table {
    let mut table: Table = text
        .and_then(|text| toml::from_str(text).ok())
        .unwrap_or_default();
    // It says what the world is, which is no number to change.
    table.remove("kind");
    table
}

/// The two files as they are now.
fn read(pair: &Pair) -> [Table; 2] {
    let files = pair.files();
    [table(Some(files.text())), table(files.look_text())]
}

/// What holds for everything that a file leaves out.
fn usual() -> [Table; 2] {
    let files = library::usual_world();
    [table(Some(files.text())), table(files.look_text())]
}

/// `usual` with everything that `now` says, table by table.
fn laid(mut usual: Table, now: &Table) -> Table {
    for (key, value) in now {
        match (usual.get_mut(key), value) {
            (Some(Value::Table(usual)), Value::Table(now)) => {
                *usual = laid(std::mem::take(usual), now);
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
    use triphibian_sim::Environment;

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

    fn texts(desk: &Desk) -> (String, Option<String>) {
        let files = desk.pair.files();
        (
            files.text().to_owned(),
            files.look_text().map(str::to_owned),
        )
    }

    #[test]
    fn every_generated_world_opens_with_a_field_for_every_key() {
        let names = library::generated_worlds(&assets());
        assert!(
            names.len() >= 4 && !names.contains(&"slalom".to_owned()),
            "{names:?}"
        );
        for name in names {
            let mut desk = Desk::open(&name, 42, &assets()).unwrap();
            let rows = |fields: &Fields| fields.groups.iter().map(|g| g.rows.len()).sum::<usize>();
            assert_eq!(rows(desk.fields(Side::World)), 38, "{name}");
            // Two colours for each of seven materials, the sea and the hour.
            assert_eq!(rows(desk.fields(Side::Look)), 20, "{name}");
            assert!(!desk.pair.differs());
        }
        let flat = Desk::open("slalom", 42, &assets()).err().unwrap();
        assert!(flat.contains("flat"), "{flat}");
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
                desk.made().world.height(at.0, at.1),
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
        let mut desk = Desk::new("new", 42, &assets()).unwrap();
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
        assert_eq!(desk.made().look.ground.grass[1], [0.1, 0.2, 0.9]);
    }

    #[test]
    fn a_refused_number_is_told_at_its_row_and_the_world_stays() {
        let mut desk = Desk::open("endless", 42, &assets()).unwrap();
        let before = desk.made().clone();
        give(
            &mut desk,
            Side::World,
            &["hills", "height"],
            None,
            500.0.into(),
        );
        assert!(Arc::ptr_eq(&before, desk.made()));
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
        assert_eq!(desk.made().world.seed(), 7);
        assert!(!desk.pair.differs(), "the seed is not in the file");
    }
}
