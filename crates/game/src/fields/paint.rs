//! The look of everything drawn with `egui`: that of the instruments.

use bevy::prelude::*;
use bevy_egui::{EguiContext, PrimaryEguiContext, egui};

use crate::style;

/// Gives `egui` the letters and the look of the instruments, once for each camera.
pub fn dress(mut contexts: Query<&mut EguiContext, Added<PrimaryEguiContext>>) {
    for mut context in &mut contexts {
        let ctx = context.get_mut();
        ctx.set_fonts(fonts());
        ctx.all_styles_mut(paint);
    }
}

pub fn colour(colour: Color) -> egui::Color32 {
    let [r, g, b, a] = colour.to_srgba().to_u8_array();
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// The letters of the rest of the game, and those of `egui` for the few signs that they lack.
fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let game = egui::FontData::from_static(style::LETTERS);
    fonts.font_data.insert("game".into(), game.into());
    for family in fonts.families.values_mut() {
        family.insert(0, "game".into());
    }
    fonts
}

/// The look of the instruments: letters of one size, fields a little lighter than the ground, and no
/// outlines.
fn paint(look: &mut egui::Style) {
    for font in look.text_styles.values_mut() {
        *font = egui::FontId::proportional(style::SMALL);
    }
    look.spacing.item_spacing = egui::vec2(6.0, 4.0);
    look.spacing.button_padding = egui::vec2(5.0, 1.0);
    look.spacing.interact_size = egui::vec2(0.0, 17.0);
    let visuals = &mut look.visuals;
    visuals.override_text_color = Some(colour(style::TEXT));
    visuals.selection.bg_fill = colour(style::ACCENT);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke.color = colour(style::DIM.with_alpha(0.3));
    for (state, light) in [
        (&mut widgets.inactive, 0.0),
        (&mut widgets.hovered, 0.08),
        (&mut widgets.active, 0.16),
        (&mut widgets.open, 0.0),
    ] {
        state.weak_bg_fill = colour(style::TRACK.lighter(light));
        state.bg_fill = state.weak_bg_fill;
        state.bg_stroke = egui::Stroke::NONE;
        state.corner_radius = 4.into();
        state.expansion = 0.0;
    }
}
