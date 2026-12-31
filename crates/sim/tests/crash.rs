//! Crashes of vehicles whose bodywork dents.
//!
//! Run with `--nocapture` to see the measured values.

use triphibian_sim::{
    Controls, DQuat, DVec3, Environment, Fluid, GRAVITY, Obstacle, PlaneWorld, SEA_LEVEL, STEP,
    Simulation, Solid, Surface, SurfaceKind, VehicleConfig, VehicleId, VehicleSpec,
};

const CAR: &str = include_str!("../../../assets/vehicles/car.toml");
const PLANE: &str = include_str!("../../../assets/vehicles/plane.toml");
const BOAT: &str = include_str!("../../../assets/vehicles/boat.toml");
const TRAWLER: &str = include_str!("../../../assets/vehicles/trawler.toml");

const ASPHALT: Surface = Surface {
    friction: 0.9,
    kind: SurfaceKind::Asphalt,
};
const STEEL: Surface = Surface {
    friction: 0.6,
    kind: SurfaceKind::Metal,
};

/// What stands in the way, its face this far from the origin.
const DISTANCE: f64 = 5.0;

#[derive(Clone, Copy, Debug)]
enum Target {
    Wall,
    Pole,
    /// Covers the right half of the front.
    HalfWall,
}

impl Target {
    fn obstacle(self) -> Obstacle {
        let (half_extents, x) = match self {
            Self::Wall => (DVec3::new(6.0, 5.0, 1.0), 0.0),
            Self::Pole => (DVec3::new(0.15, 5.0, 0.15), 0.0),
            Self::HalfWall => (DVec3::new(3.0, 5.0, 1.0), 3.0),
        };
        Obstacle {
            shape: Solid::Box(half_extents),
            position: DVec3::new(x, 0.0, -DISTANCE - half_extents.z),
            rotation: DQuat::IDENTITY,
            surface: STEEL,
        }
    }
}

/// What came out of a crash.
struct Crash {
    /// Largest deceleration of the core, in g.
    peak: f64,
    /// Highest speed away from the target.
    rebound: f64,
    /// Least upward part of the vertical axis of the vehicle: 1 is upright, -1 on its roof.
    upright: f64,
    /// How far the most forward point of the shell or of the middle went, along -z.
    reached: f64,
    /// Rest place and displacement of each node, at the end.
    nodes: Vec<(DVec3, DVec3)>,
    half_length: f64,
}

impl Crash {
    /// The largest displacement of the nodes chosen by their rest place.
    fn dent(&self, chosen: impl Fn(DVec3) -> bool) -> f64 {
        self.nodes
            .iter()
            .filter(|(rest, _)| chosen(*rest))
            .map(|(_, moved)| moved.length())
            .fold(0.0, f64::max)
    }

    fn nose(&self) -> f64 {
        self.dent(|rest| rest.z < -0.99 * self.half_length)
    }
}

/// Where the nodes of a shell are in the world.
fn nodes_in_world(sim: &Simulation, id: VehicleId) -> Vec<DVec3> {
    let state = sim.state(id);
    let dents = sim.dents(id).expect("a shell");
    dents
        .rest
        .iter()
        .zip(&dents.moved)
        .map(|(rest, moved)| state.position + state.rotation * (*rest + *moved))
        .collect()
}

fn with_shell(text: &str, ground: DVec3, rotation: DQuat, velocity: DVec3) -> VehicleSpec {
    let config = VehicleConfig::from_toml(text).expect("a sound file");
    VehicleSpec {
        shell: config.shell(),
        velocity,
        ..config.vehicle(ground, rotation)
    }
}

fn crash(text: &str, target: Target, speed: f64) -> Crash {
    let mut sim = Simulation::new(PlaneWorld::flat(ASPHALT));
    sim.add_obstacle(target.obstacle());
    let velocity = DVec3::NEG_Z * speed;
    let spec = with_shell(text, DVec3::ZERO, DQuat::IDENTITY, velocity);
    let half_length = spec.half_extents.z;
    let id = sim.spawn(spec);
    let mut result = Crash {
        peak: 0.0,
        rebound: 0.0,
        upright: 1.0,
        reached: 0.0,
        nodes: Vec::new(),
        half_length,
    };
    let mut last = sim.state(id).velocity;
    for _ in 0..(4.0 / STEP) as usize {
        sim.step();
        let state = sim.state(id);
        assert!(state.position.is_finite() && state.velocity.is_finite());
        result.peak = result
            .peak
            .max((state.velocity - last).length() / STEP / GRAVITY);
        last = state.velocity;
        result.rebound = result.rebound.max(state.velocity.z);
        result.upright = result.upright.min((state.rotation * DVec3::Y).y);
        for point in nodes_in_world(&sim, id) {
            assert!(point.is_finite());
            result.reached = result.reached.max(-point.z);
        }
        result.reached = result.reached.max(-state.position.z);
    }
    let dents = sim.dents(id).expect("a shell");
    result.nodes = dents.rest.iter().copied().zip(dents.moved).collect();
    println!(
        "{target:?} at {speed} m/s: peak {:.0} g, back at {:.2} m/s, upright {:.2}, nose {:.3} m",
        result.peak,
        result.rebound,
        result.upright,
        result.nose()
    );
    result
}

