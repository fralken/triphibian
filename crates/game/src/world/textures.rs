//! Textures made in code, and the noise to make them with: there are no image files.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

/// A number from 0 to 1 that depends only on the point of a lattice.
pub fn speck(x: i64, y: i64) -> f32 {
    let mut h = (x as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h & 0xFF_FFFF) as f32 / 16_777_215.0
}

/// Smooth noise from 0 to 1 with features about one unit across. With a `period`, it repeats
/// every that many units, to make textures that tile.
pub fn noise(x: f64, y: f64, period: Option<i64>) -> f32 {
    let (west, north) = (x.floor(), y.floor());
    let fade = |t: f64| (t * t * (3.0 - 2.0 * t)) as f32;
    let (u, v) = (fade(x - west), fade(y - north));
    let wrap = |i: i64| period.map_or(i, |p| i.rem_euclid(p));
    let at = |dx: i64, dy: i64| speck(wrap(west as i64 + dx), wrap(north as i64 + dy));
    let top = at(0, 0).lerp(at(1, 0), u);
    let bottom = at(0, 1).lerp(at(1, 1), u);
    top.lerp(bottom, v)
}

/// A square texture from its texels, with the smaller versions used at a distance. `side` must be
/// a power of two. It either repeats or holds its edge.
pub fn mipmapped(side: u32, texels: Vec<[u8; 4]>, repeat: bool) -> Image {
    let mut level = texels;
    let mut data: Vec<u8> = level.concat();
    let mut width = side;
    let mut levels = 1;
    while width > 1 {
        let half = width / 2;
        level = (0..half * half)
            .map(|k| {
                let (i, j) = ((k % half) * 2, (k / half) * 2);
                let at = |i: u32, j: u32| level[(j * width + i) as usize];
                let four = [at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)];
                std::array::from_fn(|c| {
                    (four.iter().map(|p| u16::from(p[c])).sum::<u16>() / 4) as u8
                })
            })
            .collect();
        data.extend(level.concat());
        width = half;
        levels += 1;
    }

    let size = Extent3d {
        width: side,
        height: side,
        depth_or_array_layers: 1,
    };
    let mut image = Image::new_uninit(
        size,
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.mip_level_count = levels;
    image.data = Some(data);
    let address = if repeat {
        ImageAddressMode::Repeat
    } else {
        ImageAddressMode::ClampToEdge
    };
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: address,
        address_mode_v: address,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_texture_has_every_smaller_level() {
        let image = mipmapped(64, vec![[10, 20, 30, 255]; 64 * 64], true);
        assert_eq!(image.texture_descriptor.mip_level_count, 7);
        let texels: u32 = (0..7).map(|level| (64_u32 >> level).pow(2)).sum();
        assert_eq!(image.data.unwrap().len(), texels as usize * 4);
    }

    #[test]
    fn periodic_noise_repeats() {
        for (x, y) in [(0.3, 0.7), (-2.5, 9.25)] {
            assert_eq!(noise(x, y, Some(8)), noise(x + 8.0, y - 16.0, Some(8)));
            assert!((0.0..=1.0).contains(&noise(x, y, None)));
        }
    }
}
