//! A hull in the water. The hull box is cut into cells, and the water acts on them in two ways.
//!
//! Each cell is pushed up by the weight of the water it displaces, tilted with the slope of the
//! wave, so that a hull slides down the face of one. A linear damping of the up and down motion
//! relative to the water stops the bobbing.
//!
//! Each face of a cell that lies on the outside of the box is pushed back when it moves into the
//! water, with `1/2 rho A |v| v_n` along its normal, and feels skin friction along itself. Drag,
//! planing, slamming, leeway and leaning into a turn all come from this one law. A face moving away
//! from the water feels only the friction: there is no suction.

use glam::{DMat3, DVec3};
use serde::Deserialize;

use crate::{Body, ConfigError, ForceModel, GRAVITY, MountId, Step, WATER_DENSITY, WaterTelemetry};

/// Half the height a face is given at least, in metres, so that a flat bottom meets the water
/// gradually.
const MIN_FACE_HALF: f64 = 0.05;

/// Distance on either side of the hull at which the water is sampled for its slope, in metres.
const SLOPE_SPAN: f64 = 0.5;

fn default_skin() -> f64 {
    0.004
}

/// How a hull floats, as read from a vehicle file.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuoyancyConfig {
    /// Share of the volume of the hull box that keeps water out, above 0 and at most 1. A vehicle
    /// is not a sealed box: at 1 a car would float like a cork. There is no flooding, so the share
    /// never changes.
    pub share: f64,
    /// Number of cells across, up and along the hull box.
    pub cells: [usize; 3],
    /// Damping of the up and down motion. It depends neither on the number of cells nor on
    /// `share`: a hull sunk to half its height is damped at about half this ratio of critical. 0 to 2.
    pub damping: f64,
    /// Angle, in degrees, by which the bottom faces left and right of the middle tilt outwards,
    /// like the two sides of a V bottom. It makes a boat lean into its turns. 0 to 80.
    #[serde(default)]
    pub deadrise: f64,
    /// Angle, in degrees, by which the front faces tilt downwards, like a raked bow. It lifts the
    /// bow over a wave. 0 to 80.
    #[serde(default)]
    pub rake: f64,
    /// Friction coefficient of the wet faces along themselves. 0 to 0.1.
    #[serde(default = "default_skin")]
    pub skin: f64,
}

impl BuoyancyConfig {
    /// Refuses values that make no physical sense.
    pub fn check(&self) -> Result<(), ConfigError> {
        let [across, up, along] = self.cells;
        if !(self.share > 0.0 && self.share <= 1.0) {
            return Err(ConfigError::Invalid(
                "the buoyant share is above 0, up to 1",
            ));
        }
        if !((2..=8).contains(&across) && (1..=8).contains(&up) && (2..=8).contains(&along)) {
            return Err(ConfigError::Invalid(
                "buoyancy needs 2 to 8 cells across and along, and 1 to 8 up",
            ));
        }
        if !(0.0..=2.0).contains(&self.damping) {
            return Err(ConfigError::Invalid("the buoyancy damping is from 0 to 2"));
        }
        let angle = 0.0..=80.0;
        if !(angle.contains(&self.deadrise) && angle.contains(&self.rake)) {
            return Err(ConfigError::Invalid(
                "deadrise and rake are from 0 to 80 degrees",
            ));
        }
        if !(0.0..=0.1).contains(&self.skin) {
            return Err(ConfigError::Invalid("the skin friction is from 0 to 0.1"));
        }
        Ok(())
    }
}

/// A face of a cell on the outside of the hull box, in hull coordinates.
#[derive(Clone, Copy, Debug)]
struct Face {
    /// From the centre of the cell to the centre of the face.
    offset: DVec3,
    /// Half sizes: zero across the face.
    half: DVec3,
    /// Outward unit normal, tilted by the deadrise or the rake.
    normal: DVec3,
    /// Area in m².
    area: f64,
}

struct Cell {
    centre: DVec3,
    faces: Vec<Face>,
    mount: Option<MountId>,
}

/// A hull box in the water.
pub struct Floating {
    cells: Vec<Cell>,
    /// Half sizes of one cell.
    half: DVec3,
    /// Weight of water, in newtons, that a whole cell displaces.
    lift: f64,
    /// Vertical damping of a whole cell, in N s/m.
    damping: f64,
    skin: f64,
    /// The centre of the box, where the slope of the water is sampled.
    middle: Option<MountId>,
    /// Face forces of the current step: entry of the telemetry, point, force. Kept here so that a
    /// step allocates nothing.
    loads: Vec<(usize, DVec3, DVec3)>,
}

