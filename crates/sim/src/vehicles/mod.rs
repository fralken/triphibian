//! The vehicles: what their files say, and which [`forces`](crate::forces) each is made of.

mod attachments;
mod boat;
mod car;
mod floats;
mod helicopter;
mod hull;
mod plane;
mod vehicle;

pub use attachments::AttachmentsConfig;
pub use boat::BoatConfig;
pub use car::CarConfig;
pub use floats::FloatsConfig;
pub use helicopter::{BoomConfig, HelicopterConfig, SkidsConfig};
pub use hull::{BodyConfig, Outline, PlaneBodyConfig};
pub use plane::{PlaneConfig, TravelConfig};
pub use vehicle::{HullShape, VehicleConfig};
