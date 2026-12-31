//! Behaviour of the simulation: ray queries, forces, contacts and replay.
//!
//! Run with `--nocapture` to see the measured values.

use std::sync::{Arc, Mutex};

use triphibian_sim::{
    Body, CarConfig, Controls, DQuat, DVec3, ForceModel, GRAVITY, Ground, MountId, MountState,
    Obstacle, ObstacleConfig, ObstacleShape, PlaneWorld, STEP, Simulation, Solid, Step, Surface,
    SurfaceKind, VehicleId, VehicleSpec, WheelTelemetry,
};

const HULL: DVec3 = DVec3::new(0.9, 0.35, 2.0);
const MASS: f64 = 1000.0;
const DOWN: DVec3 = DVec3::NEG_Y;

fn ground_with(friction: f64) -> Surface {
    Surface {
        friction,
        kind: SurfaceKind::Grass,
    }
}

fn flat_world() -> Simulation {
    Simulation::new(PlaneWorld::flat(ground_with(0.5)))
}

/// A simulation without gravity, over ground far enough below to be out of the way.
fn space() -> Simulation {
    let mut sim = flat_world();
    sim.set_gravity(DVec3::ZERO);
    sim
}

fn spec_at(position: DVec3) -> VehicleSpec {
    VehicleSpec {
        position,
        ..VehicleSpec::cuboid(HULL, MASS)
    }
}

fn run(sim: &mut Simulation, seconds: f64) {
    for _ in 0..(seconds / STEP).round() as usize {
        sim.step();
    }
}

fn momentum(sim: &Simulation, vehicles: &[VehicleId]) -> DVec3 {
    vehicles.iter().map(|v| sim.state(*v).velocity * MASS).sum()
}

/// Pushes with `force * throttle` at a point of the hull.
struct Thruster {
    local: DVec3,
    force: DVec3,
    mount: Option<MountId>,
}

impl Thruster {
    fn boxed(local: DVec3, force: DVec3) -> Box<Self> {
        Box::new(Self {
            local,
            force,
            mount: None,
        })
    }
}

impl ForceModel for Thruster {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mount = Some(body.attach(self.local));
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let mount = self.mount.expect("attached");
        step.body
            .apply_force(mount, self.force * step.controls.throttle);
    }
}

/// Pushes itself away from whatever is below, and pushes that the other way.
struct Repulsor {
    mount: Option<MountId>,
}

impl ForceModel for Repulsor {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mount = Some(body.attach(DVec3::ZERO));
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let mount = self.mount.expect("attached");
        let origin = step.body.mount(mount).position;
        if let Some(hit) = step.ground.cast(origin, DOWN, 10.0) {
            let force = DVec3::Y * 2000.0;
            step.body.apply_force(mount, force);
            step.push_back(&hit, -force);
        }
    }
}

/// Records what a mount reports and writes some telemetry.
struct Probe {
    mount: Option<MountId>,
    seen: Arc<Mutex<Option<MountState>>>,
}

impl ForceModel for Probe {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mount = Some(body.attach(DVec3::new(1.0, 0.0, 0.0)));
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let state = step.body.mount(self.mount.expect("attached"));
        *self.seen.lock().unwrap() = Some(state);
        step.telemetry.wheels.push(WheelTelemetry {
            spin: step.time,
            ..WheelTelemetry::default()
        });
    }
}

/// Asks the hull how it answers a push at a mount along a direction, and keeps the answer.
struct Asker {
    local: DVec3,
    direction: DVec3,
    mount: Option<MountId>,
    answer: Arc<Mutex<Option<f64>>>,
}

impl ForceModel for Asker {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mount = Some(body.attach(self.local));
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let point = step.body.mount(self.mount.expect("attached")).position;
        *self.answer.lock().unwrap() = Some(step.body.response(point, self.direction));
    }
}

