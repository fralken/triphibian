//! The arrows of the forces, drawn over the vehicle, and their legend. `F` shows and hides both.

use bevy::prelude::*;
use triphibian_sim::{DQuat, DVec3, VehicleConfig};

use super::{EDGE, GROUND, Layer, SMALL, panel, plain};
use crate::physics::Physics;
use crate::scene::Origin;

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
pub(super) const AIR: Color = Color::srgb(0.2, 0.9, 1.0);
const SEPARATED: Color = Color::srgb(1.0, 0.25, 0.9);
const THRUST: Color = Color::WHITE;

#[derive(Resource)]
pub(super) struct ShowArrows(pub bool);

/// Newtons drawn as one metre of arrow.
fn newtons_per_metre(physics: &Physics) -> f32 {
    if physics.is_plane() {
        PLANE_NEWTONS_PER_METRE
    } else {
        CAR_NEWTONS_PER_METRE
    }
}

/// Room for the name of a colour in the legend.
const NAMES: f32 = 56.0;

pub(super) fn spawn(hud: &mut ChildSpawnerCommands, physics: &Physics) {
    let scale = format!(
        "1 m of arrow is {:.0} N, or {:.1} m/s in blue",
        newtons_per_metre(physics),
        1.0 / METRES_PER_SPEED
    );
    let wheels = [
        ("green", "load: the ground holding the wheel up", LOAD),
        ("red", "grip: drive, brakes and cornering", GRIP),
        ("yellow", "grip of a tyre that is sliding", SLIDING),
    ];
    let lines = match physics.config {
        VehicleConfig::Car(_) => {
            let mut lines = wheels.to_vec();
            if !physics.config.surfaces().is_empty() {
                lines.push(("cyan", "water on the fin and the leg", AIR));
                lines.push(("magenta", "one of them has stalled", SEPARATED));
            }
            if physics.config.outboard().is_some() {
                lines.push(("white", "thrust of the propeller", THRUST));
            }
            lines.push(("blue", "velocity of the car", VELOCITY));
            lines
        }
        VehicleConfig::Plane(_) => {
            let (mut lines, on_strips) = if physics.config.has_wheels() {
                (wheels.to_vec(), "air on a strip of wing or tail")
            } else {
                (
                    Vec::new(),
                    "air on a strip of wing or tail, water on a rudder",
                )
            };
            lines.extend([
                ("cyan", on_strips, AIR),
                ("magenta", "a strip that has stalled", SEPARATED),
                (
                    "white",
                    if physics.jet().is_some() {
                        "thrust of the engine"
                    } else {
                        "thrust of the propeller (backwards at idle)"
                    },
                    THRUST,
                ),
                ("blue", "velocity of the aircraft", VELOCITY),
            ]);
            lines
        }
        VehicleConfig::Boat(_) => vec![
            ("cyan", "water on the leg and the skeg", AIR),
            ("magenta", "one of them has stalled", SEPARATED),
            ("white", "thrust of the propeller", THRUST),
            ("blue", "velocity of the boat", VELOCITY),
        ],
        VehicleConfig::Helicopter(_) => vec![
            ("white", "thrust of the rotor", THRUST),
            ("cyan", "air on a strip of the tail", AIR),
            ("magenta", "a strip that has stalled", SEPARATED),
            ("blue", "velocity of the helicopter", VELOCITY),
        ],
    };
    // A dark backing: blue letters would be lost against the sky.
    let corner = Node {
        right: px(EDGE),
        // Below the place and the hour.
        top: px(EDGE + 32.0),
        flex_direction: FlexDirection::Column,
        ..panel()
    };
    hud.spawn((Layer::Legend, corner, BackgroundColor(GROUND)))
        .with_children(|legend| {
            for (name, meaning, colour) in lines {
                legend.spawn(Node::default()).with_children(|line| {
                    let first = Node {
                        min_width: px(NAMES),
                        ..default()
                    };
                    line.spawn((Text::new(name), plain(SMALL, colour), first));
                    line.spawn((Text::new(meaning), plain(SMALL, colour)));
                });
            }
            legend.spawn((Text::new(scale), plain(SMALL, Color::WHITE)));
        });
}

pub(super) fn toggle(keys: Res<ButtonInput<KeyCode>>, mut arrows: ResMut<ShowArrows>) {
    if keys.just_pressed(KeyCode::KeyF) {
        arrows.0 = !arrows.0;
    }
}

/// For every wheel on the ground, the load (green) and the grip (red, or yellow when the tyre is
/// sliding); for an aircraft, the air on each strip (cyan, or magenta when it has stalled) and the
/// thrust (white); for the vehicle, its velocity (blue).
pub(super) fn draw(
    show: Res<ShowArrows>,
    physics: Res<Physics>,
    origin: Res<Origin>,
    mut gizmos: Gizmos,
) {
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
