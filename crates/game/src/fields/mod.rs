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

/// The numbers in use, and those that they are compared with.
pub struct Fields {
    /// The numbers that a row can be put back to. Some rows may have none.
    pub file: Table,
    pub now: Table,
    /// What holds for the numbers that the file may leave out.
    defaults: Table,
    pub groups: Vec<Group>,
    /// The row that was refused, and why.
    pub wrong: Option<(Place, String)>,
    /// The group, and the row in it, that was pointed at last.
    about: Option<(usize, Option<usize>)>,
    /// The group to open, with all the others closed, when they are drawn next.
    pub reveal: Option<Vec<Step>>,
    /// The group that was opened like that, to be kept in sight until this time, in seconds: those above it take
    /// a moment to close.
    seek: Option<(Vec<Step>, f64)>,
    /// The group whose name was clicked.
    pub clicked: Option<Vec<Step>>,
    meanings: &'static Meanings,
}

impl Fields {
    /// The numbers of a file explained by `meanings`, all of them as they are there.
    pub fn new(file: Table, meanings: &'static Meanings) -> Self {
        Self {
            meanings,
            groups: table::groups(&file),
            now: file.clone(),
            file,
            defaults: Table::new(),
            wrong: None,
            about: None,
            reveal: None,
            seek: None,
            clicked: None,
        }
    }

    /// Other numbers, with those that they are compared with and those that hold for what the file may leave out.
    pub fn renew(&mut self, file: Table, now: Table, defaults: Table) {
        self.groups = table::groups(&now);
        self.file = file;
        self.now = now;
        self.defaults = defaults;
    }

    /// The row at a place.
    pub fn row(&self, (group, row): Place) -> Option<&Row> {
        self.groups.get(group)?.rows.get(row)
    }

    /// Whether a number of a group is not what it is compared with.
    fn differs(&self, group: usize) -> bool {
        self.groups[group].rows.iter().any(|row| {
            let original = table::value(&self.file, &row.path);
            original.is_some() && table::value(&self.now, &row.path) != original
        })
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
        (Some(about), _) if !about.name.is_empty() => about.name.clone(),
        // As in the file.
        _ => name.to_owned(),
    }
}

/// Draws all the groups, in their sections. Gives the row that was changed.
pub fn groups(ui: &mut egui::Ui, fields: &mut Fields) -> Option<Place> {
    let reveal = fields.reveal.take();
    let time = ui.input(|input| input.time);
    if let Some(path) = &reveal {
        fields.seek = Some((path.clone(), time + 0.3));
    }
    fields.seek.take_if(|(_, until)| time > *until);
    let mut changed = None;
    let sections = &fields.meanings.sections;
    let mut rest: Vec<usize> = (0..fields.groups.len()).collect();
    for (s, section) in sections.iter().enumerate() {
        let of_it = |g: &mut usize| section.has(&fields.groups[*g]);
        let inside: Vec<usize> = rest.extract_if(.., of_it).collect();
        if inside.is_empty() {
            continue;
        }
        let differs = inside.iter().any(|g| fields.differs(*g));
        let mut title = egui::text::LayoutJob::default();
        let font = |size| egui::FontId::proportional(size);
        let format = |size, tint| egui::TextFormat::simple(font(size), tint);
        title.append(&section.name, 0.0, format(14.0, tint(differs, style::TEXT)));
        let count = inside.len().to_string();
        title.append(&count, 8.0, format(style::SMALL, colour(style::DIM)));
        let shown = |path: &Vec<Step>| inside.iter().any(|g| fields.groups[*g].path == *path);
        let sought = reveal.as_ref().is_some_and(shown);
        egui::CollapsingHeader::new(title)
            .id_salt(("section", s))
            .default_open(s == 0)
            .open(sought.then_some(true))
            .show(ui, |ui| {
                for g in inside {
                    changed = group(ui, fields, g, reveal.as_ref(), false).or(changed);
                }
            })
            .header_response
            .on_hover_text(&section.text);
    }
    for g in rest {
        changed = group(ui, fields, g, reveal.as_ref(), g == 0).or(changed);
    }
    changed
}

