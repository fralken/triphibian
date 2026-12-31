//! A session: one vehicle in one world. It can be taken down and another built while the program
//! runs.
//!
//! What builds something runs in the schedule [`NewSession`], or in [`NewVehicle`] if it is about
//! the vehicle alone, instead of `Startup`. Before that, whatever was drawn for the old session is
//! despawned: every root entity with a place in the world, on the screen or among the sounds. A system that remembers something about the session keeps it in
//! [`Kept`] instead of `Local`, and resources are put back in [`Loaded::install`] and [`change`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy::ecs::{
    entity::EntityHashSet, message::Messages, query::QueryFilter, schedule::ScheduleLabel,
    system::SystemParam,
};
use bevy::prelude::*;
use bevy::time::TimeSystems;
use triphibian_sim::{
    DVec3, EndlessWorld, FlatWorld, VehicleConfig, VehicleState, WorldFile, open_water,
};

use crate::files::library::{self, Files};
use crate::files::vehicle_look::VehicleLook;
use crate::files::world_look::WorldLook;
use crate::physics::Physics;
use crate::scene::{Origin, OriginMoved, Scene};
use crate::world::sky::TimeOfDay;

/// Runs all that is built for a session, once at the start and again at each change.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct NewSession;

/// Runs all that is built for the vehicle alone, after [`NewSession`].
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct NewVehicle;

/// The number of the session, for [`Kept`].
#[derive(Resource, Default)]
struct Session(u32);

/// What a system remembers from one run to the next, begun anew with each session.
#[derive(SystemParam)]
pub struct Kept<'w, 's, T: Default + Send + 'static> {
    value: Local<'s, (u32, T)>,
    session: Option<Res<'w, Session>>,
}

impl<T: Default + Send + 'static> Kept<'_, '_, T> {
    pub fn get(&mut self) -> &mut T {
        let now = self.session.as_ref().map_or(0, |session| session.0);
        if self.value.0 != now {
            *self.value = (now, T::default());
        }
        &mut self.value.1
    }
}

/// A place to start from: metres, and a heading of the compass in degrees if one is asked for: north
/// is 0 and east 90, as on the instruments.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: f64,
    pub z: f64,
    pub heading: Option<f64>,
}

impl Place {
    /// Where a vehicle is and which way it points.
    pub fn of(state: &VehicleState) -> Self {
        let nose = state.rotation * DVec3::NEG_Z;
        Self {
            x: state.position.x,
            z: state.position.z,
            heading: Some(nose.x.atan2(-nose.z).to_degrees().rem_euclid(360.0)),
        }
    }

    /// The place for the simulator, whose angles go to the left, in radians.
    fn start(&self) -> (f64, f64, Option<f64>) {
        (self.x, self.z, self.heading.map(|h| -h.to_radians()))
    }
}

/// What a session is made of, as chosen by the user. `None` leaves it to the file of the world.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Choice {
    /// Names, or paths of files.
    pub vehicle: String,
    pub world: String,
    pub seed: u64,
    pub at: Option<Place>,
    /// Metres above the ground or the sea to start at.
    pub altitude: Option<f64>,
    pub hour: Option<f32>,
    pub wind: Option<f64>,
    pub waves: Option<f64>,
    /// A vehicle that neither dents nor bends.
    pub rigid: bool,
}

/// Where the files of vehicles and worlds are.
#[derive(Resource)]
pub struct AssetsFolder(pub PathBuf);

/// A choice whose files have been read and checked: nothing can go wrong after this.
pub struct Loaded {
    choice: Choice,
    vehicle: VehicleConfig,
    look: VehicleLook,
    files: Files,
    scene: Scene,
    world_look: WorldLook,
}

/// Reads what was chosen, or says what is wrong with it.
pub fn load(choice: &Choice, assets: &Path) -> Result<Loaded, String> {
    let vehicle = library::vehicle(&choice.vehicle, assets).map_err(|e| e.to_string())?;
    let world = library::world(&choice.world, assets).map_err(|e| e.to_string())?;
    join(choice, vehicle, world)
}

