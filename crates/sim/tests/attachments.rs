//! Wheels, wings and tails that hit things, and bend when they are hit too hard.

use triphibian_sim::{
    Controls, DQuat, DVec3, EndlessWorld, GRAVITY, Impact, Obstacle, PlaneWorld, STEP, SeaWorld,
    Simulation, Solid, Surface, SurfaceKind, VehicleConfig, VehicleId, VehicleSpec, VehicleState,
    Waves,
};

const ASPHALT: Surface = Surface {
    friction: 1.0,
    kind: SurfaceKind::Asphalt,
};
const STEEL: Surface = Surface {
    friction: 0.6,
    kind: SurfaceKind::Metal,
};

/// Attachments of the plane: the legs come first.
const LEFT_LEG: usize = 1;
const RIGHT_LEG: usize = 2;
const RIGHT_WING: usize = 3;
const LEFT_WING: usize = 4;
/// And of the car.
const RIGHT_FRONT: usize = 1;

fn config(name: &str) -> VehicleConfig {
    let path = format!("../../assets/vehicles/{name}.toml");
    let text = std::fs::read_to_string(path).expect("a shipped vehicle");
    VehicleConfig::from_toml(&text).expect("a sound file")
}

/// A vehicle that can be damaged, or one that cannot.
fn vehicle(name: &str, sound: bool, ground: DVec3, rotation: DQuat) -> VehicleSpec {
    let config = config(name);
    if sound {
        config.damageable(ground, rotation)
    } else {
        config.vehicle(ground, rotation)
    }
}

/// A post or kerb on the ground, whose near face is `ahead` metres in front of the origin.
fn block(x: f64, ahead: f64, half_extents: DVec3) -> Obstacle {
    Obstacle {
        shape: Solid::Box(half_extents),
        position: DVec3::new(x, half_extents.y, -ahead - half_extents.z),
        rotation: DQuat::IDENTITY,
        surface: STEEL,
    }
}

fn post(x: f64, height: f64) -> Obstacle {
    block(x, 6.0, DVec3::new(0.1, height / 2.0, 0.1))
}

fn degrees(bend: DQuat) -> f64 {
    bend.angle_between(DQuat::IDENTITY).to_degrees()
}

/// How far each attachment is bent, in degrees.
fn bent(sim: &Simulation, id: VehicleId) -> Vec<f64> {
    sim.bends(id).into_iter().map(degrees).collect()
}

struct Crash {
    sim: Simulation,
    id: VehicleId,
    /// Greatest change of velocity in a step, in g.
    peak: f64,
    impacts: Vec<Impact>,
}

impl Crash {
    fn state(&self) -> VehicleState {
        self.sim.state(self.id)
    }

    /// How far each attachment is bent, in degrees.
    fn bent(&self) -> Vec<f64> {
        bent(&self.sim, self.id)
    }

    /// Whether only this attachment is bent.
    fn only(&self, index: usize) -> bool {
        let bent = self.bent();
        (0..bent.len()).all(|i| (bent[i] > 0.0) == (i == index))
    }
}

fn run(mut sim: Simulation, id: VehicleId, seconds: f64) -> Crash {
    let mut peak = 0.0_f64;
    let mut last = sim.state(id).velocity;
    for _ in 0..(seconds / STEP) as usize {
        sim.step();
        let state = sim.state(id);
        assert!(state.position.is_finite() && state.velocity.is_finite());
        peak = peak.max((state.velocity - last).length() / STEP / GRAVITY);
        last = state.velocity;
    }
    let impacts = sim.take_impacts(id);
    Crash {
        sim,
        id,
        peak,
        impacts,
    }
}

/// Straight ahead on a flat road with these things on it.
fn hit(name: &str, speed: f64, things: &[Obstacle]) -> Crash {
    let mut sim = Simulation::new(PlaneWorld::flat(ASPHALT));
    for thing in things {
        sim.add_obstacle(*thing);
    }
    let id = sim.spawn(VehicleSpec {
        velocity: DVec3::NEG_Z * speed,
        ..vehicle(name, true, DVec3::ZERO, DQuat::IDENTITY)
    });
    let crash = run(sim, id, 3.0);
    println!(
        "{name} at {speed} m/s: {:.1} g, bent {:.1?}",
        crash.peak,
        crash.bent()
    );
    crash
}

