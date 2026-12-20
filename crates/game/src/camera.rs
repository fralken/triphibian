//! A camera that follows behind the car.

use bevy::{pbr::DistanceFog, pbr::FogFalloff, prelude::*};

use crate::physics::Physics;
use crate::world::SKY;

/// Distance behind and height above the car, in metres.
const BEHIND: f32 = 7.5;
const ABOVE: f32 = 2.8;
/// How quickly the camera catches up, per second.
const STIFFNESS: f32 = 6.0;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn).add_systems(Update, follow);
    }
}

fn spawn(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        DistanceFog {
            color: SKY,
            falloff: FogFalloff::Linear {
                start: 150.0,
                end: 900.0,
            },
            ..default()
        },
        Transform::from_xyz(0.0, ABOVE + 0.7, BEHIND),
    ));
}

fn follow(
    physics: Res<Physics>,
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
    mut heading: Local<Option<Vec3>>,
) {
    let (position, rotation) = physics.drawn_pose(fixed.overstep_fraction());
    let nose = (rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero();
    let blend = 1.0 - (-STIFFNESS * time.delta_secs()).exp();
    // The direction is smoothed by itself, so that the camera swings round a spinning car
    // instead of cutting through it.
    let previous = heading.unwrap_or(Vec3::NEG_Z);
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
        wanted.with_y(height.max(0.5))
    };
    camera.look_at(position + turned * 1.5 + Vec3::Y * 0.6, Vec3::Y);
}
