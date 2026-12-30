//! What is being edited: the two files of a vehicle or of a world, with the way back and the way to
//! the disk.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::editor::document::Document;
use crate::files::library::{self, Files};

/// What a pair of files describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Vehicle,
    World,
}

impl Kind {
    /// The folder of the assets for files of this kind.
    pub fn folder(self) -> &'static str {
        match self {
            Kind::Vehicle => "vehicles",
            Kind::World => "worlds",
        }
    }
}

/// Why a pair was not saved.
#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    /// The game would refuse it too.
    Wrong(String),
    /// It is part of the program: it needs a name.
    Nameless,
    /// Not a name for a file.
    BadName,
    /// There are other files with this name.
    Taken(String),
    /// Somebody else has changed the files since they were opened or saved.
    Changed,
    /// The disk refused it.
    Disk(String),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wrong(why) | Self::Disk(why) => f.write_str(why),
            Self::Nameless => f.write_str("this one is part of the program: save it under a name"),
            Self::BadName => f.write_str("a name has letters, digits, - and _"),
            Self::Taken(name) => write!(f, "the name {name} is taken"),
            Self::Changed => f.write_str("the files have changed on disk since they were opened"),
        }
    }
}

/// The texts at some moment.
type Texts = [String; 2];

/// The two files, as they are now.
pub struct Pair {
    pub kind: Kind,
    documents: [Document; 2],
    /// As they are on disk, as far as is known.
    saved: Files,
    past: Vec<Texts>,
    future: Vec<Texts>,
    /// A change is going on that began with the last of `past`.
    going: bool,
    /// It has never been on the disk.
    fresh: bool,
}

impl Pair {
    /// Opens the vehicle or world of this name or path.
    pub fn open(kind: Kind, asked: &str, assets: &Path) -> Result<Self, String> {
        let saved = match kind {
            Kind::Vehicle => library::vehicle_files(asked, assets)?,
            Kind::World => library::world_files(asked, assets)?,
        };
        Self::from(kind, saved, false)
    }

    /// Something new with these texts, to be saved under `name` in the folder of the assets.
    pub fn new(
        kind: Kind,
        name: &str,
        text: &str,
        look: Option<String>,
        assets: &Path,
    ) -> Result<Self, Refusal> {
        let path = path(kind, name, assets)?;
        if Files::taken(&path) {
            return Err(Refusal::Taken(name.into()));
        }
        let files = Files::new(String::new(), path).with(text.into(), look);
        Self::from(kind, files, true).map_err(Refusal::Wrong)
    }

    fn from(kind: Kind, saved: Files, fresh: bool) -> Result<Self, String> {
        check(kind, &saved)?;
        let document = |text: &str| Document::new(text).map_err(|e| e.to_string());
        Ok(Self {
            kind,
            documents: [
                document(saved.text())?,
                document(saved.look_text().unwrap_or_default())?,
            ],
            saved,
            past: Vec::new(),
            future: Vec::new(),
            going: false,
            fresh,
        })
    }

    fn texts(&self) -> Texts {
        self.documents.each_ref().map(Document::text)
    }

    /// The files as they would be saved now.
    pub fn files(&self) -> Files {
        let [text, look] = self.texts();
        // A pair that had no look goes on without, until something is said in it.
        let look = (self.saved.look_text().is_some() || !look.trim().is_empty()).then_some(look);
        self.saved.with(text, look)
    }

    /// Whether there is something to save.
    pub fn differs(&self) -> bool {
        self.fresh || self.files() != self.saved
    }

    /// What of a file is on the disk already, as far as is known.
    pub fn saved(&self) -> &Files {
        &self.saved
    }

    /// Changes one of the files, or both, as one step to go back over. A change that is still `going`, such
    /// as a drag of the mouse, is one step with those that follow it, up to [`Pair::finish`].
    pub fn change(&mut self, going: bool, change: impl FnOnce(&mut Document, &mut Document)) {
        let before = self.texts();
        let [physics, look] = &mut self.documents;
        change(physics, look);
        if !self.going && self.texts() != before {
            self.past.push(before);
            self.future.clear();
            self.going = going;
        }
        self.going &= going;
    }