/// The response of a box of 100 kg, 2 m by 0.4 m by 0.4 m, turned by `rotation`, to a push along
/// `direction` at the hull point `local`.
fn response(rotation: DQuat, local: DVec3, direction: DVec3) -> f64 {
    let mut sim = space();
    let answer = Arc::new(Mutex::new(None));
    let mut spec = VehicleSpec::cuboid(DVec3::new(1.0, 0.2, 0.2), 100.0);
    spec.position = DVec3::new(0.0, 1000.0, 0.0);
    spec.rotation = rotation;
    spec.models = vec![Box::new(Asker {
        local,
        direction,
        mount: None,
        answer: answer.clone(),
    })];
    sim.spawn(spec);
    sim.step();
    let found = *answer.lock().unwrap();
    found.expect("the model ran")
}

#[test]
fn the_response_of_a_hull_is_one_over_its_mass_plus_what_the_arm_adds() {
    // About the long axis the box turns easily, about the others it does not.
    let (m, easy, hard) = (100.0, 100.0 * 0.08 / 3.0, 100.0 * 1.04 / 3.0);
    // Through the centre of mass the hull answers as its mass says.
    let centre = response(DQuat::IDENTITY, DVec3::ZERO, DVec3::Y);
    assert!((centre - 1.0 / m).abs() < 1e-12, "{centre}");
    // A push along the arm makes no torque.
    let along = response(DQuat::IDENTITY, DVec3::new(0.5, 0.0, 0.0), DVec3::X);
    assert!((along - 1.0 / m).abs() < 1e-12, "{along}");
    // A push at 0.2 m above the axis, along the hull, turns it about the long axis.
    let arm = DVec3::new(0.0, 0.2, 0.0);
    let easy_turn = response(DQuat::IDENTITY, arm, DVec3::Z);
    let wanted = 1.0 / m + 0.04 / easy;
    assert!(
        (easy_turn - wanted).abs() < 1e-9,
        "{easy_turn} against {wanted}"
    );
    // With the hull turned a quarter about Y, the same push in the world turns it about a hard
    // axis: the inertia is the one in world coordinates.
    let quarter = DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2);
    let hard_turn = response(quarter, arm, DVec3::Z);
    let wanted = 1.0 / m + 0.04 / hard;
    assert!(
        (hard_turn - wanted).abs() < 1e-9,
        "{hard_turn} against {wanted}"
    );
}

#[test]
fn simulation_can_be_shared_between_threads() {
    fn check<T: Send + Sync>() {}
    check::<Simulation>();
}

#[test]
fn ray_hits_flat_terrain_right_after_spawning() {
    let mut sim = flat_world();
    sim.spawn(spec_at(DVec3::new(0.0, 1.0, 0.0)));
    let hit = sim
        .ground(None)
        .cast(DVec3::new(7.3, 5.0, -11.8), DOWN * 3.0, 20.0)
        .expect("terrain around the vehicle");
    assert!((hit.distance - 5.0).abs() < 1e-9, "{}", hit.distance);
    assert!(hit.normal.distance(DVec3::Y) < 1e-9);
    assert_eq!(hit.surface, ground_with(0.5));
    assert_eq!(hit.velocity, DVec3::ZERO);
    assert_eq!(hit.vehicle, None);
}

#[test]
fn ray_hits_sloped_terrain() {
    let mut sim = Simulation::new(PlaneWorld::sloped(0.25, ground_with(0.7)));
    sim.spawn(spec_at(DVec3::new(0.0, 3.0, 0.0)));
    let hit = sim
        .ground(None)
        .cast(DVec3::new(10.3, 8.0, 4.1), DOWN, 20.0)
        .expect("terrain");
    assert!((hit.point.y - 0.25 * 10.3).abs() < 1e-9, "{}", hit.point);
    let normal = DVec3::new(-0.25, 1.0, 0.0).normalize();
    assert!(hit.normal.distance(normal) < 1e-9, "{}", hit.normal);
}

