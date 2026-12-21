//! A camera that follows behind the vehicle: low and close for a car, higher and farther for an
//! aircraft, which also turns and climbs.

use bevy::{pbr::DistanceFog, pbr::FogFalloff, prelude::*};
use triphibian_sim::DVec3;

use crate::physics::Physics;
use crate::scene::{Origin, OriginMoved, Scene};
use crate::terrain::REACH;

/// Distance behind and height above the car, in metres.
const BEHIND: f32 = 7.5;
const ABOVE: f32 = 2.8;
/// How quickly the camera catches up, per second.
const STIFFNESS: f32 = 6.0;
/// The same for an aircraft, which is bigger and faster.
const TRAIL: f32 = 17.0;
const RAISED: f32 = 4.5;
/// How quickly the camera turns to the nose of an aircraft, and levels its horizon, per second.
const SWING: f32 = 2.5;
const LEVEL: f32 = 1.5;
/// Shaking of the view in a stall, in metres: when it is close and when the wing has let go.
const BUFFET: [f32; 2] = [0.05, 0.2];

/// The camera is in place for this frame: whatever is drawn around it runs after this.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CameraPlaced;

pub struct CameraPlugin {
    /// Smoothing of the edges.
    pub msaa: Msaa,
}

#[derive(Resource)]
struct Smoothing(Msaa);

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Smoothing(self.msaa))
            .add_systems(Startup, spawn)
            .add_systems(
                Update,
                (
                    follow.run_if(|physics: Res<Physics>| !physics.is_plane()),
                    follow_plane.run_if(|physics: Res<Physics>| physics.is_plane()),
                )
                    .in_set(CameraPlaced),
            );
    }
}

fn spawn(
    mut commands: Commands,
    scene: Res<Scene>,
    physics: Res<Physics>,
    origin: Res<Origin>,
    smoothing: Res<Smoothing>,
) {
    // The haze hides where the drawn ground ends. Its colour follows the sky.
    let (start, end) = match *scene {
        Scene::Endless(_) if physics.is_plane() => (1500.0, REACH as f32),
        Scene::Endless(_) => (400.0, REACH as f32),
        Scene::Proving => (150.0, 900.0),
    };
    let (car, rotation) = physics.drawn_pose(&origin, 1.0);
    let (behind, above) = if physics.is_plane() {
        (TRAIL, RAISED)
    } else {
        (BEHIND, ABOVE)
    };
    commands.spawn((
        Camera3d::default(),
        smoothing.0,
        Projection::Perspective(PerspectiveProjection {
            far: 20_000.0,
            ..default()
        }),
        DistanceFog {
            falloff: FogFalloff::Linear { start, end },
            ..default()
        },
        Transform::from_translation(car + rotation * Vec3::new(0.0, above, behind)),
    ));
}

/// Keeps the camera above the ground, however steep it is behind the vehicle.
fn above_ground(camera: &mut Transform, physics: &Physics, origin: &Origin) {
    let eye = origin.0 + camera.translation.as_dvec3();
    let ground = physics.sim.environment().height(eye.x, eye.z).max(0.0);
    let floor = origin.drawn(DVec3::new(eye.x, ground + 0.8, eye.z)).y;
    camera.translation.y = camera.translation.y.max(floor);
}

/// Chases an aircraft along its nose, whatever the pitch. The horizon stays level, except in a
/// loop, where the camera goes over the top with the aircraft.
fn follow_plane(
    physics: Res<Physics>,
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    origin: Res<Origin>,
    mut moved: MessageReader<OriginMoved>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
    mut chase: Local<Option<(Vec3, Vec3)>>,
) {
    for shift in moved.read() {
        camera.translation += shift.0;
    }
    let (position, rotation) = physics.drawn_pose(&origin, fixed.overstep_fraction());
    let nose = rotation * Vec3::NEG_Z;
    let top = rotation * Vec3::Y;
    let (mut ahead, mut up) = chase.unwrap_or((nose, top));
    let dt = time.delta_secs();
    ahead = ahead.rotate_towards(
        nose,
        ahead.angle_between(nose) * (1.0 - (-SWING * dt).exp()),
    );
    // Carried along with the direction, so that it does not flip when the nose goes through the
    // vertical.
    up = (up - ahead * up.dot(ahead)).normalize_or(top);
    let level = Vec3::Y - ahead * ahead.y;
    if level.length() > 0.25 && (up.y > 0.0 || top.y > 0.3) {
        let level = level.normalize();
        let angle = up.cross(level).dot(ahead).atan2(up.dot(level));
        up = Quat::from_axis_angle(ahead, angle * (1.0 - (-LEVEL * dt).exp())) * up;
    }
    *chase = Some((ahead, up));

    camera.translation = position - ahead * TRAIL + up * RAISED;
    // A wing close to the stall, or past it, shakes the view.
    let flight = physics.flight();
    if flight.warning {
        let amount = BUFFET[usize::from(flight.stalled)];
        let t = time.elapsed_secs();
        let side = ahead.cross(up);
        camera.translation +=
            side * amount * (t * 61.0).sin() + up * amount * (t * 83.0 + 1.0).sin();
    }
    above_ground(&mut camera, &physics, &origin);
    camera.look_at(position + ahead * 2.0 + up * 0.3, up);
}

fn follow(
    physics: Res<Physics>,
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    origin: Res<Origin>,
    mut moved: MessageReader<OriginMoved>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
    mut heading: Local<Option<Vec3>>,
) {
    for shift in moved.read() {
        camera.translation += shift.0;
    }
    let (position, rotation) = physics.drawn_pose(&origin, fixed.overstep_fraction());
    let nose = (rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero();
    let blend = 1.0 - (-STIFFNESS * time.delta_secs()).exp();
    // The direction is smoothed by itself, so that the camera swings round a spinning car
    // instead of cutting through it.
    let previous = heading.unwrap_or(if nose == Vec3::ZERO {
        Vec3::NEG_Z
    } else {
        nose
    });
    let turned = previous.rotate_towards(
        if nose == Vec3::ZERO { previous } else { nose },
        previous.angle_between(nose) * blend,
    );
    *heading = Some(turned);

    let wanted = position - turned * BEHIND + Vec3::Y * ABOVE;
    let jumped = camera.translation.distance(wanted) > 30.0;
    camera.translation = if jumped {
        wanted
    } else {
        // Along the ground the camera keeps up exactly; only height and direction lag.
        let height = camera.translation.y + (wanted.y - camera.translation.y) * blend;
        wanted.with_y(height)
    };
    above_ground(&mut camera, &physics, &origin);
    camera.look_at(position + turned * 1.5 + Vec3::Y * 0.6, Vec3::Y);
}
