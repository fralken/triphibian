//! Learning exercise: a tiny rigid-body core written from scratch.
//!
//! It knows boxes, gravity, planes and Coulomb friction, which is enough to show how a physics
//! engine moves bodies and keeps them out of each other. The game does not use it: it is compared
//! with Rapier in `tests/against_rapier.rs`. See `docs/physics.md`.
#![warn(missing_docs)]

mod body;
mod world;

pub use body::RigidBody;
pub use world::{Plane, World};
