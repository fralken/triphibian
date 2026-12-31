//! The bodywork of a vehicle: a lattice of nodes around its hull that is dented by what it hits.
//!
//! The rigid body that carries wheels, wings and engine becomes a smaller box inside, the core.
//! Core and shell together weigh and turn as the hull described in the file.

use glam::{DMat3, DVec3};
use rapier3d_f64::prelude::*;
use serde::Deserialize;

use crate::error::require;
use crate::{ConfigError, Dents, Outline};

/// Radius of a node, in metres: how far from the lattice it touches things.
const NODE_RADIUS: f64 = 0.03;
/// Size of the box that stands for the core, as a share of the hull along each axis. It is hidden
/// inside the shell, and stops the vehicle when the nose is used up.
const CORE_SIZE: DVec3 = DVec3::new(0.82, 0.71, 0.42);
/// The dents count as changed when a node has moved by more than this, in metres.
const NOTICED: f64 = 0.001;
/// Rows of nodes nearer to the middle than this share of the half length, when they are evenly spaced, are
/// held by the core.
const HELD: f64 = 0.47;

/// How the bodywork gives. Every value has a default, so that an empty table will do.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ShellConfig {
    /// Nodes across, up and along.
    pub nodes: [usize; 3],
    /// Share of the mass of the vehicle that is in the shell.
    pub mass_share: f64,
    /// Natural frequency of the springs between the nodes, in Hz. They are damped critically.
    pub stiffness: f64,
    /// A spring squeezed or stretched by more than this share of its length stays deformed.
    pub yield_strain: f64,
    /// How far a spring can be deformed for good, as a share of its length.
    pub crush: f64,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self {
            nodes: [3, 2, 7],
            mass_share: 0.15,
            stiffness: 110.0,
            yield_strain: 0.03,
            crush: 0.5,
        }
    }
}

/// `m` at `r`, as an inertia about the origin.
fn point_inertia(r: DVec3, m: f64) -> DMat3 {
    (DMat3::from_diagonal(DVec3::splat(r.length_squared()))
        - DMat3::from_cols(r * r.x, r * r.y, r * r.z))
        * m
}

/// Moments of inertia about its axes of an even box.
pub(crate) fn box_inertia(half_extents: DVec3, mass: f64) -> DVec3 {
    let squares = (half_extents * 2.0) * (half_extents * 2.0);
    mass / 12.0
        * DVec3::new(
            squares.y + squares.z,
            squares.x + squares.z,
            squares.x + squares.y,
        )
}

impl ShellConfig {
    /// Refuses values out of range, and a shell that leaves no sound core in a hull of this size,
    /// mass, centre of mass and inertia (that of an even box if there is none).
    pub(crate) fn check(
        &self,
        half_extents: [f64; 3],
        top: &Outline,
        mass: f64,
        centre: [f64; 3],
        inertia: Option<[f64; 3]>,
    ) -> Result<(), ConfigError> {
        let half = DVec3::from_array(half_extents);
        let inertia = inertia.map_or_else(|| box_inertia(half, mass), DVec3::from_array);
        let [across, up, along] = self.nodes;
        require(&[
            (
                (2..=9).contains(&across) && (2..=9).contains(&up) && (5..=9).contains(&along),
                "the shell needs 2 to 9 nodes across and up, and 5 to 9 along",
            ),
            (
                (0.02..=0.4).contains(&self.mass_share),
                "the shell has a share of the mass from 0.02 to 0.4",
            ),
            (
                (20.0..=200.0).contains(&self.stiffness),
                "the stiffness of the shell is from 20 to 200 Hz",
            ),
            (
                self.yield_strain > 0.0 && self.yield_strain <= 0.2,
                "the yield strain of the shell is above 0, up to 0.2",
            ),
            (
                (0.1..=0.8).contains(&self.crush),
                "the crush of the shell is from 0.1 to 0.8",
            ),
            (
                top.bends().count() + 2 <= along,
                "the top of the hull has more points than the shell has nodes along",
            ),
        ])?;
        match self.core(half, top, mass, DVec3::from_array(centre), inertia) {
            Some(_) => Ok(()),
            None => Err(ConfigError::Invalid(
                "the shell is too heavy for the inertia of the hull: lower its mass_share",
            )),
        }
    }

