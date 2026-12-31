//! The small models against what can be worked out on paper.
//!
//! Run with `--nocapture` to see the measured values.

use std::f64::consts::TAU;

use glam::{DQuat, DVec3};
use triphibian_miniphysics::{Float, Plane, Point, Push, RigidBody, Soft, Wheel, World};

const DT: f64 = 1.0 / 240.0;
const G: f64 = 9.81;

/// Moves a body for some seconds, pushed by `forces`, and gives it back with the times at which it
/// began to rise.
fn run(
    body: RigidBody,
    seconds: f64,
    mut forces: impl FnMut(&RigidBody) -> Vec<Push>,
) -> (RigidBody, Vec<f64>) {
    let mut world = World {
        bodies: vec![body],
        ..World::default()
    };
    let mut rises = Vec::new();
    for step in 0..(seconds / DT) as usize {
        let before = world.bodies[0].velocity.y;
        let pushes = forces(&world.bodies[0]);
        world.bodies[0].push(&pushes, DT);
        world.step(DT);
        if before < 0.0 && world.bodies[0].velocity.y >= 0.0 {
            rises.push(step as f64 * DT);
        }
    }
    (world.bodies[0], rises)
}

/// Mean time between one rise and the next.
fn period(rises: &[f64]) -> f64 {
    (rises[rises.len() - 1] - rises[0]) / (rises.len() - 1) as f64
}

/// A body of 1200 kg on four equal wheels.
fn cart(damping: f64) -> (RigidBody, Vec<Wheel>) {
    let wheel = |x, z| Wheel {
        top: DVec3::new(x, 0.0, z),
        length: 0.4,
        radius: 0.3,
        stiffness: 35_000.0,
        damping,
        grip: 1.0,
        steer: 0.0,
        locked: false,
        tread: DVec3::ZERO,
    };
    let wheels = [(-0.8, -1.3), (0.8, -1.3), (-0.8, 1.3), (0.8, 1.3)];
    let body = RigidBody::cuboid(DVec3::new(0.85, 0.35, 1.9), 1200.0);
    (body, wheels.map(|(x, z)| wheel(x, z)).to_vec())
}

fn on_wheels(wheels: &mut [Wheel], ground: Plane) -> impl FnMut(&RigidBody) -> Vec<Push> {
    move |body| {
        let pushes = wheels.iter_mut().map(|w| w.push(body, &ground, DT));
        pushes.flatten().collect()
    }
}

#[test]
fn a_cart_bounces_as_fast_as_its_springs_say() {
    let ground = Plane {
        normal: DVec3::Y,
        offset: 0.0,
        friction: 1.0,
    };
    let (mut body, mut wheels) = cart(0.0);
    let squeeze = 1200.0 * G / (4.0 * 35_000.0);
    body.position.y = 0.7 - squeeze + 0.02;
    let (_, rises) = run(body, 10.0, on_wheels(&mut wheels, ground));
    let expected = TAU * (1200.0_f64 / (4.0 * 35_000.0)).sqrt();
    println!(
        "bounces every {:.4} s (theory {expected:.4})",
        period(&rises)
    );
    assert!((period(&rises) / expected - 1.0).abs() < 1e-3);
}

#[test]
fn locked_wheels_hold_a_cart_on_a_slope_until_it_is_too_steep() {
    // With a friction of 0.7 the steepest slope is 35 degrees; the best grip is at a small slip.
    for (degrees, holds) in [(20.0_f64, true), (30.0, true), (40.0, false)] {
        let angle = degrees.to_radians();
        let normal = DVec3::new(0.0, angle.cos(), -angle.sin());
        let ground = Plane {
            normal,
            offset: 0.0,
            friction: 0.7,
        };
        let (mut body, mut wheels) = cart(3000.0);
        body.orientation = DQuat::from_rotation_x(-angle);
        body.position = normal * 0.62;
        for wheel in &mut wheels {
            wheel.locked = true;
        }
        let (settled, _) = run(body, 2.0, on_wheels(&mut wheels, ground));
        let (later, _) = run(settled, 5.0, on_wheels(&mut wheels, ground));
        let moved = later.position.distance(settled.position);
        println!("moved {moved:.2e} m in 5 s on {degrees} degrees");
        assert_eq!(moved < 1e-3, holds, "{moved} m on {degrees} degrees");
    }
}

const HALF: DVec3 = DVec3::new(0.9, 0.35, 2.0);

#[test]
fn a_box_sinks_until_it_has_moved_its_weight_of_water() {
    let float = Float {
        half: HALF,
        cells: [3, 2, 5],
        damping: 0.3,
    };
    let mut body = RigidBody::cuboid(HALF, 1000.0);
    body.orientation = DQuat::from_rotation_z(0.3);
    let (body, _) = run(body, 20.0, |body| float.pushes(body));
    // A cubic metre of water, on 1.8 by 4 metres.
    let expected = HALF.y - 1.0 / 7.2;
    let upright = (body.orientation * DVec3::Y).y;
    println!("floats at {:.4} m (theory {expected:.4})", body.position.y);
    assert!((body.position.y - expected).abs() < 1e-3);
    assert!(upright > 0.9999, "it still leans: {upright}");
}