#[test]
fn ray_hits_a_ramp_with_its_own_surface() {
    let mut sim = flat_world();
    let angle = 0.2_f64;
    let rubber = Surface {
        friction: 1.1,
        kind: SurfaceKind::Asphalt,
    };
    sim.add_obstacle(Obstacle {
        shape: Solid::Box(DVec3::new(4.0, 0.1, 2.0)),
        position: DVec3::new(10.0, 1.0, 0.0),
        rotation: DQuat::from_rotation_z(angle),
        surface: rubber,
    });
    // One metre along x from the centre of the ramp, on its upper face.
    let hit = sim
        .ground(None)
        .cast(DVec3::new(11.0, 6.0, 0.5), DOWN, 20.0)
        .expect("ramp");
    let expected = 1.0 + angle.tan() + 0.1 / angle.cos();
    assert!((hit.point.y - expected).abs() < 1e-9, "{}", hit.point.y);
    assert!(
        hit.normal
            .distance(DVec3::new(-angle.sin(), angle.cos(), 0.0))
            < 1e-9
    );
    assert_eq!(hit.surface, rubber);
    assert_eq!(hit.vehicle, None);
}

#[test]
fn ray_hits_a_moving_vehicle_and_reports_its_velocity() {
    let mut sim = space();
    let velocity = DVec3::new(3.0, 0.0, -1.0);
    let spin = DVec3::new(0.0, 0.5, 0.0);
    let target = sim.spawn(VehicleSpec {
        velocity,
        angular_velocity: spin,
        ..spec_at(DVec3::new(0.0, 5.0, 0.0))
    });
    let origin = DVec3::new(0.5, 8.0, 1.0);
    let hit = sim.ground(None).cast(origin, DOWN, 20.0).expect("vehicle");
    assert_eq!(hit.vehicle, Some(target));
    assert!((hit.point.y - 5.35).abs() < 1e-9);
    assert_eq!(hit.surface.kind, SurfaceKind::Metal);
    let expected = velocity + spin.cross(hit.point - DVec3::new(0.0, 5.0, 0.0));
    assert!(hit.velocity.distance(expected) < 1e-9, "{}", hit.velocity);
}

#[test]
fn ray_can_ignore_the_vehicle_that_casts_it() {
    let mut sim = flat_world();
    let vehicle = sim.spawn(spec_at(DVec3::new(0.0, 2.0, 0.0)));
    let origin = DVec3::new(0.0, 2.0, 0.0);
    let own = sim.ground(None).cast(origin, DOWN, 20.0).expect("itself");
    assert_eq!(own.vehicle, Some(vehicle));
    assert_eq!(own.distance, 0.0);
    let below = sim
        .ground(Some(vehicle))
        .cast(origin, DOWN, 20.0)
        .expect("terrain");
    assert_eq!(below.vehicle, None);
    assert!((below.distance - 2.0).abs() < 1e-9);
}

#[test]
fn mount_state_follows_the_hull() {
    let mut sim = space();
    let seen = Arc::new(Mutex::new(None));
    let rotation = DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2);
    sim.spawn(VehicleSpec {
        rotation,
        velocity: DVec3::new(2.0, 0.0, 0.0),
        angular_velocity: DVec3::new(0.0, 3.0, 0.0),
        models: vec![Box::new(Probe {
            mount: None,
            seen: seen.clone(),
        })],
        ..spec_at(DVec3::new(1.0, 10.0, 1.0))
    });
    sim.step();
    let mount = seen.lock().unwrap().expect("the model ran");
    // A quarter turn about +y carries the local +x axis to -z.
    assert!(mount.position.distance(DVec3::new(1.0, 10.0, 0.0)) < 1e-9);
    // Arm (0, 0, -1) with spin (0, 3, 0) adds (-3, 0, 0) to the velocity of the centre.
    assert!(mount.velocity.distance(DVec3::new(-1.0, 0.0, 0.0)) < 1e-9);
}

#[test]
fn free_fall_matches_the_analytic_solution() {
    let mut sim = flat_world();
    let vehicle = sim.spawn(VehicleSpec {
        velocity: DVec3::new(5.0, 0.0, 0.0),
        ..spec_at(DVec3::new(0.0, 100.0, 0.0))
    });
    run(&mut sim, 2.0);
    let state = sim.state(vehicle);
    let height = 100.0 - 0.5 * GRAVITY * 4.0;
    println!(
        "free fall 2 s: y = {:.4} (analytic {height:.4})",
        state.position.y
    );
    assert!((state.position.y - height).abs() < 0.03);
    assert!((state.velocity.y + GRAVITY * 2.0).abs() < 1e-6);
    assert!((state.position.x - 10.0).abs() < 1e-6);
}

