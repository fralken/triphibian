//! Letters, colours and sizes shared by the menu, the instruments and the parameters panel.

use bevy::prelude::*;

/// The letters of everything that is written on the screen, Fira Sans.
pub const LETTERS: &[u8] = include_bytes!("../../../assets/fonts/FiraSans-Regular.ttf");

pub const TEXT: Color = Color::srgb(0.92, 0.94, 0.97);
pub const DIM: Color = Color::srgb(0.62, 0.68, 0.76);
/// Heads of a table.
pub const HEAD: Color = Color::srgb(1.0, 0.74, 0.36);
pub const ACCENT: Color = Color::srgb(0.85, 0.26, 0.18);
/// The ground of the boxes over the game, dark enough to read them over snow.
pub const GROUND: Color = Color::srgba(0.04, 0.06, 0.09, 0.76);
/// The empty part of a scale, and the fields of the parameters.
pub const TRACK: Color = Color::srgb(0.27, 0.31, 0.37);

/// Distance of the boxes from the edges of the window, and their rounding.
pub const EDGE: f32 = 14.0;
pub const CORNER: f32 = 8.0;
/// Height of the letters of labels, help, legend and parameters.
pub const SMALL: f32 = 12.0;

/// A plugin that puts [`LETTERS`] in the place of those that Bevy uses when no others are asked for.
pub fn letters(app: &mut App) {
    let mut fonts = app.world_mut().resource_mut::<Assets<Font>>();
    fonts
        .insert(AssetId::default(), Font::from_bytes(LETTERS.to_vec()))
        .expect("the place of the default font is always there");
}