    /// The nodes laid out under the skin of the hull, with the springs and the outer faces.
    fn lattice(&self, half_extents: DVec3, top: &Outline) -> SoftBodyBuilder {
        let [across, up, along] = self.nodes;
        let mut lattice = SoftBodyBuilder::cuboid(DVec3::ZERO, half_extents, across, up, along);
        let rows = self.rows(top);
        let bottom = -half_extents.y;
        // The rows are listed from nose to tail for each place across and up.
        for nodes in lattice.positions.chunks_mut(along) {
            for (node, row) in nodes.iter_mut().zip(&rows) {
                node.z = row * half_extents.z;
                node.x *= top.breadth(node.z, half_extents);
                // They touch things a radius further out: what rests on the hull, and what it rests on.
                let high = top.at(node.z, half_extents) - NODE_RADIUS;
                let low = bottom + NODE_RADIUS;
                node.y = low + (high - low) * (node.y - bottom) / (2.0 * half_extents.y);
            }
        }
        lattice
    }

    /// Where the rows of nodes are along the hull, from -1 at the nose to 1 at the tail. They are evenly
    /// spaced, but for each place where the outline bends the nearest is moved there, and the others share the
    /// room between: so the bodywork is as high as the outline everywhere, and not only at the rows.
    pub(crate) fn rows(&self, top: &Outline) -> Vec<f64> {
        let last = self.nodes[2] - 1;
        let even = |row: usize| 2.0 * row as f64 / last as f64 - 1.0;
        // How far rows have been moved in all, and which: one for each of the first bends, as many as the
        // place in the list. It is the least way there is with the rows looked at so far.
        let mut moved: Vec<Option<(f64, Vec<usize>)>> = vec![Some((0.0, Vec::new()))];
        let bends: Vec<f64> = top.bends().collect();
        moved.resize(bends.len() + 1, None);
        for row in 1..last {
            for (k, bend) in bends.iter().enumerate().rev() {
                let Some((way, rows)) = &moved[k] else {
                    continue;
                };
                let way = way + (even(row) - bend).powi(2);
                if moved[k + 1].as_ref().is_none_or(|(least, _)| way < *least) {
                    let rows = rows.iter().copied().chain([row]).collect();
                    moved[k + 1] = Some((way, rows));
                }
            }
        }
        // `check` has seen to it that there are enough.
        let chosen = moved.pop().flatten().map_or(Vec::new(), |(_, rows)| rows);
        let mut fixed = vec![(0, -1.0)];
        fixed.extend(chosen.into_iter().zip(bends));
        fixed.push((last, 1.0));
        let mut rows = vec![-1.0];
        for ends in fixed.windows(2) {
            let ((a, from), (b, to)) = (ends[0], ends[1]);
            let share = |row: usize| (row - a) as f64 / (b - a) as f64;
            rows.extend((a + 1..=b).map(|row| from + (to - from) * share(row)));
        }
        rows
    }

    /// What is left for the core of a hull with this mass, centre and inertia about that centre,
    /// so that core and nodes together have them. `None` if nothing sound is left.
    pub(crate) fn core(
        &self,
        half_extents: DVec3,
        top: &Outline,
        mass: f64,
        centre: DVec3,
        inertia: DVec3,
    ) -> Option<MassProperties> {
        let nodes = self.lattice(half_extents, top).positions;
        let node_mass = self.mass_share * mass / nodes.len() as f64;
        let core_mass = (1.0 - self.mass_share) * mass;
        let of_nodes = nodes.iter().sum::<DVec3>() * node_mass;
        let core_centre = (centre * mass - of_nodes) / core_mass;
        let mut left = DMat3::from_diagonal(inertia);
        for node in nodes {
            left -= point_inertia(node - centre, node_mass);
        }
        left -= point_inertia(core_centre - centre, core_mass);

        let (x, y) = (left.x_axis, left.y_axis);
        let sound = x.x > 0.0 && x.x * y.y - x.y * y.x > 0.0 && left.determinant() > 0.0;
        sound.then(|| MassProperties::with_inertia_matrix(core_centre, core_mass, left))
    }
}

