//! Lifting surfaces: wing, tailplane and fin now, rudders and keels in water later.
//!
//! A surface is made of strips. Each strip meets the flow at its own place, including what the
//! rotation of the hull adds there, so stability and damping come from the geometry alone. See
//! `docs/airplane.md`.

use std::f64::consts::PI;

use glam::DVec3;
use serde::Deserialize;

use crate::error::{finite, not_negative, positive, require};
use crate::{Body, ConfigError, Controls, Fluid, FoilTelemetry, ForceModel, Medium, MountId, Step};

/// Which pilot input moves part of a strip.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FoilControl {
    /// Rolls: the two sides move opposite ways.
    Aileron,
    /// Pitches.
    Elevator,
    /// Yaws.
    Rudder,
    /// Turns a boat: moved by the steering.
    Helm,
}

impl FoilControl {
    /// The position of the input that moves it, from -1 to 1.
    pub fn input(self, controls: &Controls) -> f64 {
        match self {
            Self::Aileron => controls.roll,
            Self::Elevator => controls.pitch,
            Self::Rudder => controls.yaw,
            Self::Helm => controls.steering,
        }
    }
}

/// How much lift and drag a strip gives at each angle of attack.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    /// Angle of attack with no lift, in radians. Negative for a cambered section.
    pub zero_lift: f64,
    /// Angle of attack at which the flow separates, in radians.
    pub stall: f64,
    /// Drag coefficient with no lift.
    pub drag: f64,
    /// Aspect ratio of the whole surface the strip belongs to.
    pub aspect: f64,
}

impl Section {
    /// Lift coefficient per radian of a wing of this aspect ratio.
    pub fn lift_slope(&self) -> f64 {
        2.0 * PI * self.aspect / (self.aspect + 2.0)
    }

    /// Whether the flow has separated at `alpha` radians.
    pub fn stalled(&self, alpha: f64) -> bool {
        (alpha - self.zero_lift).abs() > self.stall - self.zero_lift
    }

    /// Lift and drag coefficients at `alpha` radians, with `flap` more angle given by a moving
    /// part of the strip.
    ///
    /// Attached flow gives lift in proportion to the angle and drag growing with its square.
    /// Past the stall the strip turns gradually into a flat plate.
    pub fn coefficients(&self, alpha: f64, flap: f64) -> (f64, f64) {
        let slope = self.lift_slope();
        let from_zero = alpha - self.zero_lift;
        let stall = self.stall - self.zero_lift;
        // A moving part adds lift but does not move the stall of the strip.
        let limit = 1.2 * slope * stall;
        let lift = (slope * (from_zero + flap)).clamp(-limit, limit);
        let drag = self.drag + lift * lift / (PI * 0.8 * self.aspect);

        let plate_lift = (2.0 * alpha).sin();
        let plate_drag = self.drag + 2.0 * alpha.sin().powi(2);

        let start = stall - 2.0_f64.to_radians();
        let separated = ((from_zero.abs() - start) / 10.0_f64.to_radians()).clamp(0.0, 1.0);
        let w = separated * separated * (3.0 - 2.0 * separated);
        (
            lift + (plate_lift - lift) * w,
            drag + (plate_drag - drag) * w,
        )
    }
}

/// A strip of a lifting surface, in hull coordinates.
#[derive(Clone, Copy, Debug)]
pub struct FoilSpec {
    /// Centre of the strip, a quarter of the chord behind its leading edge.
    pub position: DVec3,
    /// Unit vector towards positive lift, across the nose: up for a level wing, sideways for a
    /// fin.
    pub normal: DVec3,
    /// Length along the surface, in metres.
    pub span: f64,
    /// Width from leading to trailing edge, in metres.
    pub chord: f64,
    /// How much the leading edge is raised, in radians.
    pub incidence: f64,
    /// Shape of the lift and drag curves.
    pub section: Section,
    /// The input that moves part of the strip, and the angle of attack it adds at full travel.
    pub control: Option<(FoilControl, f64)>,
}

impl FoilSpec {
    /// Unit vector along the span.
    pub fn across(&self) -> DVec3 {
        DVec3::NEG_Z.cross(self.normal).normalize_or(DVec3::X)
    }

    /// Area in m².
    pub fn area(&self) -> f64 {
        self.span * self.chord
    }
}

/// A strip of wing, tailplane, fin, rudder or keel, as read from a vehicle file: a [`FoilSpec`], or
/// two of them, in degrees.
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
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        require(&[(
            positive(&[self.span, self.chord, self.aspect])
                && finite(&self.position)
                && finite(&[self.dihedral, self.incidence, self.zero_lift, self.stall])
                && not_negative(&[self.drag, self.effectiveness])
                && self.stall > self.zero_lift,
            "surfaces need a positive size and a stall above their angle of no lift",
        )])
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

/// Speed of sound in the air, in m/s: the same at every height.
const SPEED_OF_SOUND: f64 = 340.0;

/// What the air adds to the drag coefficient of a strip near the speed of sound: nothing up to
/// three quarters of it, then more and more. It is a wall to run into, not a law for supersonic
/// flight.
fn drag_near_sound(speed: f64) -> f64 {
    20.0 * (speed / SPEED_OF_SOUND - 0.75).max(0.0).powi(4)
}

