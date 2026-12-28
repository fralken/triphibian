//! The instruments on screen, the list of controls, the stall warning, and the force arrows with
//! their legend.

use bevy::{
    gizmos::config::{DefaultGizmoConfigGroup, GizmoConfigStore},
    prelude::*,
};

use triphibian_sim::{DQuat, DVec3, EndlessWorld, VehicleConfig};

use crate::menu::menu_closed;
use crate::physics::Physics;
use crate::scene::{Origin, Scene};
use crate::session::NewVehicle;

/// Newtons drawn as one metre of arrow, for a car and for an aircraft.
const CAR_NEWTONS_PER_METRE: f32 = 3000.0;
const PLANE_NEWTONS_PER_METRE: f32 = 1000.0;
/// Metres of the velocity arrow for each m/s.
const METRES_PER_SPEED: f32 = 0.15;

/// Colours of the arrows, shared with their legend.
const LOAD: Color = Color::srgb(0.2, 1.0, 0.3);
const GRIP: Color = Color::srgb(1.0, 0.2, 0.15);
const SLIDING: Color = Color::srgb(1.0, 0.9, 0.1);
const VELOCITY: Color = Color::srgb(0.3, 0.6, 1.0);
const AIR: Color = Color::srgb(0.2, 0.9, 1.0);
const SEPARATED: Color = Color::srgb(1.0, 0.25, 0.9);
const THRUST: Color = Color::WHITE;

const CAR_HELP: &str = "\
W / S    throttle / brake (press S again when stopped to reverse)
A / D    steer
Space    handbrake (with W: rev the engine)
R        back to the start          T    back on the wheels, on dry land
F        force arrows               P    pause
M        sound on/off               H    hide this help
N        later in the day
Esc      menu
Mouse    drag with a button: look round; wheel or two fingers: zoom
C        back to the chase view

Gamepad: triggers, left stick, A handbrake, Y back on the wheels,
right bumper and right stick look round, D-pad up and down zoom,
click the stick for the chase view, Start menu";

const PLANE_HELP: &str = "\
W / S    throttle up / down (the lever stays where you leave it)
Down     pull the nose up         Up      push it down
Left / Right    roll
A / D    rudder, and the nose wheel on the ground
Space    wheel brakes
R        back to the start          T    back on the wheels, on dry land
F        force arrows               P    pause
M        sound on/off               H    hide this help
N        later in the day
Esc      menu
Mouse    drag with a button: look round; wheel or two fingers: zoom
C        back to the chase view

Gamepad: left stick pitch and roll, right stick rudder,
triggers throttle, A brakes, Y back on the wheels,
right bumper and right stick look round, D-pad up and down zoom,
click the stick for the chase view, Start menu";

const SEAPLANE_HELP: &str = "\
W / S    throttle up / down (the lever stays where you leave it)
Down     pull the nose up (hold it until you fly)     Up      push it down
Left / Right    roll
A / D    rudder, and those in the water
R        back to the start          T    upright, or out to open water
F        force arrows               P    pause
M        sound on/off               H    hide this help
N        later in the day
Esc      menu
Mouse    drag with a button: look round; wheel or two fingers: zoom
C        back to the chase view

Gamepad: left stick pitch and roll, right stick rudder,
triggers throttle, Y as T,
right bumper and right stick look round, D-pad up and down zoom,
click the stick for the chase view, Start menu";

const BOAT_HELP: &str = "\
W / S    throttle / slow down (press S again when stopped to go astern)
A / D    helm
R        back to the start          T    upright, or out to open water
F        force arrows               P    pause
M        sound on/off               H    hide this help
N        later in the day
Esc      menu
Mouse    drag with a button: look round; wheel or two fingers: zoom
C        back to the chase view

Gamepad: triggers, left stick, Y as T,
right bumper and right stick look round, D-pad up and down zoom,
click the stick for the chase view, Start menu";

