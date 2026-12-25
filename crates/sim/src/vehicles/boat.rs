//! Boats described in text files: a hull that floats, an outboard engine, and the surfaces under
//! the water that steer it.

use glam::{DQuat, DVec3};
use serde::Deserialize;

use crate::{
    BodyConfig, BuoyancyConfig, ConfigError, Drag, Floating, Foil, FoilControl, FoilSpec,
    ForceModel, Outboard, OutboardConfig, ShellConfig, SurfaceConfig, VehicleSpec, WATER_DENSITY,
};

/// The boat shipped with the simulator, also used by the tests.
const STANDARD_BOAT: &str = include_str!("../../../../assets/vehicles/boat.toml");

/// A complete boat.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoatConfig {
    /// The hull.
    pub body: BodyConfig,
    /// How the hull floats.
    pub buoyancy: BuoyancyConfig,
    /// The engine.
    pub outboard: OutboardConfig,
    /// Leg, keel and rudders. A surface moved by the helm turns as far as the engine.
    #[serde(default)]
    pub surfaces: Vec<SurfaceConfig>,
    /// Bodywork that can be dented. Without it the hull is rigid.
    #[serde(default)]
    pub shell: Option<ShellConfig>,
}

impl BoatConfig {
    /// Reads and checks a boat file.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(text).map_err(ConfigError::Parse)?;
        config.check()?;
        Ok(config)
    }

    /// The boat shipped with the simulator.
    pub fn standard() -> Self {
        Self::from_toml(STANDARD_BOAT).expect("the shipped boat is valid")
    }

    fn check(&self) -> Result<(), ConfigError> {
        self.buoyancy.check()?;
        if let Some(bow) = &self.buoyancy.bow
            && bow.length > 2.0 * self.body.half_extents[2]
        {
            return Err(ConfigError::Invalid("the bow is longer than the hull"));
        }
        let positive = |values: &[f64]| values.iter().all(|v| v.is_finite() && *v > 0.0);
        let not_negative = |values: &[f64]| values.iter().all(|v| v.is_finite() && *v >= 0.0);
        let finite = |values: &[f64]| values.iter().all(|v| v.is_finite());
        let engine = &self.outboard;
        let rules = [
            (
                positive(&[self.body.mass])
                    && positive(&self.body.half_extents)
                    && finite(&self.body.centre_of_mass)
                    && not_negative(&[self.body.drag_area, self.body.friction]),
                "the hull needs a positive mass and size",
            ),
            (
                self.draft() < 2.0 * self.body.half_extents[1],
                "a boat must float: it is too heavy for its hull",
            ),
            (
                positive(&[
                    engine.power,
                    engine.static_thrust,
                    engine.efficiency,
                    engine.idle_rpm,
                ]) && engine.efficiency <= 1.0
                    && engine.max_rpm >= engine.idle_rpm
                    && finite(&engine.position)
                    && (0.0..=90.0).contains(&engine.max_angle),
                "the engine needs positive power and thrust, 0 < efficiency <= 1 and a helm of 0 to 90 degrees",
            ),
            (
                self.surfaces
                    .iter()
                    .all(|s| s.is_sound() && matches!(s.control, None | Some(FoilControl::Helm))),
                "surfaces need a positive size and a stall above their angle of no lift, and only the helm moves them",
            ),
        ];
        match rules.iter().find(|(holds, _)| !holds) {
            Some((_, what)) => Err(ConfigError::Invalid(what)),
            None => Ok(()),
        }?;
        self.shell.map_or(Ok(()), |shell| {
            let body = &self.body;
            shell.check(body.half_extents, body.mass, body.centre_of_mass, None)
        })
    }

    /// How deep the hull sits, level and at rest on calm water, in metres.
    fn draft(&self) -> f64 {
        let [x, _, z] = self.body.half_extents;
        // The bow loses, on average over its length, a third of what its tip does.
        let lost = self
            .buoyancy
            .bow
            .map_or(0.0, |bow| bow.length * (1.0 - bow.width) / 3.0);
        self.body.mass / (WATER_DENSITY * self.buoyancy.share * 2.0 * x * (2.0 * z - lost))
    }

    /// Every surface, mirrored ones included, in hull coordinates.
    pub fn strips(&self) -> Vec<FoilSpec> {
        let travel = self.outboard.max_angle.to_radians();
        SurfaceConfig::strips(&self.surfaces, |_, _| travel)
    }

    /// Half the width and half the length of the hull, in metres.
    pub fn footprint(&self) -> (f64, f64) {
        (self.body.half_extents[0], self.body.half_extents[2])
    }

    /// Height of the centre of the hull above calm water when the boat is at rest.
    pub fn ride_height(&self) -> f64 {
        self.body.half_extents[1] - self.draft()
    }

    /// The boat floating at `water`, a point on a calm surface, turned by `rotation`. It heads
    /// towards -z when unturned.
    pub fn vehicle(&self, water: DVec3, rotation: DQuat) -> VehicleSpec {
        let body = &self.body;
        let centre_of_mass = DVec3::from_array(body.centre_of_mass);
        let half = DVec3::from_array(body.half_extents);
        let mut models: Vec<Box<dyn ForceModel>> = vec![
            Box::new(Floating::new(half, &self.buoyancy)),
            Box::new(Outboard::new(self.outboard)),
            Box::new(Drag::new(body.drag_area, centre_of_mass)),
        ];
        for strip in self.strips() {
            models.push(Box::new(Foil::new(strip)));
        }
        VehicleSpec {
            centre_of_mass,
            friction: body.friction,
            position: water + rotation * DVec3::Y * self.ride_height(),
            rotation,
            models,
            ..VehicleSpec::cuboid(half, body.mass)
        }
    }
}
