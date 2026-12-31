//! Situations to simulate, each run by the simulator or by our own core.

use clap::ValueEnum;

use crate::boating;
use crate::driving::{self, CarSample};
use crate::flying::{self, PlaneSample};
use crate::hovering;
use triphibian_miniphysics::{Float, Plane, RigidBody, World};
use triphibian_sim::{
    BoatConfig, BuoyancyConfig, CarConfig, DQuat, DVec3, Floating, ForceModel, GRAVITY,
    HelicopterConfig, Obstacle, PlaneConfig, PlaneWorld, STEP, SeaWorld, Simulation, Surface,
    SurfaceKind, VehicleConfig, VehicleSpec, Waves,
};

const SEAPLANE: &str = include_str!("../../../assets/vehicles/seaplane.toml");
const JET: &str = include_str!("../../../assets/vehicles/jet.toml");
const HALF: DVec3 = DVec3::new(0.9, 0.35, 2.0);
const MASS: f64 = 1000.0;
const FRICTION: f64 = 0.5;
/// The waves of the water scenarios.
pub(crate) const WAVE_SEED: u64 = 42;
pub(crate) const WAVE_HEIGHT: f64 = 0.5;
/// The box of the water scenarios is sealed: it floats on a seventh of its height or so.
const FLOATING: BuoyancyConfig = BuoyancyConfig {
    share: 1.0,
    cells: [3, 2, 5],
    damping: 0.3,
    deadrise: 0.0,
    skin: 0.004,
    bow: None,
};

/// What happens in a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Scenario {
    /// A box thrown sideways from 100 m.
    FreeFall,
    /// A box resting on a 35 degree slope, which is steeper than friction can hold.
    Slope,
    /// A box spinning without gravity about its middle axis of inertia: it keeps flipping.
    Tumble,
    /// A box sliding at 25 m/s up a ramp and off its end. Simulator only.
    Ramp,
    /// A car starting at full throttle. Cars run in the simulator only.
    CarAccelerate,
    /// A car braking hard from 30 m/s.
    CarBrake,
    /// A car turning steadily at 15 m/s.
    CarTurn,
    /// A car pulling the handbrake in a turn at 22 m/s.
    CarSkid,
    /// A car jumping from a ramp at 18 m/s.
    CarJump,
    /// A car running into a wall at 15 m/s. The crashes are of a car with bodywork that dents.
    CrashWall,
    /// A car running into a pole at 20 m/s, in the middle of its nose.
    CrashPole,
    /// A car sliding on its roof from 20 m/s.
    RoofSlide,
    /// A plane taking off at full throttle. Planes run in the simulator only.
    PlaneTakeoff,
    /// A plane gliding with the engine off from 300 m.
    PlaneGlide,
    /// A seaplane taking off from a flat sea at full throttle.
    SeaplaneTakeoff,
    /// A jet taking off at full throttle.
    JetTakeoff,
    /// A helicopter that climbs, flies forwards and is let go. It runs in the simulator only.
    HelicopterHover,
    /// A box dropped, heeled, into a flat sea. Water scenarios run in the simulator only.
    FloatCalm,
    /// A box floating on waves of half a metre.
    FloatWaves,
    /// A motorboat starting at full throttle. Boats run in the simulator only.
    BoatRun,
    /// A motorboat putting the helm hard over at full speed.
    BoatTurn,
    /// A motorboat at full throttle with waves of half a metre on the beam.
    BoatWaves,
}

/// Which physics computes the motion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Engine {
    /// The simulator of the game, on Rapier.
    Rapier,
    /// Our own small core.
    Mini,
}

/// State of the vehicle at one instant.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub time: f64,
    pub position: DVec3,
    pub velocity: DVec3,
    pub rotation: DQuat,
    pub angular_velocity: DVec3,
    /// Present in car scenarios.
    pub car: Option<CarSample>,
    /// Present in plane scenarios.
    pub plane: Option<PlaneSample>,
}

/// Initial conditions, the same for both engines.
struct Setup {
    position: DVec3,
    rotation: DQuat,
    velocity: DVec3,
    angular_velocity: DVec3,
    gravity: DVec3,
    /// Tangent of the slope angle of the ground.
    gradient: f64,
}

