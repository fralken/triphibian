//! Interactive front end. The physics lives in `triphibian-sim`; this crate reads the controls,
//! steps the simulation and turns what it reports into pictures and sound.

mod audio;
mod awake;
mod camera;
mod clouds;
mod effects;
mod flat;
mod hud;
mod input;
mod library;
mod look;
mod physics;
mod scene;
mod screenshot;
mod sky;
mod terrain;
mod terrain_material;
mod textures;
mod view;
mod water;
mod world_look;

use std::path::PathBuf;
use std::process::{ExitCode, Termination};
use std::sync::Arc;

use bevy::prelude::*;
use clap::Parser;
use triphibian_sim::{EndlessWorld, FlatWorld, VehicleConfig, WorldFile, open_water};

use crate::scene::Scene;

/// Where to start: a point in metres and, if given, a heading in degrees to the left of north.
#[derive(Clone, Copy)]
struct Place {
    x: f64,
    z: f64,
    heading: Option<f64>,
}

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
struct Options {
    /// `endless`, the generated world without edges; `proving`, flat ground with a ramp and
    /// obstacles; another file in the `worlds` folder of the assets, without `.toml`; or the path
    /// of a world description.
    #[arg(long, default_value = "endless")]
    world: String,
    /// Seed of the generated world.
    #[arg(long, default_value_t = 42)]
    seed: u64,
    /// Start at this place instead of the usual one: x,z in metres, optionally followed by a
    /// heading in degrees to the left of north.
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
    /// Bodywork that does not dent, whatever the vehicle description says.
    #[arg(long)]
    rigid: bool,
    /// Let the vehicle do a short stunt by itself.
    #[arg(long)]
    demo: bool,
    /// Start with the force arrows shown.
    #[arg(long)]
    arrows: bool,
    /// Start this many metres above the ground or the sea: a plane flying, anything else falling.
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
    /// Save one frame to this image file and quit.
    #[arg(long)]
    screenshot: Option<PathBuf>,
    /// Seconds of play before the screenshot is taken.
    #[arg(long, default_value_t = 2.0)]
    after: f64,
}

fn main() -> ExitCode {
    match play() {
        Ok(exit) => exit.report(),
        // As text: what is wrong in a file takes several lines to show.
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn play() -> Result<AppExit, Box<dyn std::error::Error>> {
    let options = Options::parse();
    let (mut vehicle, look) = library::vehicle(&options.vehicle, &options.assets)?;
    if options.rigid {
        vehicle.make_rigid();
    }

    let (world, world_look) = library::world(&options.world, &options.assets)?;
    let scene = match world {
        WorldFile::Generated(config) => {
            let world = EndlessWorld::from_config(options.seed, &config)
                .with_wind(options.wind.unwrap_or(config.conditions.wind))
                .with_waves(options.waves.unwrap_or(config.conditions.waves));
            Scene::Endless(Arc::new(world))
        }
        WorldFile::Flat(config) => Scene::Flat(Arc::new(FlatWorld::new(config))),
    };
    if matches!(vehicle, VehicleConfig::Boat(_)) {
        let afloat = match &scene {
            Scene::Endless(world) => {
                let start = world.start();
                let (x, z) = options.at.map_or((start.x, start.z), |p| (p.x, p.z));
                open_water(&**world, x, z).is_some()
            }
            Scene::Flat(_) => false,
        };
        if !afloat {
            return Err(format!(
                "a boat needs open water, and the world {:?} has none near the start",
                options.world
            )
            .into());
        }
    }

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
    .add_plugins((
        scene::ScenePlugin {
            scene: scene.clone(),
            look: world_look.clone(),
        },
        physics::PhysicsPlugin {
            vehicle,
            scene,
            at: options
                .at
                .map(|p| (p.x, p.z, p.heading.map(f64::to_radians))),
            altitude: options.altitude,
        },
        input::InputPlugin {
            demo: options.demo,
            steer_time: options.steer_time,
        },
        sky::SkyPlugin {
            hour: options.time.unwrap_or(world_look.hour),
        },
        clouds::CloudsPlugin,
        flat::FlatPlugin,
        terrain::TerrainPlugin,
        water::WaterPlugin,
        view::ViewPlugin { look },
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
