//! Lifting surfaces: wing, tailplane and fin now, rudders and keels in water later.
//!
//! A surface is made of strips. Each strip meets the flow at its own place, including what the
//! rotation of the hull adds there, so stability and damping come from the geometry alone. See
//! `docs/airplane.md`.

use std::f64::consts::PI;

use glam::DVec3;
use serde::Deserialize;

use crate::{Body, Controls, FoilTelemetry, ForceModel, MountId, Step};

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
}

impl FoilControl {
    /// The position of the input that moves it, from -1 to 1.
    pub fn input(self, controls: &Controls) -> f64 {
        match self {
            Self::Aileron => controls.roll,
            Self::Elevator => controls.pitch,
            Self::Rudder => controls.yaw,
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

/// A strip as a [`ForceModel`]. It works in whatever fluid surrounds it.
pub struct Foil {
    spec: FoilSpec,
    /// Unit vectors towards the leading edge, the lift and the span, with the incidence.
    forward: DVec3,
    normal: DVec3,
    across: DVec3,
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
            mount: None,
        }
    }
}

impl ForceModel for Foil {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mount = Some(body.attach(self.spec.position));
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let mount = self.mount.expect("attached at spawn");
        let state = step.body.mount(mount);
        let fluid = step.environment.fluid(state.position, step.time);
        // The flow as the strip meets it, without what runs along its span.
        let flow = state.rotation.inverse() * (state.velocity - fluid.flow);
        let flow = flow - self.across * flow.dot(self.across);
        let speed_squared = flow.length_squared();
        let half = state.rotation * (self.across * (self.spec.span / 2.0));
        let mut telemetry = FoilTelemetry {
            tips: [state.position - half, state.position + half],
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
            let (lift, drag) = self.spec.section.coefficients(alpha, flap);
            let pressure = 0.5 * fluid.density * speed_squared * self.spec.area();
            // Lift is at right angles to the flow, drag along it.
            let local = self.across.cross(direction) * lift - direction * drag;
            let force = state.rotation * (local * pressure);
            step.body.apply_force(mount, force);

            telemetry.force = force;
            telemetry.lift = lift * pressure;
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
    fn a_moving_part_adds_lift_and_drag() {
        let section = wing();
        let (plain_lift, plain_drag) = section.coefficients(0.05, 0.0);
        let (lift, drag) = section.coefficients(0.05, 0.1);
        assert!(lift > plain_lift + 0.3 && drag > plain_drag);
    }
}
