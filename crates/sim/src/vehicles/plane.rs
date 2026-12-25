//! Aircraft described in text files: a hull, lifting surfaces, a propeller, and landing gear or
//! floats.

use glam::{DMat3, DQuat, DVec3};
use serde::Deserialize;

use crate::{
    BuoyancyConfig, ConfigError, Drag, FloatPiece, Floating, FloatsConfig, Foil, FoilControl,
    FoilSpec, ForceModel, GRAVITY, Gear, GroundSteeringConfig, HullPart, LegConfig, Propeller,
    PropellerConfig, Section, ShellConfig, TyreConfig, VehicleSpec, WheelConfig,
};

/// The aircraft shipped with the simulator, also used by the tests.
const STANDARD_PLANE: &str = include_str!("../../../../assets/vehicles/plane.toml");

/// Fuselage of an aircraft.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaneBodyConfig {
    /// Mass in kg, everything included.
    pub mass: f64,
    /// Half width, half height and half length of the fuselage, in metres.
    pub half_extents: [f64; 3],
    /// Centre of mass relative to the centre of the fuselage.
    pub centre_of_mass: [f64; 3],
    /// Moments of inertia about the x (pitch), y (yaw) and z (roll) axes, in kg m². Wings and
    /// tail weigh far from the centre, so a box of the size of the fuselage would not do.
    pub inertia: [f64; 3],
    /// Drag coefficient times area of fuselage and legs, in m².
    pub drag_area: f64,
    /// Friction of the hull when it scrapes.
    pub friction: f64,
}

/// Full travel of the control surfaces, in degrees.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TravelConfig {
    /// Ailerons.
    pub aileron: f64,
    /// Elevator.
    pub elevator: f64,
    /// Rudder.
    pub rudder: f64,
}

/// A strip of wing, tailplane or fin. See [`FoilSpec`].
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceConfig {
    /// Centre of the strip at a quarter of its chord, in hull coordinates.
    pub position: [f64; 3],
    /// Length along the surface, in metres.
    pub span: f64,
    /// Width from front to back, in metres.
    pub chord: f64,
    /// How much the outer end is raised, in degrees: 0 for a flat surface, 90 for a fin.
    pub dihedral: f64,
    /// How much the leading edge is raised, in degrees.
    pub incidence: f64,
    /// Angle of attack with no lift, in degrees.
    pub zero_lift: f64,
    /// Angle of attack of the stall, in degrees.
    pub stall: f64,
    /// Drag coefficient with no lift.
    pub drag: f64,
    /// Aspect ratio of the whole surface the strip belongs to.
    pub aspect: f64,
    /// Whether there is a second strip mirrored on the other side.
    #[serde(default)]
    pub mirrored: bool,
    /// The input that moves part of the strip, if any.
    #[serde(default)]
    pub control: Option<FoilControl>,
    /// Share of the deflection of that part which acts as angle of attack.
    #[serde(default)]
    pub effectiveness: f64,
}

impl SurfaceConfig {
    /// Whether the size and the angles make physical sense.
    pub(crate) fn is_sound(&self) -> bool {
        let positive = [self.span, self.chord, self.aspect]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0);
        let finite = self
            .position
            .iter()
            .chain([&self.dihedral, &self.incidence, &self.zero_lift])
            .all(|v| v.is_finite());
        let not_negative = [self.drag, self.effectiveness]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0);
        positive && finite && not_negative && self.stall > self.zero_lift
    }

    /// The strips of `surfaces`, mirrored ones included, in hull coordinates. `travel` gives the
    /// angle, in radians and with its sense, through which the part moved by a control turns for
    /// a strip at a position.
    pub(crate) fn strips(
        surfaces: &[Self],
        travel: impl Fn(FoilControl, DVec3) -> f64,
    ) -> Vec<FoilSpec> {
        let mut strips = Vec::new();
        for surface in surfaces {
            let sides: &[f64] = if surface.mirrored {
                &[1.0, -1.0]
            } else {
                &[1.0]
            };
            for &mirror in sides {
                let [x, y, z] = surface.position;
                let position = DVec3::new(mirror * x, y, z);
                let (sin, cos) = surface.dihedral.to_radians().sin_cos();
                let normal = DVec3::new(-mirror * sin, cos, 0.0);
                let control = surface
                    .control
                    .map(|control| (control, travel(control, position) * surface.effectiveness));
                strips.push(FoilSpec {
                    position,
                    normal,
                    span: surface.span,
                    chord: surface.chord,
                    incidence: surface.incidence.to_radians(),
                    section: Section {
                        zero_lift: surface.zero_lift.to_radians(),
                        stall: surface.stall.to_radians(),
                        drag: surface.drag,
                        aspect: surface.aspect,
                    },
                    control,
                });
            }
        }
        strips
    }
}