#[test]
fn a_pole_bends_the_wing_it_meets_and_does_not_stop_the_plane_dead() {
    let pole = post(3.0, 6.0);
    let mut last = 0.0;
    for (speed, bends) in [(8.0, 4.0..12.0), (15.0, 18.0..30.0), (30.0, 40.0..60.0)] {
        let crash = hit("plane", speed, &[pole]);
        assert!(crash.peak < 20.0, "{} g", crash.peak);
        // The tail may brush the pole as the plane turns about it.
        assert!(crash.bent()[..RIGHT_WING].iter().all(|b| *b == 0.0));
        assert_eq!(crash.bent()[LEFT_WING], 0.0);
        let wing = crash.bent()[RIGHT_WING];
        assert!(
            bends.contains(&wing) && wing > last,
            "{wing} degrees at {speed}"
        );
        last = wing;
        // Backwards, about a vertical axis: the tip of the right wing goes to +z.
        let tip = crash.sim.bends(crash.id)[RIGHT_WING] * DVec3::X;
        assert!(tip.z > 0.0 && tip.z > 3.0 * tip.y.abs(), "{tip}");
    }
}

#[test]
fn a_post_bends_the_wheel_it_meets() {
    let leg = hit("plane", 15.0, &[post(1.3, 0.7)]);
    assert!(leg.peak < 20.0 && leg.only(RIGHT_LEG), "{:?}", leg.bent());
    assert!(leg.bent()[RIGHT_LEG] > 40.0, "{:?}", leg.bent());
    for height in [0.35, 2.0] {
        let wheel = hit("car", 10.0, &[post(0.78, height)]);
        assert!(wheel.peak < 20.0, "{} g", wheel.peak);
        assert!(wheel.bent()[RIGHT_FRONT] > 15.0, "{:?}", wheel.bent());
        // It is told as well: the only thing of steel is the post.
        assert!(
            wheel
                .impacts
                .iter()
                .any(|i| i.surface == STEEL && i.impulse > 100.0)
        );
    }
}

#[test]
fn low_kerbs_are_climbed_as_before() {
    for height in [0.15, 0.25] {
        for speed in [5.0, 15.0] {
            let kerb = block(0.0, 6.0, DVec3::new(5.0, height / 2.0, 20.0));
            let crash = hit("car", speed, &[kerb]);
            assert!(crash.bent().iter().all(|b| *b == 0.0), "{:?}", crash.bent());
            assert!(crash.state().position.z < -8.0, "it stopped");
        }
    }
}

#[test]
fn a_vehicle_that_touches_nothing_moves_as_one_that_cannot_bend() {
    let drive = |name: &str, attachments: bool, world: bool| {
        let mut sim = if world {
            Simulation::new(EndlessWorld::new(42))
        } else {
            Simulation::new(PlaneWorld::flat(ASPHALT))
        };
        let (x, z) = if world { (300.0, 200.0) } else { (0.0, 0.0) };
        let ground = DVec3::new(x, sim.environment().height(x, z) + 0.3, z);
        // The bodywork is there in both: it is only the attachments that are compared.
        let shell = config(name).shell();
        let id = sim.spawn(VehicleSpec {
            shell,
            ..vehicle(name, attachments, ground, DQuat::IDENTITY)
        });
        let mut path = Vec::new();
        for i in 0..(10.0 / STEP) as usize {
            let steering = 0.5 * (i as f64 * STEP * 0.7).sin();
            sim.set_controls(
                id,
                Controls {
                    throttle: 0.7,
                    steering,
                    ..Controls::default()
                },
            );
            sim.step();
            path.push(sim.state(id));
        }
        path
    };
    std::thread::scope(|scope| {
        for (name, world) in [
            ("car", false),
            ("car", true),
            ("offroader", true),
            ("plane", false),
            ("jet", false),
        ] {
            scope.spawn(move || {
                let (rigid, bending) = (drive(name, false, world), drive(name, true, world));
                assert!(rigid == bending, "{name}: another path");
            });
        }
    });
}

#[test]
fn the_same_crash_twice_ends_the_same() {
    let plane = || hit("plane", 30.0, &[post(3.0, 6.0)]).state();
    assert_eq!(plane(), plane());
    let car = || hit("car", 20.0, &[post(0.78, 2.0)]).state();
    assert_eq!(car(), car());
}

