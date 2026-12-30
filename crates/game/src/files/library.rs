//! Finds the files of a vehicle or of a world, by name or by path. What is on disk wins over the copy built into
//! the program, which is there so that the program also runs by itself.

use std::error::Error;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use bevy::{log::info, prelude::Resource};
use triphibian_sim::{VehicleConfig, WorldFile};

use super::vehicle_look::{self, VehicleLook};
use super::world_look::{self, WorldLook};

/// A file that is also part of the program: its name, what the physics reads, how it is drawn if it
/// says.
type BuiltIn = (&'static str, &'static str, Option<&'static str>);

const VEHICLES: [BuiltIn; 4] = [
    (
        "car",
        include_str!("../../../../assets/vehicles/car.toml"),
        Some(vehicle_look::CAR),
    ),
    (
        "plane",
        include_str!("../../../../assets/vehicles/plane.toml"),
        Some(vehicle_look::PLANE),
    ),
    (
        "boat",
        include_str!("../../../../assets/vehicles/boat.toml"),
        Some(vehicle_look::BOAT),
    ),
    (
        "helicopter",
        include_str!("../../../../assets/vehicles/helicopter.toml"),
        Some(vehicle_look::HELICOPTER),
    ),
];

const WORLDS: [BuiltIn; 2] = [
    (
        "endless",
        include_str!("../../../../assets/worlds/endless.toml"),
        Some(world_look::ENDLESS),
    ),
    (
        "proving",
        include_str!("../../../../assets/worlds/proving.toml"),
        Some(include_str!("../../../../assets/worlds/proving.look.toml")),
    ),
];

/// The two texts found for a name or a path, and where they came from, for messages. Those of the
/// vehicle stay at hand for the parameters panel.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Files {
    /// What the physics reads.
    text: String,
    from: String,
    /// How it is drawn, if it says.
    look: Option<(String, String)>,
    /// The first of the two files, unless they are part of the program.
    path: Option<PathBuf>,
}

impl Files {
    /// What the physics reads.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// How it is drawn, if there is a file that says so.
    pub fn look_text(&self) -> Option<&str> {
        self.look.as_ref().map(|look| look.0.as_str())
    }

    /// Where it is on disk, unless it is part of the program.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The same files with other texts in them.
    pub fn with(&self, text: String, look: Option<String>) -> Self {
        let from = || {
            let beside = self.path.as_deref().map(look_beside);
            beside.map_or("the look".into(), |path| path.display().to_string())
        };
        Self {
            text,
            look: look.map(|look| {
                let known = self.look.as_ref().map(|look| look.1.clone());
                (look, known.unwrap_or_else(from))
            }),
            ..self.clone()
        }
    }

    /// The same texts, to be kept at `path`.
    pub fn at(self, path: PathBuf) -> Self {
        let beside = look_beside(&path).display().to_string();
        Self {
            text: self.text,
            from: path.display().to_string(),
            look: self.look.map(|look| (look.0, beside)),
            path: Some(path),
        }
    }

    /// Files that are not on the disk yet, to be kept at `path`.
    pub fn new(text: String, path: PathBuf) -> Self {
        Self {
            text,
            from: path.display().to_string(),
            look: None,
            path: Some(path),
        }
    }

    /// Why something was refused, without the name of the file it is about.
    pub fn without_name(&self, why: &str) -> String {
        let look = self.look.as_ref().map(|look| look.1.as_str());
        let mut names = [Some(self.from.as_str()), look].into_iter().flatten();
        let rest = names.find_map(|name| why.strip_prefix(name)?.strip_prefix(": "));
        rest.unwrap_or(why).to_owned()
    }

    /// The files at this path as they are on disk, or `None` if there is none.
    pub fn on_disk(path: &Path) -> Result<Option<Self>, String> {
        let Some(text) = read(path)? else {
            return Ok(None);
        };
        let beside = look_beside(path);
        Ok(Some(Self {
            text,
            from: path.display().to_string(),
            look: read(&beside)?.map(|look| (look, beside.display().to_string())),
            path: Some(path.to_owned()),
        }))
    }

    /// Whether one of the two files is on the disk.
    pub fn taken(path: &Path) -> bool {
        path.exists() || look_beside(path).exists()
    }

