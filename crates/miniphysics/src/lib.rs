//! Learning exercise: a vehicle simulator in small, written from scratch.
//!
//! One file for each idea, to be read in this order:
//!
//! 1. `body`: a rigid body, and what a force does to it.
//! 2. `world`: boxes that rest and slide on planes. In the game this is done by Rapier.
//! 3. `wheel`: suspension and tyre.
//! 4. `wing`: lift, drag and stall.
//! 5. `float`: Archimedes.
//! 6. `soft`: a body that is not rigid, and can be dented.
//!
//! A step goes like this: every model looks at the body and answers with a [`Push`], or several;
//! [`RigidBody::push`] lets them act; [`World::step`] adds gravity and contacts, and moves the body.
//!
//! The game does not use it. The tests compare it with theory, with Rapier and with the simulator
//! of the game, which knows much more: see `docs/physics.md`.
#![warn(missing_docs)]

mod body;
mod float;
mod soft;
mod wheel;
mod wing;
mod world;

pub use body::{Push, RigidBody};
pub use float::Float;
pub use soft::{Point, Soft, Spring};
pub use wheel::Wheel;
pub use wing::Strip;
pub use world::{Plane, World};
