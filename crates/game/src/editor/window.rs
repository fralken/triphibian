//! What is on the window of the editor: the fields on the left, the world from above or the vehicle in the
//! rest, and the questions.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use bevy::prelude::*;
use bevy::window::WindowCloseRequested;
use bevy_egui::{EguiContexts, egui};
use triphibian_sim::{PATCHED, WorldFile};

use super::PLAY;
use super::course::{Change, Course, Thing, another};
use super::desk::{Blank, Desk, Made, Side};
use super::map::Map;
use super::pair::{Kind, Refusal};
use super::proportions;
use super::vehicle::{NewPart, Offer};
use crate::fields::table::{PAINTS, Step};
use crate::fields::{self, paint::colour, taken::Taken};
use crate::files::library;
use crate::style;
use crate::view::Source;

/// Room for the fields.
const FIELDS: f32 = 460.0;

/// What is asked for, and would lose the changes that are not saved.
#[derive(Clone, Debug, PartialEq)]
enum Wish {
    Open(Kind, String),
    New,
    Leave,
}

/// A question over the window, which has to be answered first.
#[derive(Debug, PartialEq)]
enum Question {
    /// There are changes that are not saved: what about them?
    Unsaved(Wish),
    /// The name to save under, and why the last one was refused. The wish waits for it.
    SaveAs {
        name: String,
        refused: Option<Refusal>,
        then: Option<Wish>,
    },
    /// The files have been changed by somebody else.
    Changed(Option<Wish>),
    /// The name of something new, and why the last one was refused.
    New {
        name: String,
        what: What,
        like: Like,
        refused: Option<Refusal>,
    },
    /// The name of a new paint, that which it begins as, and why the last one was refused.
    Paint {
        name: String,
        like: Option<String>,
        refused: Option<String>,
    },
}

/// What can be made anew.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    World(Blank),
    Vehicle,
}

/// The vehicle that a new one is made from, and the half sizes and the mass that this gets.
#[derive(Clone, Debug, Default, PartialEq)]
struct Like {
    from: String,
    file: toml::Table,
    half: [f64; 3],
    mass: f64,
}

impl Like {
    fn new(from: &str, assets: &Path) -> Option<Self> {
        let files = library::vehicle_files(from, assets).ok()?;
        let file: toml::Table = toml::from_str(files.text()).ok()?;
        let (half, mass) = proportions::measures(&file)?;
        Some(Self {
            from: from.to_owned(),
            file,
            half,
            mass,
        })
    }
}

/// A group of fields: a part, a paint, an axle...
type Picked = (Side, Vec<Step>);

/// All that the window shows.
#[derive(Resource)]
pub struct Bench {
    assets: PathBuf,
    desk: Desk,
    side: Side,
    map: Map,
    course: Course,
    question: Option<Question>,
    /// What was done last, or could not be.
    said: String,
    /// Why something was not done.
    refused: Option<String>,
    worlds: Vec<String>,
    /// Those without water.
    dry: Vec<String>,
    /// With whether they need water.
    vehicles: Vec<(String, bool)>,
    /// What to try the world with, and where to try the vehicle.
    vehicle: String,
    world: String,
    /// The group of the fields of a vehicle that was chosen last.
    picked: Option<Picked>,
    /// What the vehicle could have, as of when that was last asked.
    offers: Vec<Offer>,
    /// Where the vehicle is seen, if there is one.
    stage: Option<egui::Rect>,
    /// A number is being dragged.
    dragging: bool,
    games: Vec<Child>,
    leaving: bool,
}

impl Bench {
    pub fn new(kind: Kind, name: &str, seed: u64, assets: PathBuf) -> Result<Self, String> {
        let mut bench = Self {
            desk: Desk::open(kind, name, seed, &assets)?,
            side: Side::Physics,
            map: Map::default(),
            course: Course::default(),
            question: None,
            said: String::new(),
            refused: None,
            worlds: Vec::new(),
            dry: Vec::new(),
            vehicles: Vec::new(),
            vehicle: "car".into(),
            world: "proving".into(),
            picked: None,
            offers: Vec::new(),
            stage: None,
            dragging: false,
            games: Vec::new(),
            leaving: false,
            assets,
        };
        bench.list();
        bench.suit();
        Ok(bench)
    }

    /// Looks up what there is in the assets.
    fn list(&mut self) {
        let assets = &self.assets;
        self.worlds = library::worlds(assets);
        let dry = |name: &&String| {
            let world = library::world_files(name, assets).and_then(|files| files.world());
            matches!(world, Ok((WorldFile::Flat(flat), _)) if flat.water.is_none())
        };
        self.dry = self.worlds.iter().filter(dry).cloned().collect();
        let afloat = |name: String| {
            let files = library::vehicle_files(&name, assets).ok()?;
            Some((name, files.vehicle().ok()?.0.afloat()))
        };
        let vehicles = library::vehicles(assets).into_iter();
        self.vehicles = vehicles.filter_map(afloat).collect();
    }

    /// Nothing floats in a world without water: what does not suit what is open gives way to what does.
    fn suit(&mut self) {
        let floats = |(name, afloat): &(String, bool)| *afloat && *name == self.vehicle;
        if self.desk.made().is_dry() && self.vehicles.iter().any(floats) {
            self.vehicle = "car".into();
        }
        // A car only drifts there.
        if self.desk.made().depth().is_some() && self.vehicle == "car" {
            self.vehicle = "boat".into();
        }
        if self.afloat() && self.dry.contains(&self.world) {
            self.world = "endless".into();
        }
    }

    /// Whether a vehicle is open that needs water.
    fn afloat(&self) -> bool {
        matches!(self.desk.made(), Made::Vehicle(built) if built.vehicle.afloat())
    }

    #[cfg(test)]
    pub fn desk_mut(&mut self) -> &mut Desk {
        &mut self.desk
    }

    pub fn desk(&self) -> &Desk {
        &self.desk
    }

    pub fn stage(&self) -> Option<egui::Rect> {
        self.stage
    }

    pub fn dragging(&self) -> bool {
        self.dragging
    }

    /// The part of the look that is chosen.
    pub fn part(&self) -> Option<usize> {
        match self.picked.as_ref()? {
            (Side::Look, path) => match &path[..] {
                [Step::Key(list), Step::At(at)] if list == "parts" => Some(*at),
                _ => None,
            },
            _ => None,
        }
    }

    /// What is open, with a star if it is not saved.
    fn title(&self) -> String {
        let kind = match self.desk.pair.kind {
            Kind::Vehicle => "Vehicle",
            Kind::World => "World",
        };
        let star = if self.desk.pair.differs() { " *" } else { "" };
        format!("{kind}: {}{star}", self.desk.name)
    }

    /// Chooses the table that something drawn comes from and shows its fields.
    pub fn choose_drawn(&mut self, source: Source) {
        let (side, path) = place(source);
        self.pick(side, path);
    }

    /// Whether this is chosen, or a table inside it.
    pub fn is_chosen(&self, source: Source) -> bool {
        let (side, path) = place(source);
        let picked = self.picked.as_ref();
        picked.is_some_and(|(of, picked)| *of == side && picked.starts_with(&path))
    }

    /// Chooses a part of the look and shows its fields.
    pub fn choose_part(&mut self, at: usize) {
        self.pick(Side::Look, vec![Step::Key("parts".into()), Step::At(at)]);
    }

    fn pick(&mut self, side: Side, path: Vec<Step>) {
        self.side = side;
        self.desk.fields(side).reveal = Some(path.clone());
        self.picked = Some((side, path));
    }

    /// Notes why something was not done. Gives what came of it otherwise.
    fn told<T>(&mut self, done: Result<T, String>) -> Option<T> {
        match done {
            Ok(done) => {
                self.refused = None;
                Some(done)
            }
            Err(why) => {
                self.refused = Some(format!("Not done: {}", why.trim_end()));
                None
            }
        }
    }

    /// Does what is asked for, after a question if there is something to lose.
    fn ask(&mut self, wish: Wish) {
        if self.desk.pair.differs() {
            self.question = Some(Question::Unsaved(wish));
        } else {
            self.grant(wish);
        }
    }

