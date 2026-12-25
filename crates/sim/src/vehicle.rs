//! Any kind of vehicle, as read from a file.

use glam::{DQuat, DVec3};

use crate::{BoatConfig, CarConfig, ConfigError, PlaneConfig, ShellConfig, VehicleSpec};

/// A vehicle described in a text file.
#[derive(Clone, Debug)]
pub enum VehicleConfig {
    /// On wheels.
    Car(CarConfig),
    /// With wings.
    Plane(PlaneConfig),
    /// With an outboard engine.
    Boat(BoatConfig),
}

impl VehicleConfig {
    /// Reads and checks a vehicle file. A file with an outboard engine is a boat; one with
    /// lifting surfaces and no outboard is an aircraft.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let table: toml::Table = toml::from_str(text).map_err(ConfigError::Parse)?;
        if table.contains_key("outboard") {
            BoatConfig::from_toml(text).map(Self::Boat)
        } else if table.contains_key("surfaces") {
            PlaneConfig::from_toml(text).map(Self::Plane)
        } else {
            CarConfig::from_toml(text).map(Self::Car)
        }
    }

    /// Mass of the whole vehicle, in kilograms.
    pub fn mass(&self) -> f64 {
        match self {
            Self::Car(car) => car.body.mass,
            Self::Plane(plane) => plane.body.mass,
            Self::Boat(boat) => boat.body.mass,
        }
    }

    /// The bodywork the file asks for. [`VehicleConfig::vehicle`] leaves it out: whoever wants a
    /// vehicle that can be dented puts it in [`VehicleSpec::shell`].
    pub fn shell(&self) -> Option<ShellConfig> {
        match self {
            Self::Car(car) => car.shell,
            Self::Plane(plane) => plane.shell,
            Self::Boat(boat) => boat.shell,
        }
    }

    /// Leaves out the bodywork that can be dented.
    pub fn make_rigid(&mut self) {
        *match self {
            Self::Car(car) => &mut car.shell,
            Self::Plane(plane) => &mut plane.shell,
            Self::Boat(boat) => &mut boat.shell,
        } = None;
    }

    /// Half width, half height and half length of the hull, in metres.
    pub fn half_extents(&self) -> [f64; 3] {
        match self {
            Self::Car(car) => car.body.half_extents,
            Self::Plane(plane) => plane.body.half_extents,
            Self::Boat(boat) => boat.body.half_extents,
        }
    }

    /// Half the widest track and half the distance between the front and back wheels.
    pub fn footprint(&self) -> (f64, f64) {
        match self {
            Self::Car(car) => car.footprint(),
            Self::Plane(plane) => plane.footprint(),
            Self::Boat(boat) => boat.footprint(),
        }
    }

    /// Height of the centre of the hull above level ground, or above calm water for a boat,
    /// when the vehicle is at rest.
    pub fn ride_height(&self) -> f64 {
        match self {
            Self::Car(car) => car.ride_height(),
            Self::Plane(plane) => plane.ride_height(),
            Self::Boat(boat) => boat.ride_height(),
        }
    }

    /// The vehicle standing on `ground`, turned by `rotation`; a boat floats there, `ground`
    /// being a point of the water surface. It heads towards -z when unturned.
    pub fn vehicle(&self, ground: DVec3, rotation: DQuat) -> VehicleSpec {
        match self {
            Self::Car(car) => car.vehicle(ground, rotation),
            Self::Plane(plane) => plane.vehicle(ground, rotation),
            Self::Boat(boat) => boat.vehicle(ground, rotation),
        }
    }
}
