//! Interactive front end. The physics lives in `triphibian-sim`; this crate reads the controls,
//! steps the simulation and turns what it reports into pictures and sound.

mod audio;
mod awake;
mod camera;
mod clouds;
mod effects;
mod hud;
mod input;
mod physics;
mod proving;
mod scene;
mod screenshot;
mod sky;
mod terrain;
mod terrain_material;
mod textures;
mod view;
mod water;

use std::path::PathBuf;
use std::sync::Arc;

use bevy::prelude::*;
use clap::{Parser, ValueEnum};
use triphibian_sim::{BoatConfig, CarConfig, EndlessWorld, PlaneConfig, VehicleConfig};

use crate::scene::Scene;

#[derive(Clone, Copy, ValueEnum)]
enum World {
    /// The generated world, without edges.
    Endless,
    /// Flat ground with a ramp and obstacles.
    Proving,
}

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
    /// Which world to drive on.
    #[arg(long, value_enum, default_value_t = World::Endless)]
    world: World,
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
    /// Time of day in hours.
    #[arg(long, default_value_t = 10.0)]
    time: f32,
    /// `car`, `plane`, `boat`, or the path of a vehicle description (TOML).
    #[arg(long, default_value = "car")]
    vehicle: String,
    /// Let the car drive a short stunt by itself.
    #[arg(long)]
    demo: bool,
    /// Start with the force arrows shown.
    #[arg(long)]
    arrows: bool,
    /// Start this many metres above the ground, flying.
    #[arg(long)]
    altitude: Option<f64>,
    /// Speed of the wind over the generated world, in m/s. Its direction follows from the seed.
    #[arg(long, default_value_t = 0.0)]
    wind: f64,
    /// Significant height of the waves on the sea, in metres, from 0 (calm) to 2. Hulls are tested
    /// up to 1.
    #[arg(long, default_value_t = 0.3, value_parser = waves, allow_hyphen_values = true)]
    waves: f64,
    /// Seconds a steering key takes to reach full lock. A gamepad stick is not affected.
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

fn main() -> Result<AppExit, Box<dyn std::error::Error>> {
    let options = Options::parse();
    let vehicle = match options.vehicle.as_str() {
        "car" => VehicleConfig::Car(CarConfig::standard()),
        "plane" => VehicleConfig::Plane(PlaneConfig::standard()),
        "boat" => VehicleConfig::Boat(BoatConfig::standard()),
        path => VehicleConfig::from_toml(&std::fs::read_to_string(path)?)?,
    };

    if matches!(vehicle, VehicleConfig::Boat(_)) && matches!(options.world, World::Proving) {
        return Err("a boat needs water, and the proving ground has none".into());
    }

    let scene = match options.world {
        World::Endless => {
            let world = EndlessWorld::new(options.seed)
                .with_wind(options.wind)
                .with_waves(options.waves);
            Scene::Endless(Arc::new(world))
        }
        World::Proving => Scene::Proving,
    };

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
        sky::SkyPlugin { hour: options.time },
        clouds::CloudsPlugin,
        proving::ProvingPlugin,
        terrain::TerrainPlugin,
        water::WaterPlugin,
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
