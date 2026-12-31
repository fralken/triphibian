//! The same scenarios in our core and in Rapier, compared with each other and with theory.
//!
//! Run with `--nocapture` to see the measured values.

use glam::{DQuat, DVec3};
use rapier3d_f64::prelude::*;
use triphibian_miniphysics::{Plane, RigidBody, World};

const DT: f64 = 1.0 / 240.0;
const G: f64 = 9.81;
const HALF: DVec3 = DVec3::new(0.9, 0.35, 2.0);
const MASS: f64 = 1000.0;

/// One box, with or without a plane through the origin, run by either engine.
struct Scene {
    start: RigidBody,
    gravity: DVec3,
    ground: Option<Plane>,
}

impl Scene {
    fn mini(&self, seconds: f64, mut watch: impl FnMut(&RigidBody)) -> RigidBody {
        let mut world = World {
            gravity: self.gravity,
            planes: self.ground.into_iter().collect(),
            bodies: vec![self.start],
            ..World::default()
        };
        for _ in 0..(seconds / DT).round() as usize {
            world.step(DT);
            watch(&world.bodies[0]);
        }
        world.bodies[0]
    }

    /// Runs Rapier and reports its state as one of our bodies.
    fn rapier(&self, seconds: f64, mut watch: impl FnMut(&RigidBody)) -> RigidBody {
        let mut world = PhysicsWorld::new();
        world.gravity = self.gravity;
        world.integration_parameters.dt = DT;
        if let Some(plane) = self.ground {
            let tilt = DQuat::from_rotation_arc(DVec3::Y, plane.normal);
            // A thick slab whose upper face is the plane.
            let centre = plane.normal * (plane.offset - 1.0);
            world.insert_collider(
                ColliderBuilder::cuboid(500.0, 1.0, 500.0)
                    .position(Pose::from_parts(centre, tilt))
                    .friction(plane.friction),
                None,
            );
        }
        let friction = self.ground.map_or(0.0, |plane| plane.friction);
        let (handle, _) = world.insert(
            RigidBodyBuilder::dynamic()
                .pose(Pose::from_parts(
                    self.start.position,
                    self.start.orientation,
                ))
                .linvel(self.start.velocity)
                .angvel(self.start.angular_velocity)
                .can_sleep(false),
            ColliderBuilder::cuboid(HALF.x, HALF.y, HALF.z)
                .mass(MASS)
                .friction(friction),
        );
        let mut state = self.start;
        for _ in 0..(seconds / DT).round() as usize {
            world.step();
            let body = &world.bodies[handle];
            state.position = body.translation();
            state.orientation = *body.rotation();
            state.velocity = body.linvel();
            state.angular_velocity = body.angvel();
            watch(&state);
        }
        state
    }

