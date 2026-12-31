//! A hull in the water. The hull box, narrowed towards the bow if the vehicle has one, is cut into
//! cells, and the water acts on them in two ways.
//!
//! Each cell is pushed up by the weight of the water it displaces, tilted with the slope of the
//! wave, so that a hull slides down the face of one. A linear damping of the up and down motion
//! relative to the water stops the bobbing.
//!
//! Each face of a cell that lies on the outside of the hull is pushed back when it moves into the
//! water, with `1/2 rho A |v| v_n` along its normal, and feels skin friction along itself. Drag,
//! planing, slamming, leeway and leaning into a turn all come from this one law. A face moving away
//! from the water feels only the friction: there is no suction.
//!
//! Several hulls that belong to one vehicle, such as a fuselage and two floats, are joined in one
//! model, so that they share the limit that keeps the step stable.

use glam::{DMat3, DQuat, DVec3};
use serde::Deserialize;

use crate::error::{positive, require};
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
    /// Friction coefficient of the wet faces along themselves. 0 to 0.1.
    #[serde(default = "default_skin")]
    pub skin: f64,
    /// A bow that parts the water. Without it the hull is a box.
    #[serde(default)]
    pub bow: Option<BowConfig>,
}

/// A hull that narrows towards the front, seen from above. Its bottom stays level: faces that look
/// down at the bow would throw it into the air at every wave.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BowConfig {
    /// Length of the part that narrows, in metres.
    pub length: f64,
    /// Width at the very front, as a share of the full width. Above 0, up to 1.
    pub width: f64,
}

impl BowConfig {
    /// Width of the hull at `z` in hull coordinates, as a share of the full width, for a hull of
    /// this half length. The sides curve in gradually, without a corner where the bow begins.
    pub fn breadth(&self, half_length: f64, z: f64) -> f64 {
        let along = ((self.length - half_length - z) / self.length).clamp(0.0, 1.0);
        1.0 - (1.0 - self.width) * along * along
    }
}

impl BuoyancyConfig {
    /// Refuses values that make no physical sense for a hull of this half length.
    pub(crate) fn check(&self, half_length: f64) -> Result<(), ConfigError> {
        let [across, up, along] = self.cells;
        require(&[
            (
                self.share > 0.0 && self.share <= 1.0,
                "the buoyant share is above 0, up to 1",
            ),
            (
                (2..=8).contains(&across) && (1..=8).contains(&up) && (2..=8).contains(&along),
                "buoyancy needs 2 to 8 cells across and along, and 1 to 8 up",
            ),
            (
                (0.0..=2.0).contains(&self.damping),
                "the buoyancy damping is from 0 to 2",
            ),
            (
                (0.0..=80.0).contains(&self.deadrise),
                "the deadrise is from 0 to 80 degrees",
            ),
            (
                self.bow
                    .is_none_or(|b| positive(&[b.length, b.width]) && b.width <= 1.0),
                "a bow needs a positive length and a width above 0, up to 1",
            ),
            (
                self.bow.is_none_or(|bow| bow.length <= 2.0 * half_length),
                "the bow is longer than the hull",
            ),
            (
                (0.0..=0.1).contains(&self.skin),
                "the skin friction is from 0 to 0.1",
            ),
        ])
    }
}

/// One of the hulls that [`Floating::joined`] puts together.
#[derive(Clone, Copy, Debug)]
pub struct FloatPiece {
    /// Centre of the box, in the coordinates of the whole hull.
    pub centre: DVec3,
    /// Half width, half height and half length of the box, in metres.
    pub half_extents: DVec3,
    /// How much the front of the box is raised, in radians.
    pub tilt: f64,
    /// How it floats.
    pub config: BuoyancyConfig,
    /// Whether it follows a step in the bottom. The water parts from the edge of the step and does
    /// not reach the front of what is behind it, so that end feels nothing. The parting itself is
    /// not computed.
    pub behind_step: bool,
}

/// A face of a cell on the outside of the hull, in hull coordinates.
#[derive(Clone, Copy, Debug)]
struct Face {
    /// From the centre of the cell to the centre of the face.
    offset: DVec3,
    /// From the centre to the middle of two neighbouring edges.
    halves: [DVec3; 2],
    /// Outward unit normal, tilted by the deadrise.
    normal: DVec3,
    /// Area in m².
    area: f64,
}