impl Scenario {
    fn setup(self) -> Setup {
        let level = Setup {
            position: DVec3::new(0.0, HALF.y, 0.0),
            rotation: DQuat::IDENTITY,
            velocity: DVec3::ZERO,
            angular_velocity: DVec3::ZERO,
            gravity: DVec3::new(0.0, -GRAVITY, 0.0),
            gradient: 0.0,
        };
        match self {
            Self::FreeFall => Setup {
                position: DVec3::new(0.0, 100.0, 0.0),
                velocity: DVec3::new(5.0, 0.0, 0.0),
                ..level
            },
            Self::Slope => {
                let angle = 35.0_f64.to_radians();
                Setup {
                    position: DVec3::new(-angle.sin(), angle.cos(), 0.0) * HALF.y,
                    rotation: DQuat::from_rotation_z(angle),
                    gradient: angle.tan(),
                    ..level
                }
            }
            Self::Tumble => Setup {
                position: DVec3::new(0.0, 10.0, 0.0),
                angular_velocity: DVec3::new(5.0, 0.02, 0.02),
                gravity: DVec3::ZERO,
                ..level
            },
            Self::Ramp => Setup {
                velocity: DVec3::new(25.0, 0.0, 0.0),
                ..level
            },
            Self::FloatCalm => Setup {
                position: DVec3::new(0.0, 1.0, 0.0),
                rotation: DQuat::from_rotation_z(20.0_f64.to_radians()),
                ..level
            },
            Self::FloatWaves => Setup {
                position: DVec3::ZERO,
                ..level
            },
            // Vehicles have their own starting conditions.
            Self::CarAccelerate
            | Self::CarBrake
            | Self::CarTurn
            | Self::CarSkid
            | Self::CarJump
            | Self::CrashWall
            | Self::CrashPole
            | Self::RoofSlide
            | Self::PlaneTakeoff
            | Self::PlaneGlide
            | Self::SeaplaneTakeoff
            | Self::JetTakeoff
            | Self::HelicopterHover
            | Self::BoatRun
            | Self::BoatTurn
            | Self::BoatWaves => level,
        }
    }

    /// How long the reference result of the scenario lasts, in seconds: long enough to show the
    /// whole manoeuvre, and a whole number of quarters of a second.
    pub fn reference_seconds(self) -> f64 {
        match self {
            Self::FreeFall => 8.0,
            Self::Slope | Self::Ramp | Self::CrashWall | Self::CrashPole => 4.0,
            Self::Tumble | Self::CarBrake | Self::CarSkid | Self::CarJump | Self::RoofSlide => 6.0,
            Self::CarAccelerate | Self::CarTurn | Self::FloatCalm => 10.0,
            Self::PlaneTakeoff
            | Self::PlaneGlide
            | Self::JetTakeoff
            | Self::FloatWaves
            | Self::BoatRun
            | Self::BoatTurn
            | Self::BoatWaves => 20.0,
            Self::SeaplaneTakeoff | Self::HelicopterHover => 30.0,
        }
    }

    pub fn is_car(self) -> bool {
        matches!(
            self,
            Self::CarAccelerate | Self::CarBrake | Self::CarTurn | Self::CarSkid | Self::CarJump
        ) || self.is_crash()
    }

    /// A car scenario whose car has a shell.
    pub fn is_crash(self) -> bool {
        matches!(self, Self::CrashWall | Self::CrashPole | Self::RoofSlide)
    }

    pub fn is_plane(self) -> bool {
        matches!(
            self,
            Self::PlaneTakeoff | Self::PlaneGlide | Self::SeaplaneTakeoff | Self::JetTakeoff
        )
    }

    pub fn is_helicopter(self) -> bool {
        self == Self::HelicopterHover
    }

    pub fn is_boat(self) -> bool {
        matches!(self, Self::BoatRun | Self::BoatTurn | Self::BoatWaves)
    }

    pub fn is_water(self) -> bool {
        matches!(self, Self::FloatCalm | Self::FloatWaves)
    }

    /// The box is turned so that its length points along the run.
    fn half_extents(self) -> DVec3 {
        match self {
            Self::Ramp => DVec3::new(HALF.z, HALF.y, HALF.x),
            _ => HALF,
        }
    }
}