    fn both(&self, seconds: f64) -> [(&'static str, RigidBody); 2] {
        [
            ("mini", self.mini(seconds, |_| {})),
            ("rapier", self.rapier(seconds, |_| {})),
        ]
    }
}

fn cuboid() -> RigidBody {
    RigidBody::cuboid(HALF, MASS)
}

/// A box lying on a plane tilted by `degrees`, downhill being towards -x.
fn on_slope(degrees: f64) -> Scene {
    let angle = degrees.to_radians();
    let normal = DVec3::new(-angle.sin(), angle.cos(), 0.0);
    let mut start = cuboid();
    start.position = normal * HALF.y;
    start.orientation = DQuat::from_rotation_z(angle);
    Scene {
        start,
        gravity: DVec3::new(0.0, -G, 0.0),
        ground: Some(Plane {
            normal,
            offset: 0.0,
            friction: 0.5,
        }),
    }
}

#[test]
fn free_fall() {
    let mut start = cuboid();
    start.velocity = DVec3::new(3.0, 0.0, 0.0);
    let scene = Scene {
        start,
        gravity: DVec3::new(0.0, -G, 0.0),
        ground: None,
    };
    let analytic = -0.5 * G * 4.0;
    for (name, body) in scene.both(2.0) {
        println!(
            "{name}: fell to y = {:.4} (analytic {analytic:.4})",
            body.position.y
        );
        assert!((body.position.y - analytic).abs() < 0.05, "{name}");
        assert!((body.position.x - 6.0).abs() < 1e-6, "{name}");
        assert!((body.velocity.y + 2.0 * G).abs() < 1e-6, "{name}");
    }
    // Semi-implicit Euler, step by step, lands exactly here.
    let steps = 480.0;
    let discrete = -G * DT * DT * steps * (steps + 1.0) / 2.0;
    assert!((scene.mini(2.0, |_| {}).position.y - discrete).abs() < 1e-9);
}

#[test]
fn a_box_holds_below_the_friction_angle() {
    let scene = on_slope(20.0);
    for (name, body) in scene.both(3.0) {
        let moved = body.position.distance(scene.start.position);
        println!("{name}: moved {moved:.5} m on 20 degrees");
        assert!(moved < 0.02, "{name} moved {moved}");
    }
}

#[test]
fn a_box_slides_above_the_friction_angle() {
    let scene = on_slope(35.0);
    let angle = 35.0_f64.to_radians();
    let expected = G * (angle.sin() - 0.5 * angle.cos());
    for (name, early) in scene.both(1.0) {
        let late = match name {
            "mini" => scene.mini(3.0, |_| {}),
            _ => scene.rapier(3.0, |_| {}),
        };
        let acceleration = (late.velocity.length() - early.velocity.length()) / 2.0;
        println!("{name}: {acceleration:.4} m/s2 on 35 degrees (analytic {expected:.4})");
        assert!((acceleration - expected).abs() < 0.02 * expected, "{name}");
    }
}

#[test]
fn a_dropped_box_comes_to_rest_on_a_face() {
    let mut start = cuboid();
    start.position = DVec3::new(0.0, 3.0, 0.0);
    start.orientation = DQuat::from_euler(glam::EulerRot::XYZ, 0.4, 0.3, 0.5);
    let scene = Scene {
        start,
        gravity: DVec3::new(0.0, -G, 0.0),
        ground: Some(Plane {
            normal: DVec3::Y,
            offset: 0.0,
            friction: 0.5,
        }),
    };
    for (name, body) in scene.both(6.0) {
        let lowest = body
            .corners()
            .map(|c| c.y)
            .into_iter()
            .fold(f64::MAX, f64::min);
        let speed = body.velocity.length() + body.angular_velocity.length();
        println!(
            "{name}: centre {:.4} m, lowest corner {lowest:.4} m, speed {speed:.5}",
            body.position.y
        );
        assert!(speed < 0.01, "{name} still moving");
        assert!(lowest.abs() < 0.01, "{name} rests at {lowest}");
        assert!((body.position.y - HALF.y).abs() < 0.01, "{name} not flat");
    }
}

/// Spin about the middle axis of inertia is unstable and the box keeps flipping over; spin about
/// the longest or shortest stays put. No torque acts, so momentum and energy should not change.
#[test]
fn torque_free_tumbling() {
    let inertia = cuboid().inertia();
    assert!(
        inertia.z < inertia.x && inertia.x < inertia.y,
        "x is the middle axis"
    );
    for (axis, name) in [(0, "middle"), (1, "largest"), (2, "smallest")] {
        let mut start = cuboid();
        let mut spin = DVec3::splat(0.02);
        spin[axis] = 5.0;
        start.angular_velocity = spin;
        let scene = Scene {
            start,
            gravity: DVec3::ZERO,
            ground: None,
        };
        for engine in ["mini", "rapier"] {
            let mut lowest = f64::MAX;
            let watch = |b: &RigidBody| {
                let local = b.orientation.inverse() * b.angular_velocity;
                lowest = lowest.min(local[axis]);
            };
            let body = match engine {
                "mini" => scene.mini(8.0, watch),
                _ => scene.rapier(8.0, watch),
            };
            let momentum = body.angular_momentum().distance(start.angular_momentum())
                / start.angular_momentum().length();
            let energy = body.kinetic_energy() / start.kinetic_energy() - 1.0;
            println!(
                "{engine}, spin about the {name} axis: lowest {lowest:.2} rad/s, momentum error \
                 {momentum:.2e}, energy change {energy:.2e}"
            );
            if axis == 0 {
                assert!(lowest < -4.0, "{engine} did not flip");
            } else {
                assert!(lowest > 4.9, "{engine} {name}: wobbled to {lowest}");
            }
            let most = match engine {
                "mini" => (1e-9, 1e-5),
                _ => (0.05, 0.1),
            };
            assert!(momentum < most.0, "{engine}: momentum error {momentum}");
            assert!(energy.abs() < most.1, "{engine}: energy change {energy}");
        }
    }
}