    /// Changes the files as one step, unless the game would then refuse them: they stay as they were, and it
    /// says why. If they were refused already, any change is as good.
    pub fn attempt(
        &mut self,
        change: impl FnOnce(&mut Document, &mut Document),
    ) -> Result<(), String> {
        self.finish();
        let (before, fine) = (self.texts(), self.check().is_ok());
        let [physics, look] = &mut self.documents;
        change(physics, look);
        if fine && let Err(why) = self.check() {
            self.put(&before);
            return Err(why);
        }
        if self.texts() != before {
            self.past.push(before);
            self.future.clear();
        }
        Ok(())
    }

    /// The change that was going on is over.
    pub fn finish(&mut self) {
        // Dragged there and back again is no change.
        if std::mem::take(&mut self.going) && self.past.last() == Some(&self.texts()) {
            self.past.pop();
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn undo(&mut self) {
        self.finish();
        if let Some(texts) = self.past.pop() {
            self.future.push(self.texts());
            self.put(&texts);
        }
    }

    pub fn redo(&mut self) {
        self.finish();
        if let Some(texts) = self.future.pop() {
            self.past.push(self.texts());
            self.put(&texts);
        }
    }

    fn put(&mut self, texts: &Texts) {
        for (document, text) in self.documents.iter_mut().zip(texts) {
            // It was a document before.
            if let Ok(old) = Document::new(text) {
                *document = old;
            }
        }
    }

    /// Says why the game would refuse the files as they are now, if it would.
    pub fn check(&self) -> Result<(), String> {
        let files = self.files();
        check(self.kind, &files).map_err(|why| files.without_name(&why))
    }

    /// Writes the files where they came from. With `over`, also if they are no longer as they were.
    pub fn save(&mut self, over: bool) -> Result<(), Refusal> {
        let files = self.files();
        self.check().map_err(Refusal::Wrong)?;
        let path = files.path().ok_or(Refusal::Nameless)?;
        let there = Files::on_disk(path).map_err(Refusal::Disk)?;
        if !over && there.is_some_and(|there| there != self.saved) {
            return Err(Refusal::Changed);
        }
        self.write(files)
    }

    /// Writes the files under another name in the folder of the assets, and goes on with those. With
    /// `over`, also if there are others.
    pub fn save_as(&mut self, name: &str, assets: &Path, over: bool) -> Result<(), Refusal> {
        let path = path(self.kind, name, assets)?;
        self.check().map_err(Refusal::Wrong)?;
        let files = self.files().at(path.clone());
        if !over && Files::taken(&path) {
            return Err(Refusal::Taken(name.into()));
        }
        self.write(files)
    }

    fn write(&mut self, files: Files) -> Result<(), Refusal> {
        files.write().map_err(Refusal::Disk)?;
        self.saved = files;
        self.fresh = false;
        Ok(())
    }
}

/// Where something of this name is kept.
fn path(kind: Kind, name: &str, assets: &Path) -> Result<PathBuf, Refusal> {
    let good = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if name.is_empty() || !name.chars().all(good) {
        return Err(Refusal::BadName);
    }
    Ok(assets.join(kind.folder()).join(format!("{name}.toml")))
}

fn check(kind: Kind, files: &Files) -> Result<(), String> {
    match kind {
        Kind::Vehicle => files.vehicle().map(drop),
        Kind::World => files.world().map(drop),
    }
}

#[cfg(test)]
pub mod tests {
    use std::fs;

    use super::*;
    use crate::fields::table::Step;

    /// A copy of some of the shipped files, removed at the end of the test.
    /// A folder of assets to write in, taken away at the end.
    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let at = format!("triphibian-pair-{name}-{}", std::process::id());
            let folder = Self(std::env::temp_dir().join(at));
            let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
            for (kind, name) in [
                ("vehicles", "van"),
                ("worlds", "proving"),
                ("worlds", "alps"),
            ] {
                fs::create_dir_all(folder.0.join(kind)).unwrap();
                for end in ["toml", "look.toml"] {
                    let file = format!("{kind}/{name}.{end}");
                    fs::copy(shipped.join(&file), folder.0.join(&file)).unwrap();
                }
            }
            folder
        }

        pub fn read(&self, file: &str) -> String {
            fs::read_to_string(self.0.join(file)).unwrap()
        }

        fn files(&self) -> usize {
            let kinds = ["vehicles", "worlds"].map(|kind| self.0.join(kind));
            let count = |folder| fs::read_dir(folder).unwrap().count();
            kinds.iter().map(count).sum()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn give(pair: &mut Pair, going: bool, path: [&str; 2], value: f64) {
        let path = path.map(|key| Step::Key(key.into()));
        pair.change(going, |physics, _| {
            assert!(physics.set(&path, &value.into()));
        });
    }

    fn mass(pair: &mut Pair, going: bool, value: f64) {
        give(pair, going, ["body", "mass"], value);
    }

    #[test]
    fn a_pair_is_saved_where_it_came_from_with_only_what_changed() {
        let folder = Folder::new("save");
        let was = folder.read("vehicles/van.toml");
        let look = folder.read("vehicles/van.look.toml");
        let mut pair = Pair::open(Kind::Vehicle, "van", &folder.0).unwrap();
        assert!(!pair.differs());
        mass(&mut pair, false, 2345.0);
        assert!(pair.differs());
        assert_eq!(folder.read("vehicles/van.toml"), was, "not yet");
        pair.save(false).unwrap();
        assert!(!pair.differs());
        let now = folder.read("vehicles/van.toml");
        let changed = was.lines().zip(now.lines()).filter(|(a, b)| a != b).count();
        assert_eq!((changed, was.lines().count()), (1, now.lines().count()));
        assert_eq!(folder.read("vehicles/van.look.toml"), look);
        assert_eq!(folder.files(), 6, "nothing is left over");
    }

    #[test]
    fn what_the_game_would_refuse_is_not_saved() {
        let folder = Folder::new("wrong");
        let was = folder.read("vehicles/van.toml");
        let mut pair = Pair::open(Kind::Vehicle, "van", &folder.0).unwrap();
        mass(&mut pair, false, -1.0);
        for refused in [pair.save(true), pair.save_as("light", &folder.0, true)] {
            assert!(matches!(&refused, Err(Refusal::Wrong(why)) if why.contains("mass")));
        }
        assert_eq!(folder.read("vehicles/van.toml"), was);
        assert_eq!(folder.files(), 6);
    }

    #[test]
    fn another_name_makes_other_files_and_asks_before_replacing_any() {
        let folder = Folder::new("names");
        let was = folder.read("worlds/alps.toml");
        let mut pair = Pair::open(Kind::World, "alps", &folder.0).unwrap();
        give(&mut pair, false, ["bumps", "height"], 0.2);
        for bad in ["", "a b", "../alps", "alps.look", "è"] {
            assert_eq!(pair.save_as(bad, &folder.0, true), Err(Refusal::BadName));
        }
        let taken = Err(Refusal::Taken("proving".into()));
        assert_eq!(pair.save_as("proving", &folder.0, false), taken);
        pair.save_as("my-alps_2", &folder.0, false).unwrap();
        assert_eq!(folder.read("worlds/alps.toml"), was);
        assert_eq!(folder.files(), 8);
        // From now on it is the new one that is saved.
        give(&mut pair, false, ["bumps", "height"], 0.25);
        pair.save(false).unwrap();
        let new = folder.read("worlds/my-alps_2.toml");
        assert_eq!(new, format!("{was}\n[bumps]\nheight = 0.25\n"));
        pair.save_as("proving", &folder.0, true).unwrap();
        assert_eq!(folder.read("worlds/proving.toml"), new);
    }

    #[test]
    fn files_changed_by_somebody_else_are_not_lost() {
        let folder = Folder::new("changed");
        let mut pair = Pair::open(Kind::Vehicle, "van", &folder.0).unwrap();
        mass(&mut pair, false, 2000.0);
        let theirs = format!("{}# mine\n", folder.read("vehicles/van.look.toml"));
        fs::write(folder.0.join("vehicles/van.look.toml"), &theirs).unwrap();
        assert_eq!(pair.save(false), Err(Refusal::Changed));
        assert_eq!(folder.read("vehicles/van.look.toml"), theirs);
        pair.save(true).unwrap();
        assert!(!folder.read("vehicles/van.look.toml").contains("mine"));
        // Taken away: there is nothing to lose.
        for end in ["toml", "look.toml"] {
            fs::remove_file(folder.0.join(format!("vehicles/van.{end}"))).unwrap();
        }
        pair.save(false).unwrap();
        assert_eq!(folder.files(), 6);
    }

    #[test]
    fn what_is_part_of_the_program_needs_a_name() {
        let folder = Folder::new("built-in");
        let mut pair = Pair::open(Kind::Vehicle, "car", &folder.0).unwrap();
        assert_eq!(pair.save(true), Err(Refusal::Nameless));
        pair.save_as("car", &folder.0, false).unwrap();
        assert_eq!(folder.files(), 8);
        pair.save(false).unwrap();
    }

    #[test]
    fn a_world_without_a_look_leaves_none_behind() {
        let folder = Folder::new("bare");
        let look = folder.0.join("worlds/alps.look.toml");
        assert!(look.exists());
        let mut pair = Pair::new(
            Kind::World,
            "mine",
            "[hills]\nheight = 9.0\n",
            None,
            &folder.0,
        )
        .unwrap();
        pair.save_as("alps", &folder.0, true).unwrap();
        assert!(!look.exists(), "it was that of the world replaced");
        assert_eq!(pair.save(false), Ok(()), "nobody else has changed it");
        // A look alone is somebody's too.
        fs::write(folder.0.join("worlds/other.look.toml"), "hour = 9.0\n").unwrap();
        let taken = Err(Refusal::Taken("other".into()));
        assert_eq!(pair.save_as("other", &folder.0, false), taken);
        assert!(Pair::new(Kind::World, "other", "", None, &folder.0).is_err());
    }

    #[test]
    fn something_new_is_not_on_the_disk_until_it_is_saved() {
        let folder = Folder::new("new");
        let new = |name| Pair::new(Kind::World, name, "kind = \"generated\"\n", None, &folder.0);
        assert!(matches!(new("alps"), Err(Refusal::Taken(_))));
        assert!(matches!(new("no/where"), Err(Refusal::BadName)));
        let mut pair = new("mine").unwrap();
        assert!(pair.differs() && !pair.can_undo());
        assert_eq!(folder.files(), 6);
        pair.save(false).unwrap();
        assert!(!pair.differs());
        assert_eq!(folder.read("worlds/mine.toml"), "kind = \"generated\"\n");
        assert_eq!(folder.files(), 7);
    }

    #[test]
    fn a_world_without_a_look_gets_one_only_if_something_is_said_in_it() {
        let folder = Folder::new("look");
        fs::remove_file(folder.0.join("worlds/alps.look.toml")).unwrap();
        let mut pair = Pair::open(Kind::World, "alps", &folder.0).unwrap();
        assert!(!pair.differs());
        give(&mut pair, false, ["hills", "height"], 25.0);
        pair.save(false).unwrap();
        assert_eq!(folder.files(), 5);
        pair.change(false, |_, look| {
            assert!(look.set(&[Step::Key("hour".into())], &18.0.into()));
        });
        pair.save(false).unwrap();
        assert_eq!(folder.read("worlds/alps.look.toml"), "hour = 18.0\n");
        pair.undo();
        pair.undo();
        assert!(!pair.can_undo());
    }

    #[test]
    fn a_step_back_is_a_whole_change_of_both_files() {
        let folder = Folder::new("undo");
        let mut pair = Pair::open(Kind::Vehicle, "van", &folder.0).unwrap();
        let was = pair.files();
        assert!(!pair.can_undo() && !pair.can_redo());
        // A drag.
        for value in [1500.0, 1600.0, 1700.0] {
            mass(&mut pair, true, value);
        }
        pair.finish();
        let dragged = pair.files();
        pair.change(false, |physics, look| {
            let mass = [Step::Key("body".into()), Step::Key("mass".into())];
            assert!(physics.set(&mass, &999.0.into()));
            assert!(look.set(
                &["sound", "pitch"].map(|k| Step::Key(k.into())),
                &2.0.into()
            ));
        });
        let both = pair.files();
        pair.undo();
        assert_eq!(pair.files(), dragged);
        pair.undo();
        assert_eq!(pair.files(), was);
        assert!(!pair.can_undo() && !pair.differs());
        pair.undo();
        pair.redo();
        assert_eq!(pair.files(), dragged);
        pair.redo();
        assert_eq!(pair.files(), both);
        pair.undo();
        // Another change: what was undone is gone.
        mass(&mut pair, false, 1234.0);
        assert!(!pair.can_redo());
        // No change, or one that comes back to where it began, is no step.
        mass(&mut pair, false, 1234.0);
        mass(&mut pair, true, 1300.0);
        mass(&mut pair, true, 1234.0);
        pair.finish();
        pair.undo();
        assert_eq!(pair.files(), dragged);
    }
}
