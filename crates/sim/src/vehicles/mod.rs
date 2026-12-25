//! The vehicles: what their files say, and which [`forces`](crate::forces) each is made of.

mod boat;
mod car;
mod car_config;
mod floats;
mod plane;
mod vehicle;

pub use boat::BoatConfig;
pub use car::Car;
pub use car_config::{
    AxleConfig, BodyConfig, BrakeConfig, CarConfig, SteeringConfig, TractionConfig,
};
pub use floats::FloatsConfig;
pub use plane::{PlaneBodyConfig, PlaneConfig, SurfaceConfig, TravelConfig};
pub use vehicle::{HullShape, VehicleConfig};
