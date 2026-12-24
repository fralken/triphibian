//! Laws that must hold for any input, tried on random ones with `proptest`.
//!
//! The example tests elsewhere pin one case each; these say what must be true everywhere. When one
//! fails, proptest shrinks the input to a small one and writes it to `proptest-regressions/`, where
//! it is tried again on every run: keep that file with the fix. See `docs/testing.md`.

use std::f64::consts::PI;

use glam::DMat3;
use proptest::prelude::*;
use triphibian_sim::{
    DQuat, DVec3, Environment, Fluid, Foil, FoilSpec, PlaneWorld, STEP, Section, Simulation,
    Surface, SurfaceKind, VehicleSpec,
};

fn asphalt() -> Surface {
    Surface {
        friction: 1.0,
        kind: SurfaceKind::Asphalt,
    }
}

// --- The curves of a lifting strip ------------------------------------------------------------

/// Sections over the range a vehicle file may ask for.
fn section() -> impl Strategy<Value = Section> {
    (
        -4.0..0.0_f64,
        10.0..20.0_f64,
        0.005..0.08_f64,
        3.0..12.0_f64,
    )
        .prop_map(|(zero, stall, drag, aspect)| Section {
            zero_lift: zero.to_radians(),
            stall: stall.to_radians(),
            drag,
            aspect,
        })
}

proptest! {
    #[test]
    fn lift_and_drag_are_finite_drag_never_pushes_and_lift_stays_inside_the_curve(
        section in section(),
        alpha in -PI..PI,
        flap in -0.6..0.6_f64,
    ) {
        let (lift, drag) = section.coefficients(alpha, flap);
        prop_assert!(lift.is_finite() && drag.is_finite());
        prop_assert!(drag >= section.drag - 1e-12, "drag {drag} under the base {}", section.drag);
        // Lift is a mix of the clamped attached curve and a flat plate, which gives at most 1.
        let attached = 1.2 * section.lift_slope() * (section.stall - section.zero_lift);
        prop_assert!(lift.abs() <= attached.max(1.0) + 1e-9, "lift {lift}");
    }

    #[test]
    fn a_symmetric_strip_gives_opposite_lift_and_equal_drag_for_opposite_angles(
        section in section(),
        alpha in -PI..PI,
        flap in -0.6..0.6_f64,
    ) {
        let section = Section { zero_lift: 0.0, ..section };
        let (lift, drag) = section.coefficients(alpha, flap);
        let (mirror_lift, mirror_drag) = section.coefficients(-alpha, -flap);
        prop_assert!((lift + mirror_lift).abs() <= 1e-12, "{lift} and {mirror_lift}");
        prop_assert!((drag - mirror_drag).abs() <= 1e-12, "{drag} and {mirror_drag}");
    }

    /// Where the flow is attached, more angle is more lift, with no jump and no dip.
    #[test]
    fn lift_rises_with_the_angle_while_the_flow_is_attached(
        section in section(),
        a in 0.0..1.0_f64,
        b in 0.0..1.0_f64,
    ) {
        // The blend towards a flat plate starts 2 degrees before the stall.
        let reach = section.stall - section.zero_lift - 2.0_f64.to_radians();
        let at = |share: f64| section.zero_lift + reach * (2.0 * share - 1.0);
        let (low, high) = (at(a.min(b)), at(a.max(b)));
        let lift = |alpha: f64| section.coefficients(alpha, 0.0).0;
        prop_assert!(lift(low) <= lift(high) + 1e-12);
    }
}

// --- A strip in a flow ------------------------------------------------------------------------

/// A fluid of any density with a steady flow, and nothing else: the ground is far below.
struct Medium {
    density: f64,
    flow: DVec3,
}

impl Environment for Medium {
    fn height(&self, _x: f64, _z: f64) -> f64 {
        -10_000.0
    }

    fn surface(&self, _x: f64, _z: f64) -> Surface {
        asphalt()
    }

    fn water_level(&self, _x: f64, _z: f64, _time: f64) -> Option<f64> {
        None
    }

    fn highest_water(&self) -> f64 {
        f64::NEG_INFINITY
    }

    fn fluid(&self, _point: DVec3, _time: f64) -> Fluid {
        // Dense or not, it is a fluid to be crossed in the air: there is no water level here.
        Fluid {
            medium: triphibian_sim::Medium::Air,
            density: self.density,
            flow: self.flow,
        }
    }
}

/// The force of one strip on a hull of `mass` kg, as the first step of a hull moving at
/// `velocity` sees it.
fn push_on(
    mass: f64,
    section: Section,
    incidence: f64,
    density: f64,
    flow: DVec3,
    velocity: DVec3,
) -> DVec3 {
    let mut sim = Simulation::new(Medium { density, flow });
    let strip = FoilSpec {
        position: DVec3::ZERO,
        normal: DVec3::Y,
        span: 1.2,
        chord: 0.4,
        incidence,
        section,
        control: None,
    };
    let mut spec = VehicleSpec::cuboid(DVec3::splat(0.5), mass);
    spec.velocity = velocity;
    spec.models = vec![Box::new(Foil::new(strip))];
    let body = sim.spawn(spec);
    sim.step();
    sim.telemetry(body).foils[0].force
}

/// The same on a hull so heavy that the strip is never held back: the aerodynamic law itself.
fn push(section: Section, incidence: f64, density: f64, flow: DVec3, velocity: DVec3) -> DVec3 {
    push_on(1.0e7, section, incidence, density, flow, velocity)
}

/// Whether two forces are the same to a part in a million of their size.
fn same(a: DVec3, b: DVec3) -> bool {
    (a - b).length() <= 1e-6 * a.length().max(b.length()) + 1e-9
}