struct Cell {
    centre: DVec3,
    /// From the centre to the middle of the right, upper and rear faces.
    halves: [DVec3; 3],
    faces: Vec<Face>,
    /// Weight of water, in newtons, that the whole cell displaces.
    lift: f64,
    /// Vertical damping of the whole cell, in N s/m.
    damping: f64,
    /// Friction coefficient of its faces.
    skin: f64,
    mount: Option<MountId>,
}

/// A hull in the water.
pub struct Floating {
    cells: Vec<Cell>,
    /// No point of a cell, or of a face of it, is further from the centre of the cell than this.
    reach: f64,
    /// The centre of the whole hull, where the slope of the water is sampled.
    middle: Option<MountId>,
    /// Face forces of the current step: entry of the telemetry, point, force. Kept here so that a
    /// step allocates nothing.
    loads: Vec<(usize, DVec3, DVec3)>,
}

/// Half the height that something with these half edges takes up in the world, `up` being the
/// upward axis of the world in hull coordinates.
fn half_height(halves: &[DVec3], up: DVec3) -> f64 {
    halves.iter().map(|half| half.dot(up).abs()).sum()
}

/// The cell at `index` of a hull cut into `config.cells`.
fn cell(index: [usize; 3], half_extents: DVec3, config: &BuoyancyConfig) -> Cell {
    let count = config.cells;
    let size = DVec3::from_array(count.map(|n| n as f64));
    // The eight corners, with the box narrowed towards the bow.
    let corner = |at: [usize; 3]| {
        let step = DVec3::from_array([0, 1, 2].map(|axis| (index[axis] + at[axis]) as f64));
        let mut point = half_extents * (2.0 * step / size - 1.0);
        if let Some(bow) = &config.bow {
            point.x *= bow.breadth(half_extents.z, point.z);
        }
        point
    };
    // The corners of the face on one side of an axis, in order around it.
    let quad = |axis: usize, side: usize| {
        [[0, 0], [1, 0], [1, 1], [0, 1]].map(|[a, b]| {
            let mut at = [side; 3];
            at[(axis + 1) % 3] = a;
            at[(axis + 2) % 3] = b;
            corner(at)
        })
    };
    let middle = |axis, side| quad(axis, side).into_iter().sum::<DVec3>() / 4.0;
    let centre = (middle(0, 0) + middle(0, 1)) / 2.0;
    let halves = [0, 1, 2].map(|axis| (middle(axis, 1) - middle(axis, 0)) / 2.0);

    // Which side of the middle the cell is, 0 for a cell astride it.
    let side_of_keel = f64::from((2 * index[0] + 1).cmp(&count[0]) as i8);
    let deadrise = DQuat::from_rotation_z(side_of_keel * config.deadrise.to_radians());
    let mut faces = Vec::new();
    for axis in 0..3 {
        for side in 0..2 {
            let outside = index[axis] + side == side * count[axis];
            if !outside {
                continue;
            }
            let [p, q, r, s] = quad(axis, side);
            let halves = [(q + r - p - s) / 4.0, (r + s - p - q) / 4.0];
            let spread = 4.0 * halves[0].cross(halves[1]);
            // The corners go round the axis, so the face looks along it; the first side looks back.
            let mut normal = spread.normalize() * if side == 0 { -1.0 } else { 1.0 };
            if axis == 1 && side == 0 {
                normal = deadrise * normal;
            }
            faces.push(Face {
                offset: middle(axis, side) - centre,
                halves,
                normal,
                area: spread.length(),
            });
        }
    }

    let volume = 8.0 * halves[0].cross(halves[1]).dot(halves[2]);
    let plan = 4.0 * halves[2].cross(halves[0]).y;
    Cell {
        centre,
        halves,
        faces,
        lift: WATER_DENSITY * GRAVITY * volume * config.share,
        damping: 2.0
            * config.damping
            * WATER_DENSITY
            * plan
            * (GRAVITY * half_extents.y).sqrt()
            * config.share
            / count[1] as f64,
        skin: config.skin,
        mount: None,
    }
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
    /// A hull that fits a box of `half_extents` centred on it.
    pub fn new(half_extents: DVec3, config: &BuoyancyConfig) -> Self {
        let [across, up, along] = config.cells;
        let mut cells = Vec::with_capacity(across * up * along);
        for i in 0..across {
            for j in 0..up {
                for k in 0..along {
                    cells.push(cell([i, j, k], half_extents, config));
                }
            }
        }
        let reach = cells
            .iter()
            .map(|cell| cell.halves.iter().map(|half| half.length()).sum())
            .fold(0.0, f64::max);
        Self {
            cells,
            reach: reach + MIN_FACE_HALF,
            middle: None,
            loads: Vec::new(),
        }
    }

    /// Several hulls that move as one.
    pub fn joined(pieces: impl IntoIterator<Item = FloatPiece>) -> Self {
        let mut whole = Self {
            cells: Vec::new(),
            reach: 0.0,
            middle: None,
            loads: Vec::new(),
        };
        for piece in pieces {
            let turn = DQuat::from_rotation_x(piece.tilt);
            let hull = Self::new(piece.half_extents, &piece.config);
            whole.reach = whole.reach.max(hull.reach);
            whole.cells.extend(hull.cells.into_iter().map(|mut cell| {
                if piece.behind_step {
                    cell.faces.retain(|face| face.normal.z > -0.5);
                }
                cell.centre = piece.centre + turn * cell.centre;
                cell.halves = cell.halves.map(|half| turn * half);
                for face in &mut cell.faces {
                    face.offset = turn * face.offset;
                    face.halves = face.halves.map(|half| turn * half);
                    face.normal = turn * face.normal;
                }
                cell
            }));
        }
        whole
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
        let Some(middle) = self.middle else { return };
        let mut up = None;
        // An upper bound of how much of the velocity the face forces would take away in one step.
        let mut trace = 0.0;
        self.loads.clear();
        for (index, cell) in self.cells.iter().enumerate() {
            let Some(mount) = cell.mount else { continue };
            let state = step.body.mount(mount);
            let at = state.position;
            if at.y - self.reach > highest {
                continue;
            }
            let Some(level) = step.environment.water_level(at.x, at.z, step.time) else {
                continue;
            };
            // Half the height the turned cell takes up in the world.
            let up_axis = DMat3::from_quat(state.rotation).row(1);
            let h = half_height(&cell.halves, up_axis);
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
                force = wet * (cell.lift * up - DVec3::Y * (cell.damping * rising));
                step.body.apply_force_at(point, force);
            }
            let before = self.loads.len();
            for face in &cell.faces {
                let centre = at + state.rotation * face.offset;
                let h = half_height(&face.halves, up_axis).max(MIN_FACE_HALF);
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
                let mut push = -along * (pressure * cell.skin * along.length());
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
                step.telemetry.water.push(WaterTelemetry {
                    cell: index,
                    point,
                    wet,
                    force,
                    push: DVec3::ZERO,
                });
            }
        }
        // The trace bounds the largest rate at which any motion is damped, so that scaled like
        // this no motion can be reversed within the step.
        let scale = (1.0 / trace).min(1.0);
        for &(entry, point, push) in &self.loads {
            let push = push * scale;
            step.body.apply_force_at(point, push);
            step.telemetry.water[entry].force += push;
            step.telemetry.water[entry].push += push;
        }
    }
}

