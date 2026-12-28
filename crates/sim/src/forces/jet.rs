//! A jet engine: it takes air in and throws it out faster.

use std::f64::consts::TAU;

use glam::DVec3;
use serde::Deserialize;
use triphibian_environment::AIR_DENSITY;

use super::model::same;
use crate::error::{finite, positive, require};
use crate::{Body, ConfigError, EngineTelemetry, ForceModel, Medium, MountId, Step};

/// A jet engine.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JetConfig {
    /// Thrust at full power with the aircraft standing still, in newtons.
    pub static_thrust: f64,
    /// Speed at which the air leaves the engine, in m/s. The thrust is gone at this airspeed.
    pub exhaust_speed: f64,
    /// Share of the thrust that is left with the throttle closed.
    pub idle_thrust: f64,
    /// Sets how long the engine takes from idle to full power: about this, in seconds.
    pub spool: f64,
    /// Engine speed with the throttle closed.
    pub idle_rpm: f64,
    /// Engine speed at full power.
    pub max_rpm: f64,
    /// Where the engine pushes, in hull coordinates.
    pub position: [f64; 3],
}

impl JetConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        require(&[(
            positive(&[
                self.static_thrust,
                self.exhaust_speed,
                self.spool,
                self.idle_rpm,
            ]) && (0.0..1.0).contains(&self.idle_thrust)
                && self.max_rpm.is_finite()
                && self.max_rpm >= self.idle_rpm
                && finite(&self.position),
            "a jet needs a positive thrust, exhaust speed and spool, and 0 <= idle_thrust < 1",
        )])
    }

    /// Thrust in newtons at a power from 0 to 1 and `speed` m/s of air coming from ahead.
    ///
    /// The engine pushes by how much faster it throws the air out than it came in.
    pub fn thrust(&self, power: f64, speed: f64) -> f64 {
        self.static_thrust * power * (1.0 - speed.max(0.0) / self.exhaust_speed).max(0.0)
    }
}

/// A jet engine pushing along the nose.
pub struct Jet {
    config: JetConfig,
    mount: Option<MountId>,
    /// Share of the full power it gives now: it follows the throttle slowly.
    power: f64,
}

impl Jet {
    /// Builds the engine described by `config`, idling.
    pub fn new(config: JetConfig) -> Self {
        Self {
            config,
            mount: None,
            power: config.idle_thrust,
        }
    }
}

impl ForceModel for Jet {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mount = Some(body.attach(DVec3::from_array(self.config.position)));
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let c = &self.config;
        let throttle = step.controls.throttle;
        let wanted = c.idle_thrust + (1.0 - c.idle_thrust) * throttle;
        // Slow to answer from idle, quicker once it turns fast.
        let change = step.dt / c.spool * (0.4 + 1.2 * self.power);
        self.power += (wanted - self.power).clamp(-change, change);

        let mount = self.mount.expect("attached at spawn");
        let state = step.body.mount(mount);
        let fluid = step.environment.fluid(state.position, step.time);
        let nose = state.rotation * DVec3::NEG_Z;
        let ahead = (state.velocity - fluid.flow).dot(nose);
        // Thinner air gives less push, and water none.
        let thrust = if fluid.medium == Medium::Air {
            c.thrust(self.power, ahead) * (fluid.density / AIR_DENSITY).min(1.0)
        } else {
            0.0
        };
        step.body.apply_force(mount, nose * thrust);

        let above_idle = (self.power - c.idle_thrust) / (1.0 - c.idle_thrust);
        let rpm = c.idle_rpm + (c.max_rpm - c.idle_rpm) * above_idle.max(0.0).sqrt();
        step.telemetry.engines.push(EngineTelemetry {
            speed: rpm * TAU / 60.0,
            thrust,
            gear: 0,
            throttle,
        });
    }

    fn reset(&mut self) {
        self.power = self.config.idle_thrust;
    }

    fn take_over(&mut self, before: &dyn ForceModel) {
        if let Some(before) = same::<Self>(before) {
            self.power = before.power;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Controls, DQuat, Environment, PlaneWorld, STEP, SeaWorld, Simulation, Surface, SurfaceKind,
        VehicleSpec, Waves,
    };

    const CONFIG: JetConfig = JetConfig {
        static_thrust: 17_000.0,
        exhaust_speed: 600.0,
        idle_thrust: 0.03,
        spool: 3.0,
        idle_rpm: 9000.0,
        max_rpm: 17_000.0,
        position: [0.0; 3],
    };

    /// The engine on a hull so heavy that it hardly moves, at `height` and `speed` towards -z, and
    /// the thrust after each step at a throttle.
    fn thrusts(
        world: impl Environment + 'static,
        height: f64,
        speed: f64,
        throttle: f64,
        seconds: f64,
    ) -> Vec<f64> {
        let mut sim = Simulation::new(world);
        sim.set_gravity(DVec3::ZERO);
        let hull = sim.spawn(VehicleSpec {
            position: DVec3::Y * height,
            rotation: DQuat::IDENTITY,
            velocity: DVec3::NEG_Z * speed,
            models: vec![Box::new(Jet::new(CONFIG))],
            ..VehicleSpec::cuboid(DVec3::ONE, 1e9)
        });
        sim.set_controls(
            hull,
            Controls {
                throttle,
                ..Controls::default()
            },
        );
        (0..(seconds / STEP) as usize)
            .map(|_| {
                sim.step();
                sim.telemetry(hull).engines[0].thrust
            })
            .collect()
    }

    fn land() -> PlaneWorld {
        PlaneWorld::flat(Surface {
            friction: 1.0,
            kind: SurfaceKind::Asphalt,
        })
    }

    #[test]
    fn it_pushes_by_how_much_faster_the_air_goes_out() {
        let full = |speed| *thrusts(land(), 100.0, speed, 1.0, 5.0).last().unwrap();
        assert!((full(0.0) - 17_000.0).abs() < 1.0, "{}", full(0.0));
        assert!((full(150.0) - 0.75 * 17_000.0).abs() < 1.0);
        assert!((full(300.0) - 0.5 * 17_000.0).abs() < 1.0);
        assert_eq!(CONFIG.thrust(1.0, 700.0), 0.0);
        let idle = thrusts(land(), 100.0, 0.0, 0.0, 1.0);
        assert!(idle.iter().all(|t| (t - 510.0).abs() < 1e-6));
    }

    #[test]
    fn it_does_nothing_in_water() {
        let sea = SeaWorld {
            depth: 50.0,
            waves: Waves::CALM,
        };
        assert!(thrusts(sea, -20.0, 0.0, 1.0, 1.0).iter().all(|t| *t == 0.0));
    }

    #[test]
    fn it_takes_three_seconds_to_full_power_most_of_them_near_idle() {
        let run = thrusts(land(), 100.0, 0.0, 1.0, 5.0);
        let until = |share: f64| {
            let reached = run.iter().position(|t| *t >= share * 17_000.0 * 0.999);
            reached.expect("it gets there") as f64 * STEP
        };
        let (half, full) = (until(0.5), until(1.0));
        println!("half power after {half:.2} s, full after {full:.2} s");
        assert!((2.8..3.6).contains(&full), "{full}");
        assert!(half > 0.6 * full, "{half} of {full}");
    }
}
