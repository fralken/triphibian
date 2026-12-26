//! Tyre forces from slip.
//!
//! A tyre pushes because its tread is deflected. The deflection `u` builds up as the tread slips
//! over the ground and is carried away as the wheel rolls:
//!
//! ```text
//! du/dt = slip speed - |rolling speed| * u / relaxation length
//! ```
//!
//! At speed this settles to the usual slip ratio and slip angle. At rest nothing carries the
//! deflection away, so the tyre behaves as a spring and holds a parked car on a slope without any
//! special case. See `docs/car.md`.

use serde::Deserialize;

use crate::error::{not_negative, positive, require};
use crate::{ConfigError, GRAVITY};

/// Damping ratio added at low speed, where the tyre spring would otherwise ring.
const DAMPING: f64 = 0.7;
/// Rolling speed above which that damping is gone, in m/s.
const DAMPING_FADE: f64 = 3.0;
/// Largest deflection kept while the tread slides, as a multiple of the deflection at best grip.
const MAX_SLIP: f64 = 10.0;
/// Below this speed of the tread over the ground, in m/s, the tyre is not sliding: it keeps at most
/// the deflection of best grip. Without this the wheels of a car that has just stopped could be
/// left pushing hard against each other.
const STICKING: f64 = 0.2;

/// Parameters of a tyre.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TyreConfig {
    /// Multiplies the friction of the surface.
    pub grip: f64,
    /// Slip ratio of best longitudinal grip.
    pub peak_slip_ratio: f64,
    /// Slip angle of best lateral grip, in degrees.
    pub peak_slip_angle: f64,
    /// Shape of the longitudinal grip curve, between 1 and 2: higher loses more grip past the peak.
    pub shape_long: f64,
    /// Shape of the lateral grip curve.
    pub shape_lat: f64,
    /// Distance rolled for the longitudinal force to build up, in metres.
    pub relaxation_long: f64,
    /// Distance rolled for the lateral force to build up, in metres.
    pub relaxation_lat: f64,
    /// Share of friction lost each time the load grows by the reference load.
    pub load_sensitivity: f64,
    /// Load at which the friction is the nominal one, in newtons.
    pub reference_load: f64,
    /// Rolling resistance as a share of the load.
    pub rolling_resistance: f64,
}

impl TyreConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        let shape = |s: f64| s > 1.0 && s < 2.0;
        require(&[
            (
                positive(&[
                    self.grip,
                    self.peak_slip_ratio,
                    self.peak_slip_angle,
                    self.relaxation_long,
                    self.relaxation_lat,
                    self.reference_load,
                ]) && shape(self.shape_long)
                    && shape(self.shape_lat),
                "tyre values must be positive and the curve shapes between 1 and 2",
            ),
            (
                not_negative(&[self.load_sensitivity, self.rolling_resistance]),
                "the load sensitivity and rolling resistance of a tyre cannot be negative",
            ),
        ])
    }
}

/// Magic formula, reduced to one parameter: grip as a share of the best, against slip as a
/// multiple of the slip of best grip. It rises from 0, reaches 1 at `slip = 1` and then falls
/// towards `sin(shape * pi / 2)`.
pub fn grip_curve(slip: f64, shape: f64) -> f64 {
    let stiffness = (std::f64::consts::FRAC_PI_2 / shape).tan();
    (shape * (stiffness * slip).atan()).sin()
}

/// Slope of the line from the origin to the curve: force per unit of normalised slip.
fn secant(slip: f64, shape: f64) -> f64 {
    if slip < 1e-6 {
        shape * (std::f64::consts::FRAC_PI_2 / shape).tan()
    } else {
        grip_curve(slip, shape) / slip
    }
}

/// Deflection of the tread along and across the wheel, in metres.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Deflection {
    pub long: f64,
    pub lat: f64,
}

/// The contact patch during one step.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Patch {
    /// Velocity of the wheel centre over the ground, along and across the wheel.
    pub speed_long: f64,
    pub speed_lat: f64,
    /// Force pressing the tyre down, in newtons.
    pub load: f64,
    /// Friction coefficient of the ground.
    pub friction: f64,
}

/// The tyre with its stiffness frozen for one step, so that the longitudinal force is a straight
/// line in the slip speed: the wheel can then be integrated implicitly, however stiff the tyre.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Solver {
    patch: Patch,
    /// Largest force the tyre can give.
    limit: f64,
    decay_long: f64,
    stiffness_long: f64,
    damping_long: f64,
    decay_lat: f64,
    stiffness_lat: f64,
    damping_lat: f64,
}

/// Outcome of one step of a tyre.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Grip {
    /// Force along the wheel, positive forwards.
    pub long: f64,
    /// Force across the wheel, positive to the right.
    pub lat: f64,
    /// Whether the friction limit cut the force.
    pub clipped: bool,
}

impl TyreConfig {
    fn peak_tan(&self) -> f64 {
        self.peak_slip_angle.to_radians().tan()
    }