/// The box that stands for the core of a hull.
pub(crate) fn core_box(half_extents: DVec3, top: &Outline) -> ColliderBuilder {
    let half = half_extents * CORE_SIZE;
    // It stays under the lowest part of the hull above it, by as much of the height as in a box.
    let room = top.lowest(half.z, half_extents) + half_extents.y;
    let high = room * (1.0 + CORE_SIZE.y) / 2.0 - half_extents.y;
    let (tall, middle) = ((high + half.y) / 2.0, (high - half.y) / 2.0);
    ColliderBuilder::cuboid(half.x, tall, half.z).translation(DVec3::Y * middle)
}

/// Core and shell overlap by design, so they never touch. Everything else touches both.
const SHELL_GROUP: Group = Group::GROUP_2;
const CORE_GROUP: Group = Group::GROUP_3;

/// What the core, and the parts fixed to it, collide with.
pub(crate) fn core_groups() -> InteractionGroups {
    InteractionGroups::new(
        CORE_GROUP,
        Group::ALL ^ SHELL_GROUP,
        InteractionTestMode::And,
    )
}

/// The shell of a vehicle in the world.
pub(crate) struct Shell {
    /// How many across, up and along.
    nodes: [usize; 3],
    /// Where the nodes are when nothing has bent them, in hull coordinates.
    rest: Vec<DVec3>,
    /// How far the nodes had moved when `changes` last went up.
    noticed: Vec<DVec3>,
    changes: u64,
    handle: SoftBodyHandle,
    /// The body Rapier hangs the colliders of the nodes on.
    root: RigidBodyHandle,
}

impl Shell {
    /// Puts an undented shell around `core`, moving with it. `mass` is that of the whole vehicle.
    pub fn build(
        config: ShellConfig,
        half_extents: DVec3,
        top: &Outline,
        mass: f64,
        friction: f64,
        core: RigidBodyHandle,
        world: &mut PhysicsWorld,
    ) -> Self {
        let lattice = config.lattice(half_extents, top);
        let rest = lattice.positions.clone();
        let node_mass = config.mass_share * mass / rest.len() as f64;
        // Springs only: cells keep their volume and push back what has been crushed.
        let edges = lattice.cell_edges();
        let whole: SoftBody = lattice.into();
        let material = SoftBodyMaterial {
            edge_softness: SpringCoefficients::new(config.stiffness, 1.0),
            edge_plastic_yield: config.yield_strain,
            // All that is beyond the yield is kept, whatever the duration of a step.
            edge_plastic_creep: f64::INFINITY,
            edge_plastic_max: config.crush,
            ..SoftBodyMaterial::default()
        };
        let skin = ColliderBuilder::ball(1.0)
            .friction(friction)
            .collision_groups(InteractionGroups::new(
                SHELL_GROUP,
                Group::ALL ^ CORE_GROUP,
                InteractionTestMode::And,
            ));
        let pose = *world.bodies[core].position();
        let nodes: Vec<DVec3> = rest
            .iter()
            .map(|local| pose.transform_point(*local))
            .collect();
        let handle = world.insert_soft_body(
            SoftBodyBuilder::new(nodes.clone())
                .edges(edges)
                .surface(whole.boundary().to_vec())
                .material(material)
                .particle_mass(node_mass)
                .particle_radius(NODE_RADIUS)
                .can_sleep(false)
                .surface_collider(skin),
        );
        let soft = &mut world.soft_bodies[handle];
        for (i, node) in nodes.iter().enumerate() {
            soft.set_particle_velocity(i, world.bodies[core].velocity_at_point(*node));
            // The middle rows, wherever they have been moved to.
            let along = config.nodes[2];
            let even = 2.0 * (i % along) as f64 / (along - 1) as f64 - 1.0;
            if even.abs() < HELD {
                soft.attach_particle(i, core, &world.bodies);
            }
        }
        Self {
            nodes: config.nodes,
            noticed: vec![DVec3::ZERO; rest.len()],
            changes: 0,
            rest,
            handle,
            root: soft.root_body(),
        }
    }

    /// Takes the dents out: every node goes back to its place around the core, moving with it.
    pub fn repair(&mut self, core: RigidBodyHandle, world: &mut PhysicsWorld) {
        let pose = *world.bodies[core].position();
        let soft = &mut world.soft_bodies[self.handle];
        soft.reset_plasticity();
        for (i, rest) in self.rest.iter().enumerate() {
            soft.set_particle_position(i, pose.transform_point(*rest));
        }
        self.follow(core, world);
        self.notice(core, world);
    }

