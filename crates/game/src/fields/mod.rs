//! The numbers of a file as fields to be changed with the mouse, drawn with `egui`: what the parameters
//! panel and the editor have in common.

pub mod meaning;
pub mod paint;
pub mod table;
pub mod taken;

use bevy::prelude::*;
use bevy_egui::egui;
use toml::{Table, Value};

use crate::style;
use meaning::{Meaning, Meanings, Space};
use paint::colour;
use table::{Group, Row, Step};

/// The colour of why something was refused.
pub const WRONG: egui::Color32 = egui::Color32::from_rgb(255, 128, 102);

/// Where a row is: its group, and its place in it.
pub type Place = (usize, usize);

/// What the numbers of a file are compared with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Against {
    /// The file as it was read.
    File,
    /// What holds for a number that the file leaves out.
    Usual,
}

/// The numbers in use, and those that they are compared with.
pub struct Fields {
    /// The numbers that a row can be put back to.
    pub file: Table,
    pub now: Table,
    pub groups: Vec<Group>,
    /// The row that was refused, and why.
    pub wrong: Option<(Place, String)>,
    /// The group, and the row in it, that was pointed at last.
    about: Option<(usize, Option<usize>)>,
    meanings: &'static Meanings,
    against: Against,
}

impl Fields {
    /// The numbers of a file explained by `meanings`, all of them as they are there.
    pub fn new(file: Table, meanings: &'static Meanings) -> Self {
        Self {
            meanings,
            against: Against::File,
            groups: table::groups(&file),
            now: file.clone(),
            file,
            wrong: None,
            about: None,
        }
    }

    /// The numbers of a file next to those that hold for what it leaves out.
    pub fn over(usual: Table, now: Table, meanings: &'static Meanings) -> Self {
        Self {
            groups: table::groups(&now),
            now,
            against: Against::Usual,
            ..Self::new(usual, meanings)
        }
    }

    /// Other numbers for the same fields.
    pub fn renew(&mut self, now: Table) {
        self.groups = table::groups(&now);
        self.now = now;
    }

    /// The row at a place.
    pub fn row(&self, (group, row): Place) -> Option<&Row> {
        self.groups.get(group)?.rows.get(row)
    }

    /// Puts all the numbers back.
    pub fn put_back(&mut self) {
        self.now.clone_from(&self.file);
        self.wrong = None;
    }

    /// The numbers were refused after that at `place` had been changed.
    pub fn refuse(&mut self, place: Place, why: String) {
        // Until all is well again it is the first that is to blame.
        let place = self.wrong.as_ref().map_or(place, |wrong| wrong.0);
        self.wrong = Some((place, why));
    }
}

/// Room for the names of the numbers.
const NAMES: f32 = 178.0;

/// The name of a group or a row, with its place if it is one of several.
fn called(meanings: &Meanings, path: &[Step], name: &str) -> String {
    match (meanings.of(path), path.last()) {
        (Some(about), Some(Step::At(at))) => format!("{} {}", about.name, at + 1),
        (Some(about), _) => about.name.clone(),
        // Not explained: as in the file.
        (None, _) => name.to_owned(),
    }
}

/// Draws all the groups. Gives the row that was changed.
pub fn groups(ui: &mut egui::Ui, fields: &mut Fields) -> Option<Place> {
    let Fields {
        file,
        now,
        groups,
        wrong,
        about,
        meanings,
        against,
    } = fields;
    let mut changed = None;
    let pointed = |ui: &egui::Ui, rect| {
        // Not at what the mouse passes over while it drags a number.
        ui.rect_contains_pointer(rect) && !ui.input(|input| input.pointer.any_down())
    };
    for (g, group) in groups.iter().enumerate() {
        let differs = group
            .rows
            .iter()
            .any(|row| table::value(now, &row.path) != table::value(file, &row.path));
        let mut title = called(meanings, &group.path, &group.name);
        if let Some(which) = table::value(now, &group.path).and_then(meaning::which)
            && matches!(group.path.last(), Some(Step::At(_)))
        {
            title += &format!(": {which}");
        }
        let header = egui::CollapsingHeader::new(
            egui::RichText::new(title).color(tint(differs, style::TEXT)),
        )
        .id_salt(g)
        .default_open(g == 0)
        .show(ui, |ui| {
            for (r, row) in group.rows.iter().enumerate() {
                let Some(original) = table::value(file, &row.path) else {
                    continue;
                };
                let (rect, touched) = line(ui, row, now, original, meanings, *against);
                if touched {
                    changed = Some((g, r));
                }
                if touched || pointed(ui, rect) {
                    *about = Some((g, Some(r)));
                }
                if let Some((place, why)) = wrong
                    && *place == (g, r)
                {
                    let why = egui::RichText::new(why.trim_end()).small();
                    ui.label(why.color(WRONG));
                }
            }
        });
        if pointed(ui, header.header_response.rect) {
            *about = Some((g, None));
        }
    }
    changed
}