    fn grant(&mut self, wish: Wish) {
        self.question = None;
        match wish {
            Wish::Open(kind, name) => {
                match Desk::open(kind, &name, self.desk.seed(), &self.assets) {
                    Ok(desk) => self.put(desk),
                    Err(why) => self.refused = Some(why),
                }
            }
            Wish::New => {
                let what = match self.desk.made() {
                    Made::Land(_) => What::World(Blank::Land),
                    made @ Made::Flat(_) if made.is_dry() => What::World(Blank::Flat),
                    Made::Flat(_) => What::World(Blank::Water),
                    Made::Vehicle(_) => What::Vehicle,
                };
                let open = (what == What::Vehicle).then_some(self.desk.name.as_str());
                let like = open
                    .and_then(|open| Like::new(open, &self.assets))
                    .or_else(|| Like::new("car", &self.assets));
                self.question = Some(Question::New {
                    name: String::new(),
                    what,
                    like: like.unwrap_or_default(),
                    refused: None,
                });
            }
            Wish::Leave => self.leaving = true,
        }
    }

    fn put(&mut self, desk: Desk) {
        self.desk = desk;
        self.map.home();
        self.course.home();
        self.side = Side::Physics;
        self.picked = None;
        self.suit();
        self.said.clear();
        self.refused = None;
    }

    /// Saves where the files came from, or asks for a name if they came from nowhere; then does what waits for
    /// it. With `over`, whatever is there now.
    fn save(&mut self, over: bool, then: Option<Wish>) {
        self.question = None;
        match self.desk.save(over) {
            Ok(()) => self.saved(then),
            Err(Refusal::Nameless) => self.save_as(then),
            Err(Refusal::Changed) => self.question = Some(Question::Changed(then)),
            Err(why) => self.refused = Some(format!("Not saved: {why}")),
        }
    }

    /// Asks for the name to save under.
    fn save_as(&mut self, then: Option<Wish>) {
        self.question = Some(Question::SaveAs {
            name: self.desk.name.clone(),
            refused: None,
            then,
        });
    }

    fn saved(&mut self, then: Option<Wish>) {
        self.question = None;
        self.list();
        self.refused = None;
        self.said = format!("saved as {}", self.desk.name);
        if let Some(wish) = then {
            self.grant(wish);
        }
    }

    /// Starts the game on what is open as it is now, without saving it, at the place chosen on the map if
    /// there is one.
    fn try_it(&mut self) {
        self.games();
        self.said = match self.start_game() {
            Ok(game) => {
                self.games.push(game);
                "the game is starting".into()
            }
            Err(why) => format!("not started: {why}"),
        };
    }

    /// Forgets the games that have ended.
    fn games(&mut self) {
        self.games
            .retain_mut(|game| matches!(game.try_wait(), Ok(None)));
    }

    fn start_game(&self) -> Result<Child, String> {
        self.desk.pair.check()?;
        let folder = aside();
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let path = folder.join(format!("{}.toml", self.desk.name));
        self.desk.pair.files().at(path.clone()).write()?;
        let program = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut game = Command::new(program);
        game.arg(PLAY).args(self.options(&path));
        game.spawn().map_err(|e| e.to_string())
    }

    /// The options of the game for the world or the vehicle at a path.
    fn options(&self, path: &Path) -> Vec<String> {
        let path = path.display().to_string();
        let (world, vehicle) = match self.desk.pair.kind {
            Kind::World => (&path, &self.vehicle),
            Kind::Vehicle => (&self.world, &path),
        };
        let mut options = vec![
            format!("--world={world}"),
            format!("--seed={}", self.desk.seed()),
            format!("--vehicle={vehicle}"),
            format!("--assets={}", self.assets.display()),
        ];
        let land = matches!(self.desk.made(), Made::Land(_));
        if let Some(at) = self.map.chosen.filter(|_| land) {
            options.push(format!("--at={:.0},{:.0}", at.x, at.y));
        }
        options
    }
}

/// Where the files are put to be tried.
fn aside() -> PathBuf {
    std::env::temp_dir().join(format!("triphibian-editor-{}", std::process::id()))
}

/// The window is to be closed: not without a question if there is something to lose.
pub fn close(
    mut asked: MessageReader<WindowCloseRequested>,
    mut bench: ResMut<Bench>,
    mut exit: MessageWriter<AppExit>,
) {
    if asked.read().count() > 0 {
        bench.ask(Wish::Leave);
    }
    if bench.leaving {
        bench.games();
        // One that is still running may read its world again. There is no folder if nothing was tried.
        if bench.games.is_empty() {
            let _ = std::fs::remove_dir_all(aside());
        }
        exit.write(AppExit::Success);
    }
}

pub fn show(
    mut contexts: EguiContexts,
    mut bench: ResMut<Bench>,
    mut taken: ResMut<Taken>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    let mut all = egui::Ui::new(
        ctx.clone(),
        "all".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.content_rect()),
    );
    draw(&mut all, &mut bench);
    // Over the vehicle the mouse is for the camera, and a drag that began there goes on beyond it.
    let (at, held) = ctx.input(|input| {
        let pointer = &input.pointer;
        (pointer.latest_pos(), pointer.any_down())
    });
    let over = at.is_some_and(|at| {
        let above = ctx.layer_id_at(at);
        bench.stage.is_some_and(|stage| stage.contains(at))
            && above.is_none_or(|layer| layer.order == egui::Order::Background)
    });
    let free = !ctx.egui_is_using_pointer()
        && bench.question.is_none()
        && if held { !taken.mouse } else { over };
    taken.set_if_neq(Taken {
        mouse: !free,
        keys: bench.question.is_some() || ctx.egui_wants_keyboard_input(),
    });
    Ok(())
}

fn draw(all: &mut egui::Ui, bench: &mut Bench) {
    let ctx = all.ctx().clone();
    if bench.question.is_none() {
        keys(&ctx, bench);
    }
    let ground = colour(style::GROUND.with_alpha(1.0));
    let frame = egui::Frame::new().fill(ground);
    egui::Panel::left("fields")
        .frame(frame.inner_margin(egui::vec2(12.0, 10.0)))
        .exact_size(FIELDS)
        .show(all, |ui| bench.dragging = left(ui, bench));
    let changing = bench.dragging;
    egui::Panel::top("try")
        .frame(frame.inner_margin(egui::vec2(12.0, 8.0)))
        .show(all, |ui| {
            bar(ui, bench);
            match bench.desk.pair.kind {
                Kind::Vehicle => workshop(ui, bench),
                Kind::World if bench.desk.made().is_flat() => tools(ui, bench),
                Kind::World => {}
            }
        });
    // The vehicle is not drawn with these means: it is seen where nothing covers it.
    bench.stage = (bench.desk.pair.kind == Kind::Vehicle).then(|| all.available_rect_before_wrap());
    if bench.stage.is_some() {
        delete(&ctx, bench);
        question(&ctx, bench);
        return;
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(egui::Color32::BLACK))
        .show(all, |ui| match bench.desk.made() {
            Made::Land(land) => bench.map.show(ui, land, changing),
            Made::Flat(flat) => {
                let flat = flat.clone();
                course(ui, bench, &flat);
            }
            Made::Vehicle(_) => {}
        });
    question(&ctx, bench);
}

/// Undo, redo and save with the usual keys.
fn keys(ctx: &egui::Context, bench: &mut Bench) {
    use egui::{Key, KeyboardShortcut, Modifiers};
    let ctrl = Modifiers::COMMAND;
    let pressed = |modifiers, key| {
        ctx.input_mut(|input| input.consume_shortcut(&KeyboardShortcut::new(modifiers, key)))
    };
    if pressed(ctrl, Key::S) {
        bench.save(false, None);
    }
    // While a number is typed they are about its letters.
    if ctx.egui_wants_keyboard_input() {
        return;
    }
    // With Shift first: without it the other would do too.
    if pressed(ctrl | Modifiers::SHIFT, Key::Z) || pressed(ctrl, Key::Y) {
        bench.desk.redo();
    } else if pressed(ctrl, Key::Z) {
        bench.desk.undo();
    }
}

fn dim(text: &str) -> egui::RichText {
    egui::RichText::new(text).color(colour(style::DIM))
}