    /// Takes the shell out of the world.
    pub fn remove(self, world: &mut PhysicsWorld) {
        world.remove_soft_body(self.handle);
        world.remove_body_with_colliders(self.root, true);
    }

    /// Follows a core that has been moved from `before` and stopped. Dents stay.
    pub fn place(&self, before: Pose, after: Pose, world: &mut PhysicsWorld) {
        let soft = &mut world.soft_bodies[self.handle];
        for i in 0..soft.num_particles() {
            let local = before.inverse_transform_point(soft.particle_position(i));
            soft.set_particle_position(i, after.transform_point(local));
            soft.set_particle_velocity(i, DVec3::ZERO);
        }
    }

    /// Gives the nodes the velocity of the core they surround.
    pub fn follow(&self, core: RigidBodyHandle, world: &mut PhysicsWorld) {
        let soft = &mut world.soft_bodies[self.handle];
        for i in 0..soft.num_particles() {
            let velocity = world.bodies[core].velocity_at_point(soft.particle_position(i));
            soft.set_particle_velocity(i, velocity);
        }
    }

    /// How far each node is from where it belongs around `core`.
    fn moved(&self, core: RigidBodyHandle, world: &PhysicsWorld) -> impl Iterator<Item = DVec3> {
        let pose = *world.bodies[core].position();
        world.soft_bodies[self.handle]
            .particle_positions()
            .zip(&self.rest)
            .map(move |(now, rest)| pose.inverse_transform_point(now) - *rest)
    }

    /// Counts a change if a node has moved enough since the last one.
    pub fn notice(&mut self, core: RigidBodyHandle, world: &PhysicsWorld) {
        let far = |(now, then): (DVec3, &DVec3)| now.distance_squared(*then) > NOTICED * NOTICED;
        if self.moved(core, world).zip(&self.noticed).any(far) {
            self.noticed = self.moved(core, world).collect();
            self.changes += 1;
        }
    }

    /// How far the nodes are from where they belong around `core`.
    pub fn dents(&self, core: RigidBodyHandle, world: &PhysicsWorld) -> Dents<'_> {
        Dents {
            nodes: self.nodes,
            rest: &self.rest,
            moved: self.moved(core, world).collect(),
            changes: self.changes,
        }
    }

    /// The colliders of the shell.
    pub fn colliders(&self, world: &PhysicsWorld) -> Vec<ColliderHandle> {
        world.soft_bodies[self.handle]
            .meshes()
            .map(SoftCollisionMesh::collider)
            .collect()
    }

    /// The body its colliders belong to.
    pub fn root(&self) -> RigidBodyHandle {
        self.root
    }

    /// The soft body, for tests.
    #[cfg(test)]
    pub fn soft<'a>(&self, world: &'a PhysicsWorld) -> &'a SoftBody {
        &world.soft_bodies[self.handle]
    }
}

#[cfg(test)]
mod tests {
    use glam::DQuat;

    use super::*;
    use crate::{
        GRAVITY, Obstacle, PlaneWorld, STEP, Simulation, Solid, Surface, SurfaceKind,
        VehicleConfig, VehicleId, VehicleSpec,
    };

    const FILES: [(&str, &str); 12] = [
        ("car", include_str!("../../../assets/vehicles/car.toml")),
        ("plane", include_str!("../../../assets/vehicles/plane.toml")),
        ("boat", include_str!("../../../assets/vehicles/boat.toml")),
        ("van", include_str!("../../../assets/vehicles/van.toml")),
        (
            "offroader",
            include_str!("../../../assets/vehicles/offroader.toml"),
        ),
        (
            "biplane",
            include_str!("../../../assets/vehicles/biplane.toml"),
        ),
        (
            "trawler",
            include_str!("../../../assets/vehicles/trawler.toml"),
        ),
        (
            "seaplane",
            include_str!("../../../assets/vehicles/seaplane.toml"),
        ),
        (
            "amphibian",
            include_str!("../../../assets/vehicles/amphibian.toml"),
        ),
        ("jet", include_str!("../../../assets/vehicles/jet.toml")),
        (
            "helicopter",
            include_str!("../../../assets/vehicles/helicopter.toml"),
        ),
        (
            "seacopter",
            include_str!("../../../assets/vehicles/seacopter.toml"),
        ),
    ];

