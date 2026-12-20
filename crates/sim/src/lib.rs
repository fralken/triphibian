//! Physics of land, air and water vehicles, built on Rapier.
//!
//! A [`Simulation`] owns an [`Environment`] and any number of vehicles. Each vehicle is a hull
//! plus [`ForceModel`]s, which reach the world only through the [`Environment`], [`Ground`] and
//! [`Body`] traits. See `docs/physics.md`.
#![warn(missing_docs)]

mod body;
mod controls;
mod ground;
mod model;
mod simulation;
mod telemetry;
mod terrain;

pub use body::{Body, MountId, MountState};
pub use controls::Controls;
pub use ground::{Ground, GroundHit};
pub use model::{ForceModel, Step};
pub use simulation::{Obstacle, Simulation, VehicleId, VehicleSpec, VehicleState};
pub use telemetry::{Contact, EngineTelemetry, FoilTelemetry, Telemetry, WheelTelemetry};

pub use glam::{DQuat, DVec3};
pub use triphibian_environment::{Environment, Fluid, PlaneWorld, Surface, SurfaceKind};

/// Duration of one physics step, in seconds.
pub const STEP: f64 = 1.0 / 240.0;

/// Standard gravity, in m/s².
pub const GRAVITY: f64 = 9.81;