    /// Friction coefficient under a load: tyres lose some as the load grows.
    fn friction(&self, surface: f64, load: f64) -> f64 {
        let loss = self.load_sensitivity * (load / self.reference_load - 1.0);
        self.grip * surface * (1.0 - loss).clamp(0.5, 1.2)
    }

    /// Combined slip relative to the best: 1 is the edge of grip.
    pub(crate) fn saturation(&self, deflection: Deflection) -> f64 {
        let long = deflection.long / (self.relaxation_long * self.peak_slip_ratio);
        let lat = deflection.lat / (self.relaxation_lat * self.peak_tan());
        long.hypot(lat)
    }

    pub(crate) fn slip_ratio(&self, deflection: Deflection) -> f64 {
        deflection.long / self.relaxation_long
    }

    pub(crate) fn slip_angle(&self, deflection: Deflection) -> f64 {
        (deflection.lat / self.relaxation_lat).atan()
    }

    /// Prepares the step of a tyre that currently has `deflection`.
    pub(crate) fn solver(&self, deflection: Deflection, patch: Patch, dt: f64) -> Solver {
        let limit = self.friction(patch.friction, patch.load) * patch.load;
        let slip = self.saturation(deflection);
        let rolling = patch.speed_long.abs();
        let fade = (1.0 - rolling / DAMPING_FADE).max(0.0);
        let mass = patch.load / GRAVITY;

        let axis = |shape: f64, relaxation: f64, peak: f64| {
            let scale = limit / (relaxation * peak);
            let at_rest = scale * secant(0.0, shape);
            (
                1.0 / (1.0 + dt * rolling / relaxation),
                scale * secant(slip, shape),
                2.0 * DAMPING * (at_rest * mass).sqrt() * fade,
            )
        };
        let (decay_long, stiffness_long, damping_long) =
            axis(self.shape_long, self.relaxation_long, self.peak_slip_ratio);
        let (decay_lat, stiffness_lat, damping_lat) =
            axis(self.shape_lat, self.relaxation_lat, self.peak_tan());
        Solver {
            patch,
            limit,
            decay_long,
            stiffness_long,
            damping_long,
            decay_lat,
            stiffness_lat,
            damping_lat,
        }
    }

    /// Advances the deflection with the slip speed reached by the wheel and returns the force.
    pub(crate) fn finish(
        &self,
        solver: &Solver,
        deflection: &mut Deflection,
        slip_speed: f64,
        dt: f64,
    ) -> Grip {
        let kept = if slip_speed.hypot(solver.patch.speed_lat) < STICKING {
            1.0
        } else {
            MAX_SLIP
        };
        let max_long = kept * self.relaxation_long * self.peak_slip_ratio;
        let max_lat = kept * self.relaxation_lat * self.peak_tan();
        deflection.long =
            (solver.decay_long * (deflection.long + dt * slip_speed)).clamp(-max_long, max_long);
        deflection.lat = (solver.decay_lat * (deflection.lat + dt * solver.patch.speed_lat))
            .clamp(-max_lat, max_lat);

        let mut long = solver.stiffness_long * deflection.long + solver.damping_long * slip_speed;
        let mut lat =
            -(solver.stiffness_lat * deflection.lat + solver.damping_lat * solver.patch.speed_lat);
        let total = long.hypot(lat);
        let clipped = total > solver.limit;
        if clipped {
            long *= solver.limit / total;
            lat *= solver.limit / total;
        }
        Grip { long, lat, clipped }
    }
}