    const STONE: Surface = Surface {
        friction: 0.9,
        kind: SurfaceKind::Rock,
    };

    /// A vehicle with its shell and no forces of its own, far above the ground.
    fn bare(text: &str) -> VehicleSpec {
        let config = VehicleConfig::from_toml(text).expect("a sound file");
        VehicleSpec {
            shell: config.shell(),
            models: Vec::new(),
            ..config.vehicle(DVec3::Y * 2000.0, DQuat::from_rotation_y(0.4))
        }
    }

    /// Mass, centre, momentum and spin about the centre of core and nodes together, with the
    /// inertia about the centre, all in world coordinates.
    fn whole(sim: &Simulation, id: VehicleId) -> (f64, DVec3, DVec3, DVec3, DMat3) {
        let (core, shell) = sim.core_and_shell(id);
        let own = core.mass_properties().local_mprops;
        let turn = DMat3::from_quat(*core.rotation());
        let own_inertia = turn * own.reconstruct_inertia_matrix() * turn.transpose();
        let (core_mass, core_centre) = (core.mass(), core.center_of_mass());

        let nodes = || shell.particles().iter();
        let mass = core_mass + nodes().map(|p| p.mass()).sum::<f64>();
        let centre = (core_centre * core_mass
            + nodes().map(|p| p.position() * p.mass()).sum::<DVec3>())
            / mass;
        let momentum =
            core.linvel() * core_mass + nodes().map(|p| p.velocity() * p.mass()).sum::<DVec3>();
        let spin = own_inertia * core.angvel()
            + (core_centre - centre).cross(core.linvel() * core_mass)
            + nodes()
                .map(|p| (p.position() - centre).cross(p.velocity() * p.mass()))
                .sum::<DVec3>();
        let inertia = nodes().fold(
            own_inertia + point_inertia(core_centre - centre, core_mass),
            |sum, p| sum + point_inertia(p.position() - centre, p.mass()),
        );
        (mass, centre, momentum, spin, inertia)
    }

    /// How far the nodes are from their places.
    fn moved(sim: &Simulation, id: VehicleId) -> Vec<DVec3> {
        sim.dents(id).expect("a shell").moved
    }

    fn deepest(sim: &Simulation, id: VehicleId) -> f64 {
        moved(sim, id)
            .iter()
            .map(|m| m.length())
            .fold(0.0, f64::max)
    }

