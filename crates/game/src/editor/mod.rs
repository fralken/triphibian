//! The program that makes and changes vehicles and worlds. What it writes are the files that the
//! game reads. See `docs/editor.md`.

mod course;
mod desk;
mod document;
mod map;
mod pair;
mod proportions;
mod stage;
mod vehicle;
mod view;
mod window;

use std::path::PathBuf;
use std::process::{ExitCode, Termination};

use bevy::camera::{CameraOutputMode, visibility::RenderLayers};
use bevy::prelude::*;
use bevy::render::render_resource::BlendState;
use bevy_egui::{EguiPrimaryContextPass, PrimaryEguiContext};
use clap::Parser;

use crate::fields::{paint, taken};
use crate::session::Lasting;
use crate::{screenshot, style};
use pair::Kind;
use window::Bench;

/// The first option with which the program of the editor is the game.
pub const PLAY: &str = "play";

/// Make and change vehicles and worlds for the game.
#[derive(Parser)]
#[command(name = "editor")]
struct Options {
    /// The world to open: a file in the `worlds` folder of the assets, without `.toml`, or the
    /// path of one.
    #[arg(long, default_value = "endless")]
    world: String,
    /// The vehicle to open instead: a file in the `vehicles` folder of the assets, or the path of
    /// one.
    #[arg(long, conflicts_with = "world")]
    vehicle: Option<String>,
    /// Seed to look at a generated world with.
    #[arg(long, default_value_t = 42)]
    seed: u64,
    /// Folder of the descriptions of vehicles and worlds.
    #[arg(long, default_value = "assets")]
    assets: PathBuf,
    /// Save one frame to this image file and quit.
    #[arg(long)]
    screenshot: Option<PathBuf>,
    /// Seconds before the screenshot is taken.
    #[arg(long, default_value_t = 2.0)]
    after: f64,
}

/// Runs the editor with the options it was started with.
pub fn main() -> ExitCode {
    let options = Options::parse();
    let (kind, name) = match &options.vehicle {
        Some(vehicle) => (Kind::Vehicle, vehicle),
        None => (Kind::World, &options.world),
    };
    let assets = options.assets.clone();
    let made = Bench::new(kind, name, options.seed, options.assets);
    let (bench, stage) = match made.and_then(|bench| Ok((bench, stage::plugin(assets)?))) {
        Ok(both) => both,
        Err(error) => {
            eprintln!("Error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "triphibian editor".into(),
            ..default()
        }),
        // Not before a question about what is not saved.
        close_when_requested: false,
        ..default()
    }))
    .add_plugins((style::letters, taken::plugin))
    .insert_resource(bench)
    .add_systems(Update, (paint::dress, window::close))
    .add_systems(EguiPrimaryContextPass, window::show);
    stage(&mut app);
    app.world_mut().spawn(fields_camera());
    if let Some(path) = options.screenshot {
        app.add_plugins(screenshot::ScreenshotAndExit {
            path,
            after: options.after,
        });
    }
    app.run().report()
}

/// Lays the fields and the questions over the vehicle, whose lines it does not see.
fn fields_camera() -> impl Bundle {
    (
        Camera2d,
        Camera {
            order: 1,
            // Its picture is its own: what is not cleared stays, such as a question answered long ago.
            clear_color: ClearColorConfig::Custom(Color::NONE),
            // As egui leaves it.
            output_mode: CameraOutputMode::Write {
                blend_state: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                clear_color: ClearColorConfig::Default,
            },
            ..default()
        },
        RenderLayers::layer(1),
        PrimaryEguiContext,
        Lasting,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn nothing_that_was_drawn_over_the_vehicle_stays() {
        let mut world = World::new();
        let camera = world.spawn(fields_camera()).id();
        let camera = world.get::<Camera>(camera).unwrap();
        assert!(matches!(camera.clear_color, ClearColorConfig::Custom(c) if c.alpha() == 0.0));
    }

    #[test]
    fn the_readme_lists_every_option() {
        let readme = include_str!("../../../../README.md");
        let from = readme.find("### The editor").expect("its own section");
        let section = &readme[from + 4..];
        let section = &section[..section.find("\n## ").expect("more after it")];
        for option in Options::command().get_arguments() {
            let name = option.get_long().expect("only named options");
            assert!(
                section.contains(&format!("| `--{name}")),
                "--{name} is missing"
            );
        }
    }
}