/// Puts together a vehicle and a world that have been read, or says why they do not go together.
pub fn join(
    choice: &Choice,
    (mut vehicle, look, files): (VehicleConfig, VehicleLook, Files),
    (world, world_look): (WorldFile, WorldLook),
) -> Result<Loaded, String> {
    if choice.rigid {
        vehicle.make_rigid();
    }
    let scene = match world {
        WorldFile::Generated(config) => {
            let world = EndlessWorld::from_config(choice.seed, &config)
                .with_wind(choice.wind.unwrap_or(config.conditions.wind))
                .with_waves(choice.waves.unwrap_or(config.conditions.waves));
            Scene::Endless(Arc::new(world))
        }
        WorldFile::Flat(mut config) => {
            if let (Some(water), Some(waves)) = (&mut config.water, choice.waves) {
                water.waves = waves.min(water.highest_waves());
            }
            Scene::Flat(Arc::new(FlatWorld::new(config)))
        }
    };
    if vehicle.afloat() {
        let afloat = match &scene {
            Scene::Endless(world) => {
                let start = world.start();
                let (x, z) = choice.at.map_or((start.x, start.z), |p| (p.x, p.z));
                open_water(&**world, x, z).is_some()
            }
            Scene::Flat(world) => world.waves().is_some(),
        };
        if !afloat {
            return Err(format!(
                "{:?} needs open water, and the world {:?} has none near the start",
                choice.vehicle, choice.world
            ));
        }
    }
    Ok(Loaded {
        choice: choice.clone(),
        vehicle,
        look,
        files,
        scene,
        world_look,
    })
}

impl Loaded {
    /// Puts in place the resources that every system reads.
    fn install(self, world: &mut World) {
        let Choice {
            at, altitude, hour, ..
        } = self.choice;
        let at = at.map(|place| place.start());
        let hour = hour.unwrap_or(self.world_look.hour);
        world.insert_resource(Physics::new(self.vehicle, &self.scene, at, altitude));
        world.insert_resource(self.scene);
        world.insert_resource(TimeOfDay(hour.rem_euclid(24.0)));
        world.insert_resource(self.world_look);
        world.insert_resource(self.look);
        world.insert_resource(self.files);
        world.insert_resource(Origin::default());
        world.insert_resource(self.choice);
    }
}

/// The session to begin with the next frame.
#[derive(Resource, Default)]
pub struct Next(pub Option<Loaded>);

/// How the vehicle is to be drawn from the next frame on, when its sizes have changed.
#[derive(Resource, Default)]
pub struct Redraw(pub Option<VehicleLook>);

/// On what was built in [`NewVehicle`], to be taken down without the rest.
#[derive(Component)]
struct OfVehicle;

/// On what is drawn but does not belong to a session: it stays when that changes.
#[derive(Component)]
pub struct Lasting;

/// What belongs to a session, by where it is: in the world, on the screen or among the sounds.
type Drawn = (
    Or<(
        With<Transform>,
        With<Node>,
        With<AudioPlayer<crate::audio::CarSound>>,
    )>,
    Without<ChildOf>,
    Without<Lasting>,
);

fn build(world: &mut World) {
    world.run_schedule(NewSession);
    build_vehicle(world);
}

fn build_vehicle(world: &mut World) {
    let before: EntityHashSet = all::<Drawn>(world).into_iter().collect();
    world.run_schedule(NewVehicle);
    for entity in all::<Drawn>(world) {
        if !before.contains(&entity) {
            world.entity_mut(entity).insert(OfVehicle);
        }
    }
}

fn all<F: QueryFilter>(world: &mut World) -> Vec<Entity> {
    world.query_filtered::<Entity, F>().iter(world).collect()
}

fn take_down<F: QueryFilter>(world: &mut World) {
    for entity in all::<F>(world) {
        world.despawn(entity);
    }
}

/// Takes the present session down and builds another.
fn change(world: &mut World, next: Loaded) {
    take_down::<Drawn>(world);
    crate::world::forget(world);
    crate::effects::forget(world);
    crate::camera::forget(world);
    crate::input::forget(world);
    next.install(world);
    world.resource_mut::<Messages<OriginMoved>>().clear();
    world.resource_mut::<Time<Virtual>>().unpause();
    world.resource_mut::<Session>().0 += 1;
    build(world);
}

