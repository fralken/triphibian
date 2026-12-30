//! The laws of force. Each is a [`ForceModel`] that reads the motion of a [`Body`](crate::Body) and
//! pushes it, or a piece of one.
//!
//! What a file says of a force, and the check on it, stand next to the force.
//!
//! None knows which vehicle it is mounted on: [`vehicles`](crate::vehicles) puts them together, and
//! this module uses nothing from there.

mod air_brake;
mod drag;
mod drivetrain;
mod floating;
mod foil;
mod gear;
mod hold;
mod jet;
mod model;
mod outboard;
mod propeller;
mod rotor;
mod running_gear;
mod stabiliser;
mod tyre;
mod wheel;

pub use air_brake::{AirBrake, AirBrakeConfig};
pub use drag::Drag;
pub use drivetrain::{Drivetrain, EngineConfig, EngineOutput, GearboxConfig};
pub use floating::{BowConfig, BuoyancyConfig, FloatPiece, Floating};
pub use foil::{Foil, FoilControl, FoilSpec, Section, SurfaceConfig};
pub use gear::{Gear, GroundSteeringConfig, LegConfig};
pub use hold::{Held, Hold, HoldConfig};
pub use jet::{Jet, JetConfig};
pub(crate) use model::On;
pub use model::{ForceModel, Step};
pub use outboard::{Outboard, OutboardConfig};
pub use propeller::{Propeller, PropellerConfig};
pub use rotor::{Rotor, RotorConfig, TailRotorConfig};
pub use running_gear::{AxleConfig, BrakeConfig, RunningGear, SteeringConfig, TractionConfig};
pub use stabiliser::{Stabiliser, StabiliserConfig};
pub use tyre::{TyreConfig, grip_curve};
pub use wheel::{SuspensionConfig, WheelConfig};
