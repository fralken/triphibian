//! The interface of everything that produces forces: tyres, wings, propellers and so on.

use std::any::Any;

use glam::DVec3;
use triphibian_environment::Environment;

use crate::{Body, Controls, Ground, GroundHit, Telemetry, ThingId, VehicleId};

/// A part of a vehicle that produces forces.
pub trait ForceModel: Any + Send + Sync {
    /// Registers the mounts the model needs. Called once, when the vehicle is spawned.
    fn attach(&mut self, body: &mut dyn Body);

    /// Reads the state of the world and adds the forces of one step.
    fn apply(&mut self, step: &mut Step<'_>);

    /// Forgets any internal state, because the vehicle has been put somewhere else.
    fn reset(&mut self) {}

    /// Goes on from the internal state of `before`, the same part of the vehicle this one takes the
    /// place of: see [`Simulation::replace`](crate::Simulation::replace). Whatever has a
    /// [`reset`](Self::reset) needs this too, but for what is worked out anew in every step.
    fn take_over(&mut self, _before: &dyn ForceModel) {}
}

/// Another model, if it is of the same type as the one asking.
pub(crate) fn same<T: ForceModel>(model: &dyn ForceModel) -> Option<&T> {
    (model as &dyn Any).downcast_ref()
}

/// Everything a [`ForceModel`] may use during one step.
pub struct Step<'a> {
    /// Duration of the step, in seconds.
    pub dt: f64,
    /// Simulated time at the start of the step, in seconds.
    pub time: f64,
    /// Controls of the vehicle carrying the model, already within range. What a model changes here
    /// is what the models after it see, in this step only: that is how a driver aid acts.
    pub controls: Controls,
    /// Height, surfaces, water and air.
    pub environment: &'a dyn Environment,
    /// Ray queries that ignore the vehicle carrying the model.
    pub ground: &'a dyn Ground,
    /// The hull carrying the model.
    pub body: &'a mut dyn Body,
    /// Data published for effects and instruments, cleared before every step.
    pub telemetry: &'a mut Telemetry,
    pub(crate) reactions: &'a mut Vec<Reaction>,
}

/// What a reaction acts on.
pub(crate) enum On {
    Vehicle(VehicleId),
    Thing(ThingId),
}

/// A force on another vehicle or on a thing, applied once all models have run.
pub(crate) struct Reaction {
    pub on: On,
    pub point: DVec3,
    pub force: DVec3,
}

impl Step<'_> {
    /// Applies `force` to what a ray hit, at the hit point: the other half of a force that the
    /// model took from it. Does nothing if the thing hit cannot move.
    pub fn push_back(&mut self, hit: &GroundHit, force: DVec3) {
        let on = hit.vehicle.map(On::Vehicle).or(hit.thing.map(On::Thing));
        if let Some(on) = on {
            self.reactions.push(Reaction {
                on,
                point: hit.point,
                force,
            });
        }
    }
}
