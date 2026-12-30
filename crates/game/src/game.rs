//! The program of the game: its options, and the parts it is put together from.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{ExitCode, Termination};

use bevy::prelude::*;
use clap::Parser;

use crate::session::{self, Choice, Place};
use crate::{
    audio, awake, camera, effects, hud, input, menu, panel, physics, scene, screenshot, style,
    view, world,
};

fn place(text: &str) -> Result<Place, String> {
    let numbers = text
        .split(',')
        .map(|v| v.trim().parse::<f64>().map_err(|e| format!("{v:?}: {e}")))
        .collect::<Result<Vec<_>, _>>()?;
    match numbers[..] {
        [x, z] => Ok(Place {
            x,
            z,
            heading: None,
        }),
        [x, z, heading] => Ok(Place {
            x,
            z,
            heading: Some(heading),
        }),
        _ => Err("expected x,z or x,z,heading".into()),
    }
}

/// Height of the waves in metres, from 0 (calm) to 2.
fn waves(text: &str) -> Result<f64, String> {
    let height: f64 = text.parse().map_err(|e| format!("{text:?}: {e}"))?;
    if (0.0..=2.0).contains(&height) {
        Ok(height)
    } else {
        Err("expected a height from 0 to 2 metres".into())
    }
}

/// Drive a car, fly a plane or steer a boat across a generated world.
#[derive(Parser)]
pub struct Options {
    /// `endless`, the generated world without edges; `proving`, flat ground with a ramp and
    /// obstacles; another file in the `worlds` folder of the assets, without `.toml`; or the path
    /// of a world description.
    #[arg(long, default_value = "endless")]
    world: String,
    /// Seed of the generated world.
    #[arg(long, default_value_t = 42)]
    seed: u64,
    /// Start at this place instead of the usual one: x,z in metres, optionally followed by a
    /// heading of the compass in degrees, 0 for north and 90 for east.
    #[arg(long, value_parser = place, allow_hyphen_values = true)]
    at: Option<Place>,
    /// Samples per pixel to smooth the edges: 1, 2 or 4. Fewer are faster.
    #[arg(long, default_value = "2", value_parser = ["1", "2", "4"])]
    msaa: String,
    /// Time of day in hours, instead of that in the file of the world's look.
    #[arg(long)]
    time: Option<f32>,
    /// `car`, `plane`, `boat`, another file in the `vehicles` folder of the assets, without
    /// `.toml`, or the path of a vehicle description.
    #[arg(long, default_value = "car")]
    vehicle: String,
    /// Folder of the descriptions of vehicles and worlds.
    #[arg(long, default_value = "assets")]
    assets: PathBuf,
    /// A vehicle that neither dents nor bends, whatever its description says.
    #[arg(long)]
    rigid: bool,
    /// Let the vehicle do a short stunt by itself.
    #[arg(long)]
    demo: bool,
    /// Start with the force arrows shown.
    #[arg(long)]
    arrows: bool,
    /// Start this many metres above the ground or the sea: a plane flying, a helicopter
    /// standing still, anything else falling.
    #[arg(long)]
    altitude: Option<f64>,
    /// Speed of the wind over a generated world, in m/s, instead of that in its file. Its
    /// direction follows from the seed.
    #[arg(long)]
    wind: Option<f64>,
    /// Significant height of the waves on the sea, in metres, from 0 (calm) to 2, instead of that
    /// in the file of the world. Hulls are tested up to 1.
    #[arg(long, value_parser = waves, allow_hyphen_values = true)]
    waves: Option<f64>,
    /// Seconds a steering or stick key takes to reach its end. A gamepad stick is not affected.
    #[arg(long, default_value_t = 0.5)]
    steer_time: f64,
    /// Do not wait for the screen to refresh: frames come as fast as they can, for measuring.
    #[arg(long)]
    no_vsync: bool,
    /// Start with the `menu` open, or the panel of the `parameters` of the vehicle. The menu also
    /// opens if no option is given at all.
    #[arg(long, value_parser = ["menu", "parameters"])]
    open: Option<String>,
    /// Save one frame to this image file and quit.
    #[arg(long)]
    screenshot: Option<PathBuf>,
    /// Seconds of play before the screenshot is taken.
    #[arg(long, default_value_t = 2.0)]
    after: f64,
}

/// Runs the game with these arguments, of which the first is the name of the program.
pub fn main(arguments: &[OsString]) -> ExitCode {
    match play(arguments) {
        Ok(exit) => exit.report(),
        // As text: what is wrong in a file takes several lines to show.
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn play(arguments: &[OsString]) -> Result<AppExit, Box<dyn std::error::Error>> {
    let options = Options::parse_from(arguments);
    let opens = |what| options.open.as_deref() == Some(what);
    let (menu, parameters) = (opens("menu") || arguments.len() == 1, opens("parameters"));
    let choice = Choice {
        vehicle: options.vehicle,
        world: options.world,
        seed: options.seed,
        at: options.at,
        altitude: options.altitude,
        hour: options.time,
        wind: options.wind,
        waves: options.waves,
        rigid: options.rigid,
    };
    let first = session::load(&choice, &options.assets)?;

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "triphibian".into(),
            present_mode: if options.no_vsync {
                bevy::window::PresentMode::AutoNoVsync
            } else {
                bevy::window::PresentMode::AutoVsync
            },
            ..default()
        }),
        ..default()
    }))
    .add_plugins(style::letters)
    .add_plugins((
        session::SessionPlugin::new(first, options.assets),
        scene::ScenePlugin,
        physics::PhysicsPlugin,
        input::InputPlugin {
            demo: options.demo,
            steer_time: options.steer_time,
        },
        world::WorldPlugin,
        view::ViewPlugin,
        camera::CameraPlugin {
            msaa: match options.msaa.as_str() {
                "1" => Msaa::Off,
                "4" => Msaa::Sample4,
                _ => Msaa::Sample2,
            },
        },
        hud::HudPlugin {
            arrows: options.arrows,
        },
        effects::EffectsPlugin,
        audio::VehicleAudioPlugin,
        menu::MenuPlugin { open: menu },
        panel::PanelPlugin { open: parameters },
    ));

    if let Some(path) = options.screenshot {
        app.add_plugins(screenshot::ScreenshotAndExit {
            path,
            after: options.after,
        });
    }
    // Held until the game ends.
    let _awake = awake::keep_screen_on();
    Ok(app.run())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_readme_lists_every_option() {
        let readme = include_str!("../../../README.md");
        for option in Options::command().get_arguments() {
            let name = option.get_long().expect("only named options");
            assert!(
                readme.contains(&format!("| `--{name}")),
                "--{name} is missing"
            );
        }
    }

    #[test]
    fn the_height_of_the_waves_is_checked() {
        for good in ["0", "0.3", "2"] {
            assert!(waves(good).is_ok(), "{good}");
        }
        for bad in ["-1", "3", "NaN", "inf", "rough"] {
            assert!(waves(bad).is_err(), "{bad}");
        }
    }
}
