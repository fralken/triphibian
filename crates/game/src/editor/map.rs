//! A generated world seen from above. It is worked out on other threads, coarse at first and then finer, and
//! again whenever the world or the part that is seen changes. Until then the old picture is shown where
//! it belongs.

use std::sync::Arc;
use std::time::Instant;

use bevy::{
    log::debug,
    math::DVec2,
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};
use bevy_egui::egui;
use triphibian_sim::{Environment, SEA_LEVEL, SurfaceKind};

use super::desk::Made;
use crate::style;
use crate::world::terrain;

/// Pixels across, from the first picture to the last.
const PASSES: [usize; 3] = [128, 384, 896];
/// Rows worked out together.
const STRIP: usize = 8;
/// Metres across when a world is opened, and the least and most there can be.
const ACROSS: f64 = 24_000.0;
const REACH: (f64, f64) = (1_000.0, 150_000.0);

/// The part of the world that is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct View {
    centre: DVec2,
    /// Metres from side to side.
    across: f64,
    /// Height as a share of the width.
    shape: f64,
}

impl View {
    /// Where a point of the world is on the screen, when the view fills `on`.
    fn shown(&self, on: egui::Rect, point: DVec2) -> egui::Pos2 {
        let from = (point - self.centre) / self.across * f64::from(on.width());
        on.center() + egui::vec2(from.x as f32, from.y as f32)
    }

    /// The point of the world at a place on the screen.
    fn point(&self, on: egui::Rect, at: egui::Pos2) -> DVec2 {
        let from = at - on.center();
        let metres = self.across / f64::from(on.width());
        self.centre + DVec2::new(from.x.into(), from.y.into()) * metres
    }
}

/// A picture being made.
struct Pass {
    /// Which of [`PASSES`].
    number: usize,
    view: View,
    strips: Vec<Task<(usize, Vec<egui::Color32>)>>,
    image: egui::ColorImage,
    begun: Instant,
}

#[derive(Default)]
pub struct Map {
    made: Option<Arc<Made>>,
    view: Option<View>,
    /// The picture is not that of the world and of the view as they are.
    stale: bool,
    pass: Option<Pass>,
    picture: Option<(egui::TextureHandle, View)>,
    /// The next finer picture to make.
    next: usize,
    /// The place that was chosen last.
    pub chosen: Option<DVec2>,
}

impl Map {
    /// Goes back to the start of a world that has just been opened.
    pub fn home(&mut self) {
        self.view = None;
        self.picture = None;
        self.chosen = None;
    }

    /// Whether the last picture there can be is on the screen.
    fn done(&self) -> bool {
        !self.stale && self.pass.is_none() && self.next == PASSES.len()
    }

    /// Takes in what the other threads have done, and gives them more to do. While something is `moving` only the coarse
    /// picture is made, so that it keeps up.
    fn follow(&mut self, ctx: &egui::Context, moving: bool) {
        let (Some(made), Some(view)) = (&self.made, self.view) else {
            return;
        };
        if let Some(pass) = &mut self.pass {
            // One that is under way is finished if it is quick, or nothing would ever be seen.
            if self.stale && pass.number > 0 {
                self.pass = None;
            } else if pass.gather() {
                let image = std::mem::take(&mut pass.image);
                let (number, view, took) = (pass.number, pass.view, pass.begun.elapsed());
                debug!("map: {} pixels in {took:.1?}", PASSES[number]);
                let texture = ctx.load_texture("map", image, egui::TextureOptions::LINEAR);
                self.picture = Some((texture, view));
                self.next = number + 1;
                self.pass = None;
            }
        }
        if self.pass.is_none() {
            if std::mem::take(&mut self.stale) {
                self.next = 0;
            }
            if self.next < PASSES.len() && !(moving && self.next > 0) {
                self.pass = Some(Pass::new(self.next, view, made));
            }
        }
        if !self.done() {
            ctx.request_repaint();
        }
    }