/// The share of the velocity that would stop a mount, in a step, that one strip may take away.
///
/// A strip in a dense fluid pushes back in proportion to the velocity of the water on it, and
/// with the stiffness of water that is more than the step can follow: the velocity at the strip
/// would swing past zero by more each step. A strip is therefore held to this share of what stops
/// the motion in one step. The share is small so that all the strips of a vehicle, nine on the
/// plane, can saturate at once and still not overshoot together. In air no strip comes near it,
/// so the limit changes nothing there.
const STOPPING_SHARE: f64 = 0.2;

/// A strip as a [`ForceModel`]. It works in whatever fluid surrounds it.
pub struct Foil {
    spec: FoilSpec,
    /// Unit vectors towards the leading edge, the lift and the span, with the incidence.
    forward: DVec3,
    normal: DVec3,
    across: DVec3,
    /// The attachment it hangs on.
    on: Option<usize>,
    mount: Option<MountId>,
}

impl Foil {
    /// Builds the strip described by `spec`.
    pub fn new(spec: FoilSpec) -> Self {
        let (sin, cos) = spec.incidence.sin_cos();
        Self {
            forward: DVec3::NEG_Z * cos + spec.normal * sin,
            normal: spec.normal * cos - DVec3::NEG_Z * sin,
            across: spec.across(),
            spec,
            on: None,
            mount: None,
        }
    }

    /// The same strip hanging on an attachment of the vehicle, counted from 0, if on any.
    pub fn on(self, attachment: Option<usize>) -> Self {
        Self {
            on: attachment,
            ..self
        }
    }
}

/// The share of a strip, from 0 to 1, that is under the water, given how deep its two ends are
/// (positive under the surface, negative above it, minus infinity where there is no water): the
/// surface is taken to be flat between them.
fn wet_share(depth_a: f64, depth_b: f64) -> f64 {
    if depth_a >= 0.0 && depth_b >= 0.0 {
        1.0
    } else if depth_a <= 0.0 && depth_b <= 0.0 {
        0.0
    } else {
        // One end under and one over: the surface cuts the strip where the depth is zero.
        let under = depth_a.max(depth_b);
        let over = depth_a.min(depth_b);
        under / (under - over)
    }
}

impl Foil {
    /// The fluid the strip works in: where it crosses the surface of the water, air and water in
    /// the shares in which the strip is under and over, so that the density does not jump by a
    /// factor of a thousand when the strip goes through.
    fn fluid(&self, step: &Step<'_>, centre: DVec3, tips: [DVec3; 2]) -> Fluid {
        let here = step.environment.fluid(centre, step.time);
        // A strip clear of the highest water there is has nothing more to ask.
        let highest = step.environment.highest_water();
        if here.medium == Medium::Air && tips.iter().all(|tip| tip.y > highest) {
            return here;
        }
        let depth = |tip: DVec3| {
            step.environment
                .water_level(tip.x, tip.z, step.time)
                .map_or(f64::NEG_INFINITY, |level| level - tip.y)
        };
        let wet = wet_share(depth(tips[0]), depth(tips[1]));
        if wet == 0.0 && here.medium == Medium::Air {
            return here;
        }
        // The air part has the wind of the air where the strip is, if it is in air.
        let dry = if here.medium == Medium::Air {
            here
        } else {
            Fluid::STILL_AIR
        };
        if wet == 0.0 {
            return dry;
        }
        // The water part is what the world has just under the surface below the strip.
        let water = match step.environment.water_level(centre.x, centre.z, step.time) {
            Some(level) => step
                .environment
                .fluid(DVec3::new(centre.x, level - 0.01, centre.z), step.time),
            None => Fluid::STILL_WATER,
        };
        Fluid {
            medium: if wet >= 0.5 {
                Medium::Water
            } else {
                Medium::Air
            },
            density: dry.density + wet * (water.density - dry.density),
            flow: dry.flow + wet * (water.flow - dry.flow),
        }
    }

    /// The factor, 1 or less, that keeps the force from overshooting: with the stiffness of the
    /// strip (how much force each m/s of flow across it adds, at most) and the response of the
    /// hull at the strip, the force may remove at most [`STOPPING_SHARE`] of the velocity that
    /// would stop the mount within a step.
    fn limit(&self, step: &Step<'_>, point: DVec3, force: DVec3, density: f64, speed: f64) -> f64 {
        let size = force.length();
        if size == 0.0 {
            return 1.0;
        }
        // The lift grows by half the density, the area, the speed and the slope of the lift
        // curve for each m/s across the flow; a plate across the flow, by twice the same without
        // the slope.
        let stiffness =
            density * self.spec.area() * speed * (self.spec.section.lift_slope() / 2.0).max(2.0);
        let overshoot = stiffness * step.dt * step.body.response(point, force / size);
        (STOPPING_SHARE / overshoot).min(1.0)
    }
}

