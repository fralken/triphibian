# Architecture

The three interfaces, the simulation loop, hulls that can be dented,
the generated world with its wind and waves, the car, the airplane, the helicopter, the boat, the lab and the game
exist: see [physics.md](physics.md), [car.md](car.md), [airplane.md](airplane.md),
[helicopter.md](helicopter.md), [boat.md](boat.md), [water.md](water.md), [bodywork.md](bodywork.md) and [world.md](world.md).
Vehicles and worlds are described in files: see [assets.md](assets.md), and [editor.md](editor.md) for the program that writes them. What could come next is in the [plan](plan.md).

## Crates

| Crate | Depends on Bevy | Role |
|---|---|---|
| `triphibian-sim` | no | simulation loop, vehicle force models, bridge to Rapier |
| `triphibian-environment` | no | seeded world: terrain, sea, waves and wind; the search for land and open water |
| `triphibian-miniphysics` | no | learning exercise, not used by the game |
| `triphibian-lab` | no | runs scenarios and writes CSV |
| `triphibian-game` | yes | input, camera, terrain drawing, menu, instruments, parameters panel; the editor |

An arrow points from a crate to what it uses. Nothing points back: the simulator does not know that there is a game.

```mermaid
flowchart TB
    game["<b>game</b><br/>what the player sees, hears and does"]
    lab["<b>lab</b><br/>scenarios without graphics, to CSV"]
    map["<b>map</b><br/>example: a world from above"]
    sim["<b>sim</b><br/>vehicles, forces, the step"]
    mini["<b>miniphysics</b><br/>the simulator in small, for learning"]
    environment["<b>environment</b><br/>terrain, sea, wind"]
    bevy(["Bevy"])
    egui(["egui"])
    rapier(["Rapier"])

    game --> sim
    game --> bevy
    game -- "parameters panel, editor" --> egui
    lab --> sim
    lab --> mini
    map --> environment
    sim --> environment
    sim --> rapier
    mini -. "only its tests, to compare" .-> rapier
    mini -. "only its tests, to compare" .-> sim
```

### Inside the simulator

```text
sim/src/
  simulation, body, ground, terrain    the loop, and what force models see of the world
  shell, attachment                    bodywork that dents, parts that bend
  obstacle, thing, afloat              what stands in the world, what of it moves, and what floats
  impact, telemetry                    what a step reports
  controls, error
  forces/      tyre, wheel, drivetrain, running_gear, gear, foil, propeller, jet, outboard, floating, drag, air_brake,
               stabiliser, rotor, hold
  vehicles/    car, plane, boat, helicopter   what the file of each says, and which forces it is made of
               hull, floats, attachments, vehicle   the hull, a pair of floats, what holds the parts, the choice between the four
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

### One step of the simulator

The game and the lab both do the same three things: build a `Simulation` from an `Environment`, `spawn` a vehicle, then give
it `Controls` and call `step()`, 240 times for each second. This is what a step does:

```mermaid
sequenceDiagram
    participant S as Simulation
    participant E as Environment
    participant M as ForceModel<br/>(tyre, foil, hull...)
    participant W as Ground and Body
    participant R as Rapier

    S->>E: height() near each vehicle
    S->>R: terrain colliders that are missing, near vehicles and under things
    loop each force model of each vehicle
        S->>M: apply(Step)
        M->>E: fluid(), water_level()
        M->>W: Ground::cast(), Body::mount()
        W->>R: ray casts
        M->>W: Body::apply_force()
        M-->>S: telemetry
    end
    S->>R: the sum of the forces on each hull
    S->>R: step: motion, contacts, dents
    S->>R: what was hit, and how hard
    Note over S: splashes and impacts are kept until taken