    /// Draws the map over all the room there is.
    pub fn show(&mut self, ui: &mut egui::Ui, made: &Arc<Made>, changing: bool) {
        if !self.made.as_ref().is_some_and(|old| Arc::ptr_eq(old, made)) {
            self.made = Some(made.clone());
            self.stale = true;
        }
        let start = made.world.start();
        let start = DVec2::new(start.x, start.z);
        let room = ui.available_size();
        let (on, map) = ui.allocate_exact_size(room, egui::Sense::click_and_drag());
        if on.width() < 50.0 || on.height() < 50.0 {
            return;
        }
        let shape = f64::from(on.height() / on.width());
        let old = self.view;
        let mut view = old.unwrap_or(View {
            centre: start,
            across: ACROSS,
            shape,
        });
        view.shape = shape;
        let drag = map.drag_delta();
        view.centre -= view.point(on, on.center() + drag) - view.centre;
        let wheel = ui.input(|input| input.smooth_scroll_delta.y);
        if let Some(at) = map.hover_pos().filter(|_| wheel != 0.0) {
            // What is under the mouse stays there.
            let held = view.point(on, at);
            let across = view.across * f64::from(-wheel * 0.004).exp();
            view.across = across.clamp(REACH.0, REACH.1);
            view.centre += held - view.point(on, at);
        }
        self.stale |= old != Some(view);
        self.view = Some(view);
        let moving = changing || map.dragged() || wheel != 0.0;
        self.follow(ui.ctx(), moving);

        let painter = ui.painter_at(on);
        if let Some((picture, of)) = &self.picture {
            let half = DVec2::new(of.across, of.across * of.shape) / 2.0;
            let corners = [of.centre - half, of.centre + half].map(|p| view.shown(on, p));
            let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            let [from, to] = corners;
            let place = egui::Rect::from_min_max(from, to);
            painter.image(picture.id(), place, whole, egui::Color32::WHITE);
        }
        if let Some(at) = map.interact_pointer_pos().filter(|_| map.clicked()) {
            self.chosen = Some(view.point(on, at));
        }
        let mark = |point: DVec2, colour: egui::Color32, said: &str| {
            let at = view.shown(on, point);
            painter.circle_stroke(at, 7.0, egui::Stroke::new(4.0, egui::Color32::BLACK));
            painter.circle_stroke(at, 7.0, egui::Stroke::new(2.0, colour));
            write(&painter, at + egui::vec2(12.0, -7.0), said);
        };
        mark(start, egui::Color32::from_rgb(235, 60, 40), "start");
        if let Some(chosen) = self.chosen {
            let said = said(made, chosen);
            mark(chosen, egui::Color32::from_rgb(255, 189, 92), &said);
        }
        if let Some(at) = map.hover_pos() {
            let said = said(made, view.point(on, at));
            write(&painter, on.left_bottom() + egui::vec2(12.0, -26.0), &said);
        }
        scale(&painter, on, view.across / f64::from(on.width()));
    }
}

/// A place, as on the instruments, and how high it is.
fn said(made: &Made, at: DVec2) -> String {
    let height = made.world.height(at.x, at.y) - SEA_LEVEL;
    let height = match height < 0.0 {
        true => format!("{:.0} m deep", -height),
        false => format!("{height:.0} m high"),
    };
    format!("x {:.0}   z {:.0}   {height}", at.x, at.y)
}

/// Letters that can be read over any ground.
fn write(painter: &egui::Painter, at: egui::Pos2, text: &str) {
    let letters = egui::FontId::proportional(style::SMALL);
    let text = painter.layout_no_wrap(
        text.into(),
        letters,
        crate::fields::paint::colour(style::TEXT),
    );
    let ground = egui::Rect::from_min_size(at, text.size()).expand2(egui::vec2(6.0, 3.0));
    painter.rect_filled(ground, 4.0, crate::fields::paint::colour(style::GROUND));
    painter.galley(at, text, egui::Color32::WHITE);
}

