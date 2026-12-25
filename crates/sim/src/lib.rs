//! Physics of land, air and water vehicles, built on Rapier.
//!
//! A [`Simulation`] owns an [`Environment`] and any number of vehicles. Each vehicle is a hull
//! plus [`ForceModel`]s, which reach the world only through the [`Environment`], [`Ground`] and
//! [`Body`] traits. See `docs/physics.md`.
#![warn(missing_docs)]

mod boat;
mod body;
mod car;
mod config;
mod controls;
mod drag;
mod drivetrain;
mod floating;
mod foil;
mod gear;
mod ground;
mod impact;
mod model;
mod outboard;
mod plane;
mod propeller;
mod shell;
mod simulation;
mod telemetry;
mod terrain;
mod tyre;
mod vehicle;
mod wheel;

pub use boat::BoatConfig;
pub use body::{Body, MountId, MountState};
pub use car::Car;
pub use config::{
    AxleConfig, BodyConfig, BrakeConfig, CarConfig, ConfigError, SteeringConfig, TractionConfig,
};
pub use controls::Controls;
pub use drag::Drag;
pub use drivetrain::{Drivetrain, EngineConfig, EngineOutput, GearboxConfig};
pub use floating::{BowConfig, BuoyancyConfig, Floating};
pub use foil::{Foil, FoilControl, FoilSpec, Section};
pub use gear::{Gear, GroundSteeringConfig, LegConfig};
pub use ground::{Ground, GroundHit};
pub use model::{ForceModel, Step};
pub use outboard::{Outboard, OutboardConfig};
pub use plane::{PlaneBodyConfig, PlaneConfig, SurfaceConfig, TravelConfig};
pub use propeller::{Propeller, PropellerConfig};
pub use shell::ShellConfig;
pub use simulation::{HullPart, Obstacle, Simulation, VehicleId, VehicleSpec, VehicleState};
pub use telemetry::{
    Contact, Dents, EngineTelemetry, FoilTelemetry, Impact, Splash, Telemetry, WaterTelemetry,
    WheelTelemetry,
};
pub use tyre::{TyreConfig, grip_curve};
pub use vehicle::VehicleConfig;
pub use wheel::{SuspensionConfig, WheelConfig};

pub use glam::{DQuat, DVec3};
pub use triphibian_environment::{AIR_DENSITY, WATER_DENSITY};
pub use triphibian_environment::{
    Airstrip, COARSE_CELLS, Coarse, EndlessWorld, Environment, FlatConfig, FlatWorld, Fluid,
    GENERATOR_VERSION, LEVELS, Medium, ObstacleConfig, ObstacleShape, PATCHED, PlaneWorld,
    SEA_LEVEL, SeaWorld, Start, Surface, SurfaceKind, Tile, TileKey, WAVE_COUNT, WaveComponent,
    Waves, WorldConfig, WorldError, WorldFile, dry_land, grid_triangles, morph, morph_band,
    open_water, select_tiles,
};

/// Duration of one physics step, in seconds.
pub const STEP: f64 = 1.0 / 240.0;

/// Standard gravity, in m/s².
pub const GRAVITY: f64 = 9.81;
