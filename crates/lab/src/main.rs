//! Headless runner: plays a scenario and writes the motion of its vehicle as CSV.

mod driving;
mod flying;
mod scenario;

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;

use clap::Parser;
use triphibian_sim::VehicleConfig;

use crate::driving::WHEELS;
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
    /// Vehicle description (TOML) for the car and plane scenarios. The standard one if omitted.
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
        Some(path) => write_csv(BufWriter::new(File::create(path)?), &samples)?,
        None => write_csv(BufWriter::new(io::stdout().lock()), &samples)?,
    }
    Ok(())
}

fn write_csv(mut out: impl Write, samples: &[Sample]) -> io::Result<()> {
    write!(out, "t,x,y,z,vx,vy,vz,qx,qy,qz,qw,wx,wy,wz")?;
    if samples.first().is_some_and(|s| s.car.is_some()) {
        write!(out, ",speed,gear,rpm,throttle,brake,steering,handbrake")?;
        for wheel in WHEELS {
            write!(
                out,
                ",load_{wheel},slip_ratio_{wheel},slip_angle_{wheel},spin_{wheel}"
            )?;
        }
    }
    if samples.first().is_some_and(|s| s.plane.is_some()) {
        write!(
            out,
            ",airspeed,angle_of_attack,lift,thrust,throttle,pitch,roll,yaw"
        )?;
    }
    writeln!(out)?;
    for s in samples {
        let (p, v, q, w) = (s.position, s.velocity, s.rotation, s.angular_velocity);
        write!(
            out,
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            s.time, p.x, p.y, p.z, v.x, v.y, v.z, q.x, q.y, q.z, q.w, w.x, w.y, w.z
        )?;
        if let Some(car) = &s.car {
            let c = car.controls;
            write!(
                out,
                ",{},{},{},{},{},{},{}",
                car.speed, car.gear, car.rpm, c.throttle, c.brake, c.steering, c.handbrake
            )?;
            for wheel in car.wheels {
                write!(
                    out,
                    ",{},{},{},{}",
                    wheel.load, wheel.slip_ratio, wheel.slip_angle, wheel.spin
                )?;
            }
        }
        if let Some(plane) = &s.plane {
            let c = plane.controls;
            write!(
                out,
                ",{},{},{},{},{},{},{},{}",
                plane.airspeed,
                plane.angle_of_attack,
                plane.lift,
                plane.thrust,
                c.throttle,
                c.pitch,
                c.roll,
                c.yaw
            )?;
        }
        writeln!(out)?;
    }
    out.flush()
}
