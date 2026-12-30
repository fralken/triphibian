//! How a vehicle is drawn, read from a file beside the one with its physics: paints, and parts made
//! of a few basic shapes. See `docs/assets.md`.
//!
//! What moves, and how, is code (`view/`); here is only what it looks like. Positions that the
//! physics knows (wheels, wings, engine) are not in the file, so the two cannot disagree.

use std::collections::BTreeMap;
use std::fmt;

use bevy::prelude::*;
use serde::Deserialize;
use triphibian_sim::VehicleConfig;

/// The looks that are part of the program.
pub const CAR: &str = include_str!("../../../../assets/vehicles/car.look.toml");
pub const PLANE: &str = include_str!("../../../../assets/vehicles/plane.look.toml");
/// For any aircraft on floats.
pub const SEAPLANE: &str = include_str!("../../../../assets/vehicles/seaplane.look.toml");
/// For any aircraft with a jet.
pub const JET: &str = include_str!("../../../../assets/vehicles/jet.look.toml");
pub const HELICOPTER: &str = include_str!("../../../../assets/vehicles/helicopter.look.toml");
/// For any helicopter on floats.
pub const SEACOPTER: &str = include_str!("../../../../assets/vehicles/seacopter.look.toml");
pub const BOAT: &str = include_str!("../../../../assets/vehicles/boat.look.toml");

/// Why the look of a vehicle was refused.
#[derive(Debug, PartialEq, Eq)]
pub struct LookError(String);

impl fmt::Display for LookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid look: {}", self.0)
    }
}

impl std::error::Error for LookError {}

fn refuse<T>(what: impl Into<String>) -> Result<T, LookError> {
    Err(LookError(what.into()))
}

/// When a paint that glows does so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lit {
    #[default]
    Always,
    Braking,
    Reversing,
    /// With the power of a jet engine: dim at idle.
    Power,
    /// While the sun is down or very low.
    Dark,
}

/// A material.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paint {
    /// sRGB, from 0 to 1.
    pub colour: [f32; 3],
    #[serde(default = "half")]
    pub roughness: f32,
    #[serde(default)]
    pub metallic: f32,
    /// Light given off, in linear light. It may be brighter than 1.
    pub glow: Option<[f32; 3]>,
    #[serde(default)]
    pub lit: Lit,
}

fn half() -> f32 {
    0.5
}

/// What a part moves with, and where its origin is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mount {
    /// The centre of the hull box.
    #[default]
    Hull,
    /// The engine. An outboard turns with the helm, and its origin is over the propeller at the
    /// height of the centre of the hull.
    Engine,
    /// The hub of the propeller, which spins. A jet has none.
    Propeller,
    /// The half of the wing it is nearest to, and bends with it. The origin is the centre of the hull box.
    Wing,
}

/// Which part of the width of a hull a slab takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Across {
    Whole,
    /// Two walls, one on each side.
    Sides,
    /// What the walls leave.
    Inside,
}

/// The shape of a part. Lengths are in metres.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case", deny_unknown_fields)]
pub enum Shape {
    Box {
        size: [f32; 3],
    },
    /// A box whose sides lean in: width and length of the bottom and of the top, whose centre is
    /// `shift` further back.
    Frustum {
        bottom: [f32; 2],
        top: [f32; 2],
        height: f32,
        #[serde(default)]
        shift: f32,
    },
    /// A body through cross sections: z, half width, half height, and height of the middle.
    Loft {
        sections: Vec<[f32; 4]>,
        roundness: f32,
        sides: usize,
    },
    /// A piece of the hull of what has an outboard engine, as wide as the hull is there.
    Slab {
        from: f32,
        to: f32,
        low: f32,
        high: f32,
        across: Across,
        #[serde(default)]
        wall: f32,
    },
    /// The bottom of such a hull, from the keel up to `floor`. Its sides start `rise` above the keel.
    Keel {
        floor: f32,
        rise: f32,
    },
    /// Blades round the z axis, from `hub` to `radius`, at `pitch` degrees to their disc.
    Blades {
        count: usize,
        radius: f32,
        hub: f32,
        chord: f32,
        pitch: f32,
        thickness: f32,
        camber: f32,
    },
    /// A cone that points forwards.
    Cone {
        radius: f32,
        length: f32,
    },
}