/// Runs a scenario and returns one sample per step, including the initial state. `vehicle`
/// replaces the standard car, plane, helicopter or boat in their scenarios.
pub fn run(
    scenario: Scenario,
    engine: Engine,
    seconds: f64,
    vehicle: Option<&VehicleConfig>,
) -> Result<Vec<Sample>, String> {
    if !(0.0..=3600.0).contains(&seconds) {
        return Err("the duration must be between 0 and 3600 seconds".into());
    }
    let fits = match vehicle {
        Some(VehicleConfig::Car(_)) => scenario.is_car(),
        Some(file @ VehicleConfig::Plane(_)) => {
            scenario.is_plane() && file.afloat() == (scenario == Scenario::SeaplaneTakeoff)
        }
        Some(VehicleConfig::Boat(_)) => scenario.is_boat(),
        Some(VehicleConfig::Helicopter(_)) => scenario.is_helicopter(),
        None => true,
    };
    if !fits {
        return Err("the vehicle file does not suit the scenario".into());
    }
    let steps = (seconds / STEP).round() as usize;
    let simulator_only = scenario == Scenario::Ramp
        || scenario.is_car()
        || scenario.is_plane()
        || scenario.is_helicopter()
        || scenario == Scenario::FloatWaves
        || scenario.is_boat();
    match engine {
        Engine::Mini if simulator_only => Err(
            "our core only knows boxes on planes and in calm water: run this with --engine rapier"
                .into(),
        ),
        Engine::Rapier if scenario.is_car() => {
            let car = match vehicle {
                Some(VehicleConfig::Car(car)) => car.clone(),
                _ => CarConfig::standard(),
            };
            Ok(driving::run(scenario, &car, steps))
        }
        Engine::Rapier if scenario.is_plane() => {
            let plane = match vehicle {
                Some(VehicleConfig::Plane(plane)) => plane.clone(),
                _ if scenario == Scenario::SeaplaneTakeoff => {
                    PlaneConfig::from_toml(SEAPLANE).expect("the shipped seaplane is valid")
                }
                _ if scenario == Scenario::JetTakeoff => {
                    PlaneConfig::from_toml(JET).expect("the shipped jet is valid")
                }
                _ => PlaneConfig::standard(),
            };
            Ok(flying::run(scenario, &plane, steps))
        }
        Engine::Rapier if scenario.is_helicopter() => {
            let helicopter = match vehicle {
                Some(VehicleConfig::Helicopter(helicopter)) => helicopter.clone(),
                _ => HelicopterConfig::standard(),
            };
            Ok(hovering::run(&helicopter, steps))
        }
        Engine::Rapier if scenario.is_boat() => {
            let boat = match vehicle {
                Some(VehicleConfig::Boat(boat)) => boat.clone(),
                _ => BoatConfig::standard(),
            };
            Ok(boating::run(scenario, &boat, steps))
        }
        Engine::Rapier => Ok(run_rapier(scenario, steps)),
        Engine::Mini => Ok(run_mini(scenario, steps)),
    }
}

fn run_rapier(scenario: Scenario, steps: usize) -> Vec<Sample> {
    let setup = scenario.setup();
    let surface = Surface {
        friction: FRICTION,
        kind: SurfaceKind::Grass,
    };
    let mut sim = if scenario.is_water() {
        let waves = match scenario {
            Scenario::FloatWaves => Waves::new(WAVE_SEED, WAVE_HEIGHT, DVec3::X),
            _ => Waves::CALM,
        };
        Simulation::new(SeaWorld { depth: 20.0, waves })
    } else {
        Simulation::new(PlaneWorld::sloped(setup.gradient, surface))
    };
    sim.set_gravity(setup.gravity);
    if scenario == Scenario::Ramp {
        let foot = DVec3::new(5.0, 0.0, 0.0);
        let angle = 12.0_f64.to_radians();
        sim.add_obstacle(Obstacle::ramp(foot, angle, 10.0, 6.0, surface));
    }
    let models: Vec<Box<dyn ForceModel>> = if scenario.is_water() {
        let half = scenario.half_extents();
        vec![Box::new(Floating::new(half, &FLOATING))]
    } else {
        Vec::new()
    };
    let vehicle = sim.spawn(VehicleSpec {
        models,
        friction: FRICTION,
        position: setup.position,
        rotation: setup.rotation,
        velocity: setup.velocity,
        angular_velocity: setup.angular_velocity,
        ..VehicleSpec::cuboid(scenario.half_extents(), MASS)
    });
    let sample = |sim: &Simulation| {
        let state = sim.state(vehicle);
        Sample {
            time: sim.time(),
            position: state.position,
            velocity: state.velocity,
            rotation: state.rotation,
            angular_velocity: state.angular_velocity,
            car: None,
            plane: None,
        }
    };
    let mut samples = vec![sample(&sim)];
    for _ in 0..steps {
        sim.step();
        samples.push(sample(&sim));
    }
    samples
}

