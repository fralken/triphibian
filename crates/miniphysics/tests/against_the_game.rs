//! The small models against the simulator of the game, with the numbers of the same vehicle files.
//!
//! Run with `--nocapture` to see the measured values.

use glam::{DQuat, DVec3};
use triphibian_miniphysics::{Float, Plane, Push, RigidBody, Strip, Wheel, World};
use triphibian_sim::{
    BuoyancyConfig, CarConfig, Controls, Floating, Foil, FoilSpec, ForceModel, PlaneConfig,
    PlaneWorld, STEP, SeaWorld, Simulation, Surface, SurfaceKind, VehicleId, VehicleSpec,
    VehicleState, Waves,
};

const GROUND: Plane = Plane {
    normal: DVec3::Y,
    offset: 0.0,
    friction: 1.0,
};

fn steps(seconds: f64) -> usize {
    (seconds / STEP).round() as usize
}

fn asphalt() -> PlaneWorld {
    PlaneWorld::flat(Surface {
        friction: GROUND.friction,
        kind: SurfaceKind::Asphalt,
    })
}

/// The car of the game without what the small one does not know: engine braking, anti-lock brakes,
/// anti-roll bars, drag of the air, and tyres that grip less when they are pressed harder.
fn plain_car() -> CarConfig {
    let mut car = CarConfig::standard();
    car.brakes.anti_lock = false;
    car.body.drag_area = 1e-6;
    car.engine.braking_torque = 1e-3;
    car.tyre.load_sensitivity = 0.0;
    car.tyre.rolling_resistance = 0.0;
    for axle in &mut car.axles {
        axle.anti_roll = 0.0;
    }
    car
}

/// Our car with the same numbers, driven by itself.
struct SmallCar {
    world: World,
    wheels: Vec<Wheel>,
    /// Of the centre of mass, from the middle of the hull.
    centre: DVec3,
}

impl SmallCar {
    fn new(car: &CarConfig, speed: f64) -> Self {
        let centre = DVec3::from_array(car.body.centre_of_mass);
        let half = DVec3::from_array(car.body.half_extents);
        let mut body = RigidBody::cuboid(half, car.body.mass);
        body.position.y = car.ride_height() + centre.y;
        body.velocity = DVec3::NEG_Z * speed;
        let mut wheels = Vec::new();
        for axle in &car.axles {
            let spring = &axle.suspension;
            for x in [-axle.half_track, axle.half_track] {
                wheels.push(Wheel {
                    top: DVec3::new(x, axle.height, axle.position) - centre,
                    length: spring.rest_length,
                    radius: car.wheel.radius,
                    stiffness: spring.stiffness,
                    damping: (spring.damping_bump + spring.damping_rebound) / 2.0,
                    grip: car.tyre.grip,
                    steer: 0.0,
                    locked: false,
                    tread: DVec3::ZERO,
                });
            }
        }
        let world = World {
            bodies: vec![body],
            ..World::default()
        };
        Self {
            world,
            wheels,
            centre,
        }
    }

    fn step(&mut self) {
        let body = &mut self.world.bodies[0];
        let pushes = self.wheels.iter_mut();
        let pushes: Vec<Push> = pushes
            .filter_map(|wheel| wheel.push(body, &GROUND, STEP))
            .collect();
        body.push(&pushes, STEP);
        self.world.step(STEP);
    }

    /// The middle of the hull.
    fn position(&self) -> DVec3 {
        self.world.bodies[0].place(-self.centre)
    }
}

fn game_car(car: &CarConfig, speed: f64) -> (Simulation, VehicleId) {
    let mut simulation = Simulation::new(asphalt());
    let mut spec = car.vehicle(DVec3::ZERO, DQuat::IDENTITY);
    spec.velocity = DVec3::NEG_Z * speed;
    let id = simulation.spawn(spec);
    (simulation, id)
}

#[test]
fn the_car_rests_at_the_same_height() {
    let car = plain_car();
    let mut small = SmallCar::new(&car, 0.0);
    small.world.bodies[0].position.y += 0.1;
    for _ in 0..steps(4.0) {
        small.step();
    }
    let height = small.position().y;
    println!("rests at {height:.4} m, game {:.4}", car.ride_height());
    assert!((height - car.ride_height()).abs() < 1e-3);
}

#[test]
fn locked_wheels_stop_the_car_in_the_same_distance() {
    let car = plain_car();
    let (mut game, id) = game_car(&car, 15.0);
    game.set_controls(
        id,
        Controls {
            brake: 1.0,
            handbrake: 1.0,
            ..Controls::default()
        },
    );
    let mut small = SmallCar::new(&car, 15.0);
    for wheel in &mut small.wheels {
        wheel.locked = true;
    }
    for _ in 0..steps(5.0) {
        game.step();
        small.step();
    }
    let (ours, theirs) = (-small.position().z, -game.state(id).position.z);
    println!("from 15 m/s to rest in {ours:.2} m, game {theirs:.2}");
    assert!((ours / theirs - 1.0).abs() < 0.06);
}