/// Begins the session that was asked for, or draws the vehicle anew, before anything else is done in
/// the frame.
fn begin(world: &mut World) {
    let look = world.resource_mut::<Redraw>().0.take();
    if let Some(next) = world.resource_mut::<Next>().0.take() {
        change(world, next);
    } else if let Some(look) = look {
        world.insert_resource(look);
        take_down::<With<OfVehicle>>(world);
        build_vehicle(world);
    }
}

pub struct SessionPlugin {
    /// The first session.
    pub first: std::sync::Mutex<Option<Loaded>>,
    pub assets: PathBuf,
}

impl SessionPlugin {
    pub fn new(first: Loaded, assets: PathBuf) -> Self {
        Self {
            first: Some(first).into(),
            assets,
        }
    }
}

impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        let first = self.first.lock().ok().and_then(|mut first| first.take());
        if let Some(first) = first {
            first.install(app.world_mut());
        }
        app.init_resource::<Session>()
            .init_resource::<Next>()
            .init_resource::<Redraw>()
            .insert_resource(AssetsFolder(self.assets.clone()))
            .init_schedule(NewSession)
            .init_schedule(NewVehicle)
            .add_systems(Startup, build)
            .add_systems(First, begin.after(TimeSystems));
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{input, physics, scene};

    fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    fn choice(vehicle: &str, world: &str) -> Choice {
        Choice {
            vehicle: vehicle.into(),
            world: world.into(),
            seed: 42,
            at: None,
            altitude: None,
            hour: None,
            wind: None,
            waves: None,
            rigid: false,
        }
    }

    #[test]
    fn every_vehicle_can_be_put_in_every_world_or_is_refused_with_a_reason() {
        let (vehicles, worlds) = (library::vehicles(&assets()), library::worlds(&assets()));
        assert!(vehicles.len() >= 12 && worlds.len() >= 6);
        for vehicle in &vehicles {
            let floats = load(&choice(vehicle, "endless"), &assets())
                .expect("the usual world takes every vehicle")
                .vehicle
                .afloat();
            for world in &worlds {
                let loaded = load(&choice(vehicle, world), &assets());
                let flat = ["proving", "slalom", "yard"].contains(&world.as_str());
                match loaded {
                    Ok(_) => assert!(!(flat && floats), "{vehicle} floats in {world}"),
                    Err(error) if world == "regatta" => panic!("{vehicle}: {error}"),
                    // The desert is too dry as well.
                    Err(error) => {
                        assert!(floats, "{vehicle} in {world}: {error}");
                        assert!(error.contains("needs open water"), "{error}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_name_that_does_not_exist_is_refused() {
        for (vehicle, world) in [("carr", "endless"), ("car", "endles")] {
            assert!(load(&choice(vehicle, world), &assets()).is_err());
        }
    }

    /// What was drawn by [`draw`], and the number of the session it was drawn for.
    #[derive(Component)]
    struct Drawing;

    fn draw(mut commands: Commands) {
        let root = commands.spawn((Drawing, Transform::default())).id();
        commands.spawn((Drawing, Transform::default(), ChildOf(root)));
        commands.spawn((Drawing, Node::default()));
    }

    #[derive(Resource, Default)]
    struct Counted(u32);

    fn count(mut runs: Kept<u32>, mut counted: ResMut<Counted>) {
        *runs.get() += 1;
        counted.0 = *runs.get();
    }

    fn app(first: &Choice) -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::input::InputPlugin,
            SessionPlugin::new(load(first, &assets()).unwrap(), assets()),
            scene::ScenePlugin,
            physics::PhysicsPlugin,
            input::InputPlugin {
                demo: false,
                steer_time: 0.5,
            },
        ))
        .init_resource::<Counted>()
        .add_systems(NewSession, draw)
        .add_systems(Update, count);
        app
    }

    #[test]
    fn a_change_takes_down_what_was_drawn_and_forgets_what_was_remembered() {
        let mut app = app(&choice("car", "endless"));
        for _ in 0..5 {
            app.update();
        }
        let drawn = |app: &mut App| {
            let mut all = app.world_mut().query::<&Drawing>();
            all.iter(app.world()).count()
        };
        assert_eq!(
            (drawn(&mut app), app.world().resource::<Counted>().0),
            (3, 5)
        );

        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        let next = Choice {
            hour: Some(18.0),
            at: Some(Place {
                x: 30.0,
                z: 40.0,
                heading: None,
            }),
            ..choice("plane", "proving")
        };
        app.world_mut().resource_mut::<Next>().0 = Some(load(&next, &assets()).unwrap());
        app.update();

        assert_eq!(
            (drawn(&mut app), app.world().resource::<Counted>().0),
            (3, 1)
        );
        let world = app.world();
        let physics = world.resource::<Physics>();
        assert!(physics.is_plane());
        assert!((physics.state().position.x - 30.0).abs() < 0.1);
        assert!(matches!(world.resource::<Scene>(), Scene::Flat(_)));
        assert_eq!(world.resource::<TimeOfDay>().0, 18.0);
        assert_eq!(*world.resource::<Choice>(), next);
        assert!(!world.resource::<Time<Virtual>>().is_paused());
    }

    #[test]
    fn a_vehicle_is_drawn_anew_and_the_rest_stays() {
        #[derive(Component)]
        struct Part;
        fn draw_vehicle(mut commands: Commands, look: Res<VehicleLook>) {
            assert!(look.scale.x > 0.0);
            commands.spawn((
                Part,
                Transform::default(),
                children![(Part, Transform::default())],
            ));
        }
        let mut app = app(&choice("car", "proving"));
        app.add_systems(NewVehicle, draw_vehicle);
        app.update();
        fn found<T: Component>(app: &mut App) -> Vec<Entity> {
            let mut all = app.world_mut().query_filtered::<Entity, With<T>>();
            all.iter(app.world()).collect()
        }
        let (rest, parts) = (found::<Drawing>(&mut app), found::<Part>(&mut app));
        assert_eq!((rest.len(), parts.len()), (3, 2));
        let look = load(&choice("car", "proving"), &assets()).unwrap().look;
        app.world_mut().resource_mut::<Redraw>().0 = Some(look);
        app.update();
        assert_eq!(found::<Drawing>(&mut app), rest);
        let again = found::<Part>(&mut app);
        assert_eq!(again.len(), 2);
        assert!(again.iter().all(|part| !parts.contains(part)));
    }

    #[test]
    fn a_vehicle_can_start_again_where_it_is() {
        let drive = |at: Place| {
            let choice = Choice {
                at: Some(at),
                ..choice("car", "proving")
            };
            let mut app = app(&choice);
            app.update();
            Place::of(&app.world().resource::<Physics>().state())
        };
        for heading in [0.0, 90.0, 217.0] {
            let place = Place {
                x: 12.0,
                z: -7.5,
                heading: Some(heading),
            };
            let found = drive(place);
            let turned = found.heading.unwrap() - heading;
            assert!((found.x - place.x).hypot(found.z - place.z) < 0.01);
            assert!(turned.abs() < 1e-6, "{heading}: {found:?}");
        }
        // As on a compass, east is towards +x.
        let state = VehicleState {
            rotation: triphibian_sim::DQuat::from_rotation_arc(DVec3::NEG_Z, DVec3::X),
            ..load(&choice("car", "proving"), &assets())
                .map(|l| Physics::new(l.vehicle, &l.scene, None, None).state())
                .unwrap()
        };
        assert!((Place::of(&state).heading.unwrap() - 90.0).abs() < 1e-6);
    }

    /// Every source of the game with its text up to the tests.
    fn sources(folder: &Path, found: &mut Vec<(String, String)>) {
        for entry in fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources(&path, found);
            } else {
                let text = fs::read_to_string(&path).unwrap();
                let code = text.split("#[cfg(test)]").next().unwrap().to_owned();
                found.push((entry.file_name().into_string().unwrap(), code));
            }
        }
    }

    /// A system in `Startup` would not run for the next session, and a `Local` would carry what it
    /// knows of the old one over: neither shows until somebody changes the session.
    #[test]
    fn nothing_is_built_or_remembered_outside_the_session() {
        let mut found = Vec::new();
        sources(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        // The turn of a propeller, and what lasts a single frame.
        let lasting = ["mut angle: Local", "mut shifting: Local"];
        for (file, code) in found {
            if ["session.rs", "screenshot.rs"].contains(&file.as_str()) {
                continue;
            }
            for line in code.lines() {
                assert!(!line.contains("(Startup"), "{file}: {line}");
                assert!(
                    !line.contains("Local<") || lasting.iter().any(|l| line.contains(l)),
                    "{file}: {line}"
                );
            }
        }
    }
}
