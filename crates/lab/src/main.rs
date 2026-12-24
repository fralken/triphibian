//! Headless runner: plays a scenario and writes the motion of its vehicle as CSV.

use std::fs::File;
use std::io::{self, BufWriter};
use std::path::PathBuf;

use clap::Parser;
use triphibian_lab::csv;
use triphibian_lab::scenario::{self, Engine, Scenario};
use triphibian_sim::VehicleConfig;

/// Run a physics scenario without graphics and record it as CSV.
#[derive(Parser)]
struct Args {
    /// What to simulate.
    scenario: Scenario,
    /// Which physics to use.
    #[arg(long, value_enum, default_value_t = Engine::Rapier)]
    engine: Engine,
    /// Simulated time, in seconds.
    #[arg(long, default_value_t = 4.0)]
    seconds: f64,
    /// Vehicle description (TOML) for the car, plane and boat scenarios. The standard one if omitted.
    #[arg(long)]
    vehicle: Option<PathBuf>,
    /// Output file. Standard output if omitted.
    #[arg(long)]
    out: Option<PathBuf>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let vehicle = match args.vehicle {
        Some(path) => Some(VehicleConfig::from_toml(&std::fs::read_to_string(path)?)?),
        None => None,
    };
    let samples = scenario::run(args.scenario, args.engine, args.seconds, vehicle.as_ref())?;
    match args.out {
        Some(path) => csv::write(BufWriter::new(File::create(path)?), &samples)?,
        None => csv::write(BufWriter::new(io::stdout().lock()), &samples)?,
    }
    Ok(())
}
