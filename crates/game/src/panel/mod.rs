//! The parameters panel: the numbers of the file of the vehicle, to be changed while it moves. It is
//! a tool, for the mouse, drawn with `egui`; the menu and the instruments are of Bevy.
//!
//! What is changed is a copy of the file, read again after each change like the file itself, so that
//! the same mistakes are refused. The physics follows at once; what is drawn follows when the mouse
//! lets go. Nothing is written to disk, and a new session begins with the file again.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, PrimaryEguiContext, egui};

use crate::fields::{self, Fields, Place, meaning, paint, paint::colour, taken, taken::Taken};
use crate::files::library::Files;
use crate::files::vehicle_look::VehicleLook;
use crate::menu::{Menu, menu_closed};
use crate::physics::Physics;
use crate::session::{Choice, NewSession, Redraw};
use crate::style;

pub struct PanelPlugin {
    /// Begin with the panel open.
    pub open: bool,
}

impl Plugin for PanelPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(taken::plugin)
            .insert_resource(Panel { open: self.open })
            .add_systems(NewSession, begin)
            .add_systems(
                Update,
                (attach, paint::dress)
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

/// Lets `egui` draw over the picture of the camera of this session.
fn attach(
    cameras: Query<Entity, (With<Camera3d>, Without<PrimaryEguiContext>)>,
    mut commands: Commands,
) {
    for camera in &cameras {
        commands.entity(camera).insert(PrimaryEguiContext);
    }
}

/// The numbers being tried.
#[derive(Resource)]
struct Trial {
    fields: Fields,
    /// How to draw the vehicle once the mouse lets go.
    look: Option<VehicleLook>,
}

impl Trial {
    fn new(files: &Files) -> Self {
        Self {
            // The session has already read it.
            fields: Fields::new(
                toml::from_str(files.text()).unwrap_or_default(),
                &meaning::VEHICLE,
            ),
            look: None,
        }
    }

    /// Gives the vehicle the numbers as they are now, of which that at `place` was changed last. If
    /// they cannot be, it stays as it is.
    fn apply(&mut self, place: Place, files: &Files, rigid: bool, physics: &mut Physics) {
        let read = toml::to_string(&self.fields.now)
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
                self.fields.wrong = None;
            }
            Err(why) => self.fields.refuse(place, why),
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
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if panel.open && menu_closed(menu) {
        ctx.set_zoom_factor(scale.0);
        let changed = window(ctx, &choice.vehicle, &mut panel.open, &mut trial.fields);
        if let Some(place) = changed {
            trial.apply(place, &files, choice.rigid, &mut physics);
        }
        taken.set_if_neq(Taken::by(ctx));
    } else {
        taken.set_if_neq(Taken::default());
    }
    if trial.look.is_some() && !ctx.egui_is_using_pointer() {
        redraw.0 = trial.look.take();
    }
    Ok(())
}

/// The box with all the groups, in its corner of the screen. Gives the group and the row that were
/// changed.
fn window(
    ctx: &egui::Context,
    vehicle: &str,
    open: &mut bool,
    fields: &mut Fields,
) -> Option<Place> {
    let mut changed = None;
    let ground = egui::Frame::new()
        .fill(colour(style::GROUND))
        .corner_radius(style::CORNER)
        .inner_margin(egui::vec2(10.0, 8.0));
    egui::Window::new("parameters")
        .title_bar(false)
        .frame(ground)
        // Below the place and the hour, whatever the size of the window.
        .anchor(egui::Align2::RIGHT_TOP, [-style::EDGE, 48.0])
        .default_size([540.0, 510.0])
        .show(ctx, |ui| {
            changed = top(ui, vehicle, open, fields);
            let room = ui.available_height() - fields::EXPLAINED;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(room.max(80.0))
                .show(ui, |ui| changed = fields::groups(ui, fields).or(changed));
            ui.separator();
            fields::explain(ui, fields);
        });
    changed
}

/// The head, with the sign to close the panel; then the button to put all back, and how to use it.
fn top(ui: &mut egui::Ui, vehicle: &str, open: &mut bool, fields: &mut Fields) -> Option<Place> {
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
        let differs = fields.now != fields.file;
        if ui
            .add_enabled(differs, egui::Button::new("Put all back"))
            .clicked()
        {
            fields.put_back();
            changed = Some((0, 0));
        }
        let note = "Drag a number, or click to type it. Nothing is saved.";
        ui.label(egui::RichText::new(note).small().color(colour(style::DIM)));
    });
    changed
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use toml::Value;

    use super::*;
    use crate::fields::table;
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
        .add_plugins(taken::keep)
        .add_systems(NewSession, begin);
        app.update();
        app
    }

    /// Writes a number as the panel does.
    fn give(app: &mut App, group: &str, row: &str, number: f64) {
        app.world_mut()
            .resource_scope(|world, mut trial: Mut<Trial>| {
                let g = trial
                    .fields
                    .groups
                    .iter()
                    .position(|g| g.name == group)
                    .unwrap();
                let rows = &trial.fields.groups[g].rows;
                let r = rows.iter().position(|r| r.name == row).unwrap();
                let path = rows[r].path.clone();
                *table::value_mut(&mut trial.fields.now, &path).unwrap() = Value::Float(number);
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
            assert!(trial.fields.groups.len() > 5, "{name}");
            let text = toml::to_string(&trial.fields.now).unwrap();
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
        let wrong = |app: &App| app.world().resource::<Trial>().fields.wrong.clone();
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
        assert_eq!(trial.fields.now, trial.fields.file);
    }
}
