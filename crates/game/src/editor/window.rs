//! What is on the window of the editor: the fields on the left, the world from above in the rest, and the
//! questions.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use bevy::prelude::*;
use bevy::window::WindowCloseRequested;
use bevy_egui::{EguiContexts, egui};
use triphibian_sim::PATCHED;

use super::PLAY;
use super::course::{Change, Course, Thing};
use super::desk::{Desk, Made, Side};
use super::map::Map;
use super::pair::Refusal;
use crate::fields::{self, paint::colour};
use crate::files::library;
use crate::style;

/// Room for the fields.
const FIELDS: f32 = 440.0;

/// What is asked for, and would lose the changes that are not saved.
#[derive(Clone, Debug, PartialEq)]
enum Wish {
    Open(String),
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
    /// The name of a new world, and why the last one was refused.
    New {
        name: String,
        flat: bool,
        refused: Option<Refusal>,
    },
}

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
    worlds: Vec<String>,
    /// With whether they need water.
    vehicles: Vec<(String, bool)>,
    /// What to try the world with.
    vehicle: String,
    games: Vec<Child>,
    leaving: bool,
}

impl Bench {
    pub fn new(world: &str, seed: u64, assets: PathBuf) -> Result<Self, String> {
        Ok(Self {
            desk: Desk::open(world, seed, &assets)?,
            side: Side::World,
            map: Map::default(),
            course: Course::default(),
            question: None,
            said: String::new(),
            worlds: library::worlds(&assets),
            vehicles: library::vehicles(&assets)
                .into_iter()
                .filter_map(|name| {
                    let afloat = library::vehicle_files(&name, &assets)
                        .ok()?
                        .vehicle()
                        .ok()?;
                    Some((name, afloat.0.afloat()))
                })
                .collect(),
            vehicle: "car".into(),
            games: Vec::new(),
            leaving: false,
            assets,
        })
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
            Wish::Open(name) => match Desk::open(&name, self.desk.seed(), &self.assets) {
                Ok(desk) => self.put(desk),
                Err(why) => self.said = why,
            },
            Wish::New => {
                self.question = Some(Question::New {
                    name: String::new(),
                    flat: self.desk.made().is_flat(),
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
        let afloat = |(name, afloat): &(String, bool)| *afloat && *name == self.vehicle;
        if self.desk.made().is_flat() && self.vehicles.iter().any(afloat) {
            self.vehicle = "car".into();
        }
        self.said.clear();
    }

    /// Saves where the files came from, or asks for a name if they came from nowhere; then does what waits for
    /// it. With `over`, whatever is there now.
    fn save(&mut self, over: bool, then: Option<Wish>) {
        self.question = None;
        match self.desk.pair.save(over) {
            Ok(()) => self.saved(then),
            Err(Refusal::Nameless) => self.save_as(then),
            Err(Refusal::Changed) => self.question = Some(Question::Changed(then)),
            Err(why) => self.said = format!("not saved: {why}"),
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
        self.worlds = library::worlds(&self.assets);
        self.said = format!("saved as {}", self.desk.name);
        if let Some(wish) = then {
            self.grant(wish);
        }
    }

    /// Starts the game on the world as it is now, without saving it, at the place chosen on the map if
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

    /// The options of the game for the world at a path.
    fn options(&self, world: &Path) -> Vec<String> {
        let mut options = vec![
            format!("--world={}", world.display()),
            format!("--seed={}", self.desk.seed()),
            format!("--vehicle={}", self.vehicle),
            format!("--assets={}", self.assets.display()),
        ];
        let flat = self.desk.made().is_flat();
        if let Some(at) = self.map.chosen.filter(|_| !flat) {
            options.push(format!("--at={:.0},{:.0}", at.x, at.y));
        }
        options
    }
}

/// Where a world is put to be tried.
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

pub fn show(mut contexts: EguiContexts, mut bench: ResMut<Bench>) -> Result {
    let ctx = contexts.ctx_mut()?;
    let mut all = egui::Ui::new(
        ctx.clone(),
        "all".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.content_rect()),
    );
    draw(&mut all, &mut bench);
    Ok(())
}

fn draw(all: &mut egui::Ui, bench: &mut Bench) {
    let ctx = all.ctx().clone();
    if bench.question.is_none() {
        keys(&ctx, bench);
    }
    let ground = colour(style::GROUND.with_alpha(1.0));
    let frame = egui::Frame::new().fill(ground);
    let mut changing = false;
    egui::Panel::left("fields")
        .frame(frame.inner_margin(egui::vec2(12.0, 10.0)))
        .exact_size(FIELDS)
        .show(all, |ui| changing = left(ui, bench));
    egui::Panel::top("try")
        .frame(frame.inner_margin(egui::vec2(12.0, 8.0)))
        .show(all, |ui| {
            bar(ui, bench);
            if bench.desk.made().is_flat() {
                tools(ui, bench);
            }
        });
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(egui::Color32::BLACK))
        .show(all, |ui| match bench.desk.made() {
            Made::Land(land) => bench.map.show(ui, land, changing),
            Made::Flat(flat) => {
                let flat = flat.clone();
                course(ui, bench, &flat);
            }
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
        let star = if bench.desk.pair.differs() { " *" } else { "" };
        let open = egui::RichText::new(format!("{}{star}", bench.desk.name));
        let mut wish = None;
        egui::ComboBox::from_id_salt("open")
            .selected_text(open.color(colour(style::HEAD)))
            .width(150.0)
            .show_ui(ui, |ui| {
                for name in &bench.worlds {
                    if ui
                        .selectable_label(*name == bench.desk.name, name)
                        .clicked()
                    {
                        wish = Some(Wish::Open(name.clone()));
                    }
                }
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
        ui.selectable_value(&mut bench.side, Side::World, "World");
        ui.selectable_value(&mut bench.side, Side::Look, "Look");
        ui.label(dim(&bench.said).small());
    });
    if let Some(why) = &bench.desk.wrong {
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
    if let Some(thing) = shown.clicked.take().and_then(|path| Thing::at(&path)) {
        bench.course.chosen = Some(thing);
    }
    ui.separator();
    fields::explain(ui, shown);
    let going = ui.ctx().egui_is_using_pointer();
    if let Some(place) = changed {
        bench.desk.change(side, place, going);
    } else if !going {
        bench.desk.pair.finish();
    }
    going
}

/// The seed, and how to try the world.
fn bar(ui: &mut egui::Ui, bench: &mut Bench) {
    let flat = bench.desk.made().is_flat();
    ui.horizontal(|ui| {
        if !flat {
            seed(ui, bench);
        }
        let chosen = !flat && bench.map.chosen.is_some();
        let place = if chosen {
            "Try it here"
        } else {
            "Try it in the game"
        };
        let good = bench.desk.pair.check().is_ok();
        let button = ui.add_enabled(good, egui::Button::new(place));
        if button
            .on_hover_text("Starts the game on this world as it is now, without saving it.")
            .clicked()
        {
            bench.try_it();
        }
        ui.label(dim("with"));
        egui::ComboBox::from_id_salt("vehicle")
            .selected_text(bench.vehicle.as_str())
            .show_ui(ui, |ui| {
                // Nothing floats in a world without water.
                for (name, _) in bench.vehicles.iter().filter(|(_, afloat)| !(flat && *afloat)) {
                    ui.selectable_value(&mut bench.vehicle, name.clone(), name);
                }
            });
        if chosen && ui.button("From the start").clicked() {
            bench.map.chosen = None;
        }
        ui.separator();
        ui.label(dim(match flat {
            true => "Click to choose, drag to move, with Shift to turn. The wheel comes closer.",
            false => "Drag the map to move it, turn the wheel to come closer, click to choose a place.",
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
    // Not while a word is typed.
    if bench.question.is_none()
        && !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|input| input.key_pressed(egui::Key::Delete))
    {
        bench.remove();
    }
}

/// What can be added to a flat world, and done with what is chosen.
fn tools(ui: &mut egui::Ui, bench: &mut Bench) {
    ui.horizontal(|ui| {
        ui.label(dim("new"));
        for new in [New::Box, New::Ramp, New::Patch] {
            if ui.button(new.name()).clicked() {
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
        if ui
            .add_enabled(list.is_some(), egui::Button::new("Remove"))
            .clicked()
        {
            bench.remove();
        }
        // Of two that overlap the first in the file is seen.
        if let Some(Thing::Patch(at)) = chosen {
            let last = bench.desk.count("patches").saturating_sub(1);
            for (word, may, to) in [
                ("To the top", at > 0, 0),
                ("To the bottom", at < last, last),
            ] {
                if ui.add_enabled(may, egui::Button::new(word)).clicked() {
                    bench.desk.shift("patches", at, to);
                    bench.choose(Thing::Patch(to));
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
    Patch,
}

impl New {
    fn name(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Ramp => "Ramp",
            Self::Patch => "Patch",
        }
    }

    /// The list it goes in, and what the file says of it.
    fn text(self, x: f64, z: f64) -> (&'static str, String) {
        let obstacle = |name: &str, shape: &str| {
            let at = format!("[{x:?}, 0.0, {z:?}]");
            format!(
                "name = \"{name}\"\nkind = \"{name}\"\n{shape}\nat = {at}\nsurface = \"metal\"\n"
            )
        };
        match self {
            Self::Box => ("obstacles", obstacle("box", "size = [1.0, 1.0, 1.0]")),
            Self::Ramp => {
                let shape = "length = 10.0\nwidth = 5.0\nangle = 12.0";
                ("obstacles", obstacle("ramp", shape))
            }
            Self::Patch => {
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
        self.side = Side::World;
        self.desk.fields(Side::World).reveal = Some(thing.path());
    }

    fn add(&mut self, new: New) {
        let at = self.course.middle();
        let (list, text) = new.text(at.x, at.y);
        // A new patch lies over the others.
        let at = self.desk.add(list, &text, matches!(new, New::Patch));
        self.choose(match new {
            New::Patch => Thing::Patch(at),
            New::Box | New::Ramp => Thing::Obstacle(at),
        });
    }

    fn copy(&mut self) {
        let Some(thing) = self.course.chosen else {
            return;
        };
        let (Some((list, at)), Made::Flat(flat)) = (thing.place(), self.desk.made()) else {
            return;
        };
        let changes: Vec<Change> = thing.beside(flat);
        self.desk.copy(list, at, &changes);
        self.choose(thing.next());
    }

    fn remove(&mut self) {
        if let Some((list, at)) = self.course.chosen.take().and_then(Thing::place) {
            self.desk.remove(list, at);
        }
    }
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
            answer = answers(ui, &bench.desk.name, &mut question);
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

fn answers(ui: &mut egui::Ui, open: &str, question: &mut Question) -> Option<Answer> {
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
            head(ui, "The name of the world".into());
            let field = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
            if field.changed() {
                *refused = None;
            }
            entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if !field.has_focus() && !entered {
                field.request_focus();
            }
            if let Some(why) = refused {
                ui.label(egui::RichText::new(why.to_string()).color(fields::WRONG));
            }
            let taken = matches!(refused, Some(Refusal::Taken(_)));
            (if taken { "Replace it" } else { "Go on" }, None)
        }
    };
    if let Question::New { flat, .. } = question {
        ui.add_space(6.0);
        ui.radio_value(flat, false, "generated: land and sea without end");
        ui.radio_value(flat, true, "flat: a meadow to put things on");
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        // A new world never takes the place of another.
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
            (Question::New { name, flat, .. }, _) => {
                match Desk::new(&name, flat, self.desk.seed(), &self.assets) {
                    Ok(desk) => self.put(desk),
                    Err(why) => {
                        self.question = Some(Question::New {
                            name,
                            flat,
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

    fn bench(folder: &Folder) -> Bench {
        Bench::new("alps", 42, folder.0.clone()).unwrap()
    }

    /// Makes the hills of the open world higher.
    fn raise(bench: &mut Bench) {
        let fields = bench.desk.fields(Side::World);
        let named = |g: &fields::table::Group| g.rows.iter().position(|r| r.path.len() == 2);
        let group = fields
            .groups
            .iter()
            .position(|g| g.name == "hills")
            .unwrap();
        let place = (group, named(&fields.groups[group]).unwrap());
        fields.now["hills"]["height"] = 33.0.into();
        bench.desk.change(Side::World, place, false);
        assert!(bench.desk.pair.differs());
    }

    fn name(bench: &mut Bench, new: &str) {
        match bench.question.as_mut() {
            Some(Question::SaveAs { name, refused, .. } | Question::New { name, refused, .. }) => {
                *name = new.into();
                *refused = None;
            }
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
        bench.put(Desk::new("mine", true, 42, &folder.0).unwrap());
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
            .map(|y| egui::pos2(860.0, y as f32))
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
        let folder = Folder::new("pieces");
        let mut bench = Bench::new("proving", 42, folder.0.clone()).unwrap();
        for new in [New::Box, New::Ramp, New::Patch] {
            for (x, z) in [(0.0, 0.0), (900.0, -900.0)] {
                let (list, text) = new.text(x, z);
                bench.desk.add(list, &text, false);
                assert_eq!(bench.desk.wrong, None, "{new:?}");
            }
            bench.add(new);
            bench.copy();
            assert_eq!(bench.desk.wrong, None, "{new:?}");
        }
    }
}