/// The faces of the cell at `index` that are on the outside of a box of `count` cells.
fn faces(index: [usize; 3], count: [usize; 3], half: DVec3, config: &BuoyancyConfig) -> Vec<Face> {
    let [i, j, k] = index;
    // Which side of the middle the cell is, 0 for a cell astride it.
    let side = (2 * i + 1).cmp(&count[0]) as i8;
    let (deadrise_sin, deadrise_cos) = config.deadrise.to_radians().sin_cos();
    let bottom = if side == 0 {
        DVec3::NEG_Y
    } else {
        DVec3::new(f64::from(side) * deadrise_sin, -deadrise_cos, 0.0)
    };
    let (rake_sin, rake_cos) = config.rake.to_radians().sin_cos();
    let front = DVec3::new(0.0, -rake_sin, -rake_cos);
    [
        (i == 0, DVec3::NEG_X, DVec3::NEG_X),
        (i + 1 == count[0], DVec3::X, DVec3::X),
        (j == 0, DVec3::NEG_Y, bottom),
        (j + 1 == count[1], DVec3::Y, DVec3::Y),
        (k == 0, DVec3::NEG_Z, front),
        (k + 1 == count[2], DVec3::Z, DVec3::Z),
    ]
    .into_iter()
    .filter(|&(outside, ..)| outside)
    .map(|(_, axis, normal)| {
        let across = axis.abs();
        let spread = half * (DVec3::ONE - across);
        let area = 4.0 * DVec3::new(half.y * half.z, half.x * half.z, half.x * half.y).dot(across);
        Face {
            offset: axis * half,
            half: spread,
            normal,
            area,
        }
    })
    .collect()
}

/// The share of something under water, when the water is `depth` above its middle and it reaches
/// `half` above and below it.
fn wet_share(depth: f64, half: f64) -> f64 {
    ((depth + half) / (2.0 * half)).clamp(0.0, 1.0)
}

/// The direction the water pushes up in at `middle`: the normal of the wave there, with the
/// vertical part left at 1. Straight up where there is no water on one side.
fn upthrust(step: &Step<'_>, middle: DVec3) -> DVec3 {
    let level = |x: f64, z: f64| step.environment.water_level(x, z, step.time);
    let slope = |behind: Option<f64>, ahead: Option<f64>| match (behind, ahead) {
        (Some(behind), Some(ahead)) => (ahead - behind) / (2.0 * SLOPE_SPAN),
        _ => 0.0,
    };
    let DVec3 { x, z, .. } = middle;
    DVec3::new(
        -slope(level(x - SLOPE_SPAN, z), level(x + SLOPE_SPAN, z)),
        1.0,
        -slope(level(x, z - SLOPE_SPAN), level(x, z + SLOPE_SPAN)),
    )
}

impl Floating {
    /// A box of `half_extents` centred on the hull.
    pub fn new(half_extents: DVec3, config: &BuoyancyConfig) -> Self {
        let count = config.cells;
        let [across, up, along] = count;
        let half = half_extents / DVec3::new(across as f64, up as f64, along as f64);
        let mut cells = Vec::with_capacity(across * up * along);
        for i in 0..across {
            for j in 0..up {
                for k in 0..along {
                    let index = DVec3::new(i as f64, j as f64, k as f64);
                    cells.push(Cell {
                        centre: half * (2.0 * index + DVec3::ONE) - half_extents,
                        faces: faces([i, j, k], count, half, config),
                        mount: None,
                    });
                }
            }
        }
        let volume = 8.0 * half.x * half.y * half.z;
        let plan = 4.0 * half.x * half.z;
        Self {
            cells,
            half,
            lift: WATER_DENSITY * GRAVITY * volume * config.share,
            damping: 2.0
                * config.damping
                * WATER_DENSITY
                * plan
                * (GRAVITY * half_extents.y).sqrt()
                * config.share
                / up as f64,
            skin: config.skin,
            middle: None,
            loads: Vec::new(),
        }
    }
}