/// A velocity of `speed` along -z, tilted up or down by `tilt` radians, so that the strip meets the
/// flow at any angle from flat to stalled.
fn heading(speed: f64, tilt: f64) -> DVec3 {
    DVec3::new(0.0, tilt.sin(), -tilt.cos()) * speed
}

proptest! {
    #[test]
    fn a_strip_pushes_with_the_density_and_the_square_of_the_speed(
        section in section(),
        incidence in -0.1..0.1_f64,
        density in 1.0..1500.0_f64,
        speed in 3.0..100.0_f64,
        tilt in -0.5..0.5_f64,
    ) {
        let base = push(section, incidence, density, DVec3::ZERO, heading(speed, tilt));
        let denser = push(section, incidence, 2.0 * density, DVec3::ZERO, heading(speed, tilt));
        let faster = push(section, incidence, density, DVec3::ZERO, heading(2.0 * speed, tilt));
        prop_assert!(same(denser, base * 2.0), "{denser} against {}", base * 2.0);
        prop_assert!(same(faster, base * 4.0), "{faster} against {}", base * 4.0);
    }

    /// On a light hull in dense water the strip is held back: in one step its force changes the
    /// velocity of the hull by much less than the speed of the flow, so that it cannot push the
    /// hull past standstill, whatever the density.
    #[test]
    fn a_strip_in_a_dense_fluid_cannot_overshoot_in_one_step(
        section in section(),
        incidence in -0.1..0.1_f64,
        density in 1.0..5000.0_f64,
        mass in 20.0..2000.0_f64,
        speed in 3.0..100.0_f64,
        tilt in -0.5..0.5_f64,
    ) {
        let force = push_on(mass, section, incidence, density, DVec3::ZERO, heading(speed, tilt));
        let change = force.length() * STEP / mass;
        prop_assert!(change <= 0.5 * speed, "{change} m/s of {speed} m/s in one step");
    }

    #[test]
    fn a_wind_is_the_same_as_moving_through_still_air(
        section in section(),
        incidence in -0.1..0.1_f64,
        speed in 5.0..80.0_f64,
        tilt in -0.4..0.4_f64,
        wind in (-15.0..15.0_f64, -5.0..5.0_f64, -15.0..15.0_f64),
    ) {
        let (velocity, flow) = (heading(speed, tilt), DVec3::new(wind.0, wind.1, wind.2));
        let blowing = push(section, incidence, 1.225, flow, velocity);
        let still = push(section, incidence, 1.225, DVec3::ZERO, velocity - flow);
        prop_assert!(same(blowing, still), "{blowing} against {still}");
    }
}

// --- A hull with nothing pushing it ------------------------------------------------------------

/// Linear momentum, angular momentum and kinetic energy of a box, from its state.
fn conserved(
    half: DVec3,
    mass: f64,
    rotation: DQuat,
    velocity: DVec3,
    spin: DVec3,
) -> (DVec3, DVec3, f64) {
    let body = DVec3::new(
        half.y * half.y + half.z * half.z,
        half.x * half.x + half.z * half.z,
        half.x * half.x + half.y * half.y,
    ) * (mass / 3.0);
    let turn = DMat3::from_quat(rotation);
    let inertia = turn * DMat3::from_diagonal(body) * turn.transpose();
    let angular = inertia * spin;
    (
        velocity * mass,
        angular,
        0.5 * mass * velocity.length_squared() + 0.5 * spin.dot(angular),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// In empty space a box keeps its momentum, and its spin keeps its angular momentum and its
    /// energy while the box tumbles. The momentum came out exact in every box tried, and its bound
    /// is a part in a billion. Rapier does not keep the other two exactly while a box tumbles: over
    /// 4000 random boxes for two seconds the drift reached 0.9 % of the angular momentum and 0.4 %
    /// of the energy, so the bound is 2 % for both. It catches an integrator that gains or loses
    /// spin, not the last digits.
    #[test]
    fn a_free_box_keeps_its_momentum_and_nearly_its_spin_and_energy(
        half in (0.2..2.0_f64, 0.2..2.0_f64, 0.2..2.0_f64),
        mass in 50.0..5000.0_f64,
        velocity in (-40.0..40.0_f64, -40.0..40.0_f64, -40.0..40.0_f64),
        spin in (-6.0..6.0_f64, -6.0..6.0_f64, -6.0..6.0_f64),
    ) {
        let half = DVec3::new(half.0, half.1, half.2);
        let (velocity, spin) = (
            DVec3::new(velocity.0, velocity.1, velocity.2),
            DVec3::new(spin.0, spin.1, spin.2),
        );
        let mut sim = Simulation::new(PlaneWorld::flat(asphalt()));
        sim.set_gravity(DVec3::ZERO);
        let mut spec = VehicleSpec::cuboid(half, mass);
        spec.position = DVec3::new(0.0, 5000.0, 0.0);
        spec.velocity = velocity;
        spec.angular_velocity = spin;
        let id = sim.spawn(spec);
        let (p0, l0, e0) = conserved(half, mass, DQuat::IDENTITY, velocity, spin);
        for _ in 0..(2.0 / STEP) as usize {
            sim.step();
        }
        let now = sim.state(id);
        let (p1, l1, e1) = conserved(half, mass, now.rotation, now.velocity, now.angular_velocity);
        prop_assert!((p1 - p0).length() <= 1e-9 * p0.length().max(1.0), "momentum {p0} then {p1}");
        prop_assert!((l1 - l0).length() <= 0.02 * l0.length().max(1e-6), "angular momentum {l0} then {l1}");
        prop_assert!((e1 - e0).abs() <= 0.02 * e0.max(1e-6), "energy {e0} then {e1}");
    }
}