/// A round length, drawn as long as it is.
fn scale(painter: &egui::Painter, on: egui::Rect, metres: f64) {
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

impl Pass {
    fn new(number: usize, view: View, made: &Arc<Made>) -> Self {
        let columns = PASSES[number];
        let rows = ((columns as f64 * view.shape).ceil() as usize).max(1);
        let strips = (0..rows).step_by(STRIP).map(|from| {
            let made = made.clone();
            let strip = from..(from + STRIP).min(rows);
            AsyncComputeTaskPool::get()
                .spawn(async move { (from, colours(&made, view, [columns, rows], strip)) })
        });
        Self {
            number,
            view,
            strips: strips.collect(),
            image: egui::ColorImage::filled([columns, rows], egui::Color32::BLACK),
            begun: Instant::now(),
        }
    }

    /// Takes in the strips that are ready. Says whether that was all.
    fn gather(&mut self) -> bool {
        let columns = self.image.width();
        self.strips.retain_mut(|strip| {
            let Some((from, colours)) = block_on(poll_once(strip)) else {
                return true;
            };
            let from = from * columns;
            self.image.pixels[from..from + colours.len()].copy_from_slice(&colours);
            false
        });
        self.strips.is_empty()
    }
}

/// The colours of some rows of a picture.
fn colours(
    made: &Made,
    view: View,
    [columns, rows]: [usize; 2],
    strip: std::ops::Range<usize>,
) -> Vec<egui::Color32> {
    let pixel = view.across / columns as f64;
    let at = |row: f64, column: f64| {
        let from = DVec2::new(column - columns as f64 / 2.0, row - rows as f64 / 2.0);
        view.centre + (from + 0.5) * pixel
    };
    let heights = |row: f64| -> Vec<f64> {
        // One more on the left, for the light on the first.
        let columns = 0..=columns;
        let places = columns.map(|column| at(row, column as f64 - 1.0));
        places.map(|p| made.world.height(p.x, p.y)).collect()
    };
    let mut above = heights(strip.start as f64 - 1.0);
    let mut colours = Vec::with_capacity(strip.len() * columns);
    for row in strip {
        let here = heights(row as f64);
        for column in 0..columns {
            // Light from the north-west shows the relief.
            let lean = (here[column + 1] - above[column]) / pixel;
            let place = at(row as f64, column as f64);
            colours.push(shade(made, place, here[column + 1], lean));
        }
        above = here;
    }
    colours
}

/// The ground as the game colours it, and the sea over it.
fn shade(made: &Made, at: DVec2, height: f64, lean: f64) -> egui::Color32 {
    let kind = made.world.surface(at.x, at.y).kind;
    if kind == SurfaceKind::Asphalt {
        return egui::Color32::BLACK;
    }
    let [red, green, blue, _] = terrain::colour(&made.look, kind, height, at.x, at.y);
    let ground = LinearRgba::rgb(red, green, blue) * (1.0 + 0.7 * lean).clamp(0.4, 1.6) as f32;
    let seen = if height < SEA_LEVEL {
        let sea = &made.look.sea;
        let [red, green, blue] = sea.colour;
        ground.mix(&Color::srgb(red, green, blue).to_linear(), sea.opacity)
    } else {
        ground
    };
    let [red, green, blue, _] = Srgba::from(seen).to_u8_array();
    egui::Color32::from_rgb(red, green, blue)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::world_look::WorldLook;
    use triphibian_sim::EndlessWorld;

    const ON: egui::Rect = egui::Rect {
        min: egui::pos2(100.0, 50.0),
        max: egui::pos2(900.0, 450.0),
    };

    fn view() -> View {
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

    #[test]
    fn strips_join_into_the_same_picture_as_the_whole() {
        let made = Made {
            world: EndlessWorld::new(42),
            look: WorldLook::default(),
        };
        let size = [24, 12];
        let whole = colours(&made, view(), size, 0..12);
        let strips = [0..5, 5..12].map(|strip| colours(&made, view(), size, strip));
        assert_eq!(whole, strips.concat());
        let kinds: std::collections::HashSet<_> = whole.iter().collect();
        assert!(kinds.len() > 20, "there is something to see");
    }
}
