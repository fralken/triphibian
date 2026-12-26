# Architecture

The three interfaces, the simulation loop, hulls that can be dented,
the generated world with its wind and waves, the car, the airplane, the boat, the lab and the game
exist: see [physics.md](physics.md), [car.md](car.md), [airplane.md](airplane.md),
[boat.md](boat.md), [water.md](water.md), [bodywork.md](bodywork.md) and [world.md](world.md).
Vehicles and worlds are described in files: see [assets.md](assets.md). What could come next is in the [plan](plan.md).

## Crates

| Crate | Depends on Bevy | Role |
|---|---|---|
| `triphibian-sim` | no | simulation loop, vehicle force models, bridge to Rapier |
| `triphibian-environment` | no | seeded world: terrain, sea, waves and wind; the search for land and open water |
| `triphibian-miniphysics` | no | learning exercise, not used by the game |
| `triphibian-lab` | no | runs scenarios and writes CSV |
| `triphibian-game` | yes | input, camera, terrain drawing, instruments |

### Inside the simulator

```text
sim/src/
  simulation, body, ground, terrain    the loop, and what force models see of the world
  shell, impact, telemetry             bodywork, and what a step reports
  controls, error
  forces/      tyre, wheel, drivetrain, running_gear, gear, foil, propeller, outboard, floating, drag
  vehicles/    car, plane, boat        what the file of each says, and which forces it is made of
               hull, floats, vehicle   the hull, a pair of floats, the choice between the three
```

A vehicle is put together from forces that do not know it, so `vehicles` uses `forces` and never the
other way round. A new vehicle is a file in `vehicles`, with one in `forces` only if it needs a law that is
not there. A kind may also take a part of another, as a plane does with floats and a car with an outboard engine
([decision 0017](decisions/0017-parts-of-other-kinds.md)). All public names are at the root of the crate, whatever folder they come from.

**A piece of a file stands next to what it describes.** `OutboardConfig` is in `forces/outboard.rs`, beside the law
that reads it, since both a boat and a car may have one; only what describes a whole vehicle, its hull or its floats is in
`vehicles`. Each piece has a `check` of its own that refuses values which make no sense, so that a mistake is refused in
the same way in every vehicle. A vehicle checks only what concerns the whole, such as that a boat is light enough to
float.

### Inside the game

```text
game/src/
  main, physics, scene                 the program, the simulation in it, where things are drawn
  input, camera, hud, audio            the player
  files/       library, vehicle_look, world_look      finding and reading the files
  world/       terrain, water, sky, clouds, flat, and their shaders
  view/        the vehicle as drawn
  effects/     what follows from the telemetry: marks, smoke, trails, wake, spray, sparks
```

`world`, `view` and `effects` read the simulation and never write to it. The controls and the help go by the kind of vehicle.
The rest asks `VehicleConfig` what it has: `afloat()` (does it live on the water), `has_wheels()`, `outboard()`,
`hulls()`. A vehicle that mixes parts then needs no case of its own.

## Division of work

| Rapier | triphibian |
|---|---|
| integration, contacts, friction, joints | tyres, suspension, drivetrain |
| rigid and soft bodies, springs that take a permanent set | wings, rudders, keel, propellers, buoyancy |
| | what is core and what is shell, and their masses |
| collision shapes | world generation, wind, waves |

## Conventions

- SI units (m, kg, s), standard gravity 9.81 m/s².
- Y up, -Z forward, +X right.
- `f64` simulation with a fixed step, 240 Hz to start with.
- Rendering interpolates between steps and draws the world in `f32` around the camera.

## The three interfaces

Force models see the world only through these, so they work on any body and in any medium.

```rust
// triphibian-environment: what the world is made of. No Rapier, no Bevy.
pub trait Environment {
    fn height(&self, x: f64, z: f64) -> f64;
    fn surface(&self, x: f64, z: f64) -> Surface; // friction, kind
    fn water_level(&self, x: f64, z: f64, time: f64) -> Option<f64>;
    fn highest_water(&self) -> f64; // no water surface ever passes this
    fn fluid(&self, point: DVec3, time: f64) -> Fluid; // medium, density, flow (wind, current)
}

// triphibian-sim: what a vehicle can touch, and what it can push.
pub trait Ground {
    /// First solid thing along a ray, ignoring the vehicle that asks.
    fn cast(&self, origin: DVec3, direction: DVec3, max_distance: f64) -> Option<GroundHit>;
}

pub trait Body {
    fn attach(&mut self, local: DVec3) -> MountId;
    fn mount(&self, id: MountId) -> MountState; // position, velocity, orientation
    fn apply_force(&mut self, id: MountId, force: DVec3);
    // Points that move over the hull, such as the contact patch of a wheel.
    fn velocity_at(&self, point: DVec3) -> DVec3;
    fn apply_force_at(&mut self, point: DVec3, force: DVec3);
    // How the hull answers a push: 1/m plus the arm's share, along a unit direction.
    fn response(&self, point: DVec3, direction: DVec3) -> f64;
}
```

