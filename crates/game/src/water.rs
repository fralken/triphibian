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
        MeshMaterial3d(materials.add(sea_material())),
        NotShadowCaster,
    ));
}

/// How far behind everything else the sea is put in the order of drawing, in metres.
const SORT_BEHIND: f32 = -1.0e5;

fn sea_material() -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgba(0.05, 0.22, 0.34, 0.85),
        perceptual_roughness: 0.18,
        alpha_mode: AlphaMode::Blend,
        // Blended surfaces are drawn farthest first, judged by the distance of the *middle* of
        // each. The sea and the sheet of clouds are both centred under the camera, so which one
        // is "farther" depends on whether the camera looks up or down, and with a level view
        // from above the clouds the sea was drawn over them. The sea is the lowest thing there
        // is: it goes first, whatever the view.
        depth_bias: SORT_BEHIND,
        ..default()
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sea_is_drawn_before_anything_that_is_blended_over_it() {
        // The middle of a blended sheet is at most a few kilometres from the camera.
        let material = sea_material();
        assert!(matches!(material.alpha_mode, AlphaMode::Blend));
        assert!(material.depth_bias <= -2.0 * SIDE);
    }
}