/// Room for the explanation below the groups.
pub const EXPLAINED: f32 = 88.0;

/// What was pointed at last: what it does, where it is in the file, and what the file says.
pub fn explain(ui: &mut egui::Ui, fields: &Fields) {
    ui.set_min_height(EXPLAINED - 16.0);
    let dim = |text: String| egui::RichText::new(text).small().color(colour(style::DIM));
    let Some((group, row)) = fields
        .about
        .and_then(|(g, r)| Some((fields.groups.get(g)?, r)))
    else {
        ui.label(dim("Point at a name to read what it is.".into()));
        return;
    };
    let row = row.and_then(|r| group.rows.get(r));
    let path = row.map_or(&group.path, |row| &row.path);
    if let Some(about) = fields.meanings.of(path) {
        ui.label(&about.text);
    }
    let mut place = format!("In the file: {}", meaning::keys(path).join("."));
    if let Some(value) = row.and_then(|row| table::value(&fields.file, &row.path)) {
        place += &match fields.against {
            Against::File => format!(" = {value}"),
            Against::Usual => format!(". Usually {value}"),
        };
    }
    // The keys outside any table are not together in the file.
    if !path.is_empty() {
        ui.label(dim(place));
    }
}

/// The colour of a name, `usual` unless its value differs from that of the file.
fn tint(differs: bool, usual: Color) -> egui::Color32 {
    colour(if differs { style::HEAD } else { usual })
}

/// One row: name, value, and a button to put it back if it is not the `original`. Gives where it is, and
/// whether it was changed.
fn line(
    ui: &mut egui::Ui,
    row: &Row,
    now: &mut Table,
    original: &Value,
    meanings: &Meanings,
    against: Against,
) -> (egui::Rect, bool) {
    let Some(value) = table::value_mut(now, &row.path) else {
        return (egui::Rect::NOTHING, false);
    };
    let about = meanings.of(&row.path);
    let mut changed = false;
    let all = ui.horizontal(|ui| {
        let differs = value != original;
        let name = egui::RichText::new(called(meanings, &row.path, &row.name))
            .color(tint(differs, style::DIM));
        let left = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(egui::vec2(NAMES, 17.0), left, |ui| {
            ui.set_min_width(NAMES);
            ui.add(egui::Label::new(name).truncate().selectable(false));
        });
        changed = match about.and_then(|about| about.colour) {
            Some(space) => paint(ui, value, space),
            None => values(ui, value, size(original), about),
        };
        if differs
            && ui
                .small_button("⟲")
                .on_hover_text(match against {
                    Against::File => "as in the file",
                    Against::Usual => "as usual",
                })
                .clicked()
        {
            value.clone_from(original);
            changed = true;
        }
    });
    (all.response.rect, changed)
}

/// A colour as a button that opens a chooser. Says whether it was changed.
fn paint(ui: &mut egui::Ui, value: &mut Value, space: Space) -> bool {
    let read = |value: &Value| Some(value.as_float()? as f32);
    let Some(&[red, green, blue]) = value
        .as_array()
        .and_then(|list| list.iter().map(read).collect::<Option<Vec<_>>>())
        .as_deref()
    else {
        return false;
    };
    // The chooser works with light.
    let given = [red, green, blue];
    let mut light = match space {
        Space::Srgb => Color::srgb_from_array(given)
            .to_linear()
            .to_f32_array_no_alpha(),
        Space::Linear => given,
    };
    if !ui.color_edit_button_rgb(&mut light).changed() {
        return false;
    }
    let chosen = match space {
        Space::Srgb => LinearRgba::from_f32_array_no_alpha(light).into(),
        Space::Linear => Srgba::from_f32_array_no_alpha(light),
    };
    let short = |part: f32| (f64::from(part) * 1000.0).round() / 1000.0;
    let list = chosen
        .to_f32_array_no_alpha()
        .map(|part| Value::Float(short(part)));
    *value = Value::Array(list.to_vec());
    true
}