```

A force model never calls another one. What they do to each other goes through the motion of the hull, one step later.

There is one exception, for driver aids: the `controls` in `Step` are handed on from each model to the next, so one that comes first can change
what the others see. The stabiliser of the jet and the aid of the helicopter do ([decision 0018](decisions/0018-a-jet-is-a-plane-with-an-aid.md)). `Simulation::controls` stays what
was asked for, and `Simulation::moved` is what came out, by which control surfaces are drawn.

### Inside the game

```text
game/src/
  lib                                  the crate is a library with two programs: main (the game) and bin/editor
  game, session                        the game, and the vehicle and world that it runs now
  editor/                              the editor: its window, a world from above (map, course), a vehicle (stage), what is open (desk), and the pair of files, changed piece by piece: see editor.md
  physics/, scene                      the simulation, and where things are drawn
  input, camera, audio                 the player
  menu/, hud/, panel/, style           what is on the screen besides the world: see interface.md
  fields/                              the numbers of a file as fields, for the panel and the editor
  files/       library, vehicle_look, world_look      finding and reading the files
  world/       terrain, water, sky, clouds, flat, road, and their shaders
  view/        the vehicle as drawn
  effects/     what follows from the telemetry: marks, smoke, trails, wake, spray, sparks
```

**How the pieces talk.** In Bevy the modules hardly call each other: each adds *systems*, functions that Bevy runs at every
frame, and they share data through *resources*. In the diagram rectangles are modules, rounded boxes are resources, and
**an arrow says where data goes**.

```mermaid
flowchart TB
    toml[/"assets/*.toml"/] --> files["files/<br/>library"]
    options["main<br/>command line"] -- "Choice" --> session["session"]
    menu["menu/"] -- "Choice" --> session
    files --> session
    session --> looks(["VehicleLook, WorldLook"])
    session --> scene(["Scene<br/>the world"])
    session --> physics(["<b>Physics</b><br/>Simulation, vehicle"])
    panel["panel/<br/>parameters"] -- "another vehicle in its place" --> physics
    scene -- "the same world" --> physics
    player[/"keys, mouse, gamepad"/] --> input["input"]
    input -- "Controls, R, T" --> physics
    physics -- "position" --> origin(["Origin<br/>what is drawn at zero"])

    subgraph readers ["Readers: none of them changes the simulation"]
        direction LR
        view["view/<br/>the vehicle"]
        effects["effects/<br/>smoke, wake, sparks"]
        world["world/<br/>ground, sea, sky"]
        camera["camera"]
        hud["hud"]
        audio["audio"]
        camera -- "where it looks from" --> world
        view ~~~ hud
        effects ~~~ audio
    end

    physics --> readers
    scene --> readers
    looks --> readers
    origin --> readers
```

`Physics` (`physics/mod.rs`) is the only door to the simulator: it holds the `Simulation`, steps it, and answers questions such as
`flight()` or `by_outboard()`. While driving only `input` writes to it; the panel may put another vehicle in the place of the one that moves
(`Physics::revise`), and a new session replaces it whole.

`session` holds one vehicle in one world. The menu begins another without starting the program again: what was drawn is taken down, and the
schedules `NewSession` and `NewVehicle` build it again. That is why no system runs in `Startup`: the rules are in
[interface.md](interface.md#sessions). What each reader takes:

| Reader | From `Physics` | Also from |
|---|---|---|
| `view` | pose, wheels, engines, controls, dents, bends | `VehicleLook` |
| `effects` | wheels, foils, wet cells, splashes, impacts | both looks |
| `camera` | pose, stall, jolt, height of the ground and the sea | `VehicleLook`, `Scene`, the mouse and the right stick |
| `hud` | speed, engine, flight, place, forces for the arrows | `Scene`: seed, wind, waves; the time of day |
| `audio` | engine, wheels, speed in water, splashes, impacts, work that bends parts, stall warning | `VehicleLook` |
| `world` | time of the waves, pose of the hull that keeps the sea out | `Scene`, both looks, the camera |

**One frame.** The simulator runs at its own rate, so a frame holds as many steps as fit in it: four at 60 frames a
second, sometimes none. Everything drawn is therefore placed between the last two steps.

```mermaid
flowchart TB
    subgraph before ["1. First, PreUpdate"]
        direction LR
        begin["session<br/>another one, if asked for"]
        keys["panel, menu<br/>keep the keys meant for them"]
        controls["input<br/>reads keys and gamepad"]
        zero["scene<br/>moves the origin near the vehicle"]
        begin --> keys --> controls ~~~ zero
    end
    subgraph fixed ["2. FixedUpdate, 0 or more times"]
        step["physics<br/>Simulation::step()"]
    end
    subgraph update ["3. Update"]
        direction LR
        gather["physics<br/>gather_events:<br/>splashes, impacts, jolt"]
        cam["camera<br/>follow, shake"]
        ground["world<br/>terrain, sea, sky, clouds"]
        events["audio, spray, sparks"]
        free["view, hud, menu, the other effects:<br/>in any order"]
        gather --> cam --> ground
        gather --> events
    end
    subgraph after ["4. PostUpdate"]
        emit["effects<br/>new particles"]
        tool["panel<br/>drawn by egui"]
        emit ~~~ tool
    end
    before --> fixed --> update --> after
