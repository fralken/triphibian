//! The material of the ground: Bevy's standard one, extended with a vertex stage that slides each
//! vertex towards the surface of the coarser tile that will replace its tile, and with foam where
//! the sea meets the ground.
//!
//! The mesh of a tile carries, besides the usual attributes, the height, normal and colour that
//! the parent tile has at each vertex. The vertex shader mixes the two by how far the vertex is
//! from the eye. That distance is the same one `select_tiles` uses, so a tile arrives at the
//! distance where it is swapped looking exactly like its replacement. Every level has its own
//! material, because every level has its own band of distances.

use bevy::{
    asset::{embedded_asset, embedded_path},
    mesh::{MeshVertexAttribute, MeshVertexBufferLayoutRef},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
        VertexFormat,
    },
    shader::{ShaderDefVal, ShaderRef},
};
use triphibian_sim::morph_band;

/// Height of the parent tile at the vertex.
pub const MORPH_HEIGHT: MeshVertexAttribute =
    MeshVertexAttribute::new("MorphHeight", 0x7e11_0001, VertexFormat::Float32);
/// Normal of the parent tile at the vertex (not of unit length: it is an average).
pub const MORPH_NORMAL: MeshVertexAttribute =
    MeshVertexAttribute::new("MorphNormal", 0x7e11_0002, VertexFormat::Float32x3);
/// Colour of the parent tile at the vertex.
pub const MORPH_COLOUR: MeshVertexAttribute =
    MeshVertexAttribute::new("MorphColour", 0x7e11_0003, VertexFormat::Float32x4);

/// The material of every tile of the ground.
pub type TerrainMaterial = ExtendedMaterial<StandardMaterial, TerrainMorph>;

pub struct TerrainMaterialPlugin;

impl Plugin for TerrainMaterialPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "terrain.wesl");
        app.add_plugins(MaterialPlugin::<TerrainMaterial>::default());
    }
}

/// Where the vertex shader is, as embedded in the program.
fn shader_path() -> String {
    format!("embedded://{}", embedded_path!("terrain.wesl").display())
}

/// What the vertex shader needs besides the mesh. The binding is 100: Bevy keeps the lower ones for
/// the standard material.
///
/// Where the eye is the shader reads from the view, which Bevy refreshes every frame at no cost.
/// Changing this material, on the other hand, is not free: Bevy goes over every tile that uses it.
/// So the one thing that changes, the height of the eye above the ground, is written only when it
/// has moved by a metre or so.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct TerrainMorph {
    /// Distances from the eye, in metres, where the slide starts (x) and ends (y); the height of
    /// the eye above the ground (z).
    #[uniform(100)]
    pub morph: Vec4,
    #[uniform(101)]
    pub foam: Foam,
}

/// As `Foam` in `terrain.wesl`: what the foam on the shore goes by. All zero draws none.
#[derive(ShaderType, Reflect, Debug, Clone, Copy, Default)]
pub struct Foam {
    pub waves: [Vec4; 6],
    pub shore: Vec4,
}

impl TerrainMorph {
    /// For the tiles of one level.
    pub fn new(level: u8) -> Self {
        let (start, end) = morph_band(level);
        // The top level never moves: the band is far beyond anything that can be seen.
        let (start, end) = if start.is_finite() {
            (start as f32, end as f32)
        } else {
            (1.0e9, 2.0e9)
        };
        Self {
            morph: Vec4::new(start, end, 0.0, 0.0),
            foam: Foam::default(),
        }
    }

    /// The same, with the eye this high above the ground.
    pub fn at_height(&self, height: f32) -> Self {
        Self {
            morph: self.morph.with_z(height),
            ..*self
        }
    }
}

impl MaterialExtension for TerrainMorph {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(shader_path().into())
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(shader_path().into())
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // The shadow pass reads the vertices by its own numbering and never uses the slide: the
        // layout it was given is the right one.
        let shadow_pass =
            descriptor.vertex.shader_defs.iter().any(
                |def| matches!(def, ShaderDefVal::Bool(name, true) if name == "PREPASS_PIPELINE"),
            );
        if shadow_pass {
            return Ok(());
        }
        let buffer = layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(2),
            Mesh::ATTRIBUTE_COLOR.at_shader_location(5),
            MORPH_HEIGHT.at_shader_location(8),
            MORPH_NORMAL.at_shader_location(9),
            MORPH_COLOUR.at_shader_location(10),
        ])?;
        descriptor.vertex.buffers = vec![buffer];
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_is_found_where_the_material_looks_for_it() {
        assert_eq!(
            shader_path(),
            "embedded://triphibian_game/world/terrain.wesl"
        );
    }

    #[test]
    fn the_ground_that_throws_shadows_has_not_started_to_slide() {
        // The shadow pass does not know about the slide: it must not matter there. A little
        // room is left, because the shadow distance is along the view and this one is as the
        // crow flies.
        let start = f64::from(TerrainMorph::new(0).morph.x);
        assert!(
            start > 1.15 * f64::from(crate::world::sky::SHADOW_DISTANCE),
            "{start}"
        );
    }

    #[test]
    fn the_top_level_never_moves_and_the_others_have_a_band() {
        let top = TerrainMorph::new(triphibian_sim::LEVELS - 1);
        assert!(top.morph.x > 1.0e8 && top.morph.y > top.morph.x);
        for level in 0..triphibian_sim::LEVELS - 1 {
            let band = TerrainMorph::new(level).morph;
            assert!(band.x > 100.0 && band.y > band.x, "level {level}");
        }
    }
}