/// Draws one group. Gives the row that was changed.
fn group(
    ui: &mut egui::Ui,
    fields: &mut Fields,
    g: usize,
    reveal: Option<&Vec<Step>>,
    open: bool,
) -> Option<Place> {
    let differs = fields.differs(g);
    let Fields {
        file,
        now,
        defaults,
        groups,
        wrong,
        about,
        seek,
        clicked,
        meanings,
        ..
    } = fields;
    let group = &groups[g];
    let mut changed = None;
    let pointed = |ui: &egui::Ui, rect| {
        // Not at what the mouse passes over while it drags a number.
        ui.rect_contains_pointer(rect) && !ui.input(|input| input.pointer.any_down())
    };
    let mut title = called(meanings, &group.path, &group.name);
    let which = match &group.path[..] {
        [_, Step::At(_)] => table::value(now, &group.path).and_then(meaning::which),
        [_, Step::Key(name)] => Some(name.clone()),
        _ => None,
    };
    if let Some(which) = which {
        title += &format!(": {which}");
    }
    let header =
        egui::CollapsingHeader::new(egui::RichText::new(title).color(tint(differs, style::TEXT)))
            .id_salt(g)
            .default_open(open)
            .open(reveal.map(|path| *path == group.path))
            .show(ui, |ui| {
                for (r, row) in group.rows.iter().enumerate() {
                    let known = [&*file, &*defaults].map(|all| table::value(all, &row.path));
                    let (rect, touched) = line(ui, row, now, known, meanings);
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
    if header.header_response.clicked() {
        *clicked = Some(group.path.clone());
    }
    if seek.as_ref().is_some_and(|(path, _)| *path == group.path) {
        let at_once = egui::style::ScrollAnimation::none();
        let head = header.header_response.rect;
        ui.scroll_to_rect_animation(head, Some(egui::Align::TOP), at_once);
    }
    if pointed(ui, header.header_response.rect) {
        *about = Some((g, None));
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
    let of = |all| row.and_then(|row| table::value(all, &row.path));
    let default = of(&fields.defaults);
    // One that is as by default may not be in the file.
    if let Some(value) = of(&fields.file).filter(|value| Some(*value) != default) {
        place += &format!(" = {value}");
    }
    if let Some(value) = default {
        place += &format!(". Default: {value}");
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

/// One row: name, value, and a button to put it back if there is an `original` and it is another; there may be a
/// `default` as well. Gives where it is, and whether it was changed.
fn line(
    ui: &mut egui::Ui,
    row: &Row,
    now: &mut Table,
    [original, default]: [Option<&Value>; 2],
    meanings: &Meanings,
) -> (egui::Rect, bool) {
    let about = meanings.of(&row.path);
    // Those there are now.
    let table = about.and_then(|about| now.get(about.key_of.as_ref()?)?.as_table());
    let names: Option<Vec<String>> = table.map(|table| table.keys().cloned().collect());
    let words = match &names {
        Some(names) => names,
        None => about.map_or(&[][..], |about| &about.one_of),
    };
    let Some(value) = table::value_mut(now, &row.path) else {
        return (egui::Rect::NOTHING, false);
    };
    let mut changed = false;
    let all = ui.horizontal(|ui| {
        let differs = original.is_some_and(|original| value != original);
        let name = egui::RichText::new(called(meanings, &row.path, &row.name))
            .color(tint(differs, style::DIM));
        let left = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(egui::vec2(NAMES, 17.0), left, |ui| {
            ui.set_min_width(NAMES);
            ui.add(egui::Label::new(name).truncate().selectable(false));
        });
        changed = match about.and_then(|about| about.colour) {
            Some(space) => paint(ui, value, space),
            None => {
                let known = [original, default].into_iter().flatten().map(size);
                let size = known.reduce(f64::max).unwrap_or_else(|| size(value));
                values(ui, value, size, about, words)
            }
        };
        if let Some(original) = original.filter(|_| differs)
            && ui
                .small_button("⟲")
                .on_hover_text("as in the file")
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
    // The button is as wide as the least that anything is, which is nothing in our style.
    let changed = ui.scope(|ui| {
        ui.spacing_mut().interact_size.x = 40.0;
        ui.color_edit_button_rgb(&mut light).changed()
    });
    if !changed.inner {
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

/// The numbers of a row with their names and units, or its words, of which there are `words` to choose
/// from. Says whether one was changed.
fn values(
    ui: &mut egui::Ui,
    value: &mut Value,
    size: f64,
    about: Option<&Meaning>,
    words: &[String],
) -> bool {
    // One unit for all is written once, after them.
    let shared = about.and_then(|about| about.unit.as_deref());
    let after = |unit: &str| format!(" {unit}");
    if let Value::String(word) = value {
        return choose(ui, word, about, words);
    }
    let reach = Reach::of(size, about);
    let Value::Array(list) = value else {
        return edit(ui, value, reach, "", &shared.map(after).unwrap_or_default());
    };
    let mut changed = false;
    for (at, value) in list.iter_mut().enumerate() {
        if let Value::String(word) = value {
            changed |= choose(ui, word, about, words);
            continue;
        }
        let name = about.and_then(|about| about.each.get(at));
        let name = name.map(|name| format!("{name} ")).unwrap_or_default();
        let unit = about.and_then(|about| about.units.get(at));
        let unit = unit.map(|unit| after(unit)).unwrap_or_default();
        changed |= edit(ui, value, reach, &name, &unit);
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

/// A word: one of those there are, or one's own. Says whether it was changed.
fn choose(ui: &mut egui::Ui, word: &mut String, about: Option<&Meaning>, words: &[String]) -> bool {
    let id = ui.next_auto_id();
    let before = word.clone();
    if !words.is_empty() {
        egui::ComboBox::from_id_salt(id)
            .selected_text(before.as_str())
            .show_ui(ui, |ui| {
                for one in words {
                    ui.selectable_value(word, one.clone(), one);
                }
            });
    } else if about.is_some_and(|about| about.written) {
        // It counts when it is finished.
        let id = id.with("word");
        let mut typed = ui
            .data(|data| data.get_temp(id))
            .unwrap_or_else(|| before.clone());
        let field = egui::TextEdit::singleline(&mut typed).id(id);
        let field = ui.add(field.desired_width(130.0));
        if field.has_focus() {
            ui.data_mut(|data| data.insert_temp(id, typed));
        } else if field.lost_focus() {
            ui.data_mut(|data| data.remove::<String>(id));
            if !typed.trim().is_empty() {
                typed.trim().clone_into(word);
            }
        }
    } else {
        ui.weak(before.as_str());
    }
    *word != before
}

/// From where to where a number may go, and how much for each point that the mouse is dragged.
#[derive(Clone, Copy)]
struct Reach {
    least: f64,
    most: f64,
    drag: f64,
}

impl Reach {
    /// For a number that is `size` in the file. Vehicles were tried up to there: far beyond, a slip in
    /// typing would keep the simulator busy for minutes.
    fn of(size: f64, about: Option<&Meaning>) -> Self {
        let (most, drag) = match size > 0.0 {
            true => (10.0 * size, 0.005 * size),
            false => (1000.0, 0.01),
        };
        let most = about.and_then(|about| about.most).unwrap_or(most);
        Self {
            least: about.and_then(|about| about.least).unwrap_or(-most),
            most,
            drag: about.and_then(|about| about.drag).unwrap_or(drag),
        }
    }
}

/// What changes a number or a switch, without changing its type. Says whether it did.
fn edit(ui: &mut egui::Ui, value: &mut Value, reach: Reach, before: &str, after: &str) -> bool {
    let Reach { least, most, drag } = reach;
    // A typed number counts when it is finished: on the way to 2400 there is 2.
    match value {
        Value::Float(number) => ui
            .add(
                egui::DragValue::new(number)
                    .prefix(before)
                    .suffix(after)
                    .speed(drag)
                    .range(least..=most)
                    .custom_formatter(|number, decimals| short(number, *decimals.end()))
                    .update_while_editing(false),
            )
            .changed(),
        Value::Integer(number) => ui
            .add(
                egui::DragValue::new(number)
                    .prefix(before)
                    .suffix(after)
                    .speed(drag.max(0.05))
                    .range(least as i64..=most as i64)
                    .update_while_editing(false),
            )
            .changed(),
        Value::Boolean(on) => {
            let word = if *on { "yes" } else { "no" };
            ui.checkbox(on, word).changed()
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_can_go_up_to_ten_times_the_largest_of_its_line() {
        let line = |text: &str| {
            let file: Table = toml::from_str(text).unwrap();
            Reach::of(size(&file["a"]), None).most
        };
        assert_eq!(line("a = -0.5"), 5.0);
        assert_eq!(line("a = [0.0, -2.0, 1.0]"), 20.0);
        assert_eq!(line("a = 0.0"), 1000.0);
    }

    #[test]
    fn what_counts_something_does_not_go_below_its_least() {
        let runways = [Step::Key("airstrips".into()), Step::Key("one_in".into())];
        let reach = Reach::of(3.0, meaning::WORLD.of(&runways));
        assert_eq!((reach.least, reach.most), (0.0, 30.0));
        let height = [Step::Key("start".into()), Step::Key("x".into())];
        assert_eq!(Reach::of(3.0, meaning::WORLD.of(&height)).least, -2500.0);
    }

    #[test]
    fn a_colour_has_a_button_that_can_be_seen() {
        let ctx = egui::Context::default();
        ctx.global_style_mut(|style| style.spacing.interact_size.x = 0.0);
        let mut wide = 0.0;
        let mut value = Value::Array([0.1, 0.5, 0.9].map(Value::Float).to_vec());
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let button = ui.horizontal(|ui| assert!(!paint(ui, &mut value, Space::Srgb)));
            wide = button.response.rect.width();
        })
        .textures_delta
        .clear();
        assert!(wide > 20.0, "{wide}");
    }

    #[test]
    fn numbers_are_written_as_short_as_they_are() {
        assert_eq!(short(0.85, 3), "0.85");
        assert_eq!(short(-0.1, 4), "-0.1");
        assert_eq!(short(1200.0, 0), "1200");
        assert_eq!(short(0.0, 2), "0");
    }
}