impl Solver {
    /// The longitudinal force as `base + gain * slip speed`, before the friction limit.
    pub(crate) fn line(&self, deflection: Deflection, dt: f64) -> (f64, f64) {
        let kept = self.stiffness_long * self.decay_long;
        (kept * deflection.long, kept * dt + self.damping_long)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn the_curve_peaks_at_one_and_then_falls() {
        for shape in [1.2, 1.5, 1.8] {
            assert!((grip_curve(1.0, shape) - 1.0).abs() < 1e-12);
            assert!(grip_curve(0.5, shape) < 1.0 && grip_curve(3.0, shape) < 1.0);
            assert_eq!(grip_curve(0.0, shape), 0.0);
            assert_eq!(grip_curve(-0.7, shape), -grip_curve(0.7, shape));
            let tail = (shape * std::f64::consts::FRAC_PI_2).sin();
            assert!((grip_curve(1e9, shape) - tail).abs() < 1e-6);
        }
    }

    /// Tyres over the range a vehicle file may reasonably ask for.
    fn tyre() -> impl Strategy<Value = TyreConfig> {
        (
            0.5..2.0_f64,
            0.05..0.2_f64,
            4.0..12.0_f64,
            1.1..1.9_f64,
            1.1..1.9_f64,
            0.1..1.0_f64,
            0.1..1.0_f64,
            0.0..0.3_f64,
            2000.0..8000.0_f64,
            0.0..0.03_f64,
        )
            .prop_map(
                |(grip, ratio, angle, long, lat, rl, rt, sens, load, roll)| TyreConfig {
                    grip,
                    peak_slip_ratio: ratio,
                    peak_slip_angle: angle,
                    shape_long: long,
                    shape_lat: lat,
                    relaxation_long: rl,
                    relaxation_lat: rt,
                    load_sensitivity: sens,
                    reference_load: load,
                    rolling_resistance: roll,
                },
            )
    }

    /// Any contact patch, from a parked wheel to one at 200 km/h, light or heavily loaded.
    fn patch() -> impl Strategy<Value = Patch> {
        (
            -60.0..60.0_f64,
            -60.0..60.0_f64,
            50.0..25_000.0_f64,
            0.05..1.6_f64,
        )
            .prop_map(|(speed_long, speed_lat, load, friction)| Patch {
                speed_long,
                speed_lat,
                load,
                friction,
            })
    }

    /// A deflection anywhere in the range the tyre allows, given as shares of the largest.
    fn deflection(tyre: &TyreConfig, long: f64, lat: f64) -> Deflection {
        Deflection {
            long: long * MAX_SLIP * tyre.relaxation_long * tyre.peak_slip_ratio,
            lat: lat * MAX_SLIP * tyre.relaxation_lat * tyre.peak_tan(),
        }
    }

    proptest! {
        #[test]
        fn grip_is_odd_bounded_and_rises_up_to_the_peak(
            shape in 1.05..1.95_f64,
            slip in 0.0..50.0_f64,
            lower in 0.0..1.0_f64,
            higher in 0.0..1.0_f64,
        ) {
            prop_assert!(grip_curve(slip, shape).abs() <= 1.0 + 1e-12);
            prop_assert_eq!(grip_curve(-slip, shape), -grip_curve(slip, shape));
            let (a, b) = (lower.min(higher), lower.max(higher));
            prop_assert!(grip_curve(a, shape) <= grip_curve(b, shape) + 1e-12);
        }

        /// The one law a tyre cannot break: the push along and across together is at most the load
        /// times the friction, whatever it has been through.
        #[test]
        fn the_force_never_leaves_the_friction_circle(
            tyre in tyre(),
            patch in patch(),
            shares in (-1.0..1.0_f64, -1.0..1.0_f64),
            slip_speed in -60.0..60.0_f64,
            dt in (1.0 / 480.0)..(1.0 / 60.0),
        ) {
            let mut state = deflection(&tyre, shares.0, shares.1);
            let solver = tyre.solver(state, patch, dt);
            let grip = tyre.finish(&solver, &mut state, slip_speed, dt);
            let limit = tyre.friction(patch.friction, patch.load) * patch.load;
            prop_assert!(grip.long.is_finite() && grip.lat.is_finite());
            prop_assert!(grip.long.hypot(grip.lat) <= limit * (1.0 + 1e-9));
        }

        #[test]
        fn the_deflection_stays_within_what_the_tyre_can_hold(
            tyre in tyre(),
            patch in patch(),
            shares in (-1.0..1.0_f64, -1.0..1.0_f64),
            slip_speed in -60.0..60.0_f64,
            dt in (1.0 / 480.0)..(1.0 / 60.0),
        ) {
            let mut state = deflection(&tyre, shares.0, shares.1);
            let solver = tyre.solver(state, patch, dt);
            tyre.finish(&solver, &mut state, slip_speed, dt);
            prop_assert!(state.long.abs() <= MAX_SLIP * tyre.relaxation_long * tyre.peak_slip_ratio * (1.0 + 1e-12));
            prop_assert!(state.lat.abs() <= MAX_SLIP * tyre.relaxation_lat * tyre.peak_tan() * (1.0 + 1e-12));
        }

        /// A tyre that starts untouched and is dragged sideways pushes back, never along.
        #[test]
        fn a_sideways_drag_is_resisted(
            tyre in tyre(),
            patch in patch(),
            slip_speed in -60.0..60.0_f64,
            dt in (1.0 / 480.0)..(1.0 / 60.0),
        ) {
            let mut state = Deflection::default();
            let solver = tyre.solver(state, patch, dt);
            let grip = tyre.finish(&solver, &mut state, slip_speed, dt);
            prop_assert!(grip.lat * patch.speed_lat <= 1e-9, "{} against {}", grip.lat, patch.speed_lat);
        }

        #[test]
        fn a_tyre_that_does_not_move_does_not_push(
            tyre in tyre(),
            load in 50.0..25_000.0_f64,
            friction in 0.05..1.6_f64,
            dt in (1.0 / 480.0)..(1.0 / 60.0),
        ) {
            let patch = Patch { speed_long: 0.0, speed_lat: 0.0, load, friction };
            let mut state = Deflection::default();
            let solver = tyre.solver(state, patch, dt);
            let grip = tyre.finish(&solver, &mut state, 0.0, dt);
            prop_assert!(grip.long == 0.0 && grip.lat == 0.0);
        }
    }
}
