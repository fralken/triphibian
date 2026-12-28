//! The parameters panel: the numbers of the file of the vehicle, to be changed while it moves. It is
//! a tool, for the mouse, drawn with `egui`; the menu and the instruments are of Bevy.
//!
//! What is changed is a copy of the file, read again after each change like the file itself, so that
//! the same mistakes are refused. The physics follows at once; what is drawn follows when the mouse
//! lets go. Nothing is written to disk, and a new session begins with the file again.

mod meaning;
mod table;

use bevy::{
    input::{InputSystems, keyboard, mouse},
    prelude::*,
};
use bevy_egui::{
    EguiContext, EguiContexts, EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass,
    PrimaryEguiContext, egui,
};
use toml::{Table, Value};

use crate::files::library::Files;
use crate::files::vehicle_look::VehicleLook;
use crate::menu::{Menu, menu_closed};
use crate::physics::Physics;
use crate::session::{Choice, NewSession, Redraw};
use crate::style;
use meaning::Meaning;
use table::{Group, Row, Step};

pub struct PanelPlugin {
    /// Begin with the panel open.
    pub open: bool,
}

impl Plugin for PanelPlugin {
    fn build(&self, app: &mut App) {
        // By itself it would only find the camera of the first session.
        app.insert_resource(EguiGlobalSettings {
            auto_create_primary_context: false,
            ..default()
        })
        .add_plugins(EguiPlugin::default())
        .insert_resource(Panel { open: self.open })
        .init_resource::<Taken>()
        .add_systems(NewSession, begin)
        .add_systems(
            PreUpdate,
            hush.in_set(InputSystems)
                .after(keyboard::keyboard_input_system)
                .after(mouse::mouse_button_input_system)
                .after(mouse::accumulate_mouse_scroll_system),
        )
        .add_systems(
            Update,
            (attach, dress)
                .chain()
                .run_if(|panel: Res<Panel>| panel.open),
        )
        .add_systems(EguiPrimaryContextPass, show);
    }
}

/// Whether the panel is on the screen, while the menu is not.
#[derive(Resource)]
pub struct Panel {
    pub open: bool,
}

/// What of the mouse and the keys the panel keeps for itself.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
struct Taken {
    mouse: bool,
    keys: bool,
}

/// The rest of the game does not hear what is meant for the panel.
fn hush(
    taken: Res<Taken>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut buttons: ResMut<ButtonInput<MouseButton>>,
    mut scroll: ResMut<mouse::AccumulatedMouseScroll>,
) {
    if taken.keys {
        keys.reset_all();
    }
    if taken.mouse {
        buttons.reset_all();
        scroll.delta = Vec2::ZERO;
    }
}

/// Lets `egui` draw over the picture of the camera of this session.
fn attach(
    cameras: Query<Entity, (With<Camera3d>, Without<PrimaryEguiContext>)>,
    mut commands: Commands,
) {
    for camera in &cameras {
        commands.entity(camera).insert(PrimaryEguiContext);
    }
}

/// Gives `egui` the letters and the look of the instruments, once for each camera.
fn dress(mut contexts: Query<&mut EguiContext, Added<PrimaryEguiContext>>) {
    for mut context in &mut contexts {
        let ctx = context.get_mut();
        ctx.set_fonts(fonts());
        ctx.all_styles_mut(paint);
    }
}

/// The numbers of the file, and those in use.
#[derive(Resource)]
struct Trial {
    file: Table,
    now: Table,
    groups: Vec<Group>,
    /// The row that was refused, by group and place in it, and why.
    wrong: Option<((usize, usize), String)>,
    /// The group, and the row in it, that was pointed at last.
    about: Option<(usize, Option<usize>)>,
    /// How to draw the vehicle once the mouse lets go.
    look: Option<VehicleLook>,
}

impl Trial {
    fn new(files: &Files) -> Self {
        // The session has already read it.
        let file: Table = toml::from_str(files.text()).unwrap_or_default();
        Self {
            groups: table::groups(&file),
            now: file.clone(),
            file,
            wrong: None,
            about: None,
            look: None,
        }
    }