const HELICOPTER_HELP: &str = "\
W / S    climb / sink (let go: it holds its height)
Up / Down       forwards / backwards
Left / Right    sideways, or into a turn when fast
A / D    turn on the spot
Let go of everything and it stops over the ground
R        back to the start          T    upright, on dry land
F        force arrows               P    pause
M        sound on/off               H    hide this help
N        later in the day
Esc      menu
Mouse    drag with a button: look round; wheel or two fingers: zoom
C        back to the chase view

Gamepad: left stick tilts, triggers climb and sink,
right stick turns, Y as T,
right bumper and right stick look round, D-pad up and down zoom,
click the stick for the chase view, Start menu";

pub struct HudPlugin {
    pub arrows: bool,
}

#[derive(Resource)]
struct ShowArrows(bool);

#[derive(Component)]
struct Dashboard;

#[derive(Component)]
struct Help;

/// Lights up when the wing is close to the stall.
#[derive(Component)]
struct StallWarning;

/// What the arrows mean, shown with them.
#[derive(Component)]
struct Legend;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ShowArrows(self.arrows))
            .add_systems(NewVehicle, build)
            .add_systems(
                Update,
                (
                    dashboard,
                    toggle.run_if(menu_closed),
                    arrows,
                    legend,
                    warning,
                ),
            );
    }
}

/// The keys of the vehicle.
fn help(physics: &Physics) -> String {
    let text = match physics.config {
        VehicleConfig::Car(_) => CAR_HELP,
        VehicleConfig::Plane(_) if physics.config.has_wheels() => PLANE_HELP,
        VehicleConfig::Plane(_) => SEAPLANE_HELP,
        VehicleConfig::Boat(_) => BOAT_HELP,
        VehicleConfig::Helicopter(_) => HELICOPTER_HELP,
    };
    if physics.air_brake().is_some() {
        text.replace(
            "Space    wheel brakes",
            "Space    air brake and wheel brakes",
        )
    } else if physics.config.afloat() {
        text.replace("upright, on dry land", "upright, or out to open water")
    } else {
        text.to_owned()
    }
}

/// Newtons drawn as one metre of arrow.
fn newtons_per_metre(physics: &Physics) -> f32 {
    if physics.is_plane() {
        PLANE_NEWTONS_PER_METRE
    } else {
        CAR_NEWTONS_PER_METRE
    }
}