**Water.** `water_level(x, z, t)` is the height of the surface of the water over (x, z), or `None`
where there is none; there is water exactly where the ground is below that surface. A point is in
water if it is below the level over such a place. `fluid` returns water (`Medium::Water`, the
density of sea water, the motion of the waves) for a point in water and air, with the wind, for any
other. `highest_water` is the height no surface passes: anything above it asks nothing more, so a
vehicle in the air pays nothing for the sea. Models made for air (`Drag`, the air `Propeller`) do nothing in water; the drag of a hull in water is that of its faces (`Floating`), and a
propeller under water is the `Outboard`. A `Foil` works in either:
over the surface it takes the density of air and under it that of water, and where the surface cuts
the strip, the mean of the two weighted by the share of the span that is wet, so the force does not
jump by a factor of a thousand as a strip goes through.

**Stiff forces.** Water is about 800 times denser than air, and a lifting strip then pushes back
harder than a 240 Hz step can follow: the velocity at its mount would swing past zero by more each
step, until it blew up (a wing tip in water reached the angular speed limit of Rapier within a
fraction of a second). `Body::response` gives the inverse effective mass at the mount, and a
strip limits its force to a fifth of what would stop the motion at its mount in one step. That
share is small so that all nine strips of the plane can reach it at once without overshooting
together. In air no strip comes near the limit, and the limit changes nothing there; the reference
results are unchanged. A model with a force of the same kind and more mounts should use the same
rule or a smaller share. The faces of a hull are many and are limited together instead, by the
sum of their stiffness ([decision 0013](decisions/0013-forces-on-hull-faces.md)).

`GroundHit` holds the distance, point, normal, surface, velocity of the surface and, if the thing
hit is a vehicle, its identifier, so that the opposite force can be applied to it. `Ground` is answered by
Rapier ray casts, so wheels can drive on terrain, ramps, bridges and other vehicles alike. One ray
per wheel to start with; several rays if sharp steps feel wrong.

Crates depend on each other in one direction: `environment` <- `sim` <- `lab`, `game`.

Each step, the simulation resets the user forces, runs the vehicle modules, then steps Rapier.

A new medium or vehicle adds modules and data. It does not change existing force models.
How hulls float is in [water.md](water.md).

`Simulation` owns any number of vehicles. Each receives a `Controls` value per step, so a seed plus
the recorded controls is a replay.

## Telemetry and effects

The simulation draws nothing. Each step it publishes plain data, and the game turns it into
pictures and sound:

| Telemetry | Content | Used for |
|---|---|---|
| wheel | contact point and normal, surface, load, slip, spin | skid marks, tyre smoke, dust, squeal |
| foil | tip positions, force, lift, angle of attack, stall | wing-tip trails, mist over the wing, shaking of the view, stall warning |
| engine, propeller | speed, thrust; a car with a propeller has two, that of the wheels first | engine sound, propeller disc |
| impacts | for each thing touched: point, normal, sum and strongest value of the push, sliding speed, surface, since last taken | sparks, dust, crunch, scrape |
| dents | how far each node of the bodywork has moved, and a counter of the changes | bending the parts drawn on the hull |
| hull in water | wet part of each cell, how much of it, force, push of the faces | wake, rush of water |
| splashes | for each cell: sum and strongest value of the push, since last taken | spray, thump |

Telemetry is cleared at every step and the game reads the latest, so a short event could be missed.
Splashes and impacts are therefore gathered by the simulation over all steps until the game takes them,
once a frame. Effects
never feed back: a test checks that reading telemetry leaves the trajectory bit-identical.

See [decision 0005](decisions/0005-telemetry-and-effects.md).

## Terrain

The world is a function of a seed and a position ([world.md](world.md)). Colliders are triangle
meshes built from `Environment::height` ([decision 0003](decisions/0003-terrain-colliders.md)) and
loaded around every vehicle, not around the camera. Physics always uses the finest grid, whatever
is drawn.

Several world styles share one interface: generated worlds without edges (`EndlessWorld`) and flat
courses with obstacles (`FlatWorld`). A `WorldFile` says which of the two a file describes.

## Descriptions

Vehicles and worlds are data. Each has a file that the libraries read and, beside it, one that only
the game reads:

```text
assets/vehicles/van.toml       -> VehicleConfig (sim)          -> force models
assets/vehicles/van.look.toml  -> VehicleLook (game)           -> parts, camera, sound
assets/worlds/desert.toml      -> WorldConfig (environment)    -> EndlessWorld
assets/worlds/slalom.toml      -> FlatConfig (environment)     -> FlatWorld, obstacles
assets/worlds/desert.look.toml -> WorldLook (game)             -> colours, hour
```

`files/library.rs` in the game finds them by name or path. `view/parts.rs` turns a look into meshes, and takes
from the vehicle's configuration what the physics already knows. How to write them is in
[assets.md](assets.md), why they are so in [decision 0015](decisions/0015-vehicles-and-worlds-from-files.md).