/// Light that a part throws forwards in the dark.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Beam {
    /// Distance at which it is as bright as the moon, in metres.
    pub reach: f32,
    /// Width of the cone, in degrees.
    pub spread: f32,
    /// How far it points below straight ahead, in degrees.
    #[serde(default)]
    pub down: f32,
}

impl Beam {
    fn check(&self) -> Result<(), LookError> {
        if !(5.0..=500.0).contains(&self.reach)
            || !(5.0..=120.0).contains(&self.spread)
            || !(-90.0..=90.0).contains(&self.down)
        {
            return refuse(
                "beam: reach goes from 5 to 500 m, spread from 5 to 120 degrees and down from -90 to 90",
            );
        }
        Ok(())
    }
}

/// A piece of the vehicle.
#[derive(Clone, Debug)]
pub struct Part {
    pub shape: Shape,
    pub paint: String,
    pub at: Vec3,
    pub mount: Mount,
    /// Drawn again on the other side.
    pub mirrored: bool,
    /// For a headlight.
    pub beam: Option<Beam>,
}

/// What every part has, whatever its shape.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Common {
    paint: String,
    #[serde(default)]
    at: [f32; 3],
    #[serde(default)]
    mount: Mount,
    #[serde(default)]
    mirrored: bool,
    beam: Option<Beam>,
}

/// The wheels, whose place and radius are those of the physics.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WheelsLook {
    pub width: f32,
    pub tyre: String,
    pub cap: String,
    /// Two bars that show that the wheel turns.
    pub spokes: String,
}

/// The legs of a landing gear, and those that hold floats or skids.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrutsLook {
    pub paint: String,
    /// Width and depth.
    pub size: [f32; 2],
    /// Largest distance of the top of a leg from the middle of the fuselage.
    pub inset: f32,
    /// Height of the top of a leg over the point where the wheel is mounted, or over the bottom of
    /// the hull box for the leg of a float or of a skid.
    pub rise: f32,
}

/// The floats, whose place and shape are those of the physics.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloatsLook {
    pub paint: String,
}

/// Rotors, boom and skids of a helicopter, whose places and sizes are those of the physics.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelicopterLook {
    /// Blades of the main rotor. The more there are the narrower they are, and the quicker their
    /// beat.
    pub blades: usize,
    /// Radius of the tail rotor, in metres.
    pub tail_radius: f32,
    /// Paints of the blades and hubs of both rotors, of the boom and of the skids, if it has them.
    pub blade: String,
    pub hub: String,
    pub boom: String,
    #[serde(default)]
    pub skids: Option<String>,
}

/// The plates of an air brake, whose place and size are those of the physics.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AirBrakeLook {
    pub paint: String,
}

/// Wings, tail and fins, whose place, size and camber are those of the physics.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfacesLook {
    pub paint: String,
    /// Paint of the parts that move.
    pub moving: String,
    /// Share of the chord of a control surface that moves.
    pub hinged: f32,
    /// Thickness of a cambered profile and of a symmetric one, as shares of the chord.
    pub wing_thickness: f32,
    pub tail_thickness: f32,
    /// Paints of the lights at the tips of the wing, left and right.
    pub tip_lights: Option<[String; 2]>,
}

/// Where the camera follows from, in metres.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CameraLook {
    pub behind: f32,
    pub above: f32,
    /// Whether it tilts with the slope the vehicle is on. An aircraft has a camera of its own,
    /// which does not ask.
    pub follow_slope: bool,
}