#[test]
fn a_force_lasts_only_as_long_as_the_control_that_asks_for_it() {
    let mut sim = space();
    let vehicle = sim.spawn(VehicleSpec {
        models: vec![Thruster::boxed(DVec3::ZERO, DVec3::new(0.0, 0.0, -3000.0))],
        ..spec_at(DVec3::new(0.0, 10.0, 0.0))
    });
    let throttle = |amount| Controls {
        throttle: amount,
        ..Controls::default()
    };
    sim.set_controls(vehicle, throttle(0.5));
    run(&mut sim, 1.0);
    let pushed = sim.state(vehicle).velocity.z;
    sim.set_controls(vehicle, throttle(0.0));
    run(&mut sim, 1.0);
    let coasting = sim.state(vehicle).velocity.z;
    assert!((pushed + 1.5).abs() < 1e-9, "{pushed}");
    assert!((coasting - pushed).abs() < 1e-12, "{coasting}");
}

#[test]
fn out_of_range_controls_are_clamped() {
    let wild = Controls {
        throttle: 7.0,
        brake: -1.0,
        steering: -9.0,
        pitch: f64::NAN,
        ..Controls::default()
    };
    let tame = wild.clamped();
    assert_eq!((tame.throttle, tame.brake), (1.0, 0.0));
    assert_eq!((tame.steering, tame.pitch), (-1.0, 0.0));
}

#[test]
fn an_off_centre_force_turns_the_hull() {
    let mut sim = space();
    let vehicle = sim.spawn(VehicleSpec {
        models: vec![Thruster::boxed(
            DVec3::new(0.0, 0.0, -2.0),
            DVec3::new(1000.0, 0.0, 0.0),
        )],
        ..spec_at(DVec3::new(0.0, 10.0, 0.0))
    });
    sim.set_controls(
        vehicle,
        Controls {
            throttle: 1.0,
            ..Controls::default()
        },
    );
    sim.step();
    // Torque = arm x force = (0, 0, -2) x (1000, 0, 0) = (0, -2000, 0).
    let inertia_y = MASS / 12.0 * (1.8 * 1.8 + 4.0 * 4.0);
    let expected = -2000.0 / inertia_y * STEP;
    let spin = sim.state(vehicle).angular_velocity.y;
    assert!((spin - expected).abs() < 1e-9, "{spin} against {expected}");
}

#[test]
fn colliding_vehicles_conserve_momentum() {
    let mut sim = space();
    let first = sim.spawn(VehicleSpec {
        velocity: DVec3::new(10.0, 0.0, 0.0),
        ..spec_at(DVec3::new(-4.0, 10.0, 0.0))
    });
    let second = sim.spawn(VehicleSpec {
        velocity: DVec3::new(-2.0, 0.0, 0.0),
        ..spec_at(DVec3::new(0.0, 10.2, 0.7))
    });
    let before = momentum(&sim, &[first, second]);
    run(&mut sim, 2.0);
    let after = momentum(&sim, &[first, second]);
    let changed = (sim.state(first).velocity.x - 10.0).abs();
    println!("collision: momentum {before} -> {after}, first lost {changed:.2} m/s");
    assert!(changed > 1.0, "the vehicles did not collide");
    assert!(before.distance(after) < 1e-6 * before.length());
}

#[test]
fn a_reaction_pushes_the_other_vehicle_equally() {
    let mut sim = space();
    let lower = sim.spawn(spec_at(DVec3::new(0.0, 10.0, 0.0)));
    let upper = sim.spawn(VehicleSpec {
        models: vec![Box::new(Repulsor { mount: None })],
        ..spec_at(DVec3::new(0.0, 12.0, 0.0))
    });
    run(&mut sim, 0.5);
    let (up, down) = (sim.state(upper).velocity, sim.state(lower).velocity);
    assert!(up.y > 0.5 && down.y < -0.5, "{up} {down}");
    assert!(momentum(&sim, &[lower, upper]).length() < 1e-9);
}