#[cfg(test)]
mod tests {
    use triphibian_environment::{SeaWorld, Waves};

    use super::*;
    use crate::{STEP, Simulation, VehicleSpec, VehicleState};

    const CONFIG: BuoyancyConfig = BuoyancyConfig {
        share: 0.5,
        cells: [3, 2, 5],
        damping: 0.3,
        deadrise: 15.0,
        skin: 0.004,
        bow: Some(BowConfig {
            length: 1.5,
            width: 0.4,
        }),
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

    /// Where a hull of 900 kg with this model is after three seconds in waves.
    fn adrift(model: Floating) -> VehicleState {
        let mut simulation = Simulation::new(SeaWorld {
            depth: 20.0,
            waves: Waves::new(1, 0.5, DVec3::X),
        });
        let mut spec = VehicleSpec::cuboid(DVec3::new(0.9, 0.35, 2.0), 900.0);
        spec.velocity = DVec3::new(2.0, 0.0, -8.0);
        spec.models = vec![Box::new(model)];
        let hull = simulation.spawn(spec);
        for _ in 0..(3.0 / STEP).round() as usize {
            simulation.step();
        }
        simulation.state(hull)
    }

    #[test]
    fn one_piece_in_the_middle_is_the_hull_itself() {
        let half = DVec3::new(0.9, 0.35, 2.0);
        let piece = FloatPiece {
            centre: DVec3::ZERO,
            half_extents: half,
            tilt: 0.0,
            config: CONFIG,
            behind_step: false,
        };
        let (alone, joined) = (
            adrift(Floating::new(half, &CONFIG)),
            adrift(Floating::joined([piece])),
        );
        assert!(alone.position.distance(joined.position) < 1e-9);
        assert!(alone.velocity.distance(joined.velocity) < 1e-9);
    }

    #[test]
    fn behind_a_step_only_the_front_end_is_missing() {
        let half = DVec3::new(0.3, 0.2, 1.0);
        let faces = |behind_step| -> Vec<Face> {
            let piece = FloatPiece {
                centre: DVec3::new(1.0, -1.0, 0.5),
                half_extents: half,
                tilt: -0.1,
                config: BuoyancyConfig {
                    bow: None,
                    ..CONFIG
                },
                behind_step,
            };
            let hull = Floating::joined([piece]);
            hull.cells.into_iter().flat_map(|cell| cell.faces).collect()
        };
        let area = |faces: &[Face]| faces.iter().map(|face| face.area).sum::<f64>();
        let (whole, cut) = (faces(false), faces(true));
        assert!((area(&whole) - area(&cut) - 4.0 * half.x * half.y).abs() < 1e-9);
        assert!(cut.iter().all(|face| face.normal.z > -0.5));
    }

    #[test]
    fn the_faces_close_the_hull() {
        let half = DVec3::new(0.9, 0.35, 2.0);
        let flat = BuoyancyConfig {
            deadrise: 0.0,
            ..CONFIG
        };
        let hull = Floating::new(half, &flat);
        let faces = || {
            hull.cells
                .iter()
                .flat_map(|cell| cell.faces.iter().map(move |face| (cell, face)))
        };
        // The same pressure all over a closed surface pushes it nowhere.
        let sum: DVec3 = faces().map(|(_, face)| face.normal * face.area).sum();
        assert!(sum.length() < 1e-9, "{sum}");
        // All look outwards, and those of the bow partly ahead.
        for (cell, face) in faces() {
            assert!(face.normal.dot(face.offset) > 0.0, "{face:?}");
            let on_a_side = face.normal.x.abs() > 0.5;
            if on_a_side && cell.centre.z < -1.0 {
                assert!(face.normal.z < -0.1, "{face:?}");
            }
        }
        // Volume lost: the mean of `(1 - width) t²` over the bow, a third of `1 - width`.
        let lost = 0.6 * 1.5 / 3.0 / 4.0;
        let lift: f64 = hull.cells.iter().map(|cell| cell.lift).sum();
        let whole = WATER_DENSITY * GRAVITY * 8.0 * half.x * half.y * half.z * CONFIG.share;
        assert!(
            (lift / whole - (1.0 - lost)).abs() < 0.03,
            "{}",
            lift / whole
        );
    }

    #[test]
    fn values_without_physical_sense_are_refused() {
        assert!(CONFIG.check(2.0).is_ok());
        for bad in [
            BuoyancyConfig {
                deadrise: 81.0,
                ..CONFIG
            },
            BuoyancyConfig {
                bow: Some(BowConfig {
                    length: 1.0,
                    width: 0.0,
                }),
                ..CONFIG
            },
            BuoyancyConfig {
                skin: 0.2,
                ..CONFIG
            },
            // Longer than a hull of 4 m.
            BuoyancyConfig {
                bow: Some(BowConfig {
                    length: 4.5,
                    width: 0.5,
                }),
                ..CONFIG
            },
        ] {
            assert!(bad.check(2.0).is_err(), "{bad:?}");
        }
    }
}