impl Default for CameraLook {
    fn default() -> Self {
        Self {
            behind: 7.5,
            above: 2.8,
            follow_slope: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundLook {
    /// Pitch of the engine, 1 being that of the car.
    pub pitch: f32,
}

impl Default for SoundLook {
    fn default() -> Self {
        Self { pitch: 1.0 }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WakeLook {
    /// Width of the wake as a share of that of the hull.
    pub width: f64,
}

impl Default for WakeLook {
    fn default() -> Self {
        Self { width: 0.7 }
    }
}

/// The file as written, before its parts are read one by one.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    drawn_for: [f64; 3],
    paints: BTreeMap<String, Paint>,
    #[serde(default)]
    parts: Vec<toml::Table>,
    wheels: Option<WheelsLook>,
    floats: Option<FloatsLook>,
    struts: Option<StrutsLook>,
    surfaces: Option<SurfacesLook>,
    air_brake: Option<AirBrakeLook>,
    helicopter: Option<HelicopterLook>,
    #[serde(default)]
    camera: CameraLook,
    #[serde(default)]
    sound: SoundLook,
    #[serde(default)]
    wake: WakeLook,
}

/// How a vehicle is drawn, heard and followed.
#[derive(Resource, Clone, Debug)]
pub struct VehicleLook {
    /// How much larger than the hull this was drawn for the hull of the vehicle is, on each axis.
    pub scale: Vec3,
    pub paints: BTreeMap<String, Paint>,
    pub parts: Vec<Part>,
    pub wheels: Option<WheelsLook>,
    pub floats: Option<FloatsLook>,
    pub struts: Option<StrutsLook>,
    pub surfaces: Option<SurfacesLook>,
    pub air_brake: Option<AirBrakeLook>,
    pub helicopter: Option<HelicopterLook>,
    pub camera: CameraLook,
    pub sound: SoundLook,
    pub wake: WakeLook,
}

impl VehicleLook {
    /// Reads and checks the look of `vehicle`.
    pub fn from_toml(text: &str, vehicle: &VehicleConfig) -> Result<Self, LookError> {
        let file: File = toml::from_str(text).map_err(|e| LookError(e.to_string()))?;
        if !file.drawn_for.iter().all(|v| v.is_finite() && *v > 0.0) {
            return refuse("drawn_for needs three positive half extents");
        }
        let half = vehicle.half_extents();
        let parts = file
            .parts
            .into_iter()
            .enumerate()
            .map(|(index, table)| Part::read(table, vehicle).map_err(|e| in_part(index, &e)))
            .collect::<Result<_, _>>()?;
        let look = Self {
            scale: Vec3::from_array(std::array::from_fn(|axis| {
                (half[axis] / file.drawn_for[axis]) as f32
            })),
            paints: file.paints,
            parts,
            wheels: file.wheels,
            floats: file.floats,
            struts: file.struts,
            surfaces: file.surfaces,
            air_brake: file.air_brake,
            helicopter: file.helicopter,
            camera: file.camera,
            sound: file.sound,
            wake: file.wake,
        };
        look.check(vehicle)?;
        Ok(look)
    }

    /// The look shipped for vehicles of this kind. It does not fit all of them: there is none for
    /// an aircraft with both wheels and floats.
    pub fn standard(vehicle: &VehicleConfig) -> Result<Self, LookError> {
        Self::from_toml(Self::shipped(vehicle), vehicle)
    }

    /// The text of that look.
    pub fn shipped(vehicle: &VehicleConfig) -> &'static str {
        match vehicle {
            VehicleConfig::Car(_) => CAR,
            VehicleConfig::Plane(plane) if plane.floats.is_some() => SEAPLANE,
            VehicleConfig::Plane(plane) if plane.jet.is_some() => JET,
            VehicleConfig::Plane(_) => PLANE,
            VehicleConfig::Boat(_) => BOAT,
            VehicleConfig::Helicopter(own) if own.floats.is_some() => SEACOPTER,
            VehicleConfig::Helicopter(_) => HELICOPTER,
        }
    }

    /// Width of the tyres, in metres: 0 without wheels.
    pub fn tyre_width(&self) -> f32 {
        self.wheels.as_ref().map_or(0.0, |wheels| wheels.width)
    }

    /// How far the sides of the bottom of a boat rise above its keel, in metres.
    pub fn rise(&self) -> f32 {
        self.parts
            .iter()
            .find_map(|part| match part.shape {
                Shape::Keel { rise, .. } => Some(rise * self.scale.y),
                _ => None,
            })
            .unwrap_or(0.0)
    }

    fn check(&self, vehicle: &VehicleConfig) -> Result<(), LookError> {
        for (name, paint) in &self.paints {
            let shares = [paint.roughness, paint.metallic];
            if !paint
                .colour
                .iter()
                .chain(&shares)
                .all(|v| (0.0..=1.0).contains(v))
            {
                return refuse(format!(
                    "paint {name:?}: colour, roughness and metallic go from 0 to 1"
                ));
            }
            if !paint
                .glow
                .iter()
                .flatten()
                .all(|v| v.is_finite() && *v >= 0.0)
            {
                return refuse(format!("paint {name:?}: glow cannot be negative"));
            }
        }
        for (index, part) in self.parts.iter().enumerate() {
            self.has(&part.paint).map_err(|e| in_part(index, &e))?;
        }
        match (&self.wheels, vehicle.has_wheels()) {
            (None, true) => return refuse("a vehicle with wheels needs a [wheels] table"),
            (Some(_), false) => return refuse("wheels: the vehicle has none"),
            (None, false) => {}
            (Some(wheels), true) => {
                if !positive(&[wheels.width]) {
                    return refuse("wheels: width must be positive");
                }
                for paint in [&wheels.tyre, &wheels.cap, &wheels.spokes] {
                    self.has(paint).map_err(|e| within("wheels", &e))?;
                }
            }
        }
        match (&self.floats, vehicle.floats().is_some()) {
            (None, true) => return refuse("a vehicle with floats needs a [floats] table"),
            (Some(_), false) => return refuse("floats: the vehicle has none"),
            (None, false) => {}
            (Some(floats), true) => self.has(&floats.paint).map_err(|e| within("floats", &e))?,
        }
        let brakes = matches!(vehicle, VehicleConfig::Plane(plane) if plane.air_brake.is_some());
        match (&self.air_brake, brakes) {
            (None, true) => {
                return refuse("an aircraft with an air brake needs an [air_brake] table");
            }
            (Some(_), false) => return refuse("air_brake: the vehicle has none"),
            (None, false) => {}
            (Some(plates), true) => self
                .has(&plates.paint)
                .map_err(|e| within("air_brake", &e))?,
        }
        let rotors = match vehicle {
            VehicleConfig::Helicopter(helicopter) => Some(helicopter),
            _ => None,
        };
        match (&self.helicopter, rotors) {
            (None, Some(_)) => return refuse("a helicopter needs a [helicopter] table"),
            (Some(_), None) => return refuse("helicopter: the vehicle is not one"),
            (None, None) => {}
            (Some(own), Some(config)) => {
                if !(2..=8).contains(&own.blades) || !positive(&[own.tail_radius]) {
                    return refuse(
                        "helicopter: blades go from 2 to 8, and tail_radius must be positive",
                    );
                }
                if own.skids.is_some() != config.skids.is_some() {
                    return refuse("helicopter: skids is the paint of [skids], and goes with them");
                }
                let paints = [&own.blade, &own.hub, &own.boom];
                for paint in paints.into_iter().chain(&own.skids) {
                    self.has(paint).map_err(|e| within("helicopter", &e))?;
                }
            }
        }
        if let Some(struts) = &self.struts {
            if rotors.is_none() && !matches!(vehicle, VehicleConfig::Plane(_)) {
                return refuse("struts: only an aircraft has them");
            }
            if !positive(&struts.size) || !finite(&[struts.inset, struts.rise]) {
                return refuse("struts: size must be positive, inset and rise finite");
            }
            self.has(&struts.paint).map_err(|e| within("struts", &e))?;
        }
        if let Some(surfaces) = &self.surfaces {
            if matches!(vehicle, VehicleConfig::Car(_)) {
                return refuse("surfaces: a car has none");
            }
            if !(surfaces.hinged > 0.0 && surfaces.hinged < 1.0)
                || ![surfaces.wing_thickness, surfaces.tail_thickness]
                    .iter()
                    .all(|t| (0.01..=0.4).contains(t))
            {
                return refuse(
                    "surfaces: hinged is between 0 and 1, and the thicknesses from 0.01 to 0.4",
                );
            }
            let lights = surfaces.tip_lights.iter().flatten();
            for paint in [&surfaces.paint, &surfaces.moving]
                .into_iter()
                .chain(lights)
            {
                self.has(paint).map_err(|e| within("surfaces", &e))?;
            }
        }
        if !positive(&[self.camera.behind]) || !finite(&[self.camera.above]) {
            return refuse("camera: behind must be positive and above finite");
        }
        if !(0.1..=10.0).contains(&self.sound.pitch) {
            return refuse("sound: pitch goes from 0.1 to 10");
        }
        if !(0.0..=2.0).contains(&self.wake.width) {
            return refuse("wake: width goes from 0 to 2");
        }
        Ok(())
    }

    fn has(&self, paint: &str) -> Result<(), LookError> {
        if self.paints.contains_key(paint) {
            return Ok(());
        }
        let known: Vec<&str> = self.paints.keys().map(String::as_str).collect();
        refuse(format!(
            "there is no paint {paint:?}, only {}",
            known.join(", ")
        ))
    }
}

/// Says which part a mistake is in, counted from 1 as a person would.
fn in_part(index: usize, error: &LookError) -> LookError {
    within(&format!("part {}", index + 1), error)
}

fn within(place: &str, error: &LookError) -> LookError {
    LookError(format!("{place}: {}", error.0.trim_end()))
}

fn positive(values: &[f32]) -> bool {
    values.iter().all(|v| v.is_finite() && *v > 0.0)
}

fn finite(values: &[f32]) -> bool {
    values.iter().all(|v| v.is_finite())
}

impl Part {
    /// Splits the keys every part has from those of its shape, so that a key that belongs to
    /// neither is refused: `serde` cannot do that with a flattened enum.
    fn read(table: toml::Table, vehicle: &VehicleConfig) -> Result<Self, LookError> {
        let (common, shape): (toml::Table, toml::Table) =
            table.into_iter().partition(|(key, _)| {
                ["paint", "at", "mount", "mirrored", "beam"].contains(&key.as_str())
            });
        let read = |e: toml::de::Error| LookError(e.message().to_owned());
        let common: Common = toml::Value::Table(common).try_into().map_err(read)?;
        let shape: Shape = toml::Value::Table(shape).try_into().map_err(read)?;
        let part = Self {
            shape,
            paint: common.paint,
            at: Vec3::from_array(common.at),
            mount: common.mount,
            mirrored: common.mirrored,
            beam: common.beam,
        };
        part.check(vehicle)?;
        Ok(part)
    }

    fn check(&self, vehicle: &VehicleConfig) -> Result<(), LookError> {
        if !self.at.is_finite() {
            return refuse("at must be finite");
        }
        if let Some(beam) = &self.beam {
            beam.check()?;
        }
        // A boat, or a car that swims.
        let boat = vehicle.outboard().is_some();
        let wings = matches!(vehicle, VehicleConfig::Plane(_));
        if self.mount != Mount::Hull && !boat && !wings {
            return refuse(
                "mount: only what has a propeller mounts parts elsewhere than on its hull",
            );
        }
        if self.mount == Mount::Wing && !wings {
            return refuse("mount: only a plane has a wing");
        }
        let jet = matches!(vehicle, VehicleConfig::Plane(plane) if plane.engine.is_none());
        if jet && self.mount == Mount::Propeller {
            return refuse("mount: a jet has no propeller");
        }
        if jet && matches!(self.shape, Shape::Blades { .. }) {
            return refuse("blades: a jet has no propeller");
        }
        match &self.shape {
            Shape::Box { size } => {
                if !positive(size) {
                    return refuse("size must be positive");
                }
            }
            Shape::Frustum {
                bottom,
                top,
                height,
                shift,
            } => {
                if !positive(bottom) || !positive(top) || !positive(&[*height]) {
                    return refuse("bottom, top and height must be positive");
                }
                if !shift.is_finite() {
                    return refuse("shift must be finite");
                }
            }
            Shape::Loft {
                sections,
                roundness,
                sides,
            } => {
                if sections.len() < 2 || !sections.windows(2).all(|pair| pair[0][0] < pair[1][0]) {
                    return refuse("sections: at least two are needed, from the front to the back");
                }
                if !sections.iter().all(|s| finite(s) && positive(&s[1..3])) {
                    return refuse("sections need a positive half width and half height");
                }
                if !(0.05..=2.0).contains(roundness) || !(3..=64).contains(sides) {
                    return refuse("roundness goes from 0.05 to 2, and sides from 3 to 64");
                }
            }
            Shape::Slab {
                from,
                to,
                low,
                high,
                wall,
                ..
            } => {
                if !boat || self.mount != Mount::Hull {
                    return refuse(
                        "a slab follows the hull of a boat, or of a car with an outboard: only they have it",
                    );
                }
                if !finite(&[*from, *to, *low, *high, *wall])
                    || from >= to
                    || low >= high
                    || *wall < 0.0
                {
                    return refuse("a slab needs from < to, low < high and no negative wall");
                }
            }
            Shape::Keel { floor, rise } => {
                if !boat || self.mount != Mount::Hull {
                    return refuse(
                        "a keel is the bottom of a boat, or of a car with an outboard: only they have it",
                    );
                }
                if !finite(&[*floor]) || !(rise.is_finite() && *rise >= 0.0) {
                    return refuse("floor must be finite and rise not negative");
                }
            }
            Shape::Blades {
                count,
                radius,
                hub,
                chord,
                pitch,
                thickness,
                camber,
            } => {
                if !(1..=12).contains(count) || !positive(&[*chord, *thickness]) {
                    return refuse("blades need a count from 1 to 12, a chord and a thickness");
                }
                if !(finite(&[*radius, *pitch, *camber]) && *hub >= 0.0 && hub < radius) {
                    return refuse("blades go from the hub out to a larger radius");
                }
            }
            Shape::Cone { radius, length } => {
                if !positive(&[*radius, *length]) {
                    return refuse("radius and length must be positive");
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use triphibian_sim::{BoatConfig, CarConfig, HelicopterConfig, PlaneConfig};

    use super::*;

    fn car() -> VehicleConfig {
        VehicleConfig::Car(CarConfig::standard())
    }

    fn boat() -> VehicleConfig {
        VehicleConfig::Boat(BoatConfig::standard())
    }

    fn seacopter() -> VehicleConfig {
        let text = include_str!("../../../../assets/vehicles/seacopter.toml");
        VehicleConfig::from_toml(text).expect("a sound file")
    }

    fn seaplane() -> VehicleConfig {
        let text = include_str!("../../../../assets/vehicles/seaplane.toml");
        VehicleConfig::from_toml(text).expect("a sound file")
    }

    fn jet() -> VehicleConfig {
        let text = include_str!("../../../../assets/vehicles/jet.toml");
        VehicleConfig::from_toml(text).expect("a sound file")
    }

    fn helicopter() -> VehicleConfig {
        VehicleConfig::Helicopter(HelicopterConfig::standard())
    }

    #[test]
    fn a_helicopter_and_nothing_else_has_rotors() {
        let said = |text: &str, vehicle: &VehicleConfig| {
            let look = VehicleLook::from_toml(text, vehicle);
            look.expect_err("it does not fit").to_string()
        };
        let own = HELICOPTER.split("[helicopter]").nth(1).expect("a table");
        let own = own.split('[').next().expect("its end");
        let without = HELICOPTER.replace(&format!("[helicopter]{own}"), "");
        assert!(said(&without, &helicopter()).contains("[helicopter]"));
        assert!(said(&format!("{BOAT}\n[helicopter]{own}"), &boat()).contains("not one"));
        let many = HELICOPTER.replace("blades = 2", "blades = 20");
        assert!(said(&many, &helicopter()).contains("blades"));
        let wrong = HELICOPTER.replace("boom = \"body\"", "boom = \"bodi\"");
        assert!(said(&wrong, &helicopter()).contains("bodi"));
        // With floats there are no skids to paint, and without a paint they cannot be drawn.
        let bare = HELICOPTER.replace("skids = \"grey\"\n", "");
        assert!(said(&bare, &helicopter()).contains("skids"));
        let painted = SEACOPTER.replace("boom = \"body\"", "boom = \"body\"\nskids = \"grey\"");
        assert!(said(&painted, &seacopter()).contains("skids"));
        assert!(said(HELICOPTER, &seacopter()).contains("[floats]"));
    }

    #[test]
    fn a_jet_has_an_air_brake_and_no_propeller() {
        let said = |text: &str| {
            let look = VehicleLook::from_toml(text, &jet());
            look.expect_err("it does not fit").to_string()
        };
        let cone = "[[parts]]\nshape = \"cone\"\npaint = \"dark\"\nradius = 0.1\nlength = 0.1\n";
        let blades = "[[parts]]\nshape = \"blades\"\npaint = \"dark\"\ncount = 2\nradius = 0.9\n\
                      hub = 0.1\nchord = 0.1\npitch = 20.0\nthickness = 0.1\ncamber = 0.0\n";
        let spinning = format!("{JET}\n{cone}mount = \"propeller\"\n");
        assert!(said(&spinning).contains("no propeller"));
        assert!(said(&format!("{JET}\n{blades}")).contains("no propeller"));
        let bare = JET.replace("[air_brake]\npaint = \"accent\"", "");
        assert!(said(&bare).contains("[air_brake]"));
        let plane = VehicleConfig::Plane(PlaneConfig::standard());
        assert!(VehicleLook::from_toml(JET, &plane).is_err());
    }

    #[test]
    fn wheels_and_floats_are_drawn_when_the_vehicle_has_them_and_only_then() {
        let said = |text: &str, vehicle: &VehicleConfig| {
            let look = VehicleLook::from_toml(text, vehicle);
            look.expect_err("it does not fit").to_string()
        };
        let plane = PlaneConfig::standard();
        assert!(said(PLANE, &seaplane()).contains("wheels: the vehicle has none"));
        assert!(said(SEAPLANE, &VehicleConfig::Plane(plane.clone())).contains("[wheels]"));
        let bare = SEAPLANE.replace("[floats]\npaint = \"white\"", "");
        assert!(said(&bare, &seaplane()).contains("[floats]"));
        let wrong = SEAPLANE.replace("[floats]\npaint = \"white\"", "[floats]\npaint = \"wite\"");
        let error = said(&wrong, &seaplane());
        assert!(
            error.contains("floats") && error.contains("wite"),
            "{error}"
        );
        // On wheels and floats there is no shipped look, which is said and not a panic.
        let VehicleConfig::Plane(floating) = seaplane() else {
            unreachable!("it has wings");
        };
        let both = PlaneConfig {
            floats: floating.floats,
            ..plane
        };
        assert!(VehicleLook::standard(&VehicleConfig::Plane(both)).is_err());
    }

    #[test]
    fn the_shipped_looks_are_valid_and_drawn_for_the_shipped_hulls() {
        let plane = VehicleConfig::Plane(PlaneConfig::standard());
        for vehicle in [
            car(),
            plane,
            boat(),
            seaplane(),
            jet(),
            helicopter(),
            seacopter(),
        ] {
            let look = VehicleLook::standard(&vehicle).expect("a sound look");
            assert_eq!(look.scale, Vec3::ONE);
        }
    }

    #[test]
    fn a_car_has_a_keel_slabs_and_a_propeller_only_with_an_outboard() {
        let physics = include_str!("../../../../assets/vehicles/amphibian.toml");
        let look = include_str!("../../../../assets/vehicles/amphibian.look.toml");
        let swims = VehicleConfig::from_toml(physics).expect("a sound file");
        assert!(VehicleLook::from_toml(look, &swims).is_ok());
        let VehicleConfig::Car(mut dry) = swims else {
            panic!("not a car");
        };
        dry.outboard = None;
        let error = VehicleLook::from_toml(look, &VehicleConfig::Car(dry))
            .expect_err("no outboard")
            .to_string();
        assert!(error.contains("keel"), "{error}");
    }

    #[test]
    fn a_mistake_is_refused_and_named() {
        // What is written wrong, what it was, and what the message must say.
        let mistakes = [
            ("metalic = 0.3", "metallic = 0.3", vec!["metalic"]),
            (
                "paint = \"boddy\"",
                "paint = \"body\"",
                vec!["part 1", "boddy", "headlight"],
            ),
            ("sise = [1.7", "size = [1.7", vec!["part 1", "sise"]),
            (
                "shape = \"ball\"\npaint = \"trim\"",
                "shape = \"box\"\npaint = \"trim\"",
                vec!["part 2", "ball"],
            ),
            ("height = -0.17", "height = 0.17", vec!["part 3", "height"]),
            (
                "mount = \"propeller\"\nheight = 0.05",
                "height = 0.05",
                vec!["part 4", "mount"],
            ),
            (
                "mirorred = true\nshape = \"box\"\npaint = \"headlight\"",
                "shape = \"box\"\npaint = \"headlight\"",
                vec!["part 5", "mirorred"],
            ),
            ("reach = 0.0", "reach = 110.0", vec!["part 5", "reach"]),
            ("tyre = \"tar\"", "tyre = \"rubber\"", vec!["wheels", "tar"]),
            ("drawn_for = [0.0,", "drawn_for = [0.85,", vec!["drawn_for"]),
            ("pitch = 0.0", "pitch = 1.0", vec!["pitch"]),
            (
                "lit = \"sometimes\"",
                "lit = \"braking\"",
                vec!["sometimes"],
            ),
        ];
        for (wrong, right, said) in mistakes {
            assert!(CAR.contains(right), "{right:?} is not in the file");
            let text = CAR.replacen(right, wrong, 1);
            let error = VehicleLook::from_toml(&text, &car())
                .expect_err(wrong)
                .to_string();
            for word in said {
                assert!(
                    error.contains(word),
                    "{word:?} not said for {wrong:?}: {error}"
                );
            }
        }
        // The look of another kind of vehicle does not fit.
        assert!(VehicleLook::from_toml(BOAT, &car()).is_err());
        assert!(VehicleLook::from_toml(CAR, &boat()).is_err());
    }
}
