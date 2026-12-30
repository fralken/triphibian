//! The program that makes and changes vehicles and worlds. What it writes are the files that the
//! game reads. See `docs/assets.md`.

mod course;
mod desk;
mod document;
mod map;
mod pair;
#[cfg_attr(not(test), expect(dead_code, reason = "for the editor of vehicles"))]
mod proportions;
mod view;
mod window;

use std::path::PathBuf;
use std::process::{ExitCode, Termination};

use bevy::prelude::*;
use bevy_egui::{EguiPrimaryContextPass, PrimaryEguiContext};
use clap::Parser;

use crate::fields::{paint, taken};
use crate::{screenshot, style};
use window::Bench;

/// The first option with which the program of the editor is the game.
pub const PLAY: &str = "play";

/// Make and change worlds for the game.
#[derive(Parser)]
#[command(name = "editor")]
struct Options {
    /// The world to open: a file in the `worlds` folder of the assets, without `.toml`, or the
    /// path of one.
    #[arg(long, default_value = "endless")]
    world: String,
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
    let bench = match Bench::new(&options.world, options.seed, options.assets) {
        Ok(bench) => bench,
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
    app.world_mut().spawn((Camera2d, PrimaryEguiContext));
    if let Some(path) = options.screenshot {
        app.add_plugins(screenshot::ScreenshotAndExit {
            path,
            after: options.after,
        });
    }
    app.run().report()
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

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
