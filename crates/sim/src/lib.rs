//! Physics of land, air and water vehicles, built on Rapier.
//!
//! A [`Simulation`] owns an [`Environment`] and any number of vehicles. Each vehicle is a hull
//! plus [`ForceModel`]s, which reach the world only through the [`Environment`], [`Ground`] and
//! [`Body`] traits. See `docs/physics.md`.
#![warn(missing_docs)]

mod afloat;
mod attachment;
mod body;
mod controls;
mod error;
mod forces;
mod ground;
mod impact;
mod obstacle;
mod shell;
mod simulation;
mod telemetry;
mod terrain;
mod thing;
mod vehicles;

pub use attachment::AttachmentSpec;
pub use body::{Body, MountId, MountState};
pub use controls::Controls;
pub use error::ConfigError;
pub use forces::{
    AirBrake, AirBrakeConfig, AxleConfig, BowConfig, BrakeConfig, BuoyancyConfig, Drag, Drivetrain,
    EngineConfig, EngineOutput, FloatPiece, Floating, Foil, FoilControl, FoilSpec, ForceModel,
    Gear, GearboxConfig, GroundSteeringConfig, Held, Hold, HoldConfig, Jet, JetConfig, LegConfig,
    Outboard, OutboardConfig, Propeller, PropellerConfig, Rotor, RotorConfig, RunningGear, Section,
    Stabiliser, StabiliserConfig, SteeringConfig, Step, SurfaceConfig, SuspensionConfig,
    TailRotorConfig, TractionConfig, TyreConfig, WheelConfig, grip_curve,
};
pub use ground::{Ground, GroundHit};
pub use obstacle::{Obstacle, Solid};
pub use shell::ShellConfig;
pub use simulation::{
    Fixing, HullPart, PartShape, Simulation, Touch, VehicleId, VehicleSpec, VehicleState,
};
pub use telemetry::{
    Contact, Dents, EngineTelemetry, FoilTelemetry, Impact, RotorTelemetry, Splash, Telemetry,
    WaterTelemetry, WheelTelemetry,
};
pub use thing::ThingId;
pub use vehicles::{
    AttachmentsConfig, BoatConfig, BodyConfig, BoomConfig, CarConfig, FloatsConfig,
    HelicopterConfig, HullShape, Outline, PlaneBodyConfig, PlaneConfig, SkidsConfig, TravelConfig,
    VehicleConfig,
};

pub use glam::{DQuat, DVec3};
pub use triphibian_environment::{AIR_DENSITY, WATER_DENSITY};
pub use triphibian_environment::{
    Airstrip, Along, COARSE_CELLS, Coarse, EndlessWorld, Environment, FlatConfig, FlatWorld, Fluid,
    GENERATOR_VERSION, LEVELS, Medium, ObstacleConfig, ObstacleShape, PATCHED, Patch, PlaneWorld,
    Road, RoadConfig, SEA_LEVEL, SeaWorld, Start, Surface, SurfaceKind, Tile, TileKey, WAVE_COUNT,
    WaveComponent, Waves, WorldConfig, WorldError, WorldFile, dry_land, grid_triangles, morph,
    morph_band, open_water, select_tiles,
};

/// Duration of one physics step, in seconds.
pub const STEP: f64 = 1.0 / 240.0;

/// Standard gravity, in m/s².
pub const GRAVITY: f64 = 9.81;