/// The same for several speeds, side by side.
fn crashes(text: &'static str, target: Target, speeds: &[f64]) -> Vec<Crash> {
    std::thread::scope(|scope| {
        let runs: Vec<_> = speeds
            .iter()
            .map(|speed| scope.spawn(move || crash(text, target, *speed)))
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    })
}

#[test]
fn a_light_knock_leaves_no_mark() {
    assert!(crash(CAR, Target::Wall, 3.0).dent(|_| true) < 0.01);
}

#[test]
fn a_harder_blow_leaves_a_deeper_dent() {
    let dents: Vec<f64> = crashes(CAR, Target::Wall, &[5.0, 10.0, 15.0, 20.0, 25.0])
        .iter()
        .map(Crash::nose)
        .collect();
    assert!(dents.windows(2).all(|d| d[0] < d[1]), "{dents:?}");
}

#[test]
fn the_nose_takes_a_crash_at_fifteen_metres_a_second() {
    let crash = crash(CAR, Target::Wall, 15.0);
    assert!(crash.peak < 60.0, "{} g", crash.peak);
    assert!((0.2..0.6).contains(&crash.nose()), "{} m", crash.nose());
    // The middle, which the core holds, and the tail stay as they were.
    let held = crash.dent(|rest| rest.z.abs() < 0.47 * crash.half_length);
    assert!(held < 0.01, "the middle moved by {held} m");
    let tail = crash.dent(|rest| rest.z > 0.9 * crash.half_length);
    assert!(tail < 0.05, "the tail moved by {tail} m");
}

#[test]
fn a_pole_goes_in_where_it_hits() {
    let crash = crash(CAR, Target::Pole, 20.0);
    let front = |rest: DVec3| rest.z < -0.99 * crash.half_length;
    let middle = crash.dent(|rest| front(rest) && rest.x == 0.0);
    let sides = crash.dent(|rest| front(rest) && rest.x != 0.0);
    assert!(middle > 1.5 * sides, "middle {middle} m, sides {sides} m");
}

#[test]
fn half_a_wall_goes_in_on_its_side() {
    let crash = crash(CAR, Target::HalfWall, 15.0);
    let front = |rest: DVec3| rest.z < -0.99 * crash.half_length;
    let hit = crash.dent(|rest| front(rest) && rest.x > 0.0);
    let spared = crash.dent(|rest| front(rest) && rest.x < 0.0);
    assert!(hit > 1.2 * spared, "hit {hit} m, spared {spared} m");
}

/// Up to 40 m/s the front wheels end up where the wall is, and must not climb it from inside.
#[test]
fn a_wall_neither_throws_the_car_back_nor_turns_it_over() {
    let speeds = [3.0, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0];
    for (crash, speed) in crashes(CAR, Target::Wall, &speeds).iter().zip(speeds) {
        assert!(crash.upright > 0.8, "at {speed} m/s: {}", crash.upright);
        // Below the speed that dents it the bodywork springs back.
        let share = if speed < 10.0 { 0.6 } else { 1.0 / 3.0 };
        assert!(
            crash.rebound < share * speed,
            "came at {speed} m/s, left at {}",
            crash.rebound
        );
        let through = crash.reached - DISTANCE;
        assert!(through < 0.05, "at {speed} m/s {through} m into the wall");
    }
}