/// What is open, what can be done with it, and its fields. Says whether a number is being dragged.
fn left(ui: &mut egui::Ui, bench: &mut Bench) -> bool {
    ui.horizontal(|ui| {
        let mut wish = None;
        let open = egui::RichText::new(bench.title()).color(colour(style::HEAD));
        egui::containers::menu::MenuButton::from_button(
            egui::Button::new(open)
                .right_text("⏷")
                .min_size(egui::vec2(160.0, 0.0)),
        )
        .ui(ui, |ui| {
            let vehicles = bench.vehicles.iter().map(|vehicle| &vehicle.0);
            let worlds = bench.worlds.iter();
            let mut list = |kind, head: &str, names: Vec<&String>| {
                ui.menu_button(head, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(480.0)
                        .show(ui, |ui| {
                            for name in names {
                                let open = kind == bench.desk.pair.kind && *name == bench.desk.name;
                                if ui.selectable_label(open, name).clicked() {
                                    wish = Some(Wish::Open(kind, name.clone()));
                                    ui.close();
                                }
                            }
                        });
                });
            };
            list(Kind::Vehicle, "Vehicle", vehicles.collect());
            list(Kind::World, "World", worlds.collect());
        });
        if ui.button("New").clicked() {
            wish = Some(Wish::New);
        }
        if let Some(wish) = wish {
            bench.ask(wish);
        }
        let differs = bench.desk.pair.differs();
        if ui.add_enabled(differs, egui::Button::new("Save")).clicked() {
            bench.save(false, None);
        }
        if ui.button("Save as").clicked() {
            bench.save_as(None);
        }
        ui.separator();
        let pair = &bench.desk.pair;
        let (undo, redo) = (pair.can_undo(), pair.can_redo());
        if ui.add_enabled(undo, egui::Button::new("Undo")).clicked() {
            bench.desk.undo();
        }
        if ui.add_enabled(redo, egui::Button::new("Redo")).clicked() {
            bench.desk.redo();
        }
    });
    ui.horizontal(|ui| {
        let first = match bench.desk.pair.kind {
            Kind::World => "World",
            Kind::Vehicle => "Physics",
        };
        ui.selectable_value(&mut bench.side, Side::Physics, first);
        ui.selectable_value(&mut bench.side, Side::Look, "Look");
        ui.label(dim(&bench.said).small());
    });
    if let Some(why) = bench.desk.wrong.as_ref().or(bench.refused.as_ref()) {
        ui.label(egui::RichText::new(why.trim_end()).color(fields::WRONG));
    }
    ui.separator();
    let side = bench.side;
    let shown = bench.desk.fields(side);
    let room = ui.available_height() - fields::EXPLAINED;
    let list = egui::ScrollArea::vertical()
        .id_salt(side as usize)
        .auto_shrink([false, false])
        .max_height(room.max(80.0));
    let changed = list.show(ui, |ui| fields::groups(ui, shown)).inner;
    let clicked = shown.clicked.take();
    ui.separator();
    fields::explain(ui, shown);
    let touched = changed.and_then(|(group, _)| Some(shown.groups.get(group)?.path.clone()));
    if bench.desk.pair.kind == Kind::Vehicle {
        if let Some(path) = clicked.or(touched) {
            bench.picked = Some((side, path));
        }
    } else if let Some(thing) = clicked.and_then(|path| Thing::at(&path)) {
        bench.course.chosen = Some(thing);
    }
    let going = ui.ctx().egui_is_using_pointer();
    if let Some(place) = changed {
        bench.refused = None;
        bench.desk.change(side, place, going);
    } else if !going {
        bench.desk.pair.finish();
    }
    going
}

/// The seed, and how to try what is open.
fn bar(ui: &mut egui::Ui, bench: &mut Bench) {
    let flat = bench.desk.made().is_flat();
    let vehicle = bench.desk.pair.kind == Kind::Vehicle;
    let land = !flat && !vehicle;
    ui.horizontal(|ui| {
        if land {
            seed(ui, bench);
        }
        let chosen = land && bench.map.chosen.is_some();
        let place = if chosen {
            "Try it here"
        } else {
            "Try it in the game"
        };
        let good = bench.desk.pair.check().is_ok();
        let button = ui.add_enabled(good, egui::Button::new(place));
        if button
            .on_hover_text("Starts the game with this as it is now, without saving it.")
            .clicked()
        {
            bench.try_it();
        }
        // Nothing floats in a world without water.
        if vehicle {
            let afloat = bench.afloat();
            ui.label(dim("in"));
            egui::ComboBox::from_id_salt("world")
                .selected_text(bench.world.as_str())
                .show_ui(ui, |ui| {
                    let dry = |name: &&String| !(afloat && bench.dry.contains(name));
                    for name in bench.worlds.iter().filter(dry) {
                        ui.selectable_value(&mut bench.world, name.clone(), name);
                    }
                });
        } else {
            ui.label(dim("with"));
            egui::ComboBox::from_id_salt("vehicle")
                .selected_text(bench.vehicle.as_str())
                .show_ui(ui, |ui| {
                    let there = |(_, afloat): &&(String, bool)| !(flat && *afloat);
                    for (name, _) in bench.vehicles.iter().filter(there) {
                        ui.selectable_value(&mut bench.vehicle, name.clone(), name);
                    }
                });
        }
        if chosen && ui.button("From the start").clicked() {
            bench.map.chosen = None;
        }
        ui.separator();
        ui.label(dim(if flat {
            "Click to choose, drag to move, with Shift to turn. The wheel comes closer."
        } else if vehicle {
            "Click a part to choose it, drag to look round. The wheel comes closer, C goes back."
        } else {
            "Drag the map to move it, turn the wheel to come closer, click to choose a place."
        }).small());
    });
}

fn seed(ui: &mut egui::Ui, bench: &mut Bench) {
    ui.label(dim("seed"));
    let mut seed = bench.desk.seed();
    let field = egui::DragValue::new(&mut seed).speed(0.1);
    ui.add(field).on_hover_text(
        "Another seed is another world with the same numbers. It is not in the file: the game takes it with --seed.",
    );
    bench.desk.set_seed(seed);
    ui.separator();
}

/// A flat world from above, and what the mouse does there.
fn course(ui: &mut egui::Ui, bench: &mut Bench, flat: &std::sync::Arc<super::desk::Flat>) {
    let before = bench.course.chosen;
    let changes = bench.course.show(ui, flat);
    if !changes.is_empty() {
        bench.desk.put(&changes, true);
    }
    if bench.course.chosen != before
        && let Some(thing) = bench.course.chosen
    {
        bench.show_fields(thing);
    }
    delete(ui.ctx(), bench);
}

/// Removes what is chosen with the key for it, but not while a word is typed.
fn delete(ctx: &egui::Context, bench: &mut Bench) {
    if bench.question.is_none()
        && !ctx.egui_wants_keyboard_input()
        && ctx.input(|input| input.key_pressed(egui::Key::Delete))
    {
        bench.remove();
    }
}

/// What can be added to a vehicle, and done with what is chosen.
fn workshop(ui: &mut egui::Ui, bench: &mut Bench) {
    let Made::Vehicle(built) = bench.desk.made().clone() else {
        return;
    };
    ui.horizontal(|ui| {
        ui.menu_button("New part", |ui| {
            for new in NewPart::of(&built.vehicle) {
                if ui.button(new.name()).clicked() {
                    bench.add_part(new);
                }
            }
        });
        if ui.button("New paint").clicked() {
            bench.ask_paint();
        }
        let menu = ui.menu_button("Add from another", |ui| {
            if bench.offers.is_empty() {
                ui.label(dim("There is nothing that this one lacks."));
            }
            for offer in bench.offers.clone() {
                let words = format!("{}, as on the {}", offer.name, offer.from);
                if ui.button(words).clicked() {
                    let done = bench.desk.accept(&offer);
                    bench.told(done);
                    bench.suit();
                }
            }
        });
        if menu
            .response
            .on_hover_text("Floats, wheels, an air brake: what other vehicles of this kind have.")
            .clicked()
        {
            bench.offers = bench.desk.offers();
        }
        ui.separator();
        let path = bench.picked.as_ref().map(|picked| &picked.1[..]);
        let copied = matches!(path, Some([_, _]));
        let removed = path.is_some_and(|path| !path.is_empty());
        if ui.add_enabled(copied, egui::Button::new("Copy")).clicked() {
            bench.copy();
        }
        if ui
            .add_enabled(removed, egui::Button::new("Remove"))
            .clicked()
        {
            bench.remove();
        }
        if let Some(name) = bench.picked_name() {
            ui.label(dim(&name).small());
        }
    });
}

