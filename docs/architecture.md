# Architecture

This describes the intended design. So far the three interfaces, the simulation loop, rigid hulls,
the generated world with its wind, the car, the airplane, the lab and the game exist: see
[physics.md](physics.md), [car.md](car.md), [airplane.md](airplane.md) and [world.md](world.md).
Water and boat come next, soft bodies after them.

## Crates

| Crate | Depends on Bevy | Role |
|---|---|---|
| `triphibian-sim` | no | simulation loop, vehicle force models, bridge to Rapier |
| `triphibian-environment` | no | seeded world: terrain, sea level and wind; later waves |
| `triphibian-miniphysics` | no | learning exercise, not used by the game |
| `triphibian-lab` | no | runs scenarios and writes CSV |
| `triphibian-game` | yes | input, camera, terrain drawing, instruments |

## Division of work

| Rapier | triphibian |
|---|---|
| integration, contacts, friction, joints | tyres, suspension, drivetrain |
| rigid and soft bodies, plasticity, tearing | wings, rudders, keel, propellers, buoyancy |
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
    fn fluid(&self, point: DVec3, time: f64) -> Fluid; // density, flow (wind, current)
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
}
```

`GroundHit` holds the distance, point, normal, surface, velocity of the surface and, if the thing
hit is a vehicle, its identifier, so that the opposite force can be applied to it. `Ground` is answered by
Rapier ray casts, so wheels can drive on terrain, ramps, bridges and other vehicles alike. One ray
per wheel to start with; several rays if sharp steps feel wrong.

Crates depend on each other in one direction: `environment` <- `sim` <- `lab`, `game`.

Each step, the simulation resets the user forces, runs the vehicle modules, then steps Rapier.

A new medium or vehicle adds modules and data. It does not change existing force models.

`Simulation` owns any number of vehicles. Each receives a `Controls` value per step, so a seed plus
the recorded controls is a replay.

## Telemetry and effects

The simulation draws nothing. Each step it publishes plain data, and the game turns it into
pictures and sound:

| Telemetry | Content | Used for |
|---|---|---|
| wheel | contact point and normal, surface, load, slip, spin | skid marks, tyre smoke, dust, squeal |
| foil | tip positions, force, lift, angle of attack, stall | wing-tip trails, mist over the wing, buffeting, stall warning |
| engine, propeller | speed, thrust | engine sound, propeller disc |
| impacts (later) | point, normal, impulse, surfaces | sparks, debris, sound |
| hull in water (later) | wetted points, speed, slamming force | wake, spray, foam |

Impacts will be events collected over all the steps of a frame, so that none is lost. That is not
built: telemetry is cleared at every step and the game reads the latest, so a short event could be
missed; it comes with the first effect that needs it (slamming on water, sparks). Effects
never feed back: a test checks that reading telemetry leaves the trajectory bit-identical.

See [decision 0005](decisions/0005-telemetry-and-effects.md).

## Terrain

The world is a function of a seed and a position ([world.md](world.md)). Colliders are triangle
meshes built from `Environment::height` ([decision 0003](decisions/0003-terrain-colliders.md)) and
loaded around every vehicle, not around the camera. Physics always uses the finest grid, whatever
is drawn.

Several world styles share one interface: the endless world and the proving ground now, finite
courses later.