/// A plane that comes down at `sink` m/s, banked by `bank` degrees.
fn land(name: &str, sink: f64, bank: f64, height: f64) -> Crash {
    let mut sim = Simulation::new(PlaneWorld::flat(ASPHALT));
    let rotation = DQuat::from_rotation_z(bank.to_radians());
    let speed = if name == "jet" { 70.0 } else { 28.0 };
    let id = sim.spawn(VehicleSpec {
        velocity: DVec3::new(0.0, -sink, -speed),
        ..vehicle(name, true, DVec3::Y * height, rotation)
    });
    let crash = run(sim, id, 4.0);
    println!(
        "{name} down at {sink} m/s, bank {bank}: {:.1} g, bent {:.1?}",
        crash.peak,
        crash.bent()
    );
    crash
}

#[test]
fn a_hard_landing_bends_nothing() {
    for name in ["plane", "biplane", "jet"] {
        for sink in [3.0, 5.0] {
            let crash = land(name, sink, 0.0, 0.4);
            assert!(
                crash.bent().iter().all(|b| *b == 0.0),
                "{name}: {:?}",
                crash.bent()
            );
        }
    }
}

#[test]
fn a_wing_tip_that_touches_gives_a_little_and_does_not_jerk_the_plane() {
    for (sink, bank) in [(2.0, 25.0), (5.0, 35.0)] {
        let crash = land("plane", sink, bank, 3.6);
        assert!(crash.peak < 20.0, "{} g", crash.peak);
        assert!(crash.bent()[LEFT_WING] < 3.0, "{:?}", crash.bent());
        assert_eq!(crash.bent()[LEFT_LEG].max(crash.bent()[RIGHT_LEG]), 0.0);
    }
}

#[test]
fn a_bent_wheel_is_where_it_hangs_until_it_is_repaired() {
    let mut crash = hit("car", 10.0, &[post(0.78, 0.35)]);
    let (id, bend) = (crash.id, crash.sim.bends(crash.id)[RIGHT_FRONT]);
    let sim = &mut crash.sim;
    let wheel = sim.telemetry(id).wheels[RIGHT_FRONT];
    let top = DVec3::new(0.78, -0.1, -1.35);
    assert!(wheel.strut.angle_between(bend) < 1e-6);
    let along = (wheel.hub - top).normalize();
    assert!((along - bend * DVec3::NEG_Y).length() < 1e-9, "{along}");

    // Put back on its wheels it stays bent, repaired it is straight.
    sim.place(id, DVec3::Y * 0.8, DQuat::IDENTITY);
    assert_eq!(sim.bends(id)[RIGHT_FRONT], bend);
    sim.step();
    sim.repair(id);
    sim.step();
    assert!(bent(sim, id).iter().all(|b| *b == 0.0));
    let straight = sim.telemetry(id).wheels[RIGHT_FRONT].hub;
    assert_eq!((straight.x, straight.z), (top.x, top.z));
}

#[test]
fn a_bent_wheel_rolls_on_the_ground_and_not_in_it() {
    for (name, x, speed, index) in [
        ("car", 0.75, 10.0, RIGHT_FRONT),
        ("plane", 1.3, 12.0, RIGHT_LEG),
        ("plane", 1.3, 15.0, RIGHT_LEG),
    ] {
        let crash = hit(
            name,
            speed,
            &[post(x, if name == "car" { 0.35 } else { 0.7 })],
        );
        assert!(crash.bent()[index] > 20.0, "{:?}", crash.bent());
        let state = crash.state();
        let wheels = &crash.sim.telemetry(crash.id).wheels;
        for (at, wheel) in wheels.iter().enumerate() {
            let hub = state.position + state.rotation * wheel.hub;
            println!("{name} {at}: hub at {:.3}, radius {}", hub.y, wheel.radius);
            let Some(contact) = wheel.contact else {
                assert!(hub.y > wheel.radius - 0.01, "{name} {at} is in the ground");
                continue;
            };
            assert!((hub.y - wheel.radius).abs() < 0.02, "{name} {at}");
            // It touches under its hub, but for the tilt of the hull and the way of one step.
            let aside = (contact.point - hub).with_y(0.0).length();
            assert!(aside < 0.07, "{name} {at} touches {aside} m from its hub");
        }
    }
}

#[test]
fn another_vehicle_in_the_place_of_a_bent_one_is_straight() {
    let mut crash = hit("plane", 30.0, &[post(3.0, 6.0)]);
    let other = vehicle("plane", true, DVec3::ZERO, DQuat::IDENTITY);
    crash.sim.replace(crash.id, other);
    crash.sim.step();
    assert!(crash.bent().iter().all(|b| *b == 0.0));
}