/// What can be added to a flat world, and done with what is chosen.
fn tools(ui: &mut egui::Ui, bench: &mut Bench) {
    ui.horizontal(|ui| {
        ui.label(dim("new"));
        let dry = bench.desk.made().is_dry();
        for new in New::ALL.into_iter().filter(|new| new.suits(dry)) {
            if ui.button(new.name()).on_hover_text(new.about()).clicked() {
                bench.add(new);
            }
        }
        ui.separator();
        let chosen = bench.course.chosen;
        let list = chosen.and_then(Thing::place);
        if ui
            .add_enabled(list.is_some(), egui::Button::new("Copy"))
            .clicked()
        {
            bench.copy();
        }
        let point = matches!(chosen, Some(Thing::Bend(..)));
        if ui
            .add_enabled(list.is_some() || point, egui::Button::new("Remove"))
            .clicked()
        {
            bench.remove();
        }
        if let Some(Thing::Road(road)) = chosen.map(Thing::whole) {
            let point = match chosen {
                Some(Thing::Bend(_, at)) => Some(at),
                _ => None,
            };
            let button = ui.add_enabled(point.is_some(), egui::Button::new("Add a bend"));
            let button = button
                .on_hover_text("Adds a point after the chosen one. Drag it to bend the road.")
                .on_disabled_hover_text("Click one of the points of the road first.");
            if let Some(at) = point.filter(|_| button.clicked()) {
                bench.add_bend(road, at);
            }
        }
        // Of two that overlap the first in the file is seen.
        if let Some(thing @ (Thing::Patch(at) | Thing::Road(at))) = chosen
            && let Some((list, _)) = thing.place()
        {
            let last = bench.desk.count(Side::Physics, list);
            let last = last.saturating_sub(1);
            for (word, may, to) in [
                ("To the top", at > 0, 0),
                ("To the bottom", at < last, last),
            ] {
                if ui.add_enabled(may, egui::Button::new(word)).clicked() {
                    let done = bench.desk.shift(Side::Physics, list, at, to);
                    if bench.told(done).is_some() {
                        bench.choose(match thing {
                            Thing::Road(_) => Thing::Road(to),
                            _ => Thing::Patch(to),
                        });
                    }
                }
            }
        }
    });
}

/// What can be added to a flat world.
#[derive(Clone, Copy, Debug)]
enum New {
    Box,
    Ramp,
    Barrel,
    Cone,
    Ball,
    Buoy,
    Road,
    Patch,
}

impl New {
    const ALL: [Self; 8] = [
        Self::Box,
        Self::Ramp,
        Self::Barrel,
        Self::Cone,
        Self::Ball,
        Self::Buoy,
        Self::Road,
        Self::Patch,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Ramp => "Ramp",
            Self::Barrel => "Barrel",
            Self::Cone => "Cone",
            Self::Ball => "Ball",
            Self::Buoy => "Buoy",
            Self::Road => "Road",
            Self::Patch => "Patch",
        }
    }

    /// Whether it can be added to a world, `dry` if there is no water in it.
    fn suits(self, dry: bool) -> bool {
        match self {
            Self::Buoy => !dry,
            Self::Road => dry,
            _ => true,
        }
    }

    fn about(self) -> &'static str {
        match self {
            Self::Box => "Fixed. Give it a mass, and it moves when it is hit.",
            Self::Ramp => "Fixed. It rises the way it heads.",
            Self::Barrel => "It moves when it is hit. With a mass of 0 it is fixed.",
            Self::Cone => "It moves when it is hit. With a mass of 0 it is fixed.",
            Self::Ball => "It rolls when it is hit. With a mass of 0 it is fixed.",
            Self::Buoy => "It floats on a chain to the bed, and comes back when it is hit.",
            Self::Road => "Straights and bends. Drag its points, and add others.",
            Self::Patch => "Ground of another material.",
        }
    }

    /// The list it goes in, and what the file says of it: `depth` metres over the ground if there is water.
    fn text(self, x: f64, z: f64, depth: Option<f64>) -> (&'static str, String) {
        // Its foot, over the level of the water if there is any.
        let foot = match (self, depth) {
            (Self::Box, Some(depth)) => -depth,
            (Self::Ramp, Some(_)) => -0.6,
            _ => 0.0,
        };
        let obstacle = |name: &str, kind: &str, surface: &str, shape: &str| {
            let at = format!("[{x:?}, {foot:?}, {z:?}]");
            let text = format!(
                "name = \"{name}\"\nkind = \"{kind}\"\n{shape}\nat = {at}\nsurface = \"{surface}\"\n"
            );
            ("obstacles", text)
        };
        match (self, depth) {
            // It stands on the bed, and is a metre high over the water.
            (Self::Box, Some(depth)) => {
                let shape = format!("size = [2.0, {:?}, 2.0]", depth + 1.0);
                obstacle("box", "box", "wood", &shape)
            }
            // The one that boats jump from: gentle, and slippery as they have no wheels.
            (Self::Ramp, Some(_)) => {
                let shape = "length = 12.0\nwidth = 7.0\nangle = 10.0\nfriction = 0.05";
                obstacle("ramp", "ramp", "wood", shape)
            }
            (Self::Box, None) => obstacle("box", "box", "metal", "size = [1.0, 1.0, 1.0]"),
            (Self::Ramp, None) => {
                let shape = "length = 10.0\nwidth = 5.0\nangle = 12.0";
                obstacle("ramp", "ramp", "metal", shape)
            }
            // The size of an oil drum, empty.
            (Self::Barrel, _) => {
                let shape = "radius = 0.29\nheight = 0.88\nmass = 20.0";
                obstacle("barrel", "cylinder", "metal", shape)
            }
            (Self::Cone, _) => {
                let shape = "radius = 0.2\nheight = 0.7\nmass = 3.0";
                obstacle("cone", "cone", "rubber", shape)
            }
            (Self::Ball, _) => obstacle("ball", "ball", "rubber", "radius = 0.5\nmass = 3.0"),
            (Self::Buoy, _) => {
                let shape = "radius = 0.5\nheight = 1.4\nmass = 80.0\nmoored = 0.4";
                obstacle("buoy", "cone", "rubber", shape)
            }
            (Self::Road, _) => {
                // Two bends, wherever there can be points.
                let [x, z] = [x, z].map(|at| at.clamp(-2400.0, 2400.0));
                let points = [(-60.0, 30.0), (0.0, 30.0), (0.0, -30.0), (60.0, -30.0)];
                let points = points.map(|(east, south)| {
                    let radius = if east == 0.0 { 25.0 } else { 0.0 };
                    format!("    [{:?}, {:?}, {radius:?}],\n", x + east, z + south)
                });
                let points = points.concat();
                let text = format!("surface = \"asphalt\"\nwidth = 8.0\npoints = [\n{points}]\n");
                ("roads", text)
            }
            (Self::Patch, _) => {
                // Twenty metres wide, where there can be patches.
                let edges = |at: f64, range: &std::ops::RangeInclusive<f64>| {
                    let at = at.clamp(range.start() + 10.0, range.end() - 10.0);
                    format!("[{:?}, {:?}]", at - 10.0, at + 10.0)
                };
                let [x, z] = [edges(x, &PATCHED[0]), edges(z, &PATCHED[1])];
                let text = format!("surface = \"asphalt\"\nx = {x}\nz = {z}\n");
                ("patches", text)
            }
        }
    }
}

impl Bench {
    /// Chooses something of a flat world and shows its fields.
    fn choose(&mut self, thing: Thing) {
        self.course.chosen = Some(thing);
        self.show_fields(thing);
    }

    fn show_fields(&mut self, thing: Thing) {
        self.side = Side::Physics;
        self.desk.fields(Side::Physics).reveal = Some(thing.whole().path());
    }

    /// Adds a point to a road after one of its points.
    fn add_bend(&mut self, road: usize, at: usize) {
        let Made::Flat(flat) = self.desk.made() else {
            return;
        };
        let Some((point, changes)) = another(flat.world.config(), road, at) else {
            return;
        };
        let done = self.desk.add_point([road, at + 1], &point, &changes);
        if self.told(done).is_some() {
            self.choose(Thing::Bend(road, at + 1));
        }
    }

    fn add(&mut self, new: New) {
        let at = self.course.middle();
        let (list, text) = new.text(at.x, at.y, self.desk.made().depth());
        // A new road or patch lies over the others.
        let first = matches!(new, New::Road | New::Patch);
        let done = self.desk.add(Side::Physics, list, &text, first);
        let Some(at) = self.told(done) else {
            return;
        };
        self.choose(match new {
            New::Road => Thing::Road(at),
            New::Patch => Thing::Patch(at),
            New::Box | New::Ramp | New::Barrel | New::Cone | New::Buoy | New::Ball => {
                Thing::Obstacle(at)
            }
        });
    }

