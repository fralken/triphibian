# The user interface

What is on the screen besides the world: the menu, the instruments and the parameters panel. How to use them is in the
[README](../README.md#the-menu); this page says how they are made, and how to add to them. Why they are made so is in
[decision 0020](decisions/0020-menu-instruments-and-panel.md).

| Part | For whom | Drawn with | Where |
|---|---|---|---|
| Menu | who plays | Bevy | `menu/` |
| Instruments, help, legend of the arrows | who plays | Bevy | `hud/` |
| Parameters panel | who builds vehicles | `egui` | `panel/` |
| [Editor](editor.md) | who builds vehicles and worlds | `egui` | `editor/`, a program of its own |

Letters, colours and sizes are the same in all of them and are in `style.rs`. The letters are Fira Sans, a file in `assets/fonts`
that is built into the program.

Sizes are written for a window 720 pixels high and follow its height, from 0.75 to 2 times (`UiScale`, set in
`menu/widgets.rs`; the panel takes the same number).

## Sessions

A **session** is one vehicle in one world. The menu begins a new one while the program runs, so everything that belongs to a
session must be taken down and built again. `session.rs` does it.

```mermaid
flowchart TB
    options[/"command line"/] --> choice(["Choice<br/>names and numbers"])
    menu["menu"] --> choice
    choice --> load["load<br/>reads and checks everything"]
    load -- "wrong" --> message["the menu says why,<br/>the old session goes on"]
    load -- "right" --> down["take down<br/>what was drawn"]
    down --> resources["put back<br/>the resources"]
    resources --> session["NewSession<br/>world, camera, sound"]
    session --> vehicle["NewVehicle<br/>vehicle, wake, instruments"]
    panel["panel:<br/>new sizes"] --> vehicle
```

Nothing is taken down before all has been read and checked, so a wrong file never ends the game.

**Rules for a new system.** A test reads the sources and fails if the first two are broken.

- What **builds** something runs in the schedule `NewSession`, or in `NewVehicle` if it is about the vehicle alone. Never in `Startup`.
- What a system **remembers** about the session is in `Kept<T>`, which begins anew with each one. The few `Local<T>`
  that may outlast a session are listed in the test.
- What is **drawn** needs no care: every entity at the root with a place in the world, a node of the screen or a sound is despawned.
- A **resource** about the session is put back in `Loaded::install` or in `change`.

## The menu

`Esc` and Start open it. Time stands still, and the systems that listen to the driving keys do not run: they have the condition
`menu_closed`. It is built when it opens and despawned when it closes.

What is chosen is a `Draft` (`menu/draft.rs`), which knows nothing of the screen: which rows there are, which count in this world,
what each one says and how it changes. Hour, wind and waves follow the file of the world until they are touched. *New session* turns the
draft into a `Choice` for `session::load`. *Resume* drops it.

Keys, gamepad and mouse all do the same: they choose a row and ask it to change (`Menu::ask`). Going up and down follows the list `ROWS`, because
the automatic navigation of Bevy strayed out of the menu in a trial.

**To add a row:**
1. `menu/draft.rs`: the row in `Row` and `ROWS`, then what it does in `step` and `text`. If it does not always count, say when in
   `counts`; if it has a bar, its ends in `scale`.
2. `menu/widgets.rs`: a line in `screen`, as `choice`, `amount` (with a bar) or `action`; a hint if the name is not enough.
3. If it is about the session: a field in `Choice`, used in `load` or `install`, and an option in `game.rs` with its line in the README.

## The instruments

| Vehicle | Speed | Arc of the dial | Beside it |
|---|---|---|---|
| Car | over the ground | engine speed | gear; altitude in a generated world |
| Plane | through the air | engine speed | throttle, altitude, height above the ground, climb, angle of attack, load |
| Helicopter | over the ground | power | speed of the rotor, altitude, height above the ground, climb |
| Boat, and a car that swims | over the ground | speed of the outboard engine | throttle, gear |

- The arc goes from idle to the fastest; its last tenth is red.
- What flies has a compass, with a mark for where the wind comes from.
- Wind and waves are shown to the vehicles that feel them, when there are any.
- **Top right**, for all: place, heading, hour and seed, which is what it takes to come back. `x` grows to the east and `z` to the south,
  and the heading is that of the compass: the three numbers can be given to `--at` as they are.

`hud/readings.rs` works out what to say, from `Physics` and `Scene`, and can be tested without a screen. `hud/instruments.rs` draws it, and
writes a node only when its text has changed. All digits are equally wide, so that what is written after a number does not tremble.

`H` goes through help and instruments, instruments, nothing, help. The arrows of the forces and their legend go with `F` alone.

**To add an instrument:** a `Cell` in `readings`, with its name, its value and how many letters to leave room for. It is drawn without
further changes. For something of another shape, add a node in `hud/mod.rs::build` and a `Layer` that says when it is seen.

**To add a key:** the system that listens to it with `.run_if(menu_closed)`, and a line in the table of `hud/help.rs`. The help is one table
for each kind of vehicle; what holds only for some of a kind is a note below it.

## The parameters panel

It shows the numbers of the file of the vehicle and changes them while it moves. No number is listed in the code: the groups and the
rows are the tables and the lines of the file (`fields/table.rs`), so a new key appears by itself.

1. A number is dragged or typed. It is written into a copy of the file, as a TOML table.
2. The copy is read by the same function as a file, with the same checks. If it is refused, the reason is written under the row and
   the vehicle stays as it was.
3. `Physics::revise` puts the new vehicle in the place of the old one. It takes over position, speed, controls and the state of its
   parts, such as the speed of the engine (`Simulation::replace`, `ForceModel::take_over`).
4. When the mouse lets go, the vehicle is drawn again with its new sizes: only `NewVehicle` runs.

Nothing is written to disk. Dents are lost at each change.

**Names, units and explanations** are data, in [parameters.toml](../assets/docs/parameters.toml). A test checks that it covers every
number of every shipped vehicle and nothing else. A new key of a vehicle file needs an entry there.
The sections of the list are at the top of the same file: a new table goes into one of them, and the test says so if it does not.

**Mouse and keys.** While the pointer is over the panel or a number is typed, `hush` (`fields/taken.rs`) clears mouse or keys right after Bevy has read them, so
no other system has to know of the panel. The gamepad always drives.

**Limits.** A number goes up to ten times the largest of its line. Every number of every shipped vehicle was tried up to there without a
panic; one that is a million times too large keeps the simulator busy for minutes. A new shell takes a few steps to hang its weight on
the hull, so a jet rises by some 11 cm if a number is dragged for a second.

**To add a tool with `egui`:** what tools have in common is in `fields/`: rows, explanations, look, and what they keep of mouse and keys. Each is a system in `EguiPrimaryContextPass`, as `panel::show`. The style is already set, once for each camera
(`paint::dress`). `bevy_egui` finds only the first camera by itself, so `attach` gives its context to that of each session.

## What is not there

Volume of the sound, a choice of keys, other languages, a preview of the vehicle in the menu, the parameters of the world in the panel,
and saving: that is done by the [editor](editor.md).