fn build(mut commands: Commands, mut gizmos: ResMut<GizmoConfigStore>, physics: Res<Physics>) {
    // Arrows stay visible through the car.
    gizmos.config_mut::<DefaultGizmoConfigGroup>().0.depth_bias = -1.0;
    let text = |size: f32, colour: Color| {
        (
            TextFont {
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(colour),
            TextShadow {
                offset: Vec2::splat(size / 16.0),
                ..default()
            },
        )
    };
    commands.spawn((
        Dashboard,
        Text::default(),
        text(30.0, Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(16.0),
            bottom: Val::Px(12.0),
            ..default()
        },
    ));
    commands.spawn((
        Help,
        Text::new(help(&physics)),
        text(14.0, Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(16.0),
            top: Val::Px(12.0),
            ..default()
        },
    ));
    let scale = format!(
        "1 m of arrow is {:.0} N, or {:.1} m/s in blue",
        newtons_per_metre(&physics),
        1.0 / METRES_PER_SPEED
    );
    let wheels = [
        ("green    load: the ground holding the wheel up", LOAD),
        ("red      grip: drive, brakes and cornering", GRIP),
        ("yellow   grip of a tyre that is sliding", SLIDING),
    ];
    let mut lines = match physics.config {
        VehicleConfig::Car(_) => {
            let mut lines = wheels.to_vec();
            if physics.config.outboard().is_some() {
                lines.push(("white    thrust of the propeller", THRUST));
            }
            lines.push(("blue     velocity of the car", VELOCITY));
            lines
        }
        VehicleConfig::Plane(_) => {
            let (mut lines, on_strips) = if physics.config.has_wheels() {
                (wheels.to_vec(), "cyan     air on a strip of wing or tail")
            } else {
                (
                    Vec::new(),
                    "cyan     air on a strip of wing or tail, water on a rudder",
                )
            };
            lines.extend([
                (on_strips, AIR),
                ("magenta  a strip that has stalled", SEPARATED),
                (
                    if physics.jet().is_some() {
                        "white    thrust of the engine"
                    } else {
                        "white    thrust of the propeller (backwards at idle)"
                    },
                    THRUST,
                ),
                ("blue     velocity of the aircraft", VELOCITY),
            ]);
            lines
        }
        VehicleConfig::Boat(_) => vec![
            ("cyan     water on the leg and the skeg", AIR),
            ("magenta  one of them has stalled", SEPARATED),
            ("white    thrust of the propeller", THRUST),
            ("blue     velocity of the boat", VELOCITY),
        ],
        VehicleConfig::Helicopter(_) => vec![
            ("white    thrust of the rotor", THRUST),
            ("cyan     air on a strip of the tail", AIR),
            ("magenta  a strip that has stalled", SEPARATED),
            ("blue     velocity of the helicopter", VELOCITY),
        ],
    };
    lines.push((scale.as_str(), Color::WHITE));
    // A dark backing: blue letters would be lost against the sky.
    commands
        .spawn((
            Legend,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(16.0),
                top: Val::Px(12.0),
                padding: UiRect::all(Val::Px(8.0)),
                flex_direction: FlexDirection::Column,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
        ))
        .with_children(|legend| {
            for (line, colour) in lines {
                legend.spawn((Text::new(line), text(14.0, colour)));
            }
        });
    // In the bottom right corner, on the line of the instruments but at the other end, in their
    // size and in red.
    commands.spawn((
        StallWarning,
        Text::new("STALL"),
        text(30.0, Color::srgb(1.0, 0.15, 0.1)),
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(16.0),
            bottom: Val::Px(12.0),
            ..default()
        },
        Visibility::Hidden,
    ));
}