```

The controls and the help go by the kind of vehicle.
The rest asks `VehicleConfig` what it has: `afloat()` (does it live on the water), `has_wheels()`, `outboard()`,
`hulls()`; and `Physics::flies()` says whether it is at home in the air. A vehicle that mixes parts then needs no case of its own.

### Inside the lab

The lab has no Bevy and no systems: here an arrow is a plain call.

```mermaid
flowchart LR
    main["main<br/>options"] --> run["scenario::run"]
    test["tests/reference<br/>every scenario"] --> run
    run --> driving["driving"]
    run --> flying["flying"]
    run --> boating["boating"]
    run --> hovering["hovering"]
    run --> boxes["run_rapier<br/>boxes: fall, slope, float"]
    run -- "--engine mini" --> small["run_mini<br/>boxes: fall, slope, tumble, calm water"]
    driving --> sim(["sim: Simulation"])
    flying --> sim
    boating --> sim
    hovering --> sim
    boxes --> sim
    small --> mini(["miniphysics"])
    main --> csv["csv::write"]
    test --> csv
    test -. "compares" .-> kept[/"reference/*.csv"/]
```

`driving`, `flying`, `boating` and `hovering` each set the scene, drive by a script, so many seconds of throttle and then the brake, and
return one `Sample` for each step. The test keeps one in 60 and fails if any has moved
([testing.md](testing.md)).

## Division of work

| Rapier | triphibian |
|---|---|
| integration, contacts, friction, joints | tyres, suspension, drivetrain |
| rigid and soft bodies, springs that take a permanent set | wings, rudders, keel, propellers, buoyancy |
| | what is core and what is shell, and their masses |
| | which contacts bend a part, and how far |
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
vehicle in the air pays nothing for the sea. Models made for air (`Drag`, `AirBrake`, the air `Propeller`, `Jet`, `Rotor`) do nothing in water; the drag of a hull in water is that of its faces (`Floating`), and a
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
| rotor | speed, lean of the disc, thrust | rotor as drawn, beat of the blades, instruments |
| impacts | for each thing touched: point, normal, sum and strongest value of the push, sliding speed, surface, since last taken | sparks, dust, crunch, scrape |
| dents | how far each node of the bodywork has moved, and a counter of the changes | bending the parts drawn on the hull |
| bends | how far each attachment is turned | wings, tail and what hangs on them, as drawn; crunch |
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
courses with [roads](world.md#roads-in-flat-worlds) and obstacles, fixed or [not](physics.md#things-that-move), dry or [under water](water.md#flat-worlds-of-water) (`FlatWorld`). A `WorldFile` says which of the two a file describes.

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
