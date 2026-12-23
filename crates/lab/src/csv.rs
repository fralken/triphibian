//! The record of a run, as CSV: one row per sample.

use std::io::{self, Write};

use crate::driving::WHEELS;
use crate::scenario::Sample;

/// Writes the samples as CSV, with a header row. The columns of a car or a plane follow those of
/// the hull. Numbers are written in full, so that a file read back gives the same bits.
pub fn write(mut out: impl Write, samples: &[Sample]) -> io::Result<()> {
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