impl ForceModel for Foil {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mount = Some(body.attach_on(self.spec.position, self.on));
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let mount = self.mount.expect("attached at spawn");
        let state = step.body.mount(mount);
        let half = state.rotation * (self.across * (self.spec.span / 2.0));
        let tips = [state.position - half, state.position + half];
        let fluid = self.fluid(step, state.position, tips);
        // The flow as the strip meets it, without what runs along its span.
        let flow = state.rotation.inverse() * (state.velocity - fluid.flow);
        let flow = flow - self.across * flow.dot(self.across);
        let speed_squared = flow.length_squared();
        let mut telemetry = FoilTelemetry {
            tips,
            force: DVec3::ZERO,
            lift: 0.0,
            angle_of_attack: 0.0,
            stalled: false,
        };

        if speed_squared > 0.01 {
            let direction = flow / speed_squared.sqrt();
            let alpha = (-direction.dot(self.normal)).atan2(direction.dot(self.forward));
            let flap = self.spec.control.map_or(0.0, |(control, angle)| {
                angle * control.input(&step.controls)
            });
            let (lift, mut drag) = self.spec.section.coefficients(alpha, flap);
            if fluid.medium == Medium::Air {
                drag += drag_near_sound(speed_squared.sqrt());
            }
            let pressure = 0.5 * fluid.density * speed_squared * self.spec.area();
            // Lift is at right angles to the flow, drag along it.
            let local = self.across.cross(direction) * lift - direction * drag;
            let force = state.rotation * (local * pressure);
            let scale = self.limit(
                step,
                state.position,
                force,
                fluid.density,
                speed_squared.sqrt(),
            );
            let force = force * scale;
            step.body.apply_force(mount, force);

            telemetry.force = force;
            telemetry.lift = lift * pressure * scale;
            telemetry.angle_of_attack = alpha;
            telemetry.stalled = self.spec.section.stalled(alpha);
        }
        step.telemetry.foils.push(telemetry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wing() -> Section {
        Section {
            zero_lift: -2.0_f64.to_radians(),
            stall: 16.0_f64.to_radians(),
            drag: 0.01,
            aspect: 7.0,
        }
    }

    #[test]
    fn lift_grows_to_the_stall_and_then_falls() {
        let section = wing();
        let lift = |degrees: f64| section.coefficients(degrees.to_radians(), 0.0).0;
        assert!(lift(-2.0).abs() < 1e-12);
        let slope = section.lift_slope();
        assert!((lift(8.0) - slope * 10.0_f64.to_radians()).abs() < 1e-9);
        let best = (0..900)
            .map(|k| f64::from(k) / 10.0)
            .max_by(|a, b| lift(*a).total_cmp(&lift(*b)))
            .expect("not empty");
        assert!((14.0..19.0).contains(&best), "best lift at {best} degrees");
        assert!(lift(30.0) < 0.75 * lift(best), "no stall: {}", lift(30.0));
        // Broadside on, all drag and no lift.
        let (lift_across, drag_across) = section.coefficients(PI / 2.0, 0.0);
        assert!(lift_across.abs() < 1e-9 && drag_across > 1.9);
        // No jumps anywhere round the circle.
        for k in -1800..1800 {
            let (a, b) = (f64::from(k) / 10.0, f64::from(k + 1) / 10.0);
            assert!((lift(b) - lift(a)).abs() < 0.05, "a step at {a} degrees");
        }
    }

    #[test]
    fn the_speed_of_sound_adds_drag_only_when_near() {
        for speed in [0.0, 45.0, 150.0, 254.9] {
            assert_eq!(drag_near_sound(speed), 0.0, "at {speed} m/s");
        }
        assert!(drag_near_sound(290.0) < 0.003);
        assert!(drag_near_sound(340.0) > 0.07);
    }

    #[test]
    fn the_wet_share_of_a_strip_follows_how_deep_its_ends_are() {
        let inf = f64::INFINITY;
        assert_eq!(wet_share(0.3, 0.1), 1.0, "both ends under");
        assert_eq!(wet_share(-0.3, -0.1), 0.0, "both ends over");
        assert_eq!(wet_share(-inf, -inf), 0.0, "no water at all");
        assert!(
            (wet_share(0.25, -0.25) - 0.5).abs() < 1e-12,
            "cut in the middle"
        );
        assert!(
            (wet_share(-0.1, 0.3) - 0.75).abs() < 1e-12,
            "a quarter is over"
        );
        assert!(wet_share(0.2, -inf) < 1e-9, "over land at the other end");
        // It grows without a jump as a strip goes down through the surface.
        let share = |height: f64| wet_share(0.3 - height, -0.3 - height);
        let mut last = share(1.0);
        for k in 0..200 {
            let now = share(1.0 - f64::from(k) * 0.01);
            assert!(
                (0.0..=1.0).contains(&now) && now >= last && now - last < 0.1,
                "{now} {last}"
            );
            last = now;
        }
    }

    #[test]
    fn a_moving_part_adds_lift_and_drag() {
        let section = wing();
        let (plain_lift, plain_drag) = section.coefficients(0.05, 0.0);
        let (lift, drag) = section.coefficients(0.05, 0.1);
        assert!(lift > plain_lift + 0.3 && drag > plain_drag);
    }
}