    /// Gives the vehicle the numbers as they are now, of which that at `place` was changed last. If
    /// they cannot be, it stays as it is.
    fn apply(&mut self, place: (usize, usize), files: &Files, rigid: bool, physics: &mut Physics) {
        let read = toml::to_string(&self.now)
            .map_err(|e| e.to_string())
            .and_then(|text| files.config(&text))
            .and_then(|config| files.look(&config).map(|look| (config, look)));
        match read {
            Ok((mut config, look)) => {
                if rigid {
                    config.make_rigid();
                }
                physics.revise(config);
                self.look = Some(look);
                self.wrong = None;
            }
            Err(why) => {
                // Until all is well again it is the first that is to blame.
                let place = self.wrong.as_ref().map_or(place, |wrong| wrong.0);
                self.wrong = Some((place, why));
            }
        }
    }
}

/// A session begins with the numbers of the file, and only the first with the panel, if asked for.
fn begin(
    mut commands: Commands,
    files: Res<Files>,
    mut panel: ResMut<Panel>,
    trial: Option<Res<Trial>>,
) {
    panel.open &= trial.is_none();
    commands.insert_resource(Trial::new(&files));
}

/// Draws the panel, and does what is done with it.
#[allow(clippy::too_many_arguments)]
fn show(
    mut contexts: EguiContexts,
    mut panel: ResMut<Panel>,
    mut trial: ResMut<Trial>,
    mut taken: ResMut<Taken>,
    mut redraw: ResMut<Redraw>,
    mut physics: ResMut<Physics>,
    (menu, files, choice, scale): (Option<Res<Menu>>, Res<Files>, Res<Choice>, Res<UiScale>),
    screen: Single<&Window>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if panel.open && menu_closed(menu) {
        ctx.set_zoom_factor(scale.0);
        // At first `egui` does not know the size of the window yet.
        let right = screen.width() / scale.0;
        let changed = window(ctx, right, &choice.vehicle, &mut panel.open, &mut trial);
        if let Some(place) = changed {
            trial.apply(place, &files, choice.rigid, &mut physics);
        }
        taken.set_if_neq(Taken {
            mouse: ctx.egui_wants_pointer_input(),
            keys: ctx.egui_wants_keyboard_input(),
        });
    } else {
        taken.set_if_neq(Taken::default());
    }
    if trial.look.is_some() && !ctx.egui_is_using_pointer() {
        redraw.0 = trial.look.take();
    }
    Ok(())
}

fn colour(colour: Color) -> egui::Color32 {
    let [r, g, b, a] = colour.to_srgba().to_u8_array();
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Room for the names of the numbers.
const NAMES: f32 = 178.0;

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

/// The window with all the groups, at the edge `right` of the screen to begin with. Gives the group
/// and the row that were changed.
fn window(
    ctx: &egui::Context,
    right: f32,
    vehicle: &str,
    open: &mut bool,
    trial: &mut Trial,
) -> Option<(usize, usize)> {
    let mut changed = None;
    let ground = egui::Frame::new()
        .fill(colour(style::GROUND))
        .corner_radius(style::CORNER)
        .inner_margin(egui::vec2(10.0, 8.0));
    egui::Window::new("parameters")
        .title_bar(false)
        .frame(ground)
        .pivot(egui::Align2::RIGHT_TOP)
        .default_pos([right - style::EDGE, 48.0])
        .default_size([540.0, 510.0])
        .show(ctx, |ui| {
            changed = top(ui, vehicle, open, trial);
            let room = ui.available_height() - EXPLAINED;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(room.max(80.0))
                .show(ui, |ui| changed = groups(ui, trial).or(changed));
            ui.separator();
            explain(ui, trial);
        });
    changed
}

/// The head, with the sign to close the panel; then the button to put all back, and how to use it.
fn top(
    ui: &mut egui::Ui,
    vehicle: &str,
    open: &mut bool,
    trial: &mut Trial,
) -> Option<(usize, usize)> {
    let mut changed = None;
    let head = ui.horizontal(|ui| {
        let title = egui::RichText::new(format!("parameters: {vehicle}"));
        ui.add(egui::Label::new(title.color(colour(style::HEAD))).selectable(false));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            *open &= !ui.button("x").on_hover_text("close").clicked();
        });
    });
    // A line below it, as below the heads of the help.
    let below = head.response.rect.bottom() + 2.0;
    let line = egui::Stroke::new(1.0, colour(style::HEAD.with_alpha(0.5)));
    ui.painter().hline(ui.max_rect().x_range(), below, line);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let differs = trial.now != trial.file;
        if ui
            .add_enabled(differs, egui::Button::new("Put all back"))
            .clicked()
        {
            trial.now.clone_from(&trial.file);
            trial.wrong = None;
            changed = Some((0, 0));
        }
        let note = "Drag a number, or click to type it. Nothing is saved.";
        ui.label(egui::RichText::new(note).small().color(colour(style::DIM)));
    });
    changed
}