    fn furthest_apart(a: &[DVec3], b: &[DVec3]) -> f64 {
        a.iter()
            .zip(b)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0, f64::max)
    }

    #[test]
    fn core_and_nodes_together_are_the_vehicle_of_the_file() {
        for (name, text) in FILES {
            let spec = bare(text);
            let (mass, rotation) = (spec.mass, spec.rotation);
            let centre = spec.position + rotation * spec.centre_of_mass;
            let inertia = spec
                .inertia
                .unwrap_or_else(|| box_inertia(spec.half_extents, mass));
            let mut sim = Simulation::new(PlaneWorld::flat(STONE));
            let id = sim.spawn(spec);
            let (m, c, _, _, i) = whole(&sim, id);
            let turn = DMat3::from_quat(rotation);
            let local = turn.transpose() * i * turn;
            assert!((m / mass - 1.0).abs() < 1e-9, "{name}: mass {m}");
            assert!((c - centre).length() < 1e-9, "{name}: centre {c}");
            for k in 0..3 {
                let wanted = DMat3::from_diagonal(inertia).col(k);
                let off = (local.col(k) - wanted).length() / inertia.max_element();
                assert!(off < 1e-9, "{name}: inertia {local}");
            }
        }
    }

    #[test]
    fn a_falling_vehicle_keeps_its_momentum() {
        for (name, text) in FILES {
            let mut sim = Simulation::new(PlaneWorld::flat(STONE));
            let id = sim.spawn(VehicleSpec {
                velocity: DVec3::new(3.0, 1.0, -20.0),
                angular_velocity: DVec3::new(0.0, 0.5, 0.0),
                ..bare(text)
            });
            let (mass, _, before, spin, _) = whole(&sim, id);
            for _ in 0..240 {
                sim.step();
            }
            let (_, _, after, spin_after, _) = whole(&sim, id);
            let fallen = DVec3::NEG_Y * GRAVITY * mass * 240.0 * STEP;
            let lost = (after - before - fallen).length() / before.length();
            let unspun = (spin_after - spin).length() / spin.length();
            println!("{name}: momentum off by {lost:.1e}, spin by {unspun:.1e}");
            assert!(lost < 1e-6, "{name}: momentum off by {lost:e}");
            // The springs that hold the shell to a spinning core are off by a term that shrinks with
            // the step: half the step, half the loss. It is largest in the boat, whose core has its
            // centre far aft of that of the shell.
            assert!(unspun < 2e-5, "{name}: spin off by {unspun:e}");
        }
    }

    /// A car that has run into a wall at 15 m/s.
    fn crashed(dt: f64) -> (Simulation, VehicleId) {
        let mut sim = Simulation::new(PlaneWorld::flat(STONE));
        sim.set_step(dt);
        sim.add_obstacle(Obstacle {
            shape: Solid::Box(DVec3::new(6.0, 3.0, 1.0)),
            position: DVec3::new(0.0, 0.0, -4.0),
            rotation: DQuat::IDENTITY,
            surface: STONE,
        });
        let config = VehicleConfig::from_toml(FILES[0].1).unwrap();
        let id = sim.spawn(VehicleSpec {
            shell: config.shell(),
            velocity: DVec3::NEG_Z * 15.0,
            ..config.vehicle(DVec3::ZERO, DQuat::IDENTITY)
        });
        for _ in 0..(2.0 / dt) as usize {
            sim.step();
        }
        (sim, id)
    }

    #[test]
    fn a_dent_is_carried_along_and_lasts_until_repaired() {
        let (mut sim, id) = crashed(STEP);
        let dented = moved(&sim, id);
        assert!(deepest(&sim, id) > 0.1, "dented by {}", deepest(&sim, id));

        sim.place(
            id,
            DVec3::new(300.0, 5.0, 40.0),
            DQuat::from_rotation_y(2.0),
        );
        assert!(furthest_apart(&dented, &moved(&sim, id)) < 1e-9);
        for _ in 0..480 {
            sim.step();
        }
        let shifted = furthest_apart(&dented, &moved(&sim, id));
        assert!(shifted < 0.03, "the dent moved by {shifted}");

        sim.repair(id);
        assert!(deepest(&sim, id) < 1e-9);
        for _ in 0..240 {
            sim.step();
        }
        assert!(deepest(&sim, id) < 0.01, "still {}", deepest(&sim, id));
    }

    #[test]
    fn a_dent_hardly_depends_on_the_step() {
        let depth = |dt| {
            let (sim, id) = crashed(dt);
            deepest(&sim, id)
        };
        let (whole, half) = (depth(STEP), depth(STEP / 2.0));
        println!("{whole:.3} m deep, with half the step {half:.3} m");
        assert!((half / whole - 1.0).abs() < 0.2);
    }

    #[test]
    fn the_skin_is_as_high_as_the_outline_everywhere() {
        for (name, text) in FILES {
            let config = VehicleConfig::from_toml(text).unwrap();
            let half = DVec3::from_array(config.half_extents());
            let rows = config.shell_rows().expect("a shell");
            assert_eq!(rows.first().unwrap()[0], -half.z);
            assert_eq!(rows.last().unwrap()[0], half.z);
            for ends in rows.windows(2) {
                let ([a, low, _], [b, high, _]) = (ends[0], ends[1]);
                assert!(b - a > 0.01, "{name}: rows at {a} and {b}");
                for k in 0..=10 {
                    let share = f64::from(k) / 10.0;
                    let z = a + (b - a) * share;
                    let off = low + (high - low) * share - config.top().at(z, half);
                    assert!(off.abs() < 1e-9, "{name}: {off} m off at {z}");
                }
            }
        }
    }

    #[test]
    fn the_rows_under_a_box_are_evenly_spaced() {
        let rows = ShellConfig::default().rows(&Outline::default());
        let steps = rows.windows(2).map(|two| two[1] - two[0]);
        assert_eq!(rows.len(), 7);
        assert!(
            steps
                .into_iter()
                .all(|step| (step - 1.0 / 3.0).abs() < 1e-12)
        );
    }
}