#[test]
fn a_nose_that_meets_a_wall_is_dented_as_if_there_were_no_propeller() {
    let into_wall = |name: &str, solid: bool| {
        let mut sim = Simulation::new(PlaneWorld::flat(ASPHALT));
        sim.add_obstacle(block(0.0, 6.0, DVec3::new(8.0, 5.0, 1.0)));
        let sound = vehicle(name, solid, DVec3::ZERO, DQuat::IDENTITY);
        let id = sim.spawn(VehicleSpec {
            shell: config(name).shell(),
            velocity: DVec3::NEG_Z * 15.0,
            ..sound
        });
        let crash = run(sim, id, 2.0);
        println!("{name} into a wall, solid {solid}: {:.0} g", crash.peak);
        crash.peak
    };
    for name in ["plane", "seaplane"] {
        let (without, with) = (into_wall(name, false), into_wall(name, true));
        assert!(with < 1.2 * without, "{name}: {with} g, not {without}");
    }
}

const SHIPPED: [&str; 12] = [
    "car",
    "van",
    "offroader",
    "amphibian",
    "plane",
    "biplane",
    "seaplane",
    "jet",
    "boat",
    "trawler",
    "helicopter",
    "seacopter",
];

/// Some seconds of ordinary use after coming down at `sink` m/s, on land or on the sea where the vehicle
/// belongs.
fn use_it(name: &str, damageable: bool, sink: f64) -> (Vec<VehicleState>, Vec<f64>) {
    let config = config(name);
    let mut sim = if config.afloat() {
        Simulation::new(SeaWorld {
            depth: 30.0,
            waves: Waves::CALM,
        })
    } else {
        Simulation::new(PlaneWorld::flat(ASPHALT))
    };
    let id = sim.spawn(VehicleSpec {
        shell: config.shell(),
        velocity: DVec3::NEG_Y * sink,
        ..vehicle(name, damageable, DVec3::Y * 0.2 * sink, DQuat::IDENTITY)
    });
    let mut path = Vec::new();
    for i in 0..(10.0 / STEP) as usize {
        let time = i as f64 * STEP;
        // Two seconds to settle, then on its way with some turns.
        let throttle = if time < 2.0 { 0.0 } else { 0.8 };
        let steering = if time < 2.0 { 0.0 } else { 0.4 * time.sin() };
        sim.set_controls(
            id,
            Controls {
                throttle,
                steering,
                ..Controls::default()
            },
        );
        sim.step();
        path.push(sim.state(id));
    }
    (path, bent(&sim, id))
}

#[test]
fn no_shipped_vehicle_bends_in_ordinary_use() {
    std::thread::scope(|scope| {
        for name in SHIPPED {
            scope.spawn(move || {
                for sink in [0.0, 3.0] {
                    let (path, bent) = use_it(name, true, sink);
                    assert!(bent.iter().all(|b| *b == 0.0), "{name}, {sink}: {bent:?}");
                    assert_eq!(bent.is_empty(), ["boat", "trawler"].contains(&name));
                    // Nothing it has touches anything: it goes where one that cannot bend goes. Not to
                    // the bit, because the engine may round the centre of mass of a body with
                    // more colliders otherwise. The biplane drags a wing tip in its turns.
                    if name != "biplane" {
                        let rigid = use_it(name, false, sink).0;
                        let apart = path.iter().zip(&rigid);
                        let apart = apart.map(|(a, b)| a.position.distance(b.position));
                        let apart = apart.fold(0.0, f64::max);
                        assert!(apart < 1e-9, "{name}, {sink}: {apart} m");
                    }
                }
            });
        }
    });
}

#[test]
fn cars_take_ramps_and_bumps_without_bending() {
    for name in ["car", "van", "offroader", "amphibian"] {
        for speed in [10.0, 18.0] {
            let ramp = Obstacle::ramp(DVec3::NEG_Z * 10.0, 0.15, 10.0, 6.0, STEEL);
            let ramp = ramp.turned(DVec3::NEG_Z * 10.0, std::f64::consts::FRAC_PI_2);
            let mut things = vec![ramp];
            for i in 0..6 {
                let ahead = 60.0 + 2.5 * f64::from(i);
                things.push(block(0.0, ahead, DVec3::new(3.0, 0.05, 0.2)));
            }
            let crash = hit(name, speed, &things);
            assert!(
                crash.bent().iter().all(|b| *b == 0.0),
                "{name}: {:?}",
                crash.bent()
            );
        }
    }
}
