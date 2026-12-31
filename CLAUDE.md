# triphibian

Educational, production-quality simulator of vehicles on land, air and water, in Rust. It is a sandbox of
features for games made in separate projects: no goals of play (races, scores, missions) here.

## Language
- Chat with the user in Italian.
- Everything in the repository is in English: documentation, code comments, identifiers, UI text,
  CLI help, log messages and commit messages.

## Rules
- Units are SI (m, kg, s). Y is up, -Z is forward.
- `crates/sim` and `crates/environment` must not depend on Bevy.
- Force models reach the world only through the `Environment`, `Ground` and `Body` traits. A new medium or
  vehicle adds modules and data; it does not change existing force models.
- The simulation never draws: effects and sound live in `crates/game` and read telemetry.
- In `crates/sim`, `vehicles` uses `forces` and never the other way round. Where files go is in `docs/architecture.md`.
- A kind of vehicle may have parts of another: ask `VehicleConfig` what it has (`afloat`, `has_wheels`, `outboard`,
  `hulls`), not which kind it is (`docs/decisions/0017-parts-of-other-kinds.md`). Kinds are car, plane, boat and helicopter.
- No `unsafe` code. Library crates warn on missing documentation.
- Run `scripts/check.sh` before calling a change done.
- Notes, documentation and decision records carry no calendar dates: the history in git has them.
- A new key of a file also needs an entry in the list of its kind in `assets/docs`, which the parameters panel and the editor read;
  a new table also goes into one of the sections there.
- The editor changes the text of a file and nothing else; what is drawn of a vehicle carries its `Source`, or it cannot be clicked (`docs/editor.md`).
- Vehicles and worlds are files (`docs/assets.md`): what is drawn goes in `X.look.toml`, never in the file
  the libraries read. A new key needs a default that changes nothing, a check, a line in the docs and an explanation in `assets/docs/`.
- Record design decisions in `docs/decisions/`.
- The work plan is `docs/plan.md`: follow the milestone planned there and keep its state up to date.

## Interface
- Bevy draws what the player sees (`menu`, `hud`), `egui` the tools of who builds (`panel`, `editor`, with what they share in `fields`). Letters, colours and
  sizes come from `style.rs` (`docs/interface.md`, `docs/decisions/0020-menu-instruments-and-panel.md`).
- What builds something runs in `NewSession` or `NewVehicle`, never in `Startup`; what a system remembers about the session is in
  `Kept`, not `Local`. A test reads the sources for both.
- Systems that listen to keys run only while `menu_closed`. No new driving keys without asking.
- Code never reads files of `docs/`: what the program shows is data in `assets/`.

## Physics pitfalls
See `docs/rapier-spike.md`. In short: soft bodies need triangle meshes, vehicles need
`can_sleep(false)`, rays along the seam between two terrain meshes can miss both (`ground.rs`
retries), user forces must be reset every step, and solid edges that vehicles drive onto
must be buried below the ground (use `Obstacle::ramp`).

## World pitfalls
- The generator uses only `+ - * /`, `floor` and `sqrt`, so worlds are identical everywhere. Any
  change to what a seed gives raises `GENERATOR_VERSION` and repins the test (`docs/world.md`).
- Drawing and colliders must keep sharing `grid_triangles`, or wheels sink into the ground seen.
- The simulation works in world coordinates; anything drawn goes through `Origin`, and whatever
  stays in place must handle `OriginMoved`.

## Aircraft conventions
- Pitch is positive nose up, roll positive right wing down, yaw positive nose right. A foil's
  `normal` points towards positive lift, and a positive flap angle lowers the trailing edge.
- Mass, centre of mass and inertia of an aircraft come from the file, not from its collision boxes.
- A driver aid is a force model that comes first and changes `step.controls`; control surfaces are drawn from
  `Simulation::moved`, not from `controls` (`docs/decisions/0018-a-jet-is-a-plane-with-an-aid.md`).
- A helicopter's `throttle` is a lever with its middle at 0.5, which holds the height. Its rotor is a disc, not blades, and the
  gains of its aid follow from mass and inertia: do not tune them for one machine (`docs/helicopter.md`).
- Anything drawn in the air that stays in place (trails, mist) must handle `OriginMoved`.

## Bodywork
- `VehicleSpec::shell` is `None` unless asked for: the game asks, tests and references stay rigid (`docs/bodywork.md`).
- `VehicleSpec::attachments` is the same: `VehicleConfig::damageable` gives both, `vehicle` neither. Parts that bend have no body of
  their own, and a vehicle that touches nothing must move to the bit as a rigid one (`docs/decisions/0021-parts-that-yield-at-their-attachment.md`).
- What is drawn must be where the physics has it: no part bends or moves in the drawing alone.
- Things rest on `top` in `[body]`, the outline of the hull. When parts on the hull are drawn higher, lower or elsewhere, change it too
  (`docs/decisions/0024-a-hull-as-high-as-it-is-drawn.md`).

## Tyre and effect pitfalls
- Wheel speed must be integrated implicitly together with the tyre, or it oscillates (`docs/car.md`).
- Particle counts are set after `EffectSystems::TickSpawners`, or the spawner overwrites them.
- Check rendering with `triphibian-game -- --demo --screenshot shot.png --after <seconds>`.
