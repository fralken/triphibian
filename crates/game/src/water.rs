//! The sea, for now a flat sheet at sea level. Waves and buoyancy come later.

use bevy::{light::NotShadowCaster, prelude::*};
use triphibian_sim::{DVec3, SEA_LEVEL};

use crate::camera::CameraPlaced;
use crate::scene::{Origin, Scene};

/// Side of the sheet of water, in metres: past where the haze hides everything.
const SIDE: f32 = 16_000.0;

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, build)
            .add_systems(Update, follow.after(CameraPlaced));
    }
}

#[derive(Component)]
struct Sea;

fn build(
    mut commands: Commands,
    scene: Res<Scene>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if matches!(*scene, Scene::Proving) {
        return;
    }
    commands.spawn((
        Sea,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(SIDE, SIDE))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(0.05, 0.22, 0.34, 0.85),
            perceptual_roughness: 0.18,
            alpha_mode: AlphaMode::Blend,
            ..default()
        })),
        NotShadowCaster,
    ));
}

/// The sheet goes along with the camera, so that it never ends.
fn follow(
    origin: Res<Origin>,
    camera: Single<&Transform, (With<Camera3d>, Without<Sea>)>,
    mut sea: Query<&mut Transform, With<Sea>>,
) {
    let level = origin.drawn(DVec3::new(0.0, SEA_LEVEL, 0.0)).y;
    for mut transform in &mut sea {
        transform.translation = camera.translation.with_y(level);
    }
}
