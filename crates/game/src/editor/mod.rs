//! The program that makes and changes vehicles and worlds. What it writes are the files that the
//! game reads.

// The window of the editor will use them.
#[cfg_attr(not(test), expect(dead_code))]
mod document;
#[cfg_attr(not(test), expect(dead_code))]
mod pair;

use std::process::{ExitCode, Termination};

use bevy::prelude::*;
use clap::Parser;

use crate::style;

/// Make and change vehicles and worlds for the game.
#[derive(Parser)]
struct Options {}

/// Runs the editor with the options it was started with.
pub fn main() -> ExitCode {
    let Options {} = Options::parse();
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "triphibian editor".into(),
            ..default()
        }),
        ..default()
    }))
    .add_plugins(style::letters)
    .insert_resource(ClearColor(style::GROUND.with_alpha(1.0)));
    app.world_mut().spawn(Camera2d);
    app.run().report()
}
