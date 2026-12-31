//! Solid things that stand in the world: ramps, walls, crates, barrels.

use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2};

use glam::{DQuat, DVec3};
use rapier3d_f64::prelude::*;
use triphibian_environment::{ObstacleConfig, ObstacleShape, Surface};

/// The shape of an [`Obstacle`], about its centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Solid {
    /// A box, given by its half sizes in metres.
    Box(DVec3),
    /// Its axis is along y.
    Cylinder {
        /// In metres.
        radius: f64,
        /// In metres.
        height: f64,
    },
    /// Its point is towards y. The centre is half way up.
    Cone {
        /// Of the base, in metres.
        radius: f64,
        /// In metres.
        height: f64,
    },
    /// A ball, given by its radius in metres.
    Ball(f64),
}

/// How far a round end is held back behind the square foot that stands for it, in metres.
const HELD_BACK: f64 = 0.004;
/// Half thickness of the square plate under a cone, as a share of its height.
const PLATE: f64 = 0.02;

impl Solid {
    /// Half sizes in metres of the box round it.
    pub fn half_extents(&self) -> DVec3 {
        match *self {
            Self::Box(half) => half,
            Self::Cylinder { radius, height } | Self::Cone { radius, height } => {
                DVec3::new(radius, height / 2.0, radius)
            }
            Self::Ball(radius) => DVec3::splat(radius),
        }
    }

    /// Its collider. Cylinders and cones stand on a square foot, a little longer than the round part and
    /// inside its rim: round ends that stand on each other tremble, and piles of them fall.
    pub(crate) fn collider(&self) -> ColliderBuilder {
        let at = |y: f64| Pose::from_translation(DVec3::Y * y);
        match *self {
            Self::Box(half) => ColliderBuilder::cuboid(half.x, half.y, half.z),
            Self::Cylinder { radius, height } => {
                let half = height / 2.0;
                let foot = 0.98 * radius * FRAC_1_SQRT_2;
                ColliderBuilder::compound(vec![
                    (at(0.0), SharedShape::cylinder(half - HELD_BACK, radius)),
                    (at(0.0), SharedShape::cuboid(foot, half, foot)),
                ])
            }
            Self::Cone { radius, height } => {
                let half = height / 2.0;
                let (foot, plate) = (radius * FRAC_1_SQRT_2, PLATE * height);
                ColliderBuilder::compound(vec![
                    (at(HELD_BACK), SharedShape::cone(half - HELD_BACK, radius)),
                    (at(plate - half), SharedShape::cuboid(foot, plate, foot)),
                ])
            }
            Self::Ball(radius) => ColliderBuilder::ball(radius),
        }
    }
}

/// Something solid in the world: a ramp, a wall, a platform; or with a mass, a crate or a barrel. See
/// [`Simulation::add_obstacle`](crate::Simulation::add_obstacle) and
/// [`Simulation::add_thing`](crate::Simulation::add_thing).
#[derive(Clone, Copy, Debug)]
pub struct Obstacle {
    /// Shape and size.
    pub shape: Solid,
    /// Position of the centre.
    pub position: DVec3,
    /// Orientation.
    pub rotation: DQuat,
    /// What it is made of.
    pub surface: Surface,
}

/// Thickness of a ramp.
const RAMP_THICKNESS: f64 = 0.4;
/// Depth below the ground of the lower end of a ramp.
const RAMP_FOOT_DEPTH: f64 = 0.25;

/// A ramp whose foot is higher than this over the ground stands on posts, in metres.
const HIGH: f64 = 1.0;
/// Side of a post, and how far it stands inside the edges of the ramp.
const POST: f64 = 0.4;
const INSIDE: f64 = 0.1;
/// The posts along a ramp are at most this far apart.
const SPAN: f64 = 6.0;