    /// Adds a part over the vehicle, with the paint of the one that is chosen.
    fn add_part(&mut self, new: NewPart) {
        let Made::Vehicle(built) = self.desk.made() else {
            return;
        };
        let look = &built.look;
        let like = self.part().and_then(|at| look.parts.get(at));
        let paint = like.map(|part| &part.paint);
        let Some(paint) = paint.or_else(|| look.paints.keys().next()) else {
            return;
        };
        // The numbers of the look are for the hull it was drawn for.
        let scale = look.scale.as_dvec3().to_array();
        let half = built.vehicle.half_extents();
        let text = new.text(paint, std::array::from_fn(|k| half[k] / scale[k]));
        let done = self.desk.add(Side::Look, "parts", &text, false);
        if let Some(at) = self.told(done) {
            self.choose_part(at);
        }
    }

    /// Asks for the name of a new paint, like the one that is chosen or that of the part that is.
    fn ask_paint(&mut self) {
        let like = match self.picked.as_ref().map(|picked| &picked.1[..]) {
            Some([Step::Key(table), Step::Key(name)]) if table == PAINTS => Some(name.clone()),
            _ => match self.desk.made() {
                Made::Vehicle(built) => {
                    let part = self.part().and_then(|at| built.look.parts.get(at));
                    part.map(|part| part.paint.clone())
                }
                _ => None,
            },
        };
        self.question = Some(Question::Paint {
            name: String::new(),
            like,
            refused: None,
        });
    }

    /// The group that is chosen, as the file calls it.
    fn picked_name(&self) -> Option<String> {
        match &self.picked.as_ref()?.1[..] {
            [Step::Key(list), Step::At(at)] => Some(format!("{list} {}", at + 1)),
            [Step::Key(_), Step::Key(name)] | [Step::Key(name)] => Some(name.clone()),
            _ => None,
        }
    }

    fn copy_picked(&mut self) {
        let Some((side, path)) = self.picked.clone() else {
            return;
        };
        let [Step::Key(list), Step::At(at)] = &path[..] else {
            return self.ask_paint();
        };
        // A part goes a little higher, so that both can be seen.
        let mut changes = Vec::new();
        if let (Some(part), Made::Vehicle(built)) = (self.part(), self.desk.made())
            && let Some(part) = built.look.parts.get(part)
        {
            let [x, y, z] = part
                .at
                .to_array()
                .map(|v| (f64::from(v) * 1e4).round() / 1e4);
            let up = ((y + 0.2) * 1e4).round() / 1e4;
            let place = [
                Step::Key(list.clone()),
                Step::At(at + 1),
                Step::Key("at".into()),
            ];
            changes.push((place.to_vec(), toml::Value::from(vec![x, up, z])));
        }
        let done = self.desk.copy(side, list, *at, &changes);
        if self.told(done).is_some() {
            self.pick(side, vec![Step::Key(list.clone()), Step::At(at + 1)]);
        }
    }

    fn remove_picked(&mut self) {
        let Some((side, path)) = self.picked.clone() else {
            return;
        };
        let done = match &path[..] {
            [] => return,
            [Step::Key(list), Step::At(at)] => self.desk.remove(side, list, *at),
            path => self.desk.take_out(side, path),
        };
        if self.told(done).is_some() {
            self.picked = None;
            self.suit();
        }
    }

    fn copy(&mut self) {
        if self.desk.pair.kind == Kind::Vehicle {
            return self.copy_picked();
        }
        let Some(thing) = self.course.chosen else {
            return;
        };
        let (Some((list, at)), Made::Flat(flat)) = (thing.place(), self.desk.made()) else {
            return;
        };
        let changes: Vec<Change> = thing.beside(flat);
        let done = self.desk.copy(Side::Physics, list, at, &changes);
        if self.told(done).is_some() {
            self.choose(thing.next());
        }
    }

    fn remove(&mut self) {
        if self.desk.pair.kind == Kind::Vehicle {
            return self.remove_picked();
        }
        if let Some(Thing::Bend(road, at)) = self.course.chosen {
            let done = self.desk.remove_point([road, at]);
            if self.told(done).is_some() {
                self.choose(Thing::Road(road));
            }
            return;
        }
        if let Some((list, at)) = self.course.chosen.take().and_then(Thing::place) {
            let done = self.desk.remove(Side::Physics, list, at);
            self.told(done);
        }
    }
}

/// The table that something drawn comes from.
fn place(source: Source) -> Picked {
    let (side, table, at) = match source {
        Source::Physics(table, at) => (Side::Physics, table, at),
        Source::Look(table, at) => (Side::Look, table, at),
    };
    let mut path = vec![Step::Key(table.into())];
    path.extend(at.map(Step::At));
    (side, path)
}