/// The numbers of a row with their names and units. Says whether one was changed.
fn values(ui: &mut egui::Ui, value: &mut Value, size: f64, about: Option<&Meaning>) -> bool {
    // One unit for all is written once, after them.
    let shared = about.and_then(|about| about.unit.as_deref());
    let after = |unit: &str| format!(" {unit}");
    let Value::Array(list) = value else {
        return edit(ui, value, size, "", &shared.map(after).unwrap_or_default());
    };
    let mut changed = false;
    for (at, value) in list.iter_mut().enumerate() {
        let name = about.and_then(|about| about.each.get(at));
        let name = name.map(|name| format!("{name} ")).unwrap_or_default();
        let unit = about.and_then(|about| about.units.get(at));
        let unit = unit.map(|unit| after(unit)).unwrap_or_default();
        changed |= edit(ui, value, size, &name, &unit);
    }
    if let Some(unit) = shared {
        ui.label(egui::RichText::new(unit).color(colour(style::DIM)));
    }
    changed
}

/// A number without zeros at its end.
fn short(number: f64, decimals: usize) -> String {
    let text = format!("{number:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// How large a number is, or the largest of a list.
fn size(value: &Value) -> f64 {
    match value {
        Value::Float(number) => number.abs(),
        Value::Integer(number) => number.unsigned_abs() as f64,
        Value::Array(list) => list.iter().map(size).fold(0.0, f64::max),
        _ => 0.0,
    }
}

/// How far a number may go, when it is `size` in the file. Vehicles were tried up to there: far
/// beyond, a slip in typing would keep the simulator busy for minutes.
fn limit(size: f64) -> f64 {
    if size > 0.0 { 10.0 * size } else { 1000.0 }
}

/// What changes a value, without changing its type; `size` is that of the row in the file. Says
/// whether it did.
fn edit(ui: &mut egui::Ui, value: &mut Value, size: f64, before: &str, after: &str) -> bool {
    let (most, speed) = (limit(size), if size > 0.0 { size * 0.005 } else { 0.01 });
    // A typed number counts when it is finished: on the way to 2400 there is 2.
    match value {
        Value::Float(number) => ui
            .add(
                egui::DragValue::new(number)
                    .prefix(before)
                    .suffix(after)
                    .speed(speed)
                    .range(-most..=most)
                    .custom_formatter(|number, decimals| short(number, *decimals.end()))
                    .update_while_editing(false),
            )
            .changed(),
        Value::Integer(number) => ui
            .add(
                egui::DragValue::new(number)
                    .prefix(before)
                    .suffix(after)
                    .speed(speed.max(0.05))
                    .range(-(most as i64)..=most as i64)
                    .update_while_editing(false),
            )
            .changed(),
        Value::Boolean(on) => {
            let word = if *on { "yes" } else { "no" };
            ui.checkbox(on, word).changed()
        }
        // Words choose between things that the look knows too.
        _ => {
            ui.weak(value.as_str().unwrap_or_default());
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_can_go_up_to_ten_times_the_largest_of_its_line() {
        let line = |text: &str| {
            let file: Table = toml::from_str(text).unwrap();
            limit(size(&file["a"]))
        };
        assert_eq!(line("a = -0.5"), 5.0);
        assert_eq!(line("a = [0.0, -2.0, 1.0]"), 20.0);
        assert_eq!(line("a = 0.0"), 1000.0);
    }

    #[test]
    fn numbers_are_written_as_short_as_they_are() {
        assert_eq!(short(0.85, 3), "0.85");
        assert_eq!(short(-0.1, 4), "-0.1");
        assert_eq!(short(1200.0, 0), "1200");
        assert_eq!(short(0.0, 2), "0");
    }
}