/// The name of a group or a row, with its place if it is one of several.
fn called(path: &[Step], name: &str) -> String {
    match (meaning::of(path), path.last()) {
        (Some(about), Some(Step::At(at))) => format!("{} {}", about.name, at + 1),
        (Some(about), _) => about.name.clone(),
        // Not explained: as in the file.
        (None, _) => name.to_owned(),
    }
}

fn groups(ui: &mut egui::Ui, trial: &mut Trial) -> Option<(usize, usize)> {
    let Trial {
        file,
        now,
        groups,
        wrong,
        about,
        ..
    } = trial;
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
        let mut title = called(&group.path, &group.name);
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
                let (rect, touched) = line(ui, row, now, file);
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
                    ui.label(why.color(egui::Color32::from_rgb(255, 128, 102)));
                }
            }
        });
        if pointed(ui, header.header_response.rect) {
            *about = Some((g, None));
        }
    }
    changed
}

/// Room for the explanation at the foot of the panel.
const EXPLAINED: f32 = 88.0;

/// What was pointed at last: what it does, where it is in the file, and what the file says.
fn explain(ui: &mut egui::Ui, trial: &Trial) {
    ui.set_min_height(EXPLAINED - 16.0);
    let dim = |text: String| egui::RichText::new(text).small().color(colour(style::DIM));
    let Some((group, row)) = trial
        .about
        .and_then(|(g, r)| Some((trial.groups.get(g)?, r)))
    else {
        ui.label(dim("Point at a name to read what it is.".into()));
        return;
    };
    let row = row.and_then(|r| group.rows.get(r));
    let path = row.map_or(&group.path, |row| &row.path);
    if let Some(about) = meaning::of(path) {
        ui.label(&about.text);
    }
    let mut place = format!("In the file: {}", meaning::keys(path).join("."));
    if let Some(value) = row.and_then(|row| table::value(&trial.file, &row.path)) {
        place += &format!(" = {value}");
    }
    ui.label(dim(place));
}

/// The colour of a name, `usual` unless its value differs from that of the file.
fn tint(differs: bool, usual: Color) -> egui::Color32 {
    colour(if differs { style::HEAD } else { usual })
}

