//! The part of a world that is seen from above, and what is written over it.

use std::ops::RangeInclusive;

use bevy::math::DVec2;
use bevy_egui::egui;

use crate::fields::paint::colour;
use crate::style;

/// The part of the world that is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub centre: DVec2,
    /// Metres from side to side.
    pub across: f64,
    /// Height as a share of the width.
    pub shape: f64,
}

impl View {
    /// Where a point of the world is on the screen, when the view fills `on`.
    pub fn shown(&self, on: egui::Rect, point: DVec2) -> egui::Pos2 {
        let from = (point - self.centre) / self.across * f64::from(on.width());
        on.center() + egui::vec2(from.x as f32, from.y as f32)
    }

    /// The point of the world at a place on the screen.
    pub fn point(&self, on: egui::Rect, at: egui::Pos2) -> DVec2 {
        let from = at - on.center();
        let metres = self.across / f64::from(on.width());
        self.centre + DVec2::new(from.x.into(), from.y.into()) * metres
    }
    /// Metres for each point of the screen.
    pub fn metres(&self, on: egui::Rect) -> f64 {
        self.across / f64::from(on.width())
    }

    /// Follows a drag of the mouse, unless it is about something else, and the wheel. Says whether one of
    /// the two is going on.
    pub fn follow(
        &mut self,
        ui: &egui::Ui,
        on: egui::Rect,
        mouse: &egui::Response,
        drag: bool,
        reach: RangeInclusive<f64>,
    ) -> bool {
        self.shape = f64::from(on.height() / on.width());
        if drag {
            self.centre -= self.point(on, on.center() + mouse.drag_delta()) - self.centre;
        }
        let wheel = ui.input(|input| input.smooth_scroll_delta.y);
        if let Some(at) = mouse.hover_pos().filter(|_| wheel != 0.0) {
            // What is under the mouse stays there.
            let held = self.point(on, at);
            let across = self.across * f64::from(-wheel * 0.004).exp();
            self.across = across.clamp(*reach.start(), *reach.end());
            self.centre += held - self.point(on, at);
        }
        (drag && mouse.dragged()) || wheel != 0.0
    }
}

/// Letters that can be read over any ground.
pub fn write(painter: &egui::Painter, at: egui::Pos2, text: &str) {
    let letters = egui::FontId::proportional(style::SMALL);
    let text = painter.layout_no_wrap(text.into(), letters, colour(style::TEXT));
    let ground = egui::Rect::from_min_size(at, text.size()).expand2(egui::vec2(6.0, 3.0));
    painter.rect_filled(ground, 4.0, colour(style::GROUND));
    painter.galley(at, text, egui::Color32::WHITE);
}

/// A round length, drawn as long as it is.
pub fn scale(painter: &egui::Painter, on: egui::Rect, view: &View) {
    let metres = view.metres(on);
    let longest = metres * 160.0;
    let ten = 10_f64.powf(longest.log10().floor());
    let round = [5.0, 2.0, 1.0].map(|n| n * ten);
    let length = round.into_iter().find(|l| *l <= longest).unwrap_or(ten);
    let to = on.right_bottom() - egui::vec2(16.0, 14.0);
    let from = to - egui::vec2((length / metres) as f32, 0.0);
    painter.line_segment([from, to], egui::Stroke::new(5.0, egui::Color32::BLACK));
    painter.line_segment([from, to], egui::Stroke::new(3.0, egui::Color32::WHITE));
    let said = match length >= 1000.0 {
        true => format!("{} km", length / 1000.0),
        false => format!("{length} m"),
    };
    write(painter, from - egui::vec2(-6.0, 26.0), &said);
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const ON: egui::Rect = egui::Rect {
        min: egui::pos2(100.0, 50.0),
        max: egui::pos2(900.0, 450.0),
    };

    pub fn view() -> View {
        View {
            centre: DVec2::new(3000.0, -500.0),
            across: 8000.0,
            shape: 0.5,
        }
    }

    #[test]
    fn north_is_up_and_a_place_is_where_it_is_shown() {
        let view = view();
        let centre = ON.center();
        assert_eq!(view.point(ON, centre), view.centre);
        // Ten metres a point.
        let north_east = view.point(ON, centre + egui::vec2(5.0, -7.0));
        assert_eq!(north_east, view.centre + DVec2::new(50.0, -70.0));
        assert_eq!(view.shown(ON, north_east), centre + egui::vec2(5.0, -7.0));
    }
}