#[test]
fn nothing_goes_through_the_ground() {
    for turn in [0.0, std::f64::consts::PI, std::f64::consts::FRAC_PI_2] {
        let mut sim = Simulation::new(PlaneWorld::flat(ASPHALT));
        let id = sim.spawn(with_shell(
            CAR,
            DVec3::Y * 6.0,
            DQuat::from_rotation_z(turn),
            DVec3::new(0.0, -50.0, -5.0),
        ));
        let mut lowest: f64 = 0.0;
        for _ in 0..720 {
            sim.step();
            let centre = sim.state(id).position.y;
            assert!(centre > 0.0, "turned by {turn}: the centre is at {centre}");
            for point in nodes_in_world(&sim, id) {
                lowest = lowest.min(point.y);
            }
        }
        println!("turned by {turn:.2}: down to {lowest:.3} m");
        assert!(lowest > -0.1, "turned by {turn}: a node went to {lowest}");
    }
}

#[test]
fn a_plane_can_hit_a_wall() {
    let crash = crash(PLANE, Target::Wall, 15.0);
    assert!(crash.nose() > 0.1);
    assert!(crash.reached - DISTANCE < 0.05);
}

/// Water that gets shallower towards -z and ends on a beach.
struct Beach;

impl Environment for Beach {
    fn height(&self, _x: f64, z: f64) -> f64 {
        SEA_LEVEL - (0.15 * (z + 30.0)).clamp(-3.0, 4.0)
    }

    fn surface(&self, _x: f64, _z: f64) -> Surface {
        Surface {
            friction: 0.6,
            kind: SurfaceKind::Sand,
        }
    }

    fn water_level(&self, x: f64, z: f64, _time: f64) -> Option<f64> {
        (self.height(x, z) < SEA_LEVEL).then_some(SEA_LEVEL)
    }

    fn highest_water(&self) -> f64 {
        SEA_LEVEL
    }

    fn fluid(&self, point: DVec3, time: f64) -> Fluid {
        match self.water_level(point.x, point.z, time) {
            Some(level) if point.y < level => Fluid::water(DVec3::ZERO),
            _ => Fluid::STILL_AIR,
        }
    }
}

/// What is drawn of a boat ashore must be seen to touch the sand.
#[test]
fn a_boat_ashore_lies_on_what_is_drawn() {
    // The trawler lies on its bottom, the motorboat on its bow and the tip of its engine's leg.
    let tip = DVec3::new(0.0, -0.84, 2.5);
    for (text, stern) in [(BOAT, Some(tip)), (TRAWLER, None)] {
        let config = VehicleConfig::from_toml(text).expect("a sound file");
        let half = DVec3::from_array(config.half_extents());
        let mut sim = Simulation::new(Beach);
        let id = sim.spawn(VehicleSpec {
            velocity: DVec3::NEG_Z * 12.0,
            ..config.damageable(DVec3::NEG_Z * 10.0, DQuat::IDENTITY)
        });
        for _ in 0..(10.0 / STEP) as usize {
            sim.step();
        }
        let state = sim.state(id);
        let bow = DVec3::new(0.0, -half.y, -half.z);
        let stern = stern.unwrap_or(DVec3::new(0.0, -half.y, half.z));
        for point in [bow, stern] {
            let place = state.position + state.rotation * point;
            let gap = place.y - Beach.height(place.x, place.z);
            println!("{point} is {:.1} cm over the sand", gap * 100.0);
            assert!((-0.03..0.01).contains(&gap), "{point}: {gap} m");
        }
    }
}

#[test]
fn a_boat_can_run_aground() {
    let mut sim = Simulation::new(Beach);
    let id = sim.spawn(with_shell(
        BOAT,
        DVec3::ZERO,
        DQuat::IDENTITY,
        DVec3::NEG_Z * 17.0,
    ));
    let mut landed_at = None;
    for _ in 0..(12.0 / STEP) as usize {
        sim.set_controls(
            id,
            Controls {
                throttle: if landed_at.is_none() { 1.0 } else { 0.0 },
                ..Controls::default()
            },
        );
        sim.step();
        let state = sim.state(id);
        assert!(state.position.is_finite() && state.velocity.is_finite());
        if landed_at.is_none() && state.position.z < -27.0 {
            landed_at = Some(state.velocity.length());
        }
        let floor = Beach.height(state.position.x, state.position.z);
        assert!(state.position.y > floor, "the boat is under the beach");
    }
    let state = sim.state(id);
    println!(
        "aground at {landed_at:.1?} m/s, ends {:.1} m along, {:.2} m/s",
        -state.position.z,
        state.velocity.length()
    );
    assert!(landed_at.is_some_and(|speed| speed > 8.0), "too slow");
    assert!((state.rotation * DVec3::Y).y > 0.5, "the boat turned over");
}