/// One row: name, value, and a button to put it back if it is not that of the file. Gives where it
/// is, and whether it was changed.
fn line(ui: &mut egui::Ui, row: &Row, now: &mut Table, file: &Table) -> (egui::Rect, bool) {
    let (Some(value), Some(original)) = (
        table::value_mut(now, &row.path),
        table::value(file, &row.path),
    ) else {
        return (egui::Rect::NOTHING, false);
    };
    let mut changed = false;
    let all = ui.horizontal(|ui| {
        let differs = value != original;
        let name =
            egui::RichText::new(called(&row.path, &row.name)).color(tint(differs, style::DIM));
        let left = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(egui::vec2(NAMES, 17.0), left, |ui| {
            ui.set_min_width(NAMES);
            ui.add(egui::Label::new(name).truncate().selectable(false));
        });
        changed = values(ui, value, size(original), meaning::of(&row.path));
        if differs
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
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::files::library;
    use crate::session::{self, SessionPlugin};
    use crate::{input, physics, scene};

    fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    /// The game without a window and without `egui`, with the numbers of the car.
    fn game() -> App {
        let choice = Choice {
            vehicle: "car".into(),
            world: "proving".into(),
            seed: 42,
            at: None,
            altitude: None,
            hour: None,
            wind: None,
            waves: None,
            rigid: true,
        };
        let first = session::load(&choice, &assets()).unwrap();
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::input::InputPlugin,
            SessionPlugin::new(first, assets()),
            scene::ScenePlugin,
            physics::PhysicsPlugin,
            input::InputPlugin {
                demo: false,
                steer_time: 0.5,
            },
        ))
        .insert_resource(Panel { open: true })
        .init_resource::<Taken>()
        .add_systems(NewSession, begin)
        .add_systems(PreUpdate, hush.in_set(InputSystems));
        app.update();
        app
    }

    /// Writes a number as the panel does.
    fn give(app: &mut App, group: &str, row: &str, number: f64) {
        app.world_mut()
            .resource_scope(|world, mut trial: Mut<Trial>| {
                let g = trial.groups.iter().position(|g| g.name == group).unwrap();
                let rows = &trial.groups[g].rows;
                let r = rows.iter().position(|r| r.name == row).unwrap();
                let path = rows[r].path.clone();
                *table::value_mut(&mut trial.now, &path).unwrap() = Value::Float(number);
                let files = world.resource::<Files>().clone();
                let mut physics = world.resource_mut::<Physics>();
                trial.apply((g, r), &files, true, &mut physics);
            });
    }

    #[test]
    fn the_numbers_written_back_give_the_same_vehicle() {
        for name in library::vehicles(&assets()) {
            let (config, _, files) = library::vehicle(&name, &assets()).unwrap();
            let trial = Trial::new(&files);
            assert!(trial.groups.len() > 5, "{name}");
            let text = toml::to_string(&trial.now).unwrap();
            let again = files.config(&text).unwrap();
            assert_eq!(format!("{config:?}"), format!("{again:?}"), "{name}");
        }
    }

    #[test]
    fn what_cannot_be_is_refused_and_the_vehicle_stays_as_it_was() {
        let mut app = game();
        let mass = |app: &App| app.world().resource::<Physics>().config.mass();
        give(&mut app, "body", "mass", 1500.0);
        assert_eq!(mass(&app), 1500.0);
        give(&mut app, "body", "mass", -5.0);
        assert_eq!(mass(&app), 1500.0);
        let wrong = |app: &App| app.world().resource::<Trial>().wrong.clone();
        let ((group, row), why) = wrong(&app).expect("refused");
        assert_eq!((group, row), (0, 0));
        assert!(why.contains("mass"), "{why}");
        // Something else is changed: the mass is still to blame.
        give(&mut app, "wheel", "radius", 0.35);
        assert_eq!(wrong(&app).expect("still refused").0, (0, 0));
        give(&mut app, "body", "mass", 900.0);
        assert!(wrong(&app).is_none());
        assert_eq!(mass(&app), 900.0);
        let physics = app.world().resource::<Physics>();
        assert!(physics.config.shell().is_none(), "still rigid");
    }

    #[test]
    fn what_is_typed_in_the_panel_does_not_drive() {
        let mut app = game();
        let mut throttle = |taken| {
            app.insert_resource(taken);
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::KeyW);
            app.update();
            let physics = app.world().resource::<Physics>();
            physics.sim.controls(physics.id).throttle
        };
        let [mouse, keys] =
            [(true, false), (false, true)].map(|(mouse, keys)| Taken { mouse, keys });
        assert_eq!(throttle(Taken::default()), 1.0);
        assert_eq!(throttle(keys), 0.0);
        assert_eq!(
            throttle(mouse),
            1.0,
            "the mouse is on the panel, the keys drive"
        );
    }

    #[test]
    fn a_new_session_begins_with_the_numbers_of_the_file_and_without_the_panel() {
        let mut app = game();
        assert!(app.world().resource::<Panel>().open);
        give(&mut app, "body", "mass", 1500.0);
        let next = app.world().resource::<Choice>().clone();
        app.world_mut().resource_mut::<session::Next>().0 =
            Some(session::load(&next, &assets()).unwrap());
        app.update();
        let world = app.world();
        assert!(!world.resource::<Panel>().open);
        assert_eq!(world.resource::<Physics>().config.mass(), 1200.0);
        let trial = world.resource::<Trial>();
        assert_eq!(trial.now, trial.file);
    }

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
