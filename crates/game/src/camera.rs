//! A camera that follows behind the car.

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
            .add_systems(Update, follow.in_set(CameraPlaced));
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
        Scene::Endless(_) => (400.0, REACH as f32),
        Scene::Proving => (150.0, 900.0),
    };
    let (car, rotation) = physics.drawn_pose(&origin, 1.0);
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
        Transform::from_translation(car + rotation * Vec3::new(0.0, ABOVE, BEHIND)),
    ));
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
    // Never under the ground, however steep it is behind the car.
    let eye = origin.0 + camera.translation.as_dvec3();
    let ground = physics.sim.environment().height(eye.x, eye.z).max(0.0);
    let floor = origin.drawn(DVec3::new(eye.x, ground + 0.8, eye.z)).y;
    camera.translation.y = camera.translation.y.max(floor);
    camera.look_at(position + turned * 1.5 + Vec3::Y * 0.6, Vec3::Y);
}