fn warning(physics: Res<Physics>, mut text: Single<&mut Visibility, With<StallWarning>>) {
    **text = if physics.is_plane() && physics.flight().warning {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
}

fn legend(show: Res<ShowArrows>, mut legend: Single<&mut Visibility, With<Legend>>) {
    let wanted = if show.0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if **legend != wanted {
        **legend = wanted;
    }
}

fn dashboard(
    physics: Res<Physics>,
    scene: Res<Scene>,
    time: Res<Time<Virtual>>,
    mut text: Single<&mut Text, With<Dashboard>>,
) {
    let paused = if time.is_paused() { "   PAUSED" } else { "" };
    let place = match &*scene {
        Scene::Endless(world) => format!("{}   seed {}", weather(&physics, world), world.seed()),
        Scene::Flat(_) => String::new(),
    };
    if physics.is_plane() {
        let flight = physics.flight();
        let state = physics.state();
        let engine = physics.engine();
        let rpm = engine.map_or(0.0, |e| e.speed * 60.0 / std::f64::consts::TAU);
        let throttle = engine.map_or(0.0, |e| e.throttle);
        text.0 = format!(
            "{:3.0} km/h   {:4.0} m ({:.0} above the ground)   {:+.1} m/s\n\
             throttle {:3.0}%   {rpm:4.0} rpm   angle {:+.0} deg   {:.1} g\n\
             heading {:3.0} deg{place}{paused}",
            flight.airspeed * 3.6,
            metres(state.position.y),
            metres(flight.above_ground),
            climb(state.velocity.y),
            throttle * 100.0,
            flight.angle_of_attack.to_degrees(),
            flight.load_factor,
            bearing(state.rotation * DVec3::NEG_Z),
        );
        return;
    }
    let engine = physics.engine();
    if physics.helicopter().is_some() {
        let flight = physics.flight();
        let state = physics.state();
        let rotor = physics.telemetry().rotor;
        // Over the ground, as that is what it stands still over, whatever the wind.
        text.0 = format!(
            "{:3.0} km/h   {:4.0} m ({:.0} above the ground)   {:+.1} m/s\n\
             engine {:3.0}%   rotor {:3.0}%   heading {:3.0} deg{place}{paused}",
            state.velocity.with_y(0.0).length() * 3.6,
            metres(state.position.y),
            metres(flight.above_ground),
            climb(state.velocity.y),
            engine.map_or(0.0, |e| e.throttle) * 100.0,
            rotor.map_or(0.0, |r| r.speed) * 100.0,
            bearing(state.rotation * DVec3::NEG_Z),
        );
        return;
    }
    if physics.by_outboard() {
        let rpm = engine.map_or(0.0, |e| e.speed * 60.0 / std::f64::consts::TAU);
        let throttle = engine.map_or(0.0, |e| e.throttle);
        let way = if engine.is_some_and(|e| e.gear < 0) {
            "R"
        } else {
            "F"
        };
        text.0 = format!(
            "{:3.0} km/h   throttle {:3.0}%   gear {way}   {rpm:4.0} rpm{place}{paused}",
            physics.forward_speed().abs() * 3.6,
            throttle * 100.0,
        );
        return;
    }
    let gear = match engine.map(|e| e.gear) {
        Some(gear) if gear < 0 => "R".to_owned(),
        Some(gear) => gear.to_string(),
        None => "-".to_owned(),
    };
    let rpm = engine.map_or(0.0, |e| e.speed * 60.0 / std::f64::consts::TAU);
    let speed = physics.forward_speed().abs() * 3.6;
    let altitude = match &*scene {
        Scene::Endless(_) => format!("   altitude {:.0} m", metres(physics.state().position.y)),
        Scene::Flat(_) => String::new(),
    };
    text.0 = format!("{speed:3.0} km/h   gear {gear}   {rpm:4.0} rpm{altitude}{place}{paused}");
}

/// The wind and the waves, when there are any and the vehicle feels them: the wind in an aircraft,
/// the waves in whatever lives on the water or has ended up in it.
fn weather(physics: &Physics, world: &EndlessWorld) -> String {
    let mut text = String::new();
    let wind = world.wind();
    if physics.flies() && wind.length() > 0.1 {
        let from = bearing(-wind);
        text += &format!("   wind {:.0} m/s from {from:.0} deg", wind.length());
    }
    let waves = world.waves().significant_height();
    if waves > 0.0 && (physics.config.afloat() || !physics.telemetry().water.is_empty()) {
        text += &format!("   waves {waves:.1} m");
    }
    text
}

/// Compass bearing of a direction in whole degrees, from 0 to 359: north is towards -z, east
/// towards +x.
fn bearing(direction: DVec3) -> f64 {
    let degrees = direction.x.atan2(-direction.z).to_degrees();
    // Adding zero turns -0, which would be shown as such, into 0.
    degrees.round().rem_euclid(360.0) + 0.0
}

/// A height rounded for the instruments: a vehicle afloat sits a hair above or below zero, and
/// must not read "-0".
fn metres(height: f64) -> f64 {
    height.round() + 0.0
}

/// A climb rounded for the instruments, or a hair of sinking would read "-0.0".
fn climb(speed: f64) -> f64 {
    (speed * 10.0).round() / 10.0 + 0.0
}

fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    mut arrows: ResMut<ShowArrows>,
    mut help: Single<&mut Visibility, With<Help>>,
) {
    if keys.just_pressed(KeyCode::KeyF) {
        arrows.0 = !arrows.0;
    }
    if keys.just_pressed(KeyCode::KeyH) {
        // Not `toggle_visible_hidden`, which does nothing to a node that is `Inherited`, as
        // every node is by default.
        help.toggle_inherited_hidden();
    }
}