/// A box resting on a slope holds below the friction angle, atan(0.5) = 26.6 degrees, and above
/// it accelerates at g (sin a - mu cos a).
#[test]
fn box_on_a_slope_holds_or_slides_as_friction_predicts() {
    // Distance moved and speed reached after 1 s and after 3 s.
    let slide = |degrees: f64| {
        let angle = degrees.to_radians();
        let mut sim = Simulation::new(PlaneWorld::sloped(angle.tan(), ground_with(0.5)));
        let normal = DVec3::new(-angle.sin(), angle.cos(), 0.0);
        let vehicle = sim.spawn(VehicleSpec {
            rotation: DQuat::from_rotation_z(angle),
            ..spec_at(normal * HULL.y)
        });
        run(&mut sim, 1.0);
        let early = sim.state(vehicle).velocity.length();
        run(&mut sim, 2.0);
        let state = sim.state(vehicle);
        let moved = state.position.distance(normal * HULL.y);
        (moved, early, state.velocity.length())
    };
    let (held, _, _) = slide(22.0);
    // The first moments are left out: friction takes about 20 ms to build up under a body that
    // has just been put down.
    let (_, early, late) = slide(35.0);
    let acceleration = (late - early) / 2.0;
    let angle = 35.0_f64.to_radians();
    let expected = GRAVITY * (angle.sin() - 0.5 * angle.cos());
    println!("22 deg: moved {held:.4} m; 35 deg: {acceleration:.4} m/s2 (analytic {expected:.4})");
    assert!(held < 0.02, "crept {held} m");
    assert!(
        (acceleration - expected).abs() < 0.01 * expected,
        "{acceleration}"
    );
}

#[test]
fn fast_hull_does_not_pass_through_the_terrain() {
    let mut sim = flat_world();
    let vehicle = sim.spawn(VehicleSpec {
        velocity: DVec3::new(0.0, -150.0, 0.0),
        ..spec_at(DVec3::new(0.0, 20.0, 0.0))
    });
    let mut lowest = f64::MAX;
    for _ in 0..480 {
        sim.step();
        lowest = lowest.min(sim.state(vehicle).position.y);
    }
    println!("150 m/s impact: centre never below {lowest:.3} m");
    assert!(lowest > 0.0);
}

/// The worst case for a ramp: a flat front meeting it squarely.
#[test]
fn fast_hull_runs_up_a_ramp() {
    for speed in [25.0, 40.0, 70.0] {
        let mut sim = flat_world();
        let foot = DVec3::new(8.0, 0.0, 0.0);
        sim.add_obstacle(Obstacle::ramp(foot, 0.2, 10.0, 6.0, ground_with(0.5)));
        let half = DVec3::new(HULL.z, HULL.y, HULL.x);
        let vehicle = sim.spawn(VehicleSpec {
            half_extents: half,
            velocity: DVec3::new(speed, 0.0, 0.0),
            ..spec_at(DVec3::new(0.0, half.y, 0.0))
        });
        while sim.state(vehicle).position.x < 18.0 && sim.time() < 2.0 {
            sim.step();
        }
        let state = sim.state(vehicle);
        println!(
            "ramp at {speed} m/s: left it at {:.1} m/s, height {:.2} m",
            state.velocity.length(),
            state.position.y
        );
        assert!(state.velocity.length() > 0.6 * speed, "stopped by the ramp");
        assert!(state.position.y > 1.5, "did not climb");
    }
}

#[test]
fn hull_slides_across_chunk_seams_without_bumps() {
    let mut sim = Simulation::new(PlaneWorld::flat(ground_with(0.0)));
    let vehicle = sim.spawn(VehicleSpec {
        friction: 0.0,
        velocity: DVec3::new(30.0, 0.0, 17.0),
        ..spec_at(DVec3::new(0.0, HULL.y, 0.0))
    });
    let mut worst = (0.0_f64, 0.0_f64);
    for _ in 0..720 {
        sim.step();
        let state = sim.state(vehicle);
        worst.0 = worst.0.max((state.position.y - HULL.y).abs());
        worst.1 = worst.1.max(state.angular_velocity.length());
    }
    println!(
        "over {:.0} m: height error {:.2e} m, spin {:.2e} rad/s",
        sim.state(vehicle).position.length(),
        worst.0,
        worst.1
    );
    assert!(sim.state(vehicle).position.x > 85.0);
    assert!(worst.0 < 2e-3 && worst.1 < 2e-2, "{worst:?}");
}