/// A complete aircraft.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaneConfig {
    /// The fuselage.
    pub body: PlaneBodyConfig,
    /// The engine and propeller.
    pub engine: PropellerConfig,
    /// Travel of the control surfaces.
    pub travel: TravelConfig,
    /// The steered nose wheel. This and the next two go with the landing gear.
    #[serde(default)]
    pub steering: Option<GroundSteeringConfig>,
    /// Size of the wheels, all alike.
    #[serde(default)]
    pub wheel: Option<WheelConfig>,
    /// Tyres, all alike.
    #[serde(default)]
    pub tyre: Option<TyreConfig>,
    /// The legs of the landing gear. None on a seaplane, which needs floats.
    #[serde(default)]
    pub gear: Vec<LegConfig>,
    /// Floats, for an aircraft that lives on the water.
    #[serde(default)]
    pub floats: Option<FloatsConfig>,
    /// Wing, tailplane and fin.
    pub surfaces: Vec<SurfaceConfig>,
    /// How the fuselage floats. Without it the aircraft sinks.
    #[serde(default)]
    pub buoyancy: Option<BuoyancyConfig>,
    /// Bodywork that can be dented. Without it the hull is rigid.
    #[serde(default)]
    pub shell: Option<ShellConfig>,
}

impl PlaneConfig {
    /// Reads and checks an aircraft file.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(text).map_err(ConfigError::Parse)?;
        config.check()?;
        Ok(config)
    }

    /// The aircraft shipped with the simulator.
    pub fn standard() -> Self {
        Self::from_toml(STANDARD_PLANE).expect("the shipped plane is valid")
    }

    fn check(&self) -> Result<(), ConfigError> {
        if let Some(buoyancy) = &self.buoyancy {
            buoyancy.check()?;
        }
        let positive = |values: &[f64]| values.iter().all(|v| v.is_finite() && *v > 0.0);
        let not_negative = |values: &[f64]| values.iter().all(|v| v.is_finite() && *v >= 0.0);
        let finite = |values: &[f64]| values.iter().all(|v| v.is_finite());
        let centre = self.body.centre_of_mass[2];
        let legs = || self.gear.iter().map(|leg| leg.position[2]);
        let rules = [
            (
                positive(&[self.body.mass])
                    && positive(&self.body.half_extents)
                    && positive(&self.body.inertia)
                    && finite(&self.body.centre_of_mass)
                    && not_negative(&[self.body.drag_area, self.body.friction]),
                "the fuselage needs a positive mass, size and inertia",
            ),
            (
                positive(&[
                    self.engine.power,
                    self.engine.static_thrust,
                    self.engine.efficiency,
                    self.engine.idle_rpm,
                ]) && self.engine.efficiency <= 1.0
                    && self.engine.max_rpm >= self.engine.idle_rpm
                    && finite(&self.engine.position)
                    && self.engine.idle_drag_area.is_finite()
                    && self.engine.idle_drag_area >= 0.0,
                "the engine needs positive power and thrust, 0 < efficiency <= 1 and no negative drag",
            ),
            (
                !self.gear.is_empty() || self.floats.is_some(),
                "an aircraft needs landing gear or floats",
            ),
            (
                [
                    self.steering.is_some(),
                    self.wheel.is_some(),
                    self.tyre.is_some(),
                ] == [!self.gear.is_empty(); 3],
                "steering, wheel and tyre go with landing gear: all of them or none",
            ),
            (
                self.wheel
                    .is_none_or(|wheel| positive(&[wheel.radius, wheel.inertia]))
                    && self.steering.is_none_or(|steering| {
                        positive(&[steering.rate, steering.fade_speed])
                            && not_negative(&[steering.max_angle])
                    }),
                "wheels and steering need positive values",
            ),
            (
                self.gear.iter().all(|leg| {
                    let s = leg.suspension;
                    positive(&[s.rest_length, s.stiffness])
                        && finite(&leg.position)
                        && not_negative(&[
                            s.travel,
                            s.damping_bump,
                            s.damping_rebound,
                            s.bump_stop,
                            leg.brake_torque,
                            leg.handbrake_torque,
                        ])
                }) && (self.gear.is_empty()
                    || (legs().any(|z| z < centre) && legs().any(|z| z >= centre))),
                "the gear needs legs both ahead of and behind the centre of mass",
            ),
            (
                !self.surfaces.is_empty()
                    && self
                        .surfaces
                        .iter()
                        .all(|s| s.is_sound() && s.control != Some(FoilControl::Helm)),
                "surfaces need a positive size and a stall above their angle of no lift, and no helm",
            ),
            (
                !self
                    .surfaces
                    .iter()
                    .any(|s| s.mirrored && s.control == Some(FoilControl::Rudder)),
                "a mirrored rudder would push both ways: write a surface for each side",
            ),
            (
                self.tyre.is_none_or(|tyre| {
                    positive(&[
                        tyre.grip,
                        tyre.peak_slip_ratio,
                        tyre.peak_slip_angle,
                        tyre.relaxation_long,
                        tyre.relaxation_lat,
                        tyre.reference_load,
                    ])
                }),
                "tyre values must be positive",
            ),
        ];
        match rules.iter().find(|(holds, _)| !holds) {
            Some((_, what)) => Err(ConfigError::Invalid(what)),
            None => Ok(()),
        }?;
        if let Some(floats) = &self.floats {
            floats.check(self.body.mass)?;
        }
        self.shell.map_or(Ok(()), |shell| {
            let body = &self.body;
            shell.check(
                body.half_extents,
                body.mass,
                body.centre_of_mass,
                Some(body.inertia),
            )
        })
    }

    /// Every strip, mirrored ones included, in hull coordinates.
    pub fn strips(&self) -> Vec<FoilSpec> {
        SurfaceConfig::strips(&self.surfaces, |control, position| {
            // The sense of the input: the ailerons move opposite ways, the elevator lifts the
            // tail less to raise the nose.
            let (travel, sense) = match control {
                FoilControl::Aileron => (self.travel.aileron, -position.x.signum()),
                FoilControl::Elevator => (self.travel.elevator, -1.0),
                FoilControl::Rudder => (self.travel.rudder, 1.0),
                // Refused by `check`: an aircraft has no helm.
                FoilControl::Helm => (0.0, 0.0),
            };
            sense * travel.to_radians()
        })
    }

    /// The engine, as the model that pushes the aircraft.
    fn propulsion(&self) -> Box<dyn ForceModel> {
        Box::new(Propeller::new(self.engine))
    }

    /// Where the engine pushes, in hull coordinates.
    pub fn engine_position(&self) -> DVec3 {
        DVec3::from_array(self.engine.position)
    }

    /// Half the widest track and half the distance between the front and back wheels, or the same
    /// of the floats.
    pub fn footprint(&self) -> (f64, f64) {
        if let (true, Some(floats)) = (self.gear.is_empty(), &self.floats) {
            return (floats.track, (floats.back - floats.front) / 2.0);
        }
        let half_track = self
            .gear
            .iter()
            .map(|leg| leg.position[0].abs())
            .fold(0.0, f64::max);
        let along = || self.gear.iter().map(|leg| leg.position[2]);
        let front = along().fold(f64::MAX, f64::min);
        let back = along().fold(f64::MIN, f64::max);
        (half_track, (back - front) / 2.0)
    }

    /// Height of the centre of the fuselage above level ground, or above calm water for an aircraft
    /// without landing gear, when it is at rest.
    pub fn ride_height(&self) -> f64 {
        let Some(wheel) = &self.wheel else {
            return self.floats.map_or(0.0, |floats| {
                -floats.bottom - floats.draught(self.body.mass)
            });
        };
        let centre = self.body.centre_of_mass[2];
        let group = |ahead: bool| {
            let legs: Vec<&LegConfig> = self
                .gear
                .iter()
                .filter(|leg| (leg.position[2] < centre) == ahead)
                .collect();
            let at = legs.iter().map(|leg| leg.position[2]).sum::<f64>() / legs.len() as f64;
            (legs, at)
        };
        let ((front, front_at), (back, back_at)) = (group(true), group(false));
        // Share of the weight carried by the front legs, by the lever rule.
        let on_front = (back_at - centre) / (back_at - front_at);
        let weight = self.body.mass * GRAVITY;
        let height = |legs: &[&LegConfig], share: f64| {
            let each = weight * share / legs.len() as f64;
            legs.iter()
                .map(|leg| {
                    let s = leg.suspension;
                    wheel.radius + s.rest_length - each / s.stiffness - leg.position[1]
                })
                .sum::<f64>()
                / legs.len() as f64
        };
        (height(&front, on_front) + height(&back, 1.0 - on_front)) / 2.0
    }

    /// The boxes of the surfaces and floats, so that a wing tip or the tail can touch the ground.
    fn parts(&self) -> Vec<HullPart> {
        self.strips()
            .iter()
            .map(|strip| {
                let across = strip.across();
                HullPart {
                    half_extents: DVec3::new(strip.span / 2.0, 0.04, strip.chord / 2.0),
                    // The strip is placed at a quarter of the chord; the box is in the middle.
                    position: strip.position + DVec3::Z * (strip.chord / 4.0),
                    rotation: DQuat::from_mat3(&DMat3::from_cols(across, strip.normal, DVec3::Z)),
                }
            })
            .chain(self.floats.iter().flat_map(FloatsConfig::parts))
            .collect()
    }

    /// All that keeps the aircraft on the water, if anything does.
    fn floating(&self) -> Option<Floating> {
        let half = DVec3::from_array(self.body.half_extents);
        let Some(floats) = &self.floats else {
            return self
                .buoyancy
                .as_ref()
                .map(|buoyancy| Floating::new(half, buoyancy));
        };
        let fuselage = self.buoyancy.map(|config| FloatPiece {
            centre: DVec3::ZERO,
            half_extents: half,
            tilt: 0.0,
            config,
            behind_step: false,
        });
        Some(Floating::joined(
            floats.pieces().into_iter().chain(fuselage),
        ))
    }

    /// The aircraft standing on `ground`, turned by `rotation`; without landing gear it floats
    /// there, `ground` being a point of the water surface. It heads towards -z when unturned.
    pub fn vehicle(&self, ground: DVec3, rotation: DQuat) -> VehicleSpec {
        let body = &self.body;
        let centre_of_mass = DVec3::from_array(body.centre_of_mass);
        let mut models: Vec<Box<dyn ForceModel>> = Vec::new();
        if let (Some(steering), Some(wheel), Some(tyre)) = (self.steering, self.wheel, self.tyre) {
            models.push(Box::new(Gear::new(&self.gear, steering, wheel, tyre)));
        }
        models.push(self.propulsion());
        models.push(Box::new(Drag::new(body.drag_area, centre_of_mass)));
        for strip in self.strips() {
            models.push(Box::new(Foil::new(strip)));
        }
        if let Some(floating) = self.floating() {
            models.push(Box::new(floating));
        }
        VehicleSpec {
            centre_of_mass,
            friction: body.friction,
            position: ground + rotation * DVec3::Y * self.ride_height(),
            rotation,
            inertia: Some(DVec3::from_array(body.inertia)),
            parts: self.parts(),
            models,
            ..VehicleSpec::cuboid(DVec3::from_array(body.half_extents), body.mass)
        }
    }
}