#[test]
fn a_box_bobs_as_fast_as_the_water_lifts_it() {
    let float = Float {
        half: HALF,
        cells: [3, 2, 5],
        damping: 0.0,
    };
    // Half as heavy as water: it sinks in halfway.
    let mut body = RigidBody::cuboid(HALF, 2520.0);
    body.position.y = 0.05;
    let (_, rises) = run(body, 10.0, |body| float.pushes(body));
    let expected = TAU * (HALF.y / G).sqrt();
    println!("bobs every {:.4} s (theory {expected:.4})", period(&rises));
    assert!((period(&rises) / expected - 1.0).abs() < 2e-3);
}

fn point(at: DVec3, velocity: DVec3, lightness: f64) -> Point {
    Point {
        at,
        velocity,
        lightness,
    }
}

#[test]
fn a_chain_is_stretched_by_what_hangs_on_it() {
    let mut chain = Soft::default();
    for i in 0..6 {
        let lightness = if i == 0 { 0.0 } else { 1.0 };
        let at = DVec3::NEG_Y * f64::from(i);
        chain.points.push(point(at, DVec3::ZERO, lightness));
    }
    for i in 0..5 {
        chain.join(i, i + 1, 1.0 / 10_000.0, 1.0);
    }
    for _ in 0..30 * 240 {
        chain.step(DVec3::NEG_Y * G, &[], DT, 10);
        // Something has to stop it from swinging.
        for point in &mut chain.points {
            point.velocity *= 0.99;
        }
    }
    // The first spring carries five kilograms, the next four, and so on.
    let expected = (5.0 + 4.0 + 3.0 + 2.0 + 1.0) * G / 10_000.0;
    let stretch = -chain.points[5].at.y - 5.0;
    println!("stretched {stretch:.5} m (theory {expected:.5})");
    assert!((stretch / expected - 1.0).abs() < 0.01);
}

#[test]
fn a_spring_that_yields_takes_up_the_energy_of_the_blow() {
    // A tonne runs into a spring that gives way at 300 kN.
    let (mass, force, yields) = (1000.0, 300_000.0, 0.03);
    for speed in [10.0, 15.0] {
        let mut soft = Soft::default();
        soft.points.push(point(DVec3::ZERO, DVec3::ZERO, 0.0));
        let velocity = DVec3::NEG_X * speed;
        soft.points.push(point(DVec3::X, velocity, 1.0 / mass));
        soft.join(0, 1, yields / force, yields);
        for _ in 0..240 {
            soft.step(DVec3::ZERO, &[], DT, 10);
        }
        // All of `m v² / 2` goes into `force * depth`, but for what the spring gives before it yields.
        let expected = mass * speed * speed / 2.0 / force - yields / 2.0;
        let dent = soft.springs[0].new - soft.springs[0].rest;
        println!("dented {dent:.3} m at {speed} m/s (theory {expected:.3})");
        assert!((dent / expected - 1.0).abs() < 0.04);
    }
}

/// A box of points, three across, two up and seven along, whose neighbours are joined.
fn lattice(speed: f64) -> Soft {
    let mut soft = Soft::default();
    let mut places = Vec::new();
    for k in 0..7_i32 {
        for j in 0..2_i32 {
            for i in 0..3_i32 {
                let share = DVec3::new(f64::from(i) / 2.0, f64::from(j), f64::from(k) / 6.0);
                let at = (share * 2.0 - 1.0) * DVec3::new(0.85, 0.35, 1.9);
                soft.points
                    .push(point(at, DVec3::NEG_Z * speed, 42.0 / 1200.0));
                places.push([i, j, k]);
            }
        }
    }
    for a in 0..places.len() {
        for b in a + 1..places.len() {
            if (0..3).all(|axis| (places[a][axis] - places[b][axis]).abs() <= 1) {
                soft.join(a, b, 1e-6, 0.03);
            }
        }
    }
    soft
}

#[test]
fn a_soft_box_is_crushed_where_it_hits_and_more_when_faster() {
    let wall = Plane {
        normal: DVec3::Z,
        offset: -1.95,
        friction: 0.5,
    };
    // How much shorter the front third, the middle and the back have become.
    let crushed = |speed| {
        let mut soft = lattice(speed);
        for _ in 0..240 {
            soft.step(DVec3::ZERO, &[wall], DT, 10);
        }
        let row = |k: usize| {
            let points = &soft.points[k * 6..(k + 1) * 6];
            points.iter().map(|p| p.at.z).sum::<f64>() / 6.0
        };
        [0, 2, 4].map(|k| 3.8 / 3.0 - (row(k + 2) - row(k)))
    };
    let (slow, fast) = (crushed(10.0), crushed(15.0));
    println!("front, middle and back crushed by {slow:.3?} m at 10 m/s, {fast:.3?} at 15");
    assert!(fast[0] > 0.1 && fast[0] < 0.6);
    assert!(fast[0] > 2.0 * fast[1] && fast[1] > fast[2]);
    assert!(fast[2] < 0.03);
    assert!(fast[0] > 2.0 * slow[0]);
}
