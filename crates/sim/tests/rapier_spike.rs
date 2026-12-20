//! Checks of the Rapier behaviour that triphibian relies on. See `docs/rapier-spike.md`.
//!
//! They stay in the test suite so that a Rapier upgrade cannot silently break an assumption.
//! Run with `--nocapture` to see the measured values.

mod support;

use std::time::Instant;

use rapier3d_f64::prelude::*;
use support::{Terrain, bumpy, car_hull, flat, lattice_box, world};

/// Both ways of building the test hull.
fn hulls(centre: Vector) -> [(&'static str, SoftBodyBuilder); 2] {
    [
        ("cuboid preset", car_hull(centre)),
        ("own lattice", lattice_box(centre)),
    ]
}

fn lowest_particle(world: &PhysicsWorld, handle: SoftBodyHandle) -> f64 {
    let body = world.soft_bodies.get(handle).unwrap();
    body.particle_positions()
        .map(|p| p.y)
        .fold(f64::MAX, f64::min)
}

fn set_velocity(world: &mut PhysicsWorld, handle: SoftBodyHandle, velocity: Vector) {
    let body = world.soft_bodies.get_mut(handle).unwrap();
    for i in 0..body.num_particles() {
        body.set_particle_velocity(i, velocity);
    }
}

fn run(world: &mut PhysicsWorld, seconds: f64) {
    for _ in 0..(seconds / support::DT).round() as usize {
        world.step();
    }
}

/// Q1: soft bodies do NOT collide with heightfields. If this fails after an upgrade, Rapier has
/// gained the feature and the terrain could use heightfields again.
#[test]
fn soft_body_falls_through_a_heightfield() {
    let terrain = Terrain::new(41, 40.0, flat);
    for (name, hull) in hulls(Vector::new(0.0, 1.0, 0.0)) {
        let mut world = world();
        world.insert_collider(terrain.heightfield(), None);
        let handle = world.insert_soft_body(hull);
        run(&mut world, 2.0);
        let lowest = lowest_particle(&world, handle);
        println!("{name} on a heightfield: lowest particle y = {lowest:.1} m");
        assert!(
            lowest < -5.0,
            "{name} was held by the heightfield at {lowest}"
        );
    }

    // Control case: a rigid body is held by the very same collider.
    let mut world = world();
    world.insert_collider(terrain.heightfield(), None);
    let (rigid, _) = world.insert(
        RigidBodyBuilder::dynamic().translation(Vector::new(0.0, 1.0, 0.0)),
        ColliderBuilder::cuboid(0.9, 0.35, 2.0).mass(1000.0),
    );
    run(&mut world, 2.0);
    let height = world.bodies[rigid].translation().y;
    println!("rigid box on a heightfield: centre y = {height:.4} m");
    assert!((height - 0.35).abs() < 0.01);
}

/// Q1 and Q2: an `f64` soft body settles on a triangle mesh.
#[test]
fn soft_body_rests_on_a_triangle_mesh() {
    let terrain = Terrain::new(41, 40.0, flat);
    for (name, hull) in hulls(Vector::new(0.0, 1.0, 0.0)) {
        let mut world = world();
        world.insert_collider(terrain.trimesh(), None);
        let handle = world.insert_soft_body(hull);
        run(&mut world, 4.0);
        let lowest = lowest_particle(&world, handle);
        let body = world.soft_bodies.get(handle).unwrap();
        let fastest = body
            .particle_velocities()
            .map(|v| v.length())
            .fold(0.0, f64::max);
        println!("{name}: lowest particle y = {lowest:.4} m, fastest = {fastest:.4} m/s");
        assert!(
            (-0.02..0.5).contains(&lowest),
            "{name}: lowest particle at {lowest}"
        );
        assert!(fastest < 0.1, "{name}: still moving at {fastest} m/s");
    }
}

/// Q1: a sliding soft body follows uneven ground without sinking into it.
#[test]
fn soft_body_slides_over_bumpy_ground() {
    let terrain = Terrain::new(201, 200.0, bumpy);
    let mut world = world();
    world.insert_collider(terrain.trimesh(), None);
    let handle = world.insert_soft_body(car_hull(Vector::new(0.0, 3.0, 0.0)));
    set_velocity(&mut world, handle, Vector::new(15.0, 0.0, 6.0));
    // Height of the lowest node centre above the ground under it; nodes have a 0.35 m radius.
    let mut clearance = f64::MAX;
    for _ in 0..5 * 240 {
        world.step();
        let body = world.soft_bodies.get(handle).unwrap();
        for p in body.particle_positions() {
            clearance = clearance.min(p.y - terrain.height(p.x, p.z));
        }
    }
    let centre = world.soft_bodies.get(handle).unwrap().center_of_mass();
    println!("slide: smallest node clearance = {clearance:.4} m, final centre = {centre:.2}");
    assert!(centre.x > 5.0, "the body did not slide");
    assert!(clearance > 0.25, "a node sank: clearance {clearance} m");
}

/// Q1: a fast impact does not push the body through a mesh, which has no thickness.
#[test]
fn fast_soft_body_does_not_tunnel() {
    let terrain = Terrain::new(41, 40.0, flat);
    for speed in [25.0, 50.0] {
        for (name, hull) in hulls(Vector::new(0.0, 6.0, 0.0)) {
            let mut world = world();
            world.insert_collider(terrain.trimesh(), None);
            let handle = world.insert_soft_body(hull);
            set_velocity(&mut world, handle, Vector::new(0.0, -speed, 0.0));
            let mut lowest = f64::MAX;
            for _ in 0..3 * 240 {
                world.step();
                lowest = lowest.min(lowest_particle(&world, handle));
            }
            let centre = world.soft_bodies.get(handle).unwrap().center_of_mass();
            println!(
                "{name}, impact at {speed} m/s: lowest ever = {lowest:.4} m, final y = {:.3}",
                centre.y
            );
            assert!(lowest > -0.2, "{name} at {speed} m/s reached {lowest}");
            assert!(
                centre.y > 0.0,
                "{name} at {speed} m/s ended below the ground"
            );
        }
    }
}

/// Q3: the mesh we build and the height function we use for wheels describe the same surface.
#[test]
fn mesh_matches_our_height_sampler() {
    // Irregular heights: the two possible diagonals give clearly different surfaces.
    let terrain = Terrain::new(9, 8.0, |x, z| {
        ((x * 12.9898 + z * 78.233).sin() * 43.5453).fract()
    });
    for (name, collider) in [
        ("trimesh", terrain.trimesh()),
        ("heightfield", terrain.heightfield()),
    ] {
        let mut world = world();
        world.insert_collider(collider, None);
        world.step();
        let mut worst = 0.0_f64;
        for i in 0..79 {
            for j in 0..79 {
                let (x, z) = (-3.93 + 0.1 * j as f64, -3.93 + 0.1 * i as f64);
                let ray = Ray::new(Vector::new(x, 10.0, z), Vector::new(0.0, -1.0, 0.0));
                let (_, distance) = world
                    .cast_ray(&ray, 20.0, true, QueryFilter::default())
                    .expect("the ray must hit the terrain");
                worst = worst.max((10.0 - distance - terrain.height(x, z)).abs());
            }
        }
        println!("{name}: worst height difference = {worst:e} m");
        assert!(worst < 1e-9);
    }
}

/// Fallback check: the world is made of chunks, so a body must cross a seam without a jolt.
#[test]
fn soft_body_crosses_a_chunk_seam_smoothly() {
    let slide = |chunks: &[Terrain]| {
        let mut world = world();
        for chunk in chunks {
            world.insert_collider(chunk.trimesh(), None);
        }
        let handle = world.insert_soft_body(car_hull(Vector::new(-6.0, 0.36, 0.0)));
        set_velocity(&mut world, handle, Vector::new(12.0, 0.0, 0.0));
        let mut highest = f64::MIN;
        for _ in 0..240 {
            world.step();
            highest = highest.max(world.soft_bodies.get(handle).unwrap().center_of_mass().y);
        }
        (
            world.soft_bodies.get(handle).unwrap().center_of_mass(),
            highest,
        )
    };
    let one = slide(&[Terrain::new(65, 64.0, flat)]);
    let two = slide(&[
        Terrain::around((-16.0, 0.0), 33, 32.0, flat),
        Terrain::around((16.0, 0.0), 33, 32.0, flat),
    ]);
    println!(
        "one mesh: centre {:.3}, highest {:.4}; two chunks: centre {:.3}, highest {:.4}",
        one.0, one.1, two.0, two.1
    );
    assert!(two.0.x > 1.0, "the body did not cross the seam");
    assert!((one.0 - two.0).length() < 0.05 && (one.1 - two.1).abs() < 0.02);
}

/// Wheels find the ground with rays: they must also hit soft bodies.
#[test]
fn rays_hit_a_soft_body() {
    for (name, hull) in hulls(Vector::new(0.0, 5.0, 0.0)) {
        let mut world = world();
        world.gravity = Vector::ZERO;
        world.insert_soft_body(hull);
        world.step();
        let ray = Ray::new(Vector::new(0.1, 10.0, 0.2), Vector::new(0.0, -1.0, 0.0));
        let hit = world.cast_ray(&ray, 20.0, true, QueryFilter::default());
        let height = hit.map(|(_, distance)| 10.0 - distance);
        println!("{name}: ray from above stops at y = {height:?}");
        assert!(
            height.is_some_and(|y| (5.3..5.8).contains(&y)),
            "{name}: {height:?}"
        );
    }
}

/// Pitfall: a ramp made of a solid slab whose lip is flush with the ground stops a fast box dead,
/// although the slope is gentle. The same slab carried on below the ground does not.
#[test]
fn a_flush_ramp_lip_stops_a_fast_box() {
    let speed_after = |buried: f64| {
        let terrain = Terrain::new(65, 64.0, flat);
        let mut world = world();
        world.insert_collider(terrain.trimesh(), None);
        let angle = 12.0_f64.to_radians();
        let half = Vector::new((10.0 + buried) / 2.0, 0.2, 3.0);
        let along = Vector::new(angle.cos(), angle.sin(), 0.0);
        let up = Vector::new(-angle.sin(), angle.cos(), 0.0);
        let centre = Vector::new(5.0, 0.0, 0.0) + along * ((10.0 - buried) / 2.0) - up * half.y;
        let tilt = Rotation::from_rotation_z(angle);
        world.insert_collider(
            ColliderBuilder::cuboid(half.x, half.y, half.z)
                .position(Pose::from_parts(centre, tilt)),
            None,
        );
        let (handle, _) = world.insert(
            RigidBodyBuilder::dynamic()
                .translation(Vector::new(0.0, 0.35, 0.0))
                .linvel(Vector::new(25.0, 0.0, 0.0))
                .can_sleep(false),
            ColliderBuilder::cuboid(2.0, 0.35, 0.9).mass(1000.0),
        );
        run(&mut world, 0.4);
        world.bodies[handle].linvel().length()
    };
    let (flush, buried) = (speed_after(0.0), speed_after(1.2));
    println!("speed 0.4 s after driving at a ramp at 25 m/s: flush {flush:.1}, buried {buried:.1}");
    assert!(flush < 8.0, "a flush lip no longer stops the box: {flush}");
    assert!(buried > 15.0, "{buried}");
}

/// With `f64`, a body far from the origin behaves like one near it.
#[test]
fn soft_body_far_from_the_origin() {
    let rest_height = |x: f64| {
        let terrain = Terrain::around((x, 0.0), 41, 40.0, flat);
        let mut world = world();
        world.insert_collider(terrain.trimesh(), None);
        let handle = world.insert_soft_body(car_hull(Vector::new(x, 1.0, 0.0)));
        run(&mut world, 3.0);
        world.soft_bodies.get(handle).unwrap().center_of_mass().y
    };
    let (near, far) = (rest_height(0.0), rest_height(1.0e6));
    println!("rest height near the origin = {near:.6} m, at 1000 km = {far:.6} m");
    assert!((near - far).abs() < 1e-3);
}

/// A force on one node accelerates the whole body by F/m and also turns or bends it.
#[test]
fn force_on_one_particle_conserves_momentum() {
    let mut world = world();
    world.gravity = Vector::ZERO;
    let handle = world.insert_soft_body(lattice_box(Vector::ZERO));
    let force = Vector::new(0.0, 0.0, 1000.0);
    for _ in 0..240 {
        let body = world.soft_bodies.get_mut(handle).unwrap();
        body.reset_forces(true);
        body.add_particle_force(0, force, true);
        world.step();
    }
    let body = world.soft_bodies.get(handle).unwrap();
    let momentum: Vector = body
        .particles()
        .iter()
        .map(|p| p.velocity() / p.inv_mass())
        .sum();
    let spread = (body.particle_velocity(0) - body.particle_velocity(7)).length();
    println!("momentum after 1 s of 1000 N = {momentum:.3}, velocity spread = {spread:.3} m/s");
    assert!((momentum - force).length() < 10.0, "momentum {momentum}");
    assert!(spread > 0.05, "an off-centre force must rotate the body");
}

/// Rapier keeps user forces until they are reset: the simulation loop must reset them.
#[test]
fn user_forces_persist_until_reset() {
    let mut world = world();
    world.gravity = Vector::ZERO;
    let (rigid, _) = world.insert(
        RigidBodyBuilder::dynamic().can_sleep(false),
        ColliderBuilder::ball(0.5).mass(10.0),
    );
    let soft = world.insert_soft_body(lattice_box(Vector::new(0.0, 5.0, 0.0)));
    let force = Vector::new(10.0, 0.0, 0.0);
    world.bodies[rigid].add_force(force, true);
    world
        .soft_bodies
        .get_mut(soft)
        .unwrap()
        .add_particle_force(0, force, true);

    let momenta = |world: &mut PhysicsWorld| {
        run(world, 1.0);
        let body = world.soft_bodies.get(soft).unwrap();
        let soft_momentum: f64 = body
            .particles()
            .iter()
            .map(|p| p.velocity().x / p.inv_mass())
            .sum();
        (world.bodies[rigid].linvel().x * 10.0, soft_momentum)
    };
    let pushed = momenta(&mut world);
    world.bodies[rigid].reset_forces(true);
    world.soft_bodies.get_mut(soft).unwrap().reset_forces(true);
    let coasting = momenta(&mut world);
    println!("after 1 s pushed: {pushed:?}; after 1 more second without force: {coasting:?}");
    assert!((pushed.0 - 10.0).abs() < 0.1 && (pushed.1 - 10.0).abs() < 0.1);
    assert!((coasting.0 - pushed.0).abs() < 0.1 && (coasting.1 - pushed.1).abs() < 0.1);
}

/// Pitfall: a slowly moving body is put to sleep even while a force pushes it. Vehicles must be
/// built with `can_sleep(false)`.
#[test]
fn sleeping_swallows_a_gentle_force() {
    let mut world = world();
    world.gravity = Vector::ZERO;
    let soft = world.insert_soft_body(lattice_box(Vector::ZERO).can_sleep(true));
    world.soft_bodies.get_mut(soft).unwrap().add_particle_force(
        0,
        Vector::new(10.0, 0.0, 0.0),
        true,
    );
    run(&mut world, 4.0);
    let body = world.soft_bodies.get(soft).unwrap();
    println!(
        "after 4 s of 10 N on 1000 kg: sleeping = {}",
        body.is_sleeping()
    );
    assert!(body.is_sleeping());
}

/// Q4: with `enhanced-determinism`, two identical runs are bit-for-bit identical.
#[test]
fn replay_is_bit_identical() {
    let replay = || {
        let terrain = Terrain::new(101, 100.0, bumpy);
        let mut world = world();
        world.insert_collider(terrain.trimesh(), None);
        let soft = world.insert_soft_body(car_hull(Vector::new(0.0, 4.0, 0.0)));
        let (rigid, _) = world.insert(
            RigidBodyBuilder::dynamic()
                .translation(Vector::new(6.0, 5.0, 2.0))
                .linvel(Vector::new(-8.0, 0.0, -2.0)),
            ColliderBuilder::cuboid(1.0, 0.4, 2.0).mass(900.0),
        );
        run(&mut world, 3.0);
        let body = world.soft_bodies.get(soft).unwrap();
        let mut bits: Vec<u64> = body
            .particle_positions()
            .chain([world.bodies[rigid].translation()])
            .flat_map(|p| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()])
            .collect();
        let q = world.bodies[rigid].position().rotation;
        bits.extend([q.x.to_bits(), q.y.to_bits(), q.z.to_bits(), q.w.to_bits()]);
        bits
    };
    assert_eq!(replay(), replay());
}

/// Measurement, not a requirement: cost of one step on a small mesh and on a full chunk.
#[test]
fn step_cost() {
    let cost = |samples: usize, soft: bool| {
        let terrain = Terrain::new(samples, (samples - 1) as f64, bumpy);
        let mut world = world();
        world.insert_collider(terrain.trimesh(), None);
        if soft {
            world.insert_soft_body(car_hull(Vector::new(0.0, 2.0, 0.0)));
        } else {
            world.insert(
                RigidBodyBuilder::dynamic()
                    .translation(Vector::new(0.0, 2.0, 0.0))
                    .can_sleep(false),
                ColliderBuilder::cuboid(0.9, 0.35, 2.0).mass(1000.0),
            );
        }
        run(&mut world, 1.0);
        let start = Instant::now();
        run(&mut world, 4.0);
        start.elapsed().as_secs_f64() * 1000.0 / 960.0
    };
    for samples in [17, 129] {
        let side = samples - 1;
        let (rigid, soft) = (cost(samples, false), cost(samples, true));
        println!("one step, {side} m mesh: rigid {rigid:.3} ms, soft (30 nodes) {soft:.3} ms");
    }
}
