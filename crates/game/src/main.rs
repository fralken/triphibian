//! Interactive front end. The physics lives in `triphibian-sim`; this crate reads the controls,
//! steps the simulation and turns what it reports into pictures and sound.

mod audio;
mod camera;
mod car_view;
mod effects;
mod hud;
mod input;
mod physics;
mod screenshot;
mod world;

use std::path::PathBuf;

use bevy::prelude::*;
use clap::Parser;
use triphibian_sim::CarConfig;

/// Drive a car on the test ground.
#[derive(Parser)]
struct Options {
    /// Car description (TOML). The standard car if omitted.
    #[arg(long)]
    vehicle: Option<PathBuf>,
    /// Let the car drive a short stunt by itself.
    #[arg(long)]
    demo: bool,
    /// Start with the force arrows shown.
    #[arg(long)]
    arrows: bool,
    /// Seconds a steering key takes to reach full lock. A gamepad stick is not affected.
    #[arg(long, default_value_t = 0.5)]
    steer_time: f64,
    /// Save one frame to this image file and quit.
    #[arg(long)]
    screenshot: Option<PathBuf>,
    /// Seconds of play before the screenshot is taken.
    #[arg(long, default_value_t = 2.0)]
    after: f64,
}

fn main() -> Result<AppExit, Box<dyn std::error::Error>> {
    let options = Options::parse();
    let car = match &options.vehicle {
        Some(path) => CarConfig::from_toml(&std::fs::read_to_string(path)?)?,
        None => CarConfig::standard(),
    };

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "triphibian".into(),
            ..default()
        }),
        ..default()
    }))
    .add_plugins((
        physics::PhysicsPlugin { car },
        input::InputPlugin {
            demo: options.demo,
            steer_time: options.steer_time,
        },
        world::WorldPlugin,
        car_view::CarViewPlugin,
        camera::CameraPlugin,
        hud::HudPlugin {
            arrows: options.arrows,
        },
        effects::EffectsPlugin,
        audio::CarAudioPlugin,
    ));

    if let Some(path) = options.screenshot {
        app.add_plugins(screenshot::ScreenshotAndExit {
            path,
            after: options.after,
        });
    }
    Ok(app.run())
}