impl Obstacle {
    /// A ramp rising towards +x from `foot`, the middle of its lower edge, at ground level.
    /// `angle` is in radians, `length` is measured along the slope and `width` along z.
    ///
    /// The slab carries on below the ground past the foot. A solid edge flush with the ground
    /// can stop a fast hull dead, as if it were a wall (see `docs/rapier-spike.md`).
    pub fn ramp(foot: DVec3, angle: f64, length: f64, width: f64, surface: Surface) -> Self {
        let rotation = DQuat::from_rotation_z(angle);
        let buried = RAMP_FOOT_DEPTH / angle.sin().max(0.05);
        let half_extents = DVec3::new((length + buried) / 2.0, RAMP_THICKNESS / 2.0, width / 2.0);
        // Middle of the upper face, then half a thickness down.
        let along = rotation * DVec3::X * ((length - buried) / 2.0);
        let down = rotation * DVec3::NEG_Y * half_extents.y;
        Self {
            shape: Solid::Box(half_extents),
            position: foot + along + down,
            rotation,
            surface,
        }
    }

    /// The obstacles that one entry in the file of a flat world stands for, in the order of the row.
    pub fn row(described: &ObstacleConfig, surface: Surface) -> impl Iterator<Item = Self> {
        let ObstacleConfig {
            at,
            heading,
            count,
            step,
            shape,
            ..
        } = *described;
        // Headings go round like the hands of a clock, rotations the other way.
        let yaw = -heading.to_radians();
        (0..count).map(move |i| {
            let at = at + step * f64::from(i);
            let standing = |shape: Solid| Self {
                shape,
                position: at + DVec3::Y * shape.half_extents().y,
                rotation: DQuat::from_rotation_y(yaw),
                surface,
            };
            match shape {
                ObstacleShape::Box { size } => standing(Solid::Box(DVec3::from_array(size) / 2.0)),
                ObstacleShape::Cylinder { radius, height } => {
                    standing(Solid::Cylinder { radius, height })
                }
                ObstacleShape::Cone { radius, height } => standing(Solid::Cone { radius, height }),
                ObstacleShape::Ball { radius } => standing(Solid::Ball(radius)),
                // Unturned it rises towards +x, and with a heading of zero towards -z.
                ObstacleShape::Ramp {
                    length,
                    width,
                    angle,
                } => Self::ramp(at, angle.to_radians(), length, width, surface)
                    .turned(at, FRAC_PI_2 + yaw),
            }
        })
    }

    /// What holds up the ramps of an entry that start high over the ground, which is at this height: posts in
    /// pairs, up into the ramp. A ramp in deep water would hang in it otherwise.
    pub fn posts(
        described: &ObstacleConfig,
        surface: Surface,
        ground: f64,
    ) -> impl Iterator<Item = Self> {
        let ramp = matches!(described.shape, ObstacleShape::Ramp { .. });
        let high = move |ramp: &Self| ramp.lowest() - ground > HIGH - RAMP_FOOT_DEPTH;
        let ramps = Self::row(described, surface).filter(move |one| ramp && high(one));
        ramps.flat_map(move |ramp| {
            let half = ramp.shape.half_extents();
            let ends = (half.x - POST).max(0.0);
            let side = (half.z - POST / 2.0 - INSIDE).max(0.0);
            let spans = (2.0 * ends / SPAN).ceil().max(1.0);
            let along = ramp.rotation * DVec3::X;
            let yaw = DQuat::from_rotation_y((-along.z).atan2(along.x));
            (0..=spans as u32).flat_map(move |k| {
                let x = ends * (2.0 * f64::from(k) / spans - 1.0);
                [-side, side].map(|z| {
                    // They end in the middle of the planks.
                    let top = ramp.position + ramp.rotation * DVec3::new(x, 0.0, z);
                    let height = top.y - ground;
                    Self {
                        shape: Solid::Box(DVec3::new(POST, height, POST) / 2.0),
                        position: top - DVec3::Y * (height / 2.0),
                        rotation: yaw,
                        surface,
                    }
                })
            })
        })
    }

    /// Height of its lowest corner, if it is a box.
    fn lowest(&self) -> f64 {
        let half = self.shape.half_extents();
        let reach = |axis: DVec3, half: f64| (self.rotation * axis).y.abs() * half;
        self.position.y
            - reach(DVec3::X, half.x)
            - reach(DVec3::Y, half.y)
            - reach(DVec3::Z, half.z)
    }

    /// The same obstacle turned by `yaw` radians about the vertical through `pivot`.
    pub fn turned(self, pivot: DVec3, yaw: f64) -> Self {
        let turn = DQuat::from_rotation_y(yaw);
        Self {
            position: pivot + turn * (self.position - pivot),
            rotation: turn * self.rotation,
            ..self
        }
    }
}