#[test]
fn the_car_takes_the_same_bend() {
    let car = plain_car();
    for (speed, steering, most) in [(8.0, 0.3, 1.5), (15.0, 0.3, 1.5), (25.0, 1.0, 3.0)] {
        let (mut game, id) = game_car(&car, speed);
        game.set_controls(
            id,
            Controls {
                steering,
                ..Controls::default()
            },
        );
        let mut small = SmallCar::new(&car, speed);
        for _ in 0..steps(3.0) {
            game.step();
            // The wheels are steered as the game steers them, which depends on the speed.
            let theirs = &game.telemetry(id).wheels;
            for (ours, theirs) in small.wheels.iter_mut().zip(theirs) {
                ours.steer = theirs.steer;
            }
            small.step();
        }
        let (ours, theirs) = (small.position(), game.state(id).position);
        let apart = ours.distance(theirs);
        println!(
            "3 s from {speed} m/s: {:.1} m right and {:.1} ahead, {apart:.1} m from the game",
            ours.x, -ours.z
        );
        assert!(ours.x > 10.0, "it does not turn right: {ours}");
        assert!(apart < most, "{apart} m apart from {speed} m/s");
    }
}

fn strip(foil: &FoilSpec, centre: DVec3) -> Strip {
    let raised = DQuat::from_axis_angle(foil.across(), foil.incidence);
    Strip {
        at: foil.position - centre,
        up: raised * foil.normal,
        front: raised * DVec3::NEG_Z,
        area: foil.area(),
        aspect: foil.section.aspect,
        zero: foil.section.zero_lift,
        stall: foil.section.stall,
        drag: foil.section.drag,
    }
}

#[test]
fn a_strip_lifts_the_same_but_for_the_stall() {
    let foil = PlaneConfig::standard().strips()[0];
    let ours = strip(&foil, DVec3::ZERO);
    for degrees in [-10.0_f64, 0.0, 5.0, 10.0, 14.0, 18.0, 25.0, 45.0, 90.0] {
        let angle = degrees.to_radians();
        let (lift, drag) = ours.coefficients(angle);
        let theirs = foil.section.coefficients(angle, 0.0);
        println!(
            "{degrees} degrees: lift {lift:.3}, drag {drag:.3}; game {:.3}, {:.3}",
            theirs.0, theirs.1
        );
        // The game goes from the one to the other little by little.
        if degrees != 18.0 {
            assert!((lift - theirs.0).abs() < 0.01 && (drag - theirs.1).abs() < 0.01);
        }
    }
}

/// A state to compare: ours is that of the centre of mass, and so is this.
fn centre(state: &VehicleState, centre: DVec3) -> DVec3 {
    state.position + state.rotation * centre
}

#[test]
fn a_plane_without_an_engine_glides_the_same() {
    let plane = PlaneConfig::standard();
    let foils = plane.strips();
    let middle = DVec3::from_array(plane.body.centre_of_mass);
    let inertia = DVec3::from_array(plane.body.inertia);
    let half = DVec3::from_array(plane.body.half_extents);
    let velocity = DVec3::NEG_Z * 45.0;

    // Wings and tail of the game on a bare hull.
    let mut game = Simulation::new(asphalt());
    let models = foils.iter().map(|foil| Foil::new(*foil));
    let id = game.spawn(VehicleSpec {
        centre_of_mass: middle,
        inertia: Some(inertia),
        position: DVec3::Y * 1000.0,
        velocity,
        models: models.map(|m| Box::new(m) as Box<dyn ForceModel>).collect(),
        ..VehicleSpec::cuboid(half, plane.body.mass)
    });

    let strips: Vec<Strip> = foils.iter().map(|foil| strip(foil, middle)).collect();
    let mut body = RigidBody::cuboid(half, plane.body.mass).with_inertia(inertia);
    body.position = DVec3::Y * 1000.0 + middle;
    body.velocity = velocity;
    let mut world = World {
        bodies: vec![body],
        ..World::default()
    };
    for _ in 0..steps(30.0) {
        game.step();
        let body = &mut world.bodies[0];
        let pushes: Vec<Push> = strips.iter().map(|strip| strip.push(body)).collect();
        body.push(&pushes, STEP);
        world.step(STEP);
    }
    let ours = world.bodies[0].position;
    let apart = ours.distance(centre(&game.state(id), middle));
    println!(
        "glided {:.0} m and sank {:.1}, {apart:.4} m from the game",
        -ours.z,
        1000.0 - ours.y
    );
    assert!(-ours.z > 1000.0 && ours.y > 900.0, "{ours}");
    assert!(apart < 0.1, "{apart} m apart");
}

#[test]
fn a_box_floats_at_the_same_height() {
    let half = DVec3::new(0.9, 0.35, 2.0);
    let water = BuoyancyConfig {
        share: 1.0,
        cells: [3, 2, 5],
        damping: 0.3,
        deadrise: 0.0,
        skin: 0.004,
        bow: None,
    };
    let tilted = DQuat::from_rotation_z(0.3);
    let mut game = Simulation::new(SeaWorld {
        depth: 30.0,
        waves: Waves::CALM,
    });
    let id = game.spawn(VehicleSpec {
        position: DVec3::Y,
        rotation: tilted,
        models: vec![Box::new(Floating::new(half, &water))],
        ..VehicleSpec::cuboid(half, 1000.0)
    });
    let float = Float {
        half,
        cells: water.cells,
        damping: water.damping,
    };
    let mut body = RigidBody::cuboid(half, 1000.0);
    body.position = DVec3::Y;
    body.orientation = tilted;
    let mut world = World {
        bodies: vec![body],
        ..World::default()
    };
    for _ in 0..steps(15.0) {
        game.step();
        let pushes = float.pushes(&world.bodies[0]);
        world.bodies[0].push(&pushes, STEP);
        world.step(STEP);
    }
    let (ours, theirs) = (world.bodies[0].position.y, game.state(id).position.y);
    println!("floats at {ours:.3} m, game {theirs:.3}");
    assert!((ours - theirs).abs() < 0.01);
}