/// Asks what has to be known first.
fn question(ctx: &egui::Context, bench: &mut Bench) {
    let Some(mut question) = bench.question.take() else {
        return;
    };
    let ground = egui::Frame::new()
        .fill(colour(style::GROUND.with_alpha(1.0)))
        .stroke(egui::Stroke::new(1.0, colour(style::DIM.with_alpha(0.4))))
        .corner_radius(style::CORNER)
        .inner_margin(egui::vec2(16.0, 14.0));
    let mut answer = None;
    let shown = egui::Modal::new("question".into())
        .frame(ground)
        .show(ctx, |ui| {
            ui.set_width(360.0);
            answer = answers(ui, bench, &mut question);
        });
    match answer {
        Some(answer) => bench.answer(question, answer),
        // Escape, or a click outside.
        None if shown.should_close() => {}
        None => bench.question = Some(question),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Answer {
    Yes,
    /// Without saving.
    No,
    Stay,
}

fn answers(ui: &mut egui::Ui, bench: &Bench, question: &mut Question) -> Option<Answer> {
    let open = &bench.desk.name;
    let kind = match (&*question, bench.desk.pair.kind) {
        (Question::New { .. }, _) => "new one",
        (_, Kind::World) => "world",
        (_, Kind::Vehicle) => "vehicle",
    };
    let head = |ui: &mut egui::Ui, text: String| {
        ui.label(egui::RichText::new(text).color(colour(style::HEAD)));
        ui.add_space(6.0);
    };
    let mut answer = None;
    let mut entered = false;
    let (yes, no) = match question {
        Question::Unsaved(_) => {
            head(ui, format!("{open} has changes that are not saved"));
            ("Save them", Some("Throw them away"))
        }
        Question::Changed(_) => {
            head(ui, format!("Somebody else has changed {open}"));
            ui.label("Its files are not as they were when they were opened. Saving replaces them.");
            ("Replace them", None)
        }
        Question::SaveAs { name, refused, .. } | Question::New { name, refused, .. } => {
            head(ui, format!("The name of the {kind}"));
            entered = named(ui, name, refused);
            let taken = matches!(refused, Some(Refusal::Taken(_)));
            (if taken { "Replace it" } else { "Go on" }, None)
        }
        Question::Paint {
            name,
            like,
            refused,
        } => {
            head(ui, "The name of the paint".into());
            entered = named(ui, name, refused);
            if let Some(like) = like {
                ui.label(dim(&format!("It begins like {like}.")));
            }
            ("Go on", None)
        }
    };
    if let Question::New { what, like, .. } = question {
        ui.add_space(6.0);
        for (blank, text) in [
            (Blank::Land, "a generated world: land and sea without end"),
            (Blank::Flat, "a flat world: a meadow to put things on"),
            (
                Blank::Water,
                "a flat world of water, for buoys and what floats",
            ),
        ] {
            ui.radio_value(what, What::World(blank), text);
        }
        ui.radio_value(what, What::Vehicle, "a vehicle, made from one there is");
        if *what == What::Vehicle {
            measures(ui, bench, like);
        }
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        // Something new never takes the place of another.
        let new = matches!(
            question,
            Question::New {
                refused: Some(_),
                ..
            }
        );
        if ui.add_enabled(!new, egui::Button::new(yes)).clicked() || (entered && !new) {
            answer = Some(Answer::Yes);
        }
        if let Some(no) = no
            && ui.button(no).clicked()
        {
            answer = Some(Answer::No);
        }
        if ui.button("Stay here").clicked() {
            answer = Some(Answer::Stay);
        }
    });
    answer
}

/// Where a name is typed, and why the last one was refused. Says whether it was sent with Enter.
fn named<T: ToString>(ui: &mut egui::Ui, name: &mut String, refused: &mut Option<T>) -> bool {
    let field = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
    if field.changed() {
        *refused = None;
    }
    let entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    // Another field may be typed in.
    if !entered && ui.memory(|memory| memory.focused().is_none()) {
        field.request_focus();
    }
    if let Some(why) = refused {
        ui.label(egui::RichText::new(why.to_string()).color(fields::WRONG));
    }
    entered
}

/// What a new vehicle is made from, its sizes and its mass, within what was found to work.
fn measures(ui: &mut egui::Ui, bench: &Bench, like: &mut Like) {
    ui.add_space(4.0);
    let mut from = like.from.clone();
    let name = |ui: &mut egui::Ui, text: &str| {
        let left = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(egui::vec2(90.0, 17.0), left, |ui| {
            ui.set_min_width(90.0);
            ui.label(dim(text));
        });
    };
    ui.horizontal(|ui| {
        name(ui, "made from");
        egui::ComboBox::from_id_salt("from")
            .selected_text(from.as_str())
            .show_ui(ui, |ui| {
                for (name, _) in &bench.vehicles {
                    ui.selectable_value(&mut from, name.clone(), name);
                }
            });
    });
    if from != like.from
        && let Some(other) = Like::new(&from, &bench.assets)
    {
        *like = other;
    }
    ui.spacing_mut().slider_width = 180.0;
    for (axis, text) in ["width", "height", "length"].into_iter().enumerate() {
        // How tall it may be goes by how wide it is.
        let Some(limits) = proportions::sizes(&like.file, like.half[0]) else {
            return;
        };
        let (least, most) = (2.0 * limits[axis].start(), 2.0 * limits[axis].end());
        let mut whole = (2.0 * like.half[axis]).clamp(least, most);
        ui.horizontal(|ui| {
            name(ui, text);
            let slider = egui::Slider::new(&mut whole, least..=most);
            ui.add(slider.suffix(" m").max_decimals(2));
        });
        like.half[axis] = whole / 2.0;
    }
    if let Some(limits) = proportions::masses(&like.file, like.half) {
        like.mass = like.mass.clamp(*limits.start(), *limits.end());
        ui.horizontal(|ui| {
            name(ui, "mass");
            let slider = egui::Slider::new(&mut like.mass, limits);
            ui.add(slider.suffix(" kg").max_decimals(0));
        });
    }
    ui.label(
        dim("Springs, engine, brakes, wheels and wings follow. Within these limits it still drives, flies or floats well.")
            .small(),
    );
}

impl Bench {
    fn answer(&mut self, question: Question, answer: Answer) {
        match (question, answer) {
            (_, Answer::Stay) => {}
            (Question::Unsaved(wish), Answer::Yes) => self.save(false, Some(wish)),
            (Question::Unsaved(wish), Answer::No) => self.grant(wish),
            (Question::Changed(then), _) => self.save(true, then),
            (
                Question::SaveAs {
                    name,
                    refused,
                    then,
                },
                _,
            ) => {
                // Asked about it once already.
                let over = matches!(&refused, Some(Refusal::Taken(taken)) if *taken == name);
                match self.desk.save_as(&name, over) {
                    Ok(()) => self.saved(then),
                    Err(why) => {
                        self.question = Some(Question::SaveAs {
                            name,
                            refused: Some(why),
                            then,
                        });
                    }
                }
            }
            (
                Question::New {
                    name, what, like, ..
                },
                _,
            ) => {
                let (seed, assets) = (self.desk.seed(), &self.assets);
                let new = match what {
                    What::World(blank) => Desk::new(&name, blank, seed, assets),
                    What::Vehicle => {
                        let measures = (like.half, like.mass);
                        Desk::resized(&name, &like.from, measures, seed, assets)
                    }
                };
                match new {
                    Ok(desk) => self.put(desk),
                    Err(why) => {
                        self.question = Some(Question::New {
                            name,
                            what,
                            like,
                            refused: Some(why),
                        });
                    }
                }
            }
            (Question::Paint { name, like, .. }, _) => {
                match self.desk.add_paint(&name, like.as_deref()) {
                    Ok(()) => {
                        let path = [PAINTS, &name].map(|key| Step::Key(key.into()));
                        self.pick(Side::Look, path.to_vec());
                    }
                    Err(why) => {
                        self.question = Some(Question::Paint {
                            name,
                            like,
                            refused: Some(why),
                        });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::pair::tests::Folder;
    use bevy::tasks::{AsyncComputeTaskPool, TaskPool};
    use std::path::Path;

    fn bench(folder: &Folder) -> Bench {
        Bench::new(Kind::World, "alps", 42, folder.0.clone()).unwrap()
    }

    /// Makes the hills of the open world higher.
    fn raise(bench: &mut Bench) {
        let fields = bench.desk.fields(Side::Physics);
        let named = |g: &fields::table::Group| g.rows.iter().position(|r| r.path.len() == 2);
        let group = fields
            .groups
            .iter()
            .position(|g| g.name == "hills")
            .unwrap();
        let place = (group, named(&fields.groups[group]).unwrap());
        fields.now["hills"]["height"] = 33.0.into();
        bench.desk.change(Side::Physics, place, false);
        assert!(bench.desk.pair.differs());
    }

    fn name(bench: &mut Bench, new: &str) {
        match bench.question.as_mut() {
            Some(Question::SaveAs { name, refused, .. } | Question::New { name, refused, .. }) => {
                *name = new.into();
                *refused = None;
            }
            Some(Question::Paint { name, .. }) => *name = new.into(),
            other => panic!("{other:?} asks for no name"),
        }
    }

    fn reply(bench: &mut Bench, answer: Answer) {
        let question = bench.question.take().expect("a question");
        bench.answer(question, answer);
    }

    #[test]
    fn nothing_is_lost_without_a_question() {
        let folder = Folder::new("ask");
        let mut bench = bench(&folder);
        bench.ask(Wish::Leave);
        assert!(bench.leaving, "there is nothing to lose");
        bench.leaving = false;

        raise(&mut bench);
        let was = folder.read("worlds/alps.toml");
        bench.ask(Wish::Leave);
        assert!(!bench.leaving);
        reply(&mut bench, Answer::Stay);
        assert!(!bench.leaving && bench.question.is_none() && bench.desk.pair.differs());
        bench.ask(Wish::Leave);
        reply(&mut bench, Answer::No);
        assert!(bench.leaving);
        assert_eq!(folder.read("worlds/alps.toml"), was);

        bench.leaving = false;
        bench.ask(Wish::Leave);
        reply(&mut bench, Answer::Yes);
        assert!(bench.leaving);
        assert!(folder.read("worlds/alps.toml").contains("height = 33.0"));
    }

    #[test]
    fn a_new_world_is_named_saved_and_listed() {
        let folder = Folder::new("begin");
        let mut bench = bench(&folder);
        bench.ask(Wish::New);
        name(&mut bench, "alps");
        reply(&mut bench, Answer::Yes);
        assert!(
            matches!(
                &bench.question,
                Some(Question::New {
                    refused: Some(Refusal::Taken(_)),
                    ..
                })
            ),
            "{:?}",
            bench.question
        );
        name(&mut bench, "mine");
        reply(&mut bench, Answer::Yes);
        assert_eq!(
            (bench.question.is_none(), &*bench.desk.name),
            (true, "mine")
        );
        assert!(!bench.worlds.contains(&"mine".to_owned()));
        bench.save(false, None);
        assert!(bench.worlds.contains(&"mine".to_owned()));
        assert!(!bench.desk.pair.differs());
    }

    #[test]
    fn another_world_is_only_replaced_when_asked_twice() {
        let folder = Folder::new("over");
        let mut bench = bench(&folder);
        raise(&mut bench);
        bench.save_as(Some(Wish::Leave));
        name(&mut bench, "proving");
        let was = folder.read("worlds/proving.toml");
        reply(&mut bench, Answer::Yes);
        assert_eq!(folder.read("worlds/proving.toml"), was);
        assert!(!bench.leaving);
        reply(&mut bench, Answer::Yes);
        assert!(folder.read("worlds/proving.toml").contains("33.0"));
        assert!(bench.leaving, "what waited for it is done");
        assert!(!folder.read("worlds/alps.toml").contains("33.0"));
    }

    #[test]
    fn what_somebody_else_has_written_is_not_lost() {
        let folder = Folder::new("else");
        let mut bench = bench(&folder);
        raise(&mut bench);
        let path = folder.0.join("worlds/alps.toml");
        std::fs::write(&path, "kind = \"generated\"\n").unwrap();
        bench.save(false, None);
        assert_eq!(bench.question, Some(Question::Changed(None)));
        assert_eq!(folder.read("worlds/alps.toml"), "kind = \"generated\"\n");
        reply(&mut bench, Answer::Yes);
        assert!(folder.read("worlds/alps.toml").contains("33.0"));
    }

    #[test]
    fn the_game_takes_the_options_it_is_started_with() {
        use clap::Parser;
        let folder = Folder::new("options");
        let mut bench = bench(&folder);
        bench.map.chosen = Some(bevy::math::DVec2::new(-1200.4, 35.0));
        let options = bench.options(Path::new("/tmp/a b/alps.toml"));
        let all = ["game".to_owned()].into_iter().chain(options.clone());
        if let Err(why) = crate::game::Options::try_parse_from(all) {
            panic!("{why}");
        }
        assert!(options.contains(&"--at=-1200,35".to_owned()), "{options:?}");
    }

    #[test]
    fn the_window_is_drawn_and_its_buttons_and_keys_work() {
        AsyncComputeTaskPool::get_or_init(TaskPool::new);
        let folder = Folder::new("window");
        let mut bench = bench(&folder);
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
        let frame = |bench: &mut Bench, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            // There is no screen for the letters and the map.
            ctx.run_ui(input, |ui| draw(ui, bench))
                .textures_delta
                .clear();
        };
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let command = egui::Modifiers::COMMAND | egui::Modifiers::CTRL;
        raise(&mut bench);
        frame(&mut bench, Vec::new());
        frame(&mut bench, vec![key(egui::Key::Z, command)]);
        assert!(!bench.desk.pair.differs(), "undone");
        let shift = command | egui::Modifiers::SHIFT;
        frame(&mut bench, vec![key(egui::Key::Z, shift)]);
        assert!(bench.desk.pair.differs(), "done again");

        // A click on the map chooses a place.
        let at = egui::pos2(900.0, 400.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut bench, vec![egui::Event::PointerMoved(at)]);
        frame(&mut bench, vec![button(true)]);
        frame(&mut bench, vec![button(false)]);
        assert!(bench.map.chosen.is_some());

        // The questions stop the keys, and Escape is a no.
        bench.ask(Wish::Leave);
        frame(&mut bench, vec![key(egui::Key::Z, command)]);
        assert!(bench.desk.pair.differs() && bench.question.is_some());
        frame(
            &mut bench,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        assert!(bench.question.is_none() && !bench.leaving);

        // A name is typed and sent with Enter.
        bench.save_as(None);
        name(&mut bench, "");
        frame(&mut bench, Vec::new());
        frame(&mut bench, vec![egui::Event::Text("typed".into())]);
        frame(
            &mut bench,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        assert!(bench.question.is_none(), "{:?}", bench.question);
        assert!(folder.read("worlds/typed.toml").contains("33.0"));
    }

    #[test]
    fn a_box_is_added_dragged_put_back_and_removed() {
        let folder = Folder::new("course");
        let mut bench = bench(&folder);
        bench.put(Desk::new("mine", Blank::Flat, 42, &folder.0).unwrap());
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
        let frame = |bench: &mut Bench, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| draw(ui, bench))
                .textures_delta
                .clear();
        };
        let to = |at| vec![egui::Event::PointerMoved(at)];
        let button = |pos, pressed| {
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]
        };
        frame(&mut bench, Vec::new());
        let was = bench.desk.pair.files();
        bench.add(New::Box);
        let added = bench.desk.pair.files();
        assert_eq!(bench.course.chosen, Some(Thing::Obstacle(0)));
        // It is in the middle of the picture.
        bench.course.chosen = None;
        let found = (330..450)
            .step_by(6)
            .map(|y| egui::pos2((FIELDS + 1280.0) / 2.0, y as f32))
            .find(|at| {
                frame(&mut bench, to(*at));
                frame(&mut bench, button(*at, true));
                frame(&mut bench, button(*at, false));
                bench.course.chosen == Some(Thing::Obstacle(0))
            });
        let at = found.expect("a click chooses it");
        assert_eq!(bench.desk.pair.files(), added, "a click moves nothing");

        frame(&mut bench, button(at, true));
        for k in 1..=5 {
            frame(&mut bench, to(at + egui::vec2(20.0 * k as f32, 0.0)));
        }
        frame(&mut bench, button(at + egui::vec2(100.0, 0.0), false));
        frame(&mut bench, Vec::new());
        let Made::Flat(flat) = bench.desk.made() else {
            panic!("it is flat");
        };
        let place = flat.world.config().obstacles[0].at;
        assert!(
            (15.0..30.0).contains(&place.x) && place.x % 0.5 == 0.0,
            "{place}"
        );
        bench.desk.undo();
        assert_eq!(bench.desk.pair.files(), added, "a drag is one step");

        let delete = egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut bench, vec![delete]);
        assert_eq!(bench.desk.pair.files(), was);
        assert_eq!(bench.course.chosen, None);
    }

    #[test]
    fn everything_new_is_accepted_wherever_the_picture_is() {
        for (world, moving) in [("proving", 3), ("regatta", 4)] {
            let folder = Folder::new(&format!("pieces-{world}"));
            let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
            for end in ["toml", "look.toml"] {
                let file = format!("worlds/{world}.{end}");
                std::fs::copy(shipped.join(&file), folder.0.join(&file)).unwrap();
            }
            let mut bench = Bench::new(Kind::World, world, 42, folder.0.clone()).unwrap();
            let depth = bench.desk.made().depth();
            assert_eq!(bench.vehicle, if depth.is_some() { "boat" } else { "car" });
            for new in New::ALL
                .into_iter()
                .filter(|new| new.suits(depth.is_none()))
            {
                for (x, z) in [(0.0, 0.0), (900.0, -900.0)] {
                    let (list, text) = new.text(x, z, depth);
                    bench.desk.add(Side::Physics, list, &text, false).unwrap();
                }
                bench.add(new);
                bench.copy();
                assert_eq!(bench.desk.wrong, None, "{new:?}");
            }
            let Made::Flat(flat) = bench.desk.made() else {
                panic!("it is flat");
            };
            // Four of each, after those that there were.
            let all = &flat.world.config().obstacles;
            let new = all.iter().skip(all.len() - 4 * (moving + 2));
            let moves: Vec<bool> = new.map(|o| o.mass > 0.0).collect();
            assert_eq!(moves, [vec![false; 8], vec![true; 4 * moving]].concat());
        }
    }

    #[test]
    fn a_road_is_added_bent_and_shortened() {
        let folder = Folder::new("roads");
        let mut bench = bench(&folder);
        bench.put(Desk::new("mine", Blank::Flat, 42, &folder.0).unwrap());
        let ctx = egui::Context::default();
        let points = |bench: &Bench| match bench.desk.made() {
            Made::Flat(flat) => flat.world.config().roads[0].points.clone(),
            _ => panic!("it is flat"),
        };
        frame(&ctx, &mut bench, Vec::new());
        bench.add(New::Road);
        frame(&ctx, &mut bench, Vec::new());
        let new = bench.desk.pair.files();
        assert_eq!(bench.course.chosen, Some(Thing::Road(0)));
        assert_eq!(points(&bench).len(), 4);

        // Its fields: a line for each point.
        let shown = bench.desk.fields(Side::Physics);
        let group = shown.groups.iter().find(|g| g.name == "roads 1").unwrap();
        let rows: Vec<_> = group.rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(rows[..3], ["surface", "width", "closed"]);
        assert_eq!(rows.len(), 7);

        // Between two bends, and beyond the end.
        for (after, count) in [(1, 5), (4, 6)] {
            let was = points(&bench);
            bench.course.chosen = Some(Thing::Bend(0, after));
            bench.add_bend(0, after);
            frame(&ctx, &mut bench, Vec::new());
            assert_eq!(bench.refused, None);
            assert_eq!(bench.course.chosen, Some(Thing::Bend(0, after + 1)));
            let now = points(&bench);
            assert_eq!(now.len(), count);
            assert_eq!(now[..after], was[..after]);
        }
        // In the file each has a line of its own.
        let text = bench.desk.pair.files().text().to_owned();
        assert_eq!(
            text.lines().filter(|l| l.starts_with("    [")).count(),
            6,
            "{text}"
        );
        // What was the end can bend now.
        let bend = [Step::Key("roads".into()), Step::At(0)];
        let bend = [
            &bend[..],
            &[Step::Key("points".into()), Step::At(5), Step::At(1)],
        ]
        .concat();
        let end = points(&bench)[5];
        bench.desk.put(&[(bend, (end[1] + 30.0).into())], false);
        assert_eq!(bench.desk.wrong, None);
        bench.desk.undo();

        for left in [5, 4] {
            bench.course.chosen = Some(Thing::Bend(0, if left == 5 { 5 } else { 2 }));
            bench.remove();
            assert_eq!((points(&bench).len(), &bench.refused), (left, &None));
            assert_eq!(bench.course.chosen, Some(Thing::Road(0)));
        }
        // A road has two ends.
        bench.remove_all_but_two();
        assert!(bench.refused.as_ref().unwrap().contains("points"));
        assert_eq!(points(&bench).len(), 2);
        while bench.desk.pair.files() != new {
            bench.desk.undo();
        }
        bench.course.chosen = Some(Thing::Road(0));
        bench.copy();
        assert_eq!(bench.course.chosen, Some(Thing::Road(1)));
        assert_eq!(bench.desk.count(Side::Physics, "roads"), 2);
        bench.remove();
        assert_eq!(bench.desk.pair.files(), new);
    }

    impl Bench {
        fn remove_all_but_two(&mut self) {
            while self.refused.is_none() {
                self.course.chosen = Some(Thing::Bend(0, 1));
                self.remove();
            }
        }
    }

    /// Draws the window once.
    fn frame(ctx: &egui::Context, bench: &mut Bench, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 720.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| draw(ui, bench))
            .textures_delta
            .clear();
    }

    #[test]
    fn the_parts_of_a_vehicle_are_chosen_copied_painted_and_removed() {
        let folder = Folder::new("parts");
        let mut bench = Bench::new(Kind::Vehicle, "van", 42, folder.0.clone()).unwrap();
        let ctx = egui::Context::default();
        frame(&ctx, &mut bench, Vec::new());
        let stage = bench.stage().expect("the vehicle is seen");
        assert!(stage.min.x >= FIELDS && stage.min.y > 20.0 && stage.max.x == 1280.0);
        let was = bench.desk.pair.files();
        let parts = |bench: &Bench| bench.desk.count(Side::Look, "parts");
        let there = parts(&bench);

        bench.choose_part(1);
        frame(&ctx, &mut bench, Vec::new());
        assert_eq!((bench.part(), bench.side), (Some(1), Side::Look));
        bench.copy();
        assert_eq!((bench.part(), parts(&bench)), (Some(2), there + 1));
        bench.add_part(NewPart::Cone);
        assert_eq!((bench.part(), parts(&bench)), (Some(there + 1), there + 2));

        bench.ask_paint();
        name(&mut bench, "green");
        reply(&mut bench, Answer::Yes);
        assert_eq!(bench.picked_name().as_deref(), Some("green"));
        frame(&ctx, &mut bench, Vec::new());
        let delete = egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, &mut bench, vec![delete]);
        assert_eq!(
            (bench.picked.as_ref(), bench.refused.as_ref()),
            (None, None)
        );

        // Without it the parts would have no paint.
        let paint = [PAINTS, "body"].map(|key| Step::Key(key.into()));
        bench.pick(Side::Look, paint.to_vec());
        bench.remove();
        assert!(bench.refused.as_ref().unwrap().contains("no paint"));
        assert!(bench.picked.is_some());
        for _ in 0..4 {
            bench.desk.undo();
        }
        assert_eq!(bench.desk.pair.files(), was);
    }

    /// Where a text is on the window.
    fn find(ctx: &egui::Context, bench: &mut Bench, wanted: &str) -> Option<egui::Pos2> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 720.0),
            )),
            ..Default::default()
        };
        // The first frame only measures what is new.
        frame(ctx, bench, Vec::new());
        let mut shown = ctx.run_ui(input, |ui| draw(ui, bench));
        shown.textures_delta.clear();
        shown.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == wanted => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
    }

    /// Clicks on a text, as a mouse does.
    fn click(ctx: &egui::Context, bench: &mut Bench, wanted: &str) {
        let at = find(ctx, bench, wanted);
        let at = at.unwrap_or_else(|| panic!("{wanted} is not on the window"));
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(ctx, bench, vec![egui::Event::PointerMoved(at)]);
        frame(ctx, bench, vec![button(true)]);
        frame(ctx, bench, vec![button(false)]);
    }

    #[test]
    fn the_menu_asks_first_for_the_kind() {
        AsyncComputeTaskPool::get_or_init(TaskPool::new);
        let folder = Folder::new("kinds");
        let mut bench = Bench::new(Kind::Vehicle, "van", 42, folder.0.clone()).unwrap();
        let ctx = egui::Context::default();
        click(&ctx, &mut bench, "Vehicle: van");
        assert_eq!(find(&ctx, &mut bench, "alps"), None, "not all at once");
        click(&ctx, &mut bench, "World");
        assert_eq!(find(&ctx, &mut bench, "boat"), None, "only worlds");
        click(&ctx, &mut bench, "alps");
        assert_eq!(bench.title(), "World: alps");
        assert_eq!(find(&ctx, &mut bench, "endless"), None, "it is closed");
    }

    #[test]
    fn the_fields_are_in_sections() {
        let folder = Folder::new("sections");
        let mut bench = Bench::new(Kind::Vehicle, "plane", 42, folder.0.clone()).unwrap();
        bench.side = Side::Look;
        let ctx = egui::Context::default();
        let propeller = "part 5: propeller blades, grey";
        assert!(find(&ctx, &mut bench, propeller).is_some());
        assert_eq!(find(&ctx, &mut bench, "paint: glass"), None);
        // What is clicked on the vehicle is shown, wherever it is.
        bench.choose_drawn(Source::Look("struts", None));
        ctx.input_mut(|input| input.time += 1.0);
        for _ in 0..30 {
            frame(&ctx, &mut bench, Vec::new());
        }
        assert!(find(&ctx, &mut bench, "legs").is_some());
    }

    #[test]
    fn stay_here_closes_the_questions_about_a_vehicle() {
        let folder = Folder::new("stay");
        let mut bench = Bench::new(Kind::Vehicle, "van", 42, folder.0.clone()).unwrap();
        let ctx = egui::Context::default();
        for ask in [Bench::ask_paint, |bench: &mut Bench| bench.ask(Wish::New)] {
            ask(&mut bench);
            click(&ctx, &mut bench, "Stay here");
            assert!(bench.question.is_none(), "{:?}", bench.question);
        }
        assert!(!bench.desk.pair.differs());
    }

    #[test]
    fn a_new_vehicle_is_made_from_another() {
        use clap::Parser;
        AsyncComputeTaskPool::get_or_init(TaskPool::new);
        let folder = Folder::new("vehicle");
        let mut bench = bench(&folder);
        let ctx = egui::Context::default();
        frame(&ctx, &mut bench, Vec::new());
        assert_eq!(bench.stage(), None, "a world is open");
        bench.ask(Wish::New);
        name(&mut bench, "lorry");
        let Some(Question::New { what, like, .. }) = &mut bench.question else {
            panic!("it asks");
        };
        *what = What::Vehicle;
        *like = Like::new("van", &folder.0).unwrap();
        like.half = [10.0, 0.0, 2.5];
        frame(&ctx, &mut bench, Vec::new());
        let Some(Question::New { like, .. }) = &bench.question else {
            panic!("it still asks");
        };
        let half = like.half;
        assert!(
            half[0] < 1.6 && half[1] > 0.4,
            "within the limits: {half:?}"
        );
        reply(&mut bench, Answer::Yes);
        let Made::Vehicle(built) = bench.desk.made() else {
            panic!("it is a vehicle");
        };
        assert!((built.vehicle.half_extents()[0] - half[0]).abs() < 1e-3);
        assert!(bench.desk.pair.differs());

        let options = bench.options(Path::new("/tmp/a b/lorry.toml"));
        assert!(options.contains(&"--vehicle=/tmp/a b/lorry.toml".to_owned()));
        assert!(options.contains(&"--world=proving".to_owned()));
        let all = ["game".to_owned()].into_iter().chain(options);
        assert!(crate::game::Options::try_parse_from(all).is_ok());
        bench.save(false, None);
        assert!(bench.vehicles.contains(&("lorry".to_owned(), false)));
        assert!(
            folder
                .read("vehicles/lorry.toml")
                .starts_with("# Made from van.toml")
        );
    }

    #[test]
    fn what_floats_is_tried_where_there_is_water() {
        let folder = Folder::new("water");
        let bench = Bench::new(Kind::Vehicle, "boat", 42, folder.0.clone()).unwrap();
        assert!(bench.afloat() && bench.dry == ["proving"]);
        assert_eq!(bench.world, "endless");
    }
}
