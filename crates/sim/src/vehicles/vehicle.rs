//! Any kind of vehicle, as read from a file.

use glam::{DQuat, DVec3};

use crate::{
    AttachmentSpec, BoatConfig, BowConfig, BuoyancyConfig, CarConfig, ConfigError, FloatsConfig,
    FoilSpec, HelicopterConfig, OutboardConfig, Outline, PlaneConfig, ShellConfig, SurfaceConfig,
    VehicleSpec,
};

/// The outline of a hull that meets the water, in the coordinates of the vehicle.
#[derive(Clone, Copy, Debug)]
pub struct HullShape {
    /// Centre of the box around it.
    pub centre: DVec3,
    /// Half width, half height and half length of that box, in metres.
    pub half_extents: DVec3,
    /// How its front narrows, if it does.
    pub bow: Option<BowConfig>,
}

/// A vehicle described in a text file.
#[derive(Clone, Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "there is one for each vehicle, not thousands"
)]
pub enum VehicleConfig {
    /// On wheels.
    Car(CarConfig),
    /// With wings.
    Plane(PlaneConfig),
    /// With an outboard engine.
    Boat(BoatConfig),
    /// With a rotor.
    Helicopter(HelicopterConfig),
}

impl VehicleConfig {
    /// Reads and checks a vehicle file. A file with axles is a car; one with an outboard engine is
    /// a boat; one with a rotor is a helicopter; one with lifting surfaces is an aircraft.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let table: toml::Table = toml::from_str(text).map_err(ConfigError::Parse)?;
        if table.contains_key("axles") {
            CarConfig::from_toml(text).map(Self::Car)
        } else if table.contains_key("outboard") {
            BoatConfig::from_toml(text).map(Self::Boat)
        } else if table.contains_key("rotor") {
            HelicopterConfig::from_toml(text).map(Self::Helicopter)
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
            Self::Helicopter(helicopter) => helicopter.body.mass,
        }
    }

    /// The bodywork the file asks for. [`VehicleConfig::vehicle`] leaves it out, and
    /// [`VehicleConfig::damageable`] puts it in.
    pub fn shell(&self) -> Option<ShellConfig> {
        match self {
            Self::Car(car) => car.shell,
            Self::Plane(plane) => plane.shell,
            Self::Boat(boat) => boat.shell,
            Self::Helicopter(helicopter) => helicopter.shell,
        }
    }

    /// Leaves out the bodywork that can be dented and the attachments that can be bent.
    pub fn make_rigid(&mut self) {
        match self {
            Self::Car(car) => (car.shell, car.attachments) = (None, None),
            Self::Plane(plane) => (plane.shell, plane.attachments) = (None, None),
            Self::Boat(boat) => boat.shell = None,
            Self::Helicopter(helicopter) => {
                (helicopter.shell, helicopter.attachments) = (None, None);
            }
        }
    }

    /// What bends when it is hit hard, in the order of [`Simulation::bends`](crate::Simulation::bends).
    /// Empty if the file does not ask for it.
    pub fn attached(&self) -> Vec<AttachmentSpec> {
        match self {
            Self::Car(car) => car.attached(),
            Self::Plane(plane) => plane.attached(),
            Self::Boat(_) => Vec::new(),
            Self::Helicopter(helicopter) => helicopter.attached(),
        }
    }

    /// The strips of wing, tail and rudders, in the order of their telemetry, each with the index of the attachment
    /// it hangs on. A vehicle that does not bend has indices too, but no [attachments](Self::attached).
    pub fn held_strips(&self) -> Vec<(FoilSpec, Option<usize>)> {
        match self {
            Self::Car(car) => car.strips().into_iter().map(|s| (s, None)).collect(),
            Self::Plane(plane) => plane.held_strips(),
            Self::Boat(boat) => boat.strips().into_iter().map(|s| (s, None)).collect(),
            Self::Helicopter(helicopter) => helicopter.held_strips(),
        }
    }

    /// The surfaces that the [strips](Self::held_strips) are made from, in the same order: a mirrored one gives two.
    pub fn surfaces(&self) -> &[SurfaceConfig] {
        match self {
            Self::Car(car) => &car.surfaces,
            Self::Plane(plane) => &plane.surfaces,
            Self::Boat(boat) => &boat.surfaces,
            Self::Helicopter(helicopter) => &helicopter.surfaces,
        }
    }

    /// Half width, half height and half length of the hull, in metres.
    pub fn half_extents(&self) -> [f64; 3] {
        match self {
            Self::Car(car) => car.body.half_extents,
            Self::Plane(plane) => plane.body.half_extents,
            Self::Boat(boat) => boat.body.half_extents,
            Self::Helicopter(helicopter) => helicopter.body.half_extents,
        }
    }

    /// How high the top of the hull is from nose to tail.
    pub fn top(&self) -> &Outline {
        match self {
            Self::Car(car) => &car.body.top,
            Self::Plane(plane) => &plane.body.top,
            Self::Boat(boat) => &boat.body.top,
            Self::Helicopter(helicopter) => &helicopter.body.top,
        }
    }

    /// Where each row of nodes of the bodywork is along the hull, how high the hull is there and half of how
    /// wide it is, from nose to tail and in metres.
    pub fn shell_rows(&self) -> Option<Vec<[f64; 3]>> {
        let half = DVec3::from_array(self.half_extents());
        let rows = self.shell()?.rows(self.top()).into_iter();
        let bow = match self {
            Self::Boat(boat) => boat.buoyancy.bow,
            _ => None,
        };
        let place = |row| {
            let z = row * half.z;
            let share = bow.map_or(1.0, |bow| bow.breadth(half.z, z));
            [z, self.top().at(z, half), half.x * share]
        };
        Some(rows.map(place).collect())
    }

    /// Whether the vehicle lives on the water: it has neither wheels nor skids.
    pub fn afloat(&self) -> bool {
        match self {
            Self::Car(_) => false,
            Self::Plane(plane) => plane.gear.is_empty(),
            Self::Boat(_) => true,
            Self::Helicopter(helicopter) => helicopter.floats.is_some(),
        }
    }

    /// The pair of floats under the vehicle, if it has them.
    pub fn floats(&self) -> Option<&FloatsConfig> {
        match self {
            Self::Car(_) | Self::Boat(_) => None,
            Self::Plane(plane) => plane.floats.as_ref(),
            Self::Helicopter(helicopter) => helicopter.floats.as_ref(),
        }
    }

    /// The propeller in the water, if there is one. Its engine is the last in the telemetry.
    pub fn outboard(&self) -> Option<&OutboardConfig> {
        match self {
            Self::Car(car) => car.outboard.as_ref(),
            Self::Plane(_) | Self::Helicopter(_) => None,
            Self::Boat(boat) => Some(&boat.outboard),
        }
    }

    /// Whether the vehicle has wheels.
    pub fn has_wheels(&self) -> bool {
        match self {
            Self::Car(_) => true,
            Self::Plane(plane) => !plane.gear.is_empty(),
            Self::Boat(_) | Self::Helicopter(_) => false,
        }
    }

    /// The hulls that the vehicle rides the water on: its floats, or else the hull.
    pub fn hulls(&self) -> Vec<HullShape> {
        if let Some(floats) = self.floats() {
            return floats.outlines().to_vec();
        }
        let buoyancy: Option<&BuoyancyConfig> = match self {
            Self::Car(car) => car.buoyancy.as_ref(),
            Self::Plane(plane) => plane.buoyancy.as_ref(),
            Self::Boat(boat) => Some(&boat.buoyancy),
            Self::Helicopter(helicopter) => helicopter.buoyancy.as_ref(),
        };
        vec![HullShape {
            centre: DVec3::ZERO,
            half_extents: DVec3::from_array(self.half_extents()),
            bow: buoyancy.and_then(|buoyancy| buoyancy.bow),
        }]
    }

    /// Half the widest track and half the distance between the front and back wheels.
    pub fn footprint(&self) -> (f64, f64) {
        match self {
            Self::Car(car) => car.footprint(),
            Self::Plane(plane) => plane.footprint(),
            Self::Boat(boat) => boat.footprint(),
            Self::Helicopter(helicopter) => helicopter.footprint(),
        }
    }

    /// Height of the centre of the hull above level ground, or above calm water for a vehicle that
    /// is [`afloat`](Self::afloat), when it is at rest.
    pub fn ride_height(&self) -> f64 {
        match self {
            Self::Car(car) => car.ride_height(),
            Self::Plane(plane) => plane.ride_height(),
            Self::Boat(boat) => boat.ride_height(),
            Self::Helicopter(helicopter) => helicopter.ride_height(),
        }
    }

    /// The same as [`vehicle`](Self::vehicle), but with bodywork that is dented and attachments that
    /// bend, if the file asks for either: all that is drawn then hits what it meets.
    pub fn damageable(&self, ground: DVec3, rotation: DQuat) -> VehicleSpec {
        let mut spec = self.vehicle(ground, rotation);
        spec.shell = self.shell();
        let attachments = self.attached();
        let solids = match self {
            Self::Car(car) => car.solids(),
            Self::Plane(plane) => plane.solids(),
            Self::Boat(boat) => boat.solids(),
            Self::Helicopter(helicopter) => helicopter.solids(),
        };
        if spec.shell.is_some() || !attachments.is_empty() {
            spec.attachments = attachments;
            spec.parts.extend(solids);
        }
        spec
    }

    /// The vehicle standing on `ground`, turned by `rotation`; one that is
    /// [`afloat`](Self::afloat) floats there, `ground` being a point of the water surface. It heads towards -z when unturned.
    pub fn vehicle(&self, ground: DVec3, rotation: DQuat) -> VehicleSpec {
        match self {
            Self::Car(car) => car.vehicle(ground, rotation),
            Self::Plane(plane) => plane.vehicle(ground, rotation),
            Self::Boat(boat) => boat.vehicle(ground, rotation),
            Self::Helicopter(helicopter) => helicopter.vehicle(ground, rotation),
        }
    }
}