/// For every wheel on the ground, the load (green) and the grip (red, or yellow when the tyre is
/// sliding); for an aircraft, the air on each strip (cyan, or magenta when it has stalled) and the
/// thrust (white); for the vehicle, its velocity (blue).
fn arrows(show: Res<ShowArrows>, physics: Res<Physics>, origin: Res<Origin>, mut gizmos: Gizmos) {
    if !show.0 {
        return;
    }
    let per_metre = newtons_per_metre(&physics);
    let telemetry = physics.telemetry();
    for wheel in &telemetry.wheels {
        let Some(contact) = wheel.contact else {
            continue;
        };
        let point = origin.drawn(contact.point);
        let force = wheel.force.as_vec3() / per_metre;
        let normal = contact.normal.as_vec3();
        let load = normal * force.dot(normal);
        let grip = force - load;
        let colour = if wheel.saturation > 1.0 {
            SLIDING
        } else {
            GRIP
        };
        gizmos.arrow(point, point + load, LOAD);
        gizmos.arrow(point, point + grip, colour);
    }
    let state = physics.state();
    for foil in &telemetry.foils {
        let point = origin.drawn(foil.tips[0].midpoint(foil.tips[1]));
        let colour = if foil.stalled { SEPARATED } else { AIR };
        gizmos.arrow(point, point + foil.force.as_vec3() / per_metre, colour);
    }
    if let (Some(helicopter), Some(rotor)) = (physics.helicopter(), telemetry.rotor) {
        let [ahead, aside] = rotor.tilt;
        let axis = state.rotation * DVec3::new(aside, 1.0, -ahead).normalize();
        let hub = DVec3::from_array(helicopter.rotor.position);
        let from = origin.drawn(state.position + state.rotation * hub);
        let push = axis.as_vec3() * rotor.thrust as f32 / per_metre;
        gizmos.arrow(from, from + push, THRUST);
    }
    // Where the engine or its propeller is and which way it pushes, in hull coordinates.
    let pusher = match (&physics.config, physics.config.outboard()) {
        (VehicleConfig::Plane(plane), _) => Some((plane.engine_position(), DQuat::IDENTITY)),
        (_, Some(outboard)) => {
            let helm = physics.sim.controls(physics.id).steering;
            let turn = DQuat::from_rotation_y(helm * outboard.max_angle.to_radians());
            Some((DVec3::from_array(outboard.position), turn))
        }
        (_, None) => None,
    };
    if let (Some((position, turn)), Some(engine)) = (pusher, telemetry.engines.last()) {
        let nose = state.rotation * turn * DVec3::NEG_Z;
        let hub = state.position + state.rotation * position;
        let from = origin.drawn(hub);
        gizmos.arrow(
            from,
            from + nose.as_vec3() * engine.thrust as f32 / per_metre,
            THRUST,
        );
    }
    let from = origin.drawn(state.position) + Vec3::Y;
    gizmos.arrow(
        from,
        from + state.velocity.as_vec3() * METRES_PER_SPEED,
        VELOCITY,
    );
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use triphibian_sim::{BoatConfig, CarConfig, HelicopterConfig, PlaneConfig};

    use super::*;

    #[test]
    fn bearings_go_round_the_compass_from_the_north() {
        let (north, east) = (DVec3::NEG_Z, DVec3::X);
        assert_eq!(bearing(north), 0.0);
        assert!(bearing(north).is_sign_positive(), "shown as -0");
        assert_eq!(bearing(east), 90.0);
        assert_eq!(bearing(-north), 180.0);
        assert_eq!(bearing(-east), 270.0);
        // Climbing changes nothing, and a hair west of north is 0 and not 360.
        assert_eq!(bearing(north + east + DVec3::Y), 45.0);
        assert_eq!(bearing(north - 0.001 * east), 0.0);
    }

    #[test]
    fn the_help_names_the_air_brake_only_where_there_is_one() {
        let told = |file: &str| {
            let vehicle = VehicleConfig::from_toml(file).expect("a sound file");
            let world = Arc::new(EndlessWorld::new(42));
            help(&Physics::new(vehicle, &Scene::Endless(world), None, None))
        };
        let jet = told(include_str!("../../../assets/vehicles/jet.toml"));
        let plane = told(include_str!("../../../assets/vehicles/plane.toml"));
        assert!(jet.contains("Space    air brake and wheel brakes"), "{jet}");
        assert!(plane.contains("Space    wheel brakes"), "{plane}");
    }

    #[test]
    fn wind_and_waves_are_told_to_the_vehicles_that_feel_them() {
        let told = |vehicle: VehicleConfig, wind: f64, waves: f64| {
            let world = Arc::new(EndlessWorld::new(42).with_wind(wind).with_waves(waves));
            let physics = Physics::new(vehicle, &Scene::Endless(world.clone()), None, None);
            weather(&physics, &world)
        };
        let car = || VehicleConfig::Car(CarConfig::standard());
        let plane = || VehicleConfig::Plane(PlaneConfig::standard());
        let boat = || VehicleConfig::Boat(BoatConfig::standard());
        let helicopter = VehicleConfig::Helicopter(HelicopterConfig::standard());
        let wind = told(helicopter, 8.0, 1.0);
        assert!(wind.starts_with("   wind 8 m/s from ") && !wind.contains("waves"));
        assert_eq!(told(car(), 8.0, 1.0), "");
        assert_eq!(told(plane(), 0.0, 1.0), "");
        let wind = told(plane(), 8.0, 1.0);
        assert!(wind.starts_with("   wind 8 m/s from ") && !wind.contains("waves"));
        assert_eq!(told(boat(), 8.0, 0.5), "   waves 0.5 m");
        assert_eq!(told(boat(), 8.0, 0.0), "");
    }

    /// An app with the help and the legend, the arrows on, and no window.
    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(ShowArrows(true))
            .add_systems(Update, (toggle, legend));
        // Nodes start as `Inherited`, which is the default of every node.
        app.world_mut().spawn((Help, Visibility::Inherited));
        app.world_mut().spawn((Legend, Visibility::Inherited));
        app.update();
        app
    }

    /// Presses and releases a key, with an update in between.
    fn tap(app: &mut App, key: KeyCode) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(key);
        keys.clear();
        app.update();
    }

    fn shown<T: Component>(app: &mut App) -> bool {
        let mut query = app.world_mut().query_filtered::<&Visibility, With<T>>();
        *query.single(app.world()).unwrap() != Visibility::Hidden
    }

    #[test]
    fn h_hides_and_shows_the_help_and_nothing_else() {
        let mut app = app();
        assert!(shown::<Help>(&mut app) && shown::<Legend>(&mut app));
        tap(&mut app, KeyCode::KeyH);
        assert!(!shown::<Help>(&mut app), "the help is hidden");
        assert!(shown::<Legend>(&mut app), "the legend of the arrows stays");
        tap(&mut app, KeyCode::KeyH);
        assert!(shown::<Help>(&mut app), "the help is back");
    }

    #[test]
    fn f_hides_and_shows_the_arrows_with_their_legend_and_not_the_help() {
        let mut app = app();
        tap(&mut app, KeyCode::KeyF);
        assert!(!shown::<Legend>(&mut app), "no arrows, no legend");
        assert!(shown::<Help>(&mut app), "the help stays");
        tap(&mut app, KeyCode::KeyH);
        tap(&mut app, KeyCode::KeyF);
        assert!(shown::<Legend>(&mut app), "the legend goes with the arrows");
        assert!(!shown::<Help>(&mut app), "and not with the help");
    }
}
