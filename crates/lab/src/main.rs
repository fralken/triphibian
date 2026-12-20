//! Headless runner: plays a scenario and writes the motion of its box as CSV.

mod scenario;

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;

use clap::Parser;

use crate::scenario::{Engine, Sample, Scenario};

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
    /// Output file. Standard output if omitted.
    #[arg(long)]
    out: Option<PathBuf>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let samples = scenario::run(args.scenario, args.engine, args.seconds)?;
    match args.out {
        Some(path) => write_csv(BufWriter::new(File::create(path)?), &samples)?,
        None => write_csv(BufWriter::new(io::stdout().lock()), &samples)?,
    }
    Ok(())
}

fn write_csv(mut out: impl Write, samples: &[Sample]) -> io::Result<()> {
    writeln!(out, "t,x,y,z,vx,vy,vz,qx,qy,qz,qw,wx,wy,wz")?;
    for s in samples {
        let (p, v, q, w) = (s.position, s.velocity, s.rotation, s.angular_velocity);
        writeln!(
            out,
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            s.time, p.x, p.y, p.z, v.x, v.y, v.z, q.x, q.y, q.z, q.w, w.x, w.y, w.z
        )?;
    }
    out.flush()
}
