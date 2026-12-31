//! Water under things that are not vehicles: what it does to them, and the chains of buoys.

use std::collections::HashMap;
use std::f64::consts::PI;

use glam::DVec3;
use rapier3d_f64::prelude::*;
use triphibian_environment::{Environment, Fluid, SEA_LEVEL, Surface, SurfaceKind};

use crate::body::RigidMounts;
use crate::ground::RapierGround;
use crate::{
    Body, BuoyancyConfig, Controls, Floating, ForceModel, Obstacle, Solid, Step, Telemetry,
    WATER_DENSITY,
};

/// How hard a taut chain pulls: as a spring on which the water that the thing can push aside would swing at this
/// many radians a second. So half a metre or so is enough to pull any buoy under, however light it is.
const PULL: f64 = 6.0;

/// How water acts on one thing: with the model of the hulls of boats, on few cells.
pub(crate) struct Afloat {
    /// Whether it is light enough to float.
    pub carries: bool,
    /// Mass of the water it pushes aside when it is all under, in kg.
    aside: f64,
    half: DVec3,
    /// Where it was put, and how far its chain lets it go beyond its full depth, in metres; none for what drifts.
    chain: Option<(DVec3, f64)>,
    mounts: RigidMounts,
    floating: Floating,
    /// Nobody reads it, but the model writes it.
    telemetry: Telemetry,
}

impl Afloat {
    pub fn new(added: &Obstacle, mass: f64, moored: f64) -> Self {
        let half = added.shape.half_extents();
        let config = BuoyancyConfig {
            share: volume(added.shape) / (8.0 * half.element_product()),
            cells: [2, 2, 2],
            damping: 0.3,
            deadrise: 0.0,
            skin: 0.004,
            bow: None,
        };
        let aside = WATER_DENSITY * volume(added.shape);
        let mut mounts = RigidMounts::default();
        let mut floating = Floating::new(half, &config);
        floating.attach(&mut mounts);
        Self {
            carries: mass < aside,
            aside,
            half,
            chain: (moored > 0.0).then_some((added.position, moored)),
            mounts,
            floating,
            telemetry: Telemetry::default(),
        }
    }

    /// Pushes and pulls the body for one step.
    pub fn act(
        &mut self,
        world: &mut PhysicsWorld,
        body: RigidBodyHandle,
        environment: &dyn Environment,
        time: f64,
        dt: f64,
    ) {
        let own = &world.bodies[body];
        let Some(sheet) = Sheet::under(own.translation(), self.half, environment, time) else {
            return;
        };
        self.mounts.refresh(own);
        self.telemetry.clear();
        // The model asks the ground nothing, but has to be given one.
        let ground = RapierGround {
            world,
            environment,
            surfaces: &HashMap::new(),
            vehicles: &[],
            shells: &[],
            ignoring: None,
        };
        self.floating.apply(&mut Step {
            dt,
            time,
            controls: Controls::default(),
            environment: &sheet,
            ground: &ground,
            body: &mut self.mounts,
            telemetry: &mut self.telemetry,
            reactions: &mut Vec::new(),
        });
        self.pull(own, environment);
        // On waves it must not come to rest, or it would stay behind in the air when the water sinks.
        let restless = self.carries && environment.highest_water() > SEA_LEVEL;
        self.mounts.push(&mut world.bodies[body], dt, restless);
    }

    /// The chain, from the foot of the thing to an anchor on the ground right under where it was put. It pulls
    /// down as much as back: a hull that runs into a buoy can pass over it rather than push it along.
    fn pull(&mut self, body: &RigidBody, environment: &dyn Environment) {
        let Some((home, moored)) = self.chain else {
            return;
        };
        let anchor = home.with_y(environment.height(home.x, home.z));
        let foot = body.translation() + *body.rotation() * (DVec3::NEG_Y * self.half.y);
        let away = foot - anchor;
        let depth = (home.y - self.half.y - anchor.y).max(0.0);
        let far = away.length() - depth - moored;
        if far > 0.0 {
            let out = away.normalize();
            let speed = body.linvel().dot(out).max(0.0);
            let pull = self.aside * PULL * (PULL * far + 2.0 * speed);
            self.mounts.apply_force_at(foot, -out * pull);
        }
    }
}

/// Volume of a shape, in cubic metres.
fn volume(shape: Solid) -> f64 {
    let around = 8.0 * shape.half_extents().element_product();
    match shape {
        Solid::Box(_) => around,
        Solid::Cylinder { .. } => around * PI / 4.0,
        Solid::Cone { .. } => around * PI / 12.0,
        Solid::Ball(_) => around * PI / 6.0,
    }
}

/// The water round one thing: a sloping plane that moves as one. It is looked at once for each thing and
/// not for each of its cells, which takes a seventh of the time.
struct Sheet {
    at: DVec3,
    level: f64,
    /// How it rises along x and along z.
    slope: [f64; 2],
    flow: Fluid,
    highest: f64,
}

impl Sheet {
    /// That round a thing of this size, or nothing if it is above the water.
    fn under(at: DVec3, half: DVec3, environment: &dyn Environment, time: f64) -> Option<Self> {
        let reach = half.length();
        if at.y - reach > environment.highest_water() {
            return None;
        }
        let level = environment.water_level(at.x, at.z, time)?;
        let span = half.x.max(half.z).max(0.25);
        let slope = |x: f64, z: f64| {
            let there = environment.water_level(at.x + x, at.z + z, time);
            there.map_or(0.0, |there| (there - level) / span)
        };
        let slope = [slope(span, 0.0), slope(0.0, span)];
        let below = at.with_y(at.y.min(level - 1e-3));
        Some(Self {
            at,
            level,
            slope,
            flow: environment.fluid(below, time),
            highest: level + reach * (slope[0].abs() + slope[1].abs()),
        })
    }
}

impl Environment for Sheet {
    fn height(&self, _x: f64, _z: f64) -> f64 {
        f64::NEG_INFINITY
    }

    fn surface(&self, _x: f64, _z: f64) -> Surface {
        Surface {
            friction: 1.0,
            kind: SurfaceKind::Sand,
        }
    }

    fn water_level(&self, x: f64, z: f64, _time: f64) -> Option<f64> {
        let [along_x, along_z] = self.slope;
        Some(self.level + along_x * (x - self.at.x) + along_z * (z - self.at.z))
    }

    fn highest_water(&self) -> f64 {
        self.highest
    }

    fn fluid(&self, _point: DVec3, _time: f64) -> Fluid {
        self.flow
    }
}