impl ForceModel for Floating {
    fn attach(&mut self, body: &mut dyn Body) {
        for cell in &mut self.cells {
            cell.mount = Some(body.attach(cell.centre));
        }
        self.middle = Some(body.attach(DVec3::ZERO));
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let highest = step.environment.highest_water();
        // No point of a cell, or of a face of it, is further from its centre than this.
        let reach = self.half.length() + MIN_FACE_HALF;
        let Some(middle) = self.middle else { return };
        let mut up = None;
        // An upper bound of how much of the velocity the face forces would take away in one step.
        let mut trace = 0.0;
        self.loads.clear();
        for cell in &self.cells {
            let Some(mount) = cell.mount else { continue };
            let state = step.body.mount(mount);
            let at = state.position;
            if at.y - reach > highest {
                continue;
            }
            let Some(level) = step.environment.water_level(at.x, at.z, step.time) else {
                continue;
            };
            // Half the height the turned cell takes up in the world.
            let turn = DMat3::from_quat(state.rotation);
            let rise = turn.row(1).abs();
            let h = rise.dot(self.half);
            if level - at.y + h + MIN_FACE_HALF <= 0.0 {
                continue;
            }
            let wet = wet_share(level - at.y, h);
            // The centre of the part under water.
            let point = at - DVec3::Y * (h * (1.0 - wet));
            let below = point.with_y(point.y.min(level - 1e-3));
            let flow = step.environment.fluid(below, step.time).flow;

            let entry = step.telemetry.water.len();
            let mut force = DVec3::ZERO;
            if wet > 0.0 {
                let up = *up.get_or_insert_with(|| {
                    let middle = step.body.mount(middle).position;
                    upthrust(step, middle)
                });
                let rising = step.body.velocity_at(point).y - flow.y;
                force = wet * (self.lift * up - DVec3::Y * (self.damping * rising));
                step.body.apply_force_at(point, force);
            }
            let before = self.loads.len();
            for face in &cell.faces {
                let centre = at + state.rotation * face.offset;
                let h = rise.dot(face.half).max(MIN_FACE_HALF);
                let wet = wet_share(level - centre.y, h);
                if wet == 0.0 {
                    continue;
                }
                let point = centre - DVec3::Y * (h * (1.0 - wet));
                let velocity = step.body.velocity_at(point) - flow;
                let speed = velocity.length();
                if speed < 1e-6 {
                    continue;
                }
                let normal = state.rotation * face.normal;
                let into = velocity.dot(normal);
                let along = velocity - normal * into;
                let pressure = 0.5 * WATER_DENSITY * face.area * wet;
                let mut push = -along * (pressure * self.skin * along.length());
                if into > 0.0 {
                    push -= normal * (pressure * speed * into);
                }
                let size = push.length();
                if size == 0.0 {
                    continue;
                }
                let stiffness = pressure * speed * (1.0 + (into / speed).powi(2));
                trace += stiffness * step.dt * step.body.response(point, push / size);
                self.loads.push((entry, point, push));
            }
            if wet > 0.0 || self.loads.len() > before {
                step.telemetry
                    .water
                    .push(WaterTelemetry { point, wet, force });
            }
        }
        // The trace bounds the largest rate at which any motion is damped, so that scaled like
        // this no motion can be reversed within the step.
        let scale = (1.0 / trace).min(1.0);
        for &(entry, point, push) in &self.loads {
            let push = push * scale;
            step.body.apply_force_at(point, push);
            step.telemetry.water[entry].force += push;
        }
    }
}

#[cfg(test)]
mod tests {
    use triphibian_environment::{SeaWorld, Waves};

    use super::*;
    use crate::{STEP, Simulation, VehicleSpec};

    const CONFIG: BuoyancyConfig = BuoyancyConfig {
        share: 0.5,
        cells: [3, 2, 5],
        damping: 0.3,
        deadrise: 15.0,
        rake: 60.0,
        skin: 0.004,
    };

    /// Where a box of 900 kg thrown onto the water at 15 m/s is after three seconds.
    fn thrown(step: f64) -> DVec3 {
        let half = DVec3::new(0.9, 0.35, 2.0);
        let mut simulation = Simulation::new(SeaWorld {
            depth: 20.0,
            waves: Waves::CALM,
        });
        simulation.set_step(step);
        let mut spec = VehicleSpec::cuboid(half, 900.0);
        spec.position = DVec3::new(0.0, 0.6, 0.0);
        spec.velocity = DVec3::new(2.0, 0.0, -15.0);
        spec.models = vec![Box::new(Floating::new(half, &CONFIG))];
        let hull = simulation.spawn(spec);
        for _ in 0..(3.0 / step).round() as usize {
            simulation.step();
        }
        simulation.state(hull).position
    }

    #[test]
    fn halving_the_step_keeps_the_path() {
        let (whole, halved) = (thrown(STEP), thrown(STEP / 2.0));
        let apart = whole.distance(halved);
        assert!(
            apart < 0.02 * halved.length(),
            "{apart} m apart after {} m",
            halved.length()
        );
    }

    #[test]
    fn values_without_physical_sense_are_refused() {
        assert!(CONFIG.check().is_ok());
        for bad in [
            BuoyancyConfig {
                deadrise: 81.0,
                ..CONFIG
            },
            BuoyancyConfig {
                rake: -1.0,
                ..CONFIG
            },
            BuoyancyConfig {
                skin: 0.2,
                ..CONFIG
            },
        ] {
            assert!(bad.check().is_err(), "{bad:?}");
        }
    }
}