#[test]
fn terrain_follows_the_vehicle_and_is_released_behind_it() {
    let mut sim = space();
    let vehicle = sim.spawn(VehicleSpec {
        velocity: DVec3::new(100.0, 0.0, 0.0),
        ..spec_at(DVec3::new(0.0, 50.0, 0.0))
    });
    let start = sim.terrain_chunks();
    run(&mut sim, 5.0);
    let position = sim.state(vehicle).position;
    let below = sim.ground(Some(vehicle)).cast(position, DOWN, 100.0);
    assert!(
        below.is_some(),
        "no terrain under the vehicle at {position}"
    );
    assert!(
        sim.terrain_chunks() <= start + 6,
        "{start} -> {}",
        sim.terrain_chunks()
    );
    let origin = DVec3::new(0.0, 50.0, 0.0);
    assert!(sim.ground(None).cast(origin, DOWN, 100.0).is_none());
}

/// Same controls, same bits; reading the telemetry on one side changes nothing.
#[test]
fn replay_is_bit_identical() {
    let replay = |read_telemetry: bool| {
        let mut sim = Simulation::new(PlaneWorld::sloped(0.1, ground_with(0.4)));
        let seen = Arc::new(Mutex::new(None));
        let vehicles: Vec<VehicleId> = [-3.0, 3.0]
            .map(|x| {
                sim.spawn(VehicleSpec {
                    models: vec![
                        Thruster::boxed(DVec3::new(0.3, 0.0, 1.5), DVec3::new(0.0, 0.0, -6000.0)),
                        Box::new(Probe {
                            mount: None,
                            seen: seen.clone(),
                        }),
                    ],
                    ..spec_at(DVec3::new(x, 2.0, 0.0))
                })
            })
            .to_vec();
        let mut read = 0;
        for step in 0..720 {
            for (i, vehicle) in vehicles.iter().enumerate() {
                sim.set_controls(
                    *vehicle,
                    Controls {
                        throttle: f64::from((step / 90 + i as i32) % 2),
                        ..Controls::default()
                    },
                );
            }
            sim.step();
            if read_telemetry {
                read += sim.telemetry(vehicles[0]).wheels.len();
            }
        }
        assert_eq!(read, if read_telemetry { 720 } else { 0 });
        vehicles
            .iter()
            .flat_map(|v| {
                let s = sim.state(*v);
                let q = s.rotation;
                [s.position, s.velocity, s.angular_velocity]
                    .into_iter()
                    .flat_map(|a| a.to_array())
                    .chain([q.x, q.y, q.z, q.w])
                    .map(f64::to_bits)
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<u64>>()
    };
    assert_eq!(replay(false), replay(true));
}

/// Terrain is made of separate meshes: a ray lying all but in the plane where two of them meet
/// must not slip between them. The nose wheel of an aircraft on its line of symmetry does that.
#[test]
fn a_ray_along_a_seam_of_the_terrain_still_hits() {
    let mut sim = flat_world();
    sim.spawn(spec_at(DVec3::new(0.0, 20.0, 0.0)));
    for x in [-2.0e-21, 2.0e-21, 0.0, -0.0] {
        for lean in [-1.0e-22, 1.0e-22, 0.0] {
            let origin = DVec3::new(x, 0.69, -1.6);
            let hit = sim
                .ground(None)
                .cast(origin, DVec3::new(lean, -1.0, -0.001), 0.9);
            assert!(hit.is_some(), "slipped through at x = {x:e}, lean {lean:e}");
        }
    }
}

/// What a vehicle recorded is about the place it was in: after it is moved the readings must not
/// go on describing the old place until the next step comes. A game that read the wheels of a
/// plane moved from the air to the runway saw it still flying.
#[test]
fn moving_a_vehicle_clears_what_it_recorded() {
    let mut sim = flat_world();
    let car = sim.spawn(CarConfig::standard().vehicle(DVec3::ZERO, DQuat::IDENTITY));
    for _ in 0..10 {
        sim.step();
    }
    assert!(!sim.telemetry(car).wheels.is_empty());
    sim.place(car, DVec3::new(0.0, 50.0, 0.0), DQuat::IDENTITY);
    assert!(sim.telemetry(car).wheels.is_empty());
    sim.step();
    assert!(!sim.telemetry(car).wheels.is_empty());
}

/// What a file says of an obstacle, for `heading` degrees.
fn described(shape: ObstacleShape, heading: f64) -> ObstacleConfig {
    ObstacleConfig {
        name: "thing".into(),
        at: DVec3::new(5.0, 0.0, -20.0),
        heading,
        surface: SurfaceKind::Metal,
        friction: None,
        count: 3,
        step: DVec3::new(0.0, 0.0, -10.0),
        mass: 0.0,
        moored: 0.0,
        shape,
    }
}

#[test]
fn a_ramp_high_over_the_ground_stands_on_posts() {
    let surface = Surface {
        friction: 0.05,
        kind: SurfaceKind::Wood,
    };
    let shape = ObstacleShape::Ramp {
        length: 12.0,
        width: 7.0,
        angle: 10.0,
    };
    let mut ramp = described(shape, 30.0);
    ramp.at.y = -0.6;
    let count = |ramp: &ObstacleConfig, ground| Obstacle::posts(ramp, surface, ground).count();
    // Four pairs under each of the three ramps of the row; none where they lie on the ground.
    assert_eq!(count(&ramp, -8.0), 24);
    assert_eq!(count(&ramp, -0.6), 0);
    assert_eq!(
        count(&described(ObstacleShape::Box { size: [1.0; 3] }, 0.0), -8.0),
        0
    );

    let planks = Obstacle::row(&ramp, surface).next().unwrap();
    for post in Obstacle::posts(&ramp, surface, -8.0).take(8) {
        let half = post.shape.half_extents();
        assert!(
            (post.position.y - half.y + 8.0).abs() < 1e-9,
            "on the ground"
        );
        // Its top is inside the planks, all of it.
        for (x, z) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            let corner = post.rotation * (half * DVec3::new(x, 1.0, z)) + post.position;
            let inside = planks.rotation.inverse() * (corner - planks.position);
            let room = planks.shape.half_extents() - inside.abs();
            assert!(room.min_element() > 0.0, "{inside}");
        }
    }
}

#[test]
fn a_row_stands_on_its_base_and_turns_to_its_heading() {
    let surface = Surface {
        friction: 0.8,
        kind: SurfaceKind::Metal,
    };
    let size = [1.0, 2.0, 4.0];
    let boxes: Vec<_> =
        Obstacle::row(&described(ObstacleShape::Box { size }, 90.0), surface).collect();
    let places: Vec<_> = boxes.iter().map(|b| b.position).collect();
    let expected = [-20.0, -30.0, -40.0].map(|z| DVec3::new(5.0, 1.0, z));
    assert_eq!(places, expected);
    // Its length, along z in the file, now lies along x.
    let along = boxes[0].rotation * DVec3::Z;
    assert!(along.x.abs() > 0.999, "{along}");

    let ramp = ObstacleShape::Ramp {
        length: 10.0,
        width: 4.0,
        angle: 15.0,
    };
    // North, and east as on a compass.
    for (heading, ahead) in [(0.0, DVec3::NEG_Z), (90.0, DVec3::X)] {
        let ramp = Obstacle::row(&described(ramp, heading), surface)
            .next()
            .expect("there are three");
        // Up the slope.
        let up = ramp.rotation * DVec3::X;
        assert!((up.dot(ahead) - 15.0_f64.to_radians().cos()).abs() < 1e-12);
        assert!((up.y - 15.0_f64.to_radians().sin()).abs() < 1e-12);
    }
}