    /// Writes both files. They are written beside the old ones first, which are replaced only when all of
    /// it is on the disk, so that nothing is lost if something goes wrong on the way.
    pub fn write(&self) -> Result<(), String> {
        let path = self.path.as_deref().ok_or("it has no file yet")?;
        let texts = [
            (path.to_owned(), Some(self.text.as_str())),
            (look_beside(path), self.look_text()),
        ];
        let mut ready = Vec::new();
        for (path, text) in &texts {
            let Some(text) = text else { continue };
            let beside = path.with_extension("toml.new");
            let written = fs::write(&beside, text);
            ready.push((beside, path));
            if let Err(error) = written {
                for (beside, _) in &ready {
                    let _ = fs::remove_file(beside);
                }
                return Err(format!("{}: {error}", path.display()));
            }
        }
        for (beside, path) in ready {
            fs::rename(beside, path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        // One that is left would be taken for the look of these.
        let look = look_beside(path);
        if self.look.is_none() && look.exists() {
            fs::remove_file(&look).map_err(|e| format!("{}: {e}", look.display()))?;
        }
        Ok(())
    }

    /// The vehicle that they describe, and how it is drawn.
    pub fn vehicle(&self) -> Result<(VehicleConfig, VehicleLook), String> {
        let vehicle = self
            .config(&self.text)
            .map_err(|e| format!("{}: {e}", self.from))?;
        let look = self.look(&vehicle)?;
        Ok((vehicle, look))
    }

    /// The world that they describe, and how it is drawn.
    pub fn world(&self) -> Result<(WorldFile, WorldLook), String> {
        let from = &self.from;
        let world = WorldFile::from_toml(&self.text).map_err(|e| format!("{from}: {e}"))?;
        let Some((text, from)) = &self.look else {
            return Ok((world, WorldLook::default()));
        };
        let look = WorldLook::from_toml(text).map_err(|e| format!("{from}: {e}"))?;
        match look.obstacles.keys().find(|name| !has(&world, name)) {
            Some(name) => Err(format!("{from}: the world has no obstacle called {name:?}")),
            None => Ok((world, look)),
        }
    }

    /// The vehicle described by `text`, which is that of the file or another version of it.
    pub fn config(&self, text: &str) -> Result<VehicleConfig, String> {
        VehicleConfig::from_toml(text).map_err(|e| e.to_string())
    }

    /// How such a vehicle is drawn.
    pub fn look(&self, vehicle: &VehicleConfig) -> Result<VehicleLook, String> {
        match &self.look {
            Some((text, from)) => {
                VehicleLook::from_toml(text, vehicle).map_err(|e| format!("{from}: {e}"))
            }
            None => VehicleLook::standard(vehicle)
                .map_err(|e| format!("{} needs a look of its own beside it: {e}", self.from)),
        }
    }
}

/// Reads a file, or gives `None` if there is none.
fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// `van.toml` is drawn as `van.look.toml` says.
fn look_beside(path: &Path) -> PathBuf {
    path.with_extension("look.toml")
}

/// The names that can be asked for: those built in, and those of the files in `folder`.
fn names(folder: &Path, built_in: &[BuiltIn]) -> Vec<String> {
    let mut names: Vec<String> = built_in.iter().map(|b| b.0.to_owned()).collect();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let file = entry.file_name();
        if let Some(name) = file.to_str().and_then(|f| f.strip_suffix(".toml"))
            && !name.ends_with(".look")
        {
            names.push(name.to_owned());
        }
    }
    names.sort();
    names.dedup();
    names
}

/// The names of the vehicles that can be asked for.
pub fn vehicles(assets: &Path) -> Vec<String> {
    names(&assets.join("vehicles"), &VEHICLES)
}

/// The names of the worlds that can be asked for.
pub fn worlds(assets: &Path) -> Vec<String> {
    names(&assets.join("worlds"), &WORLDS)
}

fn built_in((name, text, look): &BuiltIn) -> Files {
    Files {
        text: (*text).to_owned(),
        from: format!("built-in {name}"),
        look: look.map(|look| (look.to_owned(), format!("built-in look of {name}"))),
        path: None,
    }
}

/// Finds what was asked for. Anything with a folder or `.toml` in it is a path; the rest is a name.
fn find(asked: &str, folder: &Path, shipped: &[BuiltIn]) -> Result<Files, String> {
    if asked.ends_with(".toml") || Path::new(asked).components().count() > 1 {
        return Files::on_disk(Path::new(asked))?
            .ok_or_else(|| format!("there is no file {asked}"));
    }
    if let Some(found) = Files::on_disk(&folder.join(format!("{asked}.toml")))? {
        return Ok(found);
    }
    if let Some(found) = shipped.iter().find(|b| b.0 == asked) {
        return Ok(built_in(found));
    }
    let known = names(folder, shipped).join(", ");
    Err(format!("{asked:?} is not one of: {known}"))
}

/// The files of the vehicle of this name or path.
pub fn vehicle_files(asked: &str, assets: &Path) -> Result<Files, String> {
    find(asked, &assets.join("vehicles"), &VEHICLES)
}

/// The files of the world of this name or path.
pub fn world_files(asked: &str, assets: &Path) -> Result<Files, String> {
    find(asked, &assets.join("worlds"), &WORLDS)
}

/// The files of the world shipped with the simulator, which list every key of a generated world with the value
/// that it has when another file leaves it out.
pub fn usual_world() -> Files {
    built_in(&WORLDS[0])
}

/// The names of the worlds made from a seed.
pub fn generated_worlds(assets: &Path) -> Vec<String> {
    let mut names = worlds(assets);
    names.retain(|name| {
        let read = world_files(name, assets).ok();
        let read = read.and_then(|files| WorldFile::from_toml(files.text()).ok());
        matches!(read, Some(WorldFile::Generated(_)))
    });
    names
}

/// The vehicle of this name or path, how it is drawn, and the files that say so.
pub fn vehicle(
    asked: &str,
    assets: &Path,
) -> Result<(VehicleConfig, VehicleLook, Files), Box<dyn Error>> {
    let found = vehicle_files(asked, assets)?;
    if found.look.is_none() {
        info!("{} has no look: drawn as the shipped vehicle", found.from);
    }
    let (vehicle, look) = found.vehicle()?;
    Ok((vehicle, look, found))
}

/// Whether a world has an obstacle of this name.
fn has(world: &WorldFile, name: &str) -> bool {
    match world {
        WorldFile::Generated(_) => false,
        WorldFile::Flat(flat) => flat.obstacles.iter().any(|o| o.name == name),
    }
}

/// The world of this name or path, and how it is drawn.
pub fn world(asked: &str, assets: &Path) -> Result<(WorldFile, WorldLook), Box<dyn Error>> {
    let found = world_files(asked, assets)?;
    if found.look.is_none() {
        info!("{} has no look: drawn as the shipped world", found.from);
    }
    Ok(found.world()?)
}

#[cfg(test)]
mod tests {
    use super::super::vehicle_look::Shape;
    use super::*;
    use triphibian_sim::WorldConfig;

