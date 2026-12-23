//! The sea, for now a flat sheet at sea level. Waves and buoyancy come later.

use bevy::{
    light::NotShadowCaster,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
};
use triphibian_sim::{DVec3, SEA_LEVEL};

use crate::camera::CameraPlaced;
use crate::scene::{Origin, Scene};

/// Side of the sheet of water, in metres: past where the haze hides everything.
const SIDE: f32 = 16_000.0;

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<SeaMaterial>::default())
            .add_systems(Startup, build)
            .add_systems(Update, follow.after(CameraPlaced));
    }
}

#[derive(Component)]
struct Sea;

fn build(
    mut commands: Commands,
    scene: Res<Scene>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SeaMaterial>>,
) {
    if matches!(*scene, Scene::Proving) {
        return;
    }
    commands.spawn((
        Sea,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(SIDE, SIDE))),
        MeshMaterial3d(materials.add(SeaMaterial {
            base: sea_material(),
            extension: SeaOrder {},
        })),
        NotShadowCaster,
    ));
}

/// How far behind everything else the sea is put in the order of drawing, in metres.
const SORT_BEHIND: f32 = -1.0e5;

/// The material of the sea: the standard one, extended only to keep its `depth_bias` out of the
/// depth test (see [`SeaOrder`]).
type SeaMaterial = ExtendedMaterial<StandardMaterial, SeaOrder>;

/// Nothing is added to the material. Bevy uses `depth_bias` twice: to order blended surfaces, which
/// is what the sea needs, and as the hardware's own bias on the depth of every pixel it draws, in
/// units of the finest step the depth buffer can tell apart. The sea is one sheet that reaches
/// under the camera, where the steps are coarsest, so a bias large enough for the first purpose
/// pushed the sea behind the sea floor over all shallow water. The pipeline is set up again here
/// without the second use.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
struct SeaOrder {}

impl MaterialExtension for SeaOrder {
    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        without_depth_bias(descriptor);
        Ok(())
    }
}

/// Takes the hardware's bias off the depth of what the pipeline draws.
fn without_depth_bias(descriptor: &mut RenderPipelineDescriptor) {
    if let Some(depth_stencil) = descriptor.depth_stencil.as_mut() {
        depth_stencil.bias.constant = 0;
    }
}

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
    fn the_hardware_depth_bias_is_taken_off_the_pipeline_but_the_sort_bias_stays() {
        use bevy::render::render_resource::{
            CompareFunction, DepthBiasState, DepthStencilState, StencilState, TextureFormat,
        };
        // What the standard material makes of its `depth_bias`: the same number, as the bias of
        // the depth test.
        let material = sea_material();
        let mut descriptor = RenderPipelineDescriptor {
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::Greater),
                stencil: StencilState::default(),
                bias: DepthBiasState {
                    constant: material.depth_bias as i32,
                    slope_scale: 0.0,
                    clamp: 0.0,
                },
            }),
            ..default()
        };
        assert_ne!(descriptor.depth_stencil.as_ref().unwrap().bias.constant, 0);
        without_depth_bias(&mut descriptor);
        assert_eq!(descriptor.depth_stencil.unwrap().bias.constant, 0);
        // The order of drawing, which reads the material and not the pipeline, is not touched.
        assert!(material.depth_bias <= -2.0 * SIDE);
    }

    #[test]
    fn the_sea_is_drawn_before_anything_that_is_blended_over_it() {
        // The middle of a blended sheet is at most a few kilometres from the camera.
        let material = sea_material();
        assert!(matches!(material.alpha_mode, AlphaMode::Blend));
        assert!(material.depth_bias <= -2.0 * SIDE);
    }
}