fn run_mini(scenario: Scenario, steps: usize) -> Vec<Sample> {
    let setup = scenario.setup();
    let mut body = RigidBody::cuboid(scenario.half_extents(), MASS);
    body.position = setup.position;
    body.orientation = setup.rotation;
    body.velocity = setup.velocity;
    body.angular_velocity = setup.angular_velocity;
    let ground = Plane {
        normal: DVec3::new(-setup.gradient, 1.0, 0.0).normalize(),
        offset: 0.0,
        friction: FRICTION,
    };
    // In the water scenarios there is no ground, but the surface of the sea at the same height.
    let water = scenario.is_water().then(|| Float {
        half: scenario.half_extents(),
        cells: FLOATING.cells,
        damping: FLOATING.damping,
    });
    let mut world = World {
        gravity: setup.gravity,
        planes: if water.is_some() {
            vec![]
        } else {
            vec![ground]
        },
        bodies: vec![body],
        ..World::default()
    };
    let sample = |world: &World, step: usize| {
        let body = &world.bodies[0];
        Sample {
            time: step as f64 * STEP,
            position: body.position,
            velocity: body.velocity,
            rotation: body.orientation,
            angular_velocity: body.angular_velocity,
            car: None,
            plane: None,
        }
    };
    let mut samples = vec![sample(&world, 0)];
    for step in 1..=steps {
        if let Some(water) = &water {
            let body = &mut world.bodies[0];
            body.push(&water.pushes(body), STEP);
        }
        world.step(STEP);
        samples.push(sample(&world, step));
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scenario_runs_on_every_engine_that_supports_it() {
        for &scenario in Scenario::value_variants() {
            for &engine in Engine::value_variants() {
                match run(scenario, engine, 1.0, None) {
                    Ok(samples) => {
                        assert_eq!(samples.len(), 241);
                        assert!(samples.iter().all(|s| s.position.is_finite()));
                        assert_eq!(samples[240].car.is_some(), scenario.is_car());
                        assert_eq!(samples[240].plane.is_some(), scenario.is_plane());
                    }
                    Err(_) => {
                        assert_eq!(engine, Engine::Mini);
                        assert!(
                            scenario == Scenario::Ramp
                                || scenario.is_car()
                                || scenario.is_plane()
                                || scenario.is_helicopter()
                                || scenario == Scenario::FloatWaves
                                || scenario.is_boat()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn both_engines_agree_on_the_slope() {
        let end = |engine| run(Scenario::Slope, engine, 2.0, None).unwrap()[480].position;
        let (rapier, mini) = (end(Engine::Rapier), end(Engine::Mini));
        assert!(rapier.distance(mini) < 0.3, "{rapier} {mini}");
    }

    #[test]
    fn both_engines_agree_on_how_deep_a_box_floats() {
        let end = |engine| run(Scenario::FloatCalm, engine, 15.0, None).unwrap()[3600].position;
        let (rapier, mini) = (end(Engine::Rapier), end(Engine::Mini));
        assert!((rapier.y - mini.y).abs() < 0.01, "{rapier} {mini}");
    }

    #[test]
    fn the_box_takes_off_from_the_ramp() {
        let samples = run(Scenario::Ramp, Engine::Rapier, 3.0, None).unwrap();
        // The ramp ends about 15 m ahead and 2 m up.
        let flying = samples
            .iter()
            .any(|s| s.position.x > 20.0 && s.position.y > 2.0);
        assert!(flying, "the box never left the ramp");
        assert!(
            samples.last().unwrap().position.y < 1.0,
            "the box never came down"
        );
    }

    #[test]
    fn a_negative_duration_is_refused() {
        assert!(run(Scenario::Slope, Engine::Mini, -1.0, None).is_err());
    }

    #[test]
    fn a_vehicle_file_is_refused_where_it_does_not_belong() {
        let car = VehicleConfig::Car(CarConfig::standard());
        let plane = VehicleConfig::Plane(PlaneConfig::standard());
        assert!(run(Scenario::Slope, Engine::Rapier, 1.0, Some(&car)).is_err());
        assert!(run(Scenario::PlaneGlide, Engine::Rapier, 1.0, Some(&car)).is_err());
        assert!(run(Scenario::CarTurn, Engine::Rapier, 1.0, Some(&plane)).is_err());
        let boat = VehicleConfig::Boat(BoatConfig::standard());
        assert!(run(Scenario::BoatRun, Engine::Rapier, 1.0, Some(&boat)).is_ok());
        assert!(run(Scenario::BoatRun, Engine::Rapier, 1.0, Some(&car)).is_err());
        assert!(run(Scenario::CarTurn, Engine::Rapier, 1.0, Some(&boat)).is_err());
    }
}