    /// A folder of assets of its own for a test, removed at the end of it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("triphibian-{name}-{}", std::process::id()));
            for kind in ["vehicles", "worlds"] {
                fs::create_dir_all(path.join(kind)).expect("a folder");
            }
            Self(path)
        }

        fn write(&self, file: &str, text: &str) -> String {
            self.write_in("vehicles", file, text)
        }

        fn write_in(&self, kind: &str, file: &str, text: &str) -> String {
            let path = self.0.join(kind).join(file);
            fs::write(&path, text).expect("written");
            path.display().to_string()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn mass(asked: &str, assets: &Path) -> f64 {
        vehicle(asked, assets).expect("found").0.mass()
    }

    #[test]
    fn a_name_is_looked_for_on_disk_and_then_in_the_program() {
        let folder = Folder::new("names");
        let (_, car, look) = VEHICLES[0];
        let look = look.expect("it has one");
        assert_eq!(mass("car", &folder.0), 1200.0);
        let heavy = car.replace("mass = 1200.0", "mass = 1500.0");
        folder.write("car.toml", &heavy);
        folder.write("car.look.toml", &look.replace("pitch = 1.0", "pitch = 0.5"));
        assert_eq!(mass("car", &folder.0), 1500.0);
        assert_eq!(vehicle("car", &folder.0).expect("found").1.sound.pitch, 0.5);
        // Without a folder there is what was built in.
        assert_eq!(mass("boat", Path::new("/nowhere")), 900.0);
    }

    #[test]
    fn a_path_needs_no_look_and_takes_the_shipped_one_stretched() {
        let folder = Folder::new("paths");
        let long = VEHICLES[0].1.replace("0.35, 1.9]", "0.35, 3.8]");
        let path = folder.write("long.toml", &long);
        let (_, look, _) = vehicle(&path, Path::new("/nowhere")).expect("found");
        assert_eq!(look.scale.z, 2.0);
        assert_eq!(look.parts.len(), 7);
    }

    /// Every vehicle in the assets of the repository can be driven, not only those built in.
    #[test]
    fn the_shipped_files_are_all_valid() {
        let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"));
        let all = names(&assets.join("vehicles"), &[]);
        assert!(all.len() > VEHICLES.len(), "{all:?}");
        for name in all {
            let (_, look, _) = vehicle(&name, assets).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(look.scale, bevy::prelude::Vec3::ONE, "{name}");
        }
        for name in names(&assets.join("worlds"), &[]) {
            world(&name, assets).unwrap_or_else(|e| panic!("{e}"));
        }
    }

    /// What hits things is as large as what is drawn.
    #[test]
    fn the_shipped_wheels_and_blades_are_drawn_as_large_as_they_are() {
        let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"));
        let mut seen = 0;
        let mut same = |name: &str, physics: Option<f64>, drawn: Option<f32>| {
            let drawn = drawn.expect("a size in the look");
            let physics = physics.expect("a size in the physics");
            assert!((physics - f64::from(drawn)).abs() < 1e-6, "{name}: {drawn}");
            seen += 1;
        };
        for name in names(&assets.join("vehicles"), &[]) {
            let (config, look, _) = vehicle(&name, assets).unwrap_or_else(|e| panic!("{e}"));
            let width = look.wheels.as_ref().map(|wheels| wheels.width);
            let (wheel, engine) = match &config {
                VehicleConfig::Car(car) => (Some(&car.wheel), None),
                VehicleConfig::Plane(plane) => (plane.wheel.as_ref(), plane.engine.as_ref()),
                VehicleConfig::Boat(_) => (None, None),
                VehicleConfig::Helicopter(helicopter) => {
                    let drawn = look.helicopter.as_ref().map(|own| own.tail_radius);
                    same(&name, helicopter.tail_rotor.radius, drawn);
                    (None, None)
                }
            };
            if let Some(wheel) = wheel {
                same(&name, Some(wheel.width), width);
            }
            if let Some(engine) = engine {
                let blades = look.parts.iter().find_map(|part| match part.shape {
                    Shape::Blades { radius, .. } => Some(radius),
                    _ => None,
                });
                same(&name, engine.radius, blades);
            }
        }
        // Four cars and three planes on wheels, three propellers, two tail rotors.
        assert_eq!(seen, 12);
    }

    #[test]
    fn a_world_is_found_like_a_vehicle() {
        let folder = Folder::new("worlds");
        let nowhere = Path::new("/nowhere");
        assert_eq!(
            world("endless", nowhere).expect("built in"),
            (
                WorldFile::Generated(WorldConfig::default()),
                WorldLook::default()
            )
        );
        let path = folder.write_in("worlds", "flatter.toml", "[mountains]\nheight = 0.0");
        for asked in ["flatter", &path] {
            let (config, look) = world(asked, &folder.0).expect("found");
            let WorldFile::Generated(config) = config else {
                panic!("{asked} is not generated");
            };
            assert_eq!(config.mountains.height, 0.0);
            assert_eq!(look, WorldLook::default());
        }
        folder.write_in("worlds", "flatter.look.toml", "hour = 6.5");
        assert_eq!(world("flatter", &folder.0).expect("found").1.hour, 6.5);
        let said = world("mars", &folder.0).expect_err("unknown").to_string();
        assert!(said.ends_with("endless, flatter, proving"), "{said}");
        assert!(matches!(
            world("proving", nowhere).expect("built in").0,
            WorldFile::Flat(_)
        ));
        folder.write_in(
            "worlds",
            "flatter.look.toml",
            "[obstacles]\nramp = [1, 0, 0]",
        );
        let said = world("flatter", &folder.0)
            .expect_err("no ramp")
            .to_string();
        assert!(said.contains("\"ramp\""), "{said}");
        folder.write_in("worlds", "bad.toml", "[land]\nsize = 0.0");
        let said = world("bad", &folder.0).expect_err("wrong").to_string();
        assert!(
            said.contains("bad.toml") && said.contains("land.size"),
            "{said}"
        );
    }

    #[test]
    fn what_is_wrong_and_where_is_said() {
        let folder = Folder::new("mistakes");
        folder.write("van.toml", VEHICLES[0].1);
        folder.write(
            "van.look.toml",
            &vehicle_look::CAR.replace("roughness", "ruffness"),
        );
        let said = |asked: &str| vehicle(asked, &folder.0).expect_err(asked).to_string();
        // The names are those of vehicles, not of looks.
        assert!(
            said("truck").ends_with("boat, car, helicopter, plane, van"),
            "{}",
            said("truck")
        );
        let wrong = said("van");
        assert!(
            wrong.contains("van.look.toml") && wrong.contains("ruffness"),
            "{wrong}"
        );
        assert!(said("no/such.toml").contains("no/such.toml"));
        folder.write("bad.toml", "[body]\nmass = 1.0");
        assert!(said("bad").contains("bad.toml"));
    }
}
