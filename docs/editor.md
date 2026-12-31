# The editor

A second program that opens, makes and changes the [text files](assets.md) of vehicles and worlds. How to use it is in the
[README](../README.md#the-editor); this page says how it is made, and how to add to it. Why it is made so is in
[decision 0022](decisions/0022-an-editor-that-changes-text.md).

```sh
cargo run --release -p triphibian-game --bin editor -- --vehicle van
```

## The text is what is edited

There is no other copy of a vehicle or a world than its two texts. Each change is made in the text, and everything on the screen is
read from it again, by the code with which the game reads files.

```mermaid
flowchart LR
    disk[/"X.toml<br/>X.look.toml"/] -- "open" --> pair(["Pair<br/>two texts, and those before"])
    pair --> read["files/<br/>reads and checks"]
    read -- "right" --> made(["Made<br/>vehicle, land or course"])
    read -- "wrong" --> why["the reason, beside the field;<br/>the picture stays as it was"]
    pair --> fields["fields/<br/>rows with names and units"]
    made --> picture["map, course or stage"]
    fields -- "a number" --> pair
    picture -- "a drag, a click" --> pair
    pair -- "Save" --> disk
    pair -- "Try it in the game" --> game[["the game<br/>on a copy"]]
```

What follows from this:

- What is seen is what will be saved, and a file changed by hand is as good as one made here.
- Order, empty lines and comments stay, because nothing is written again but the value that changes (`toml_edit`, in `document.rs`). A comment at the end of a line keeps its column, and a point that is added to a road gets a line of its own if the others have one.
- **Undo** goes back to the texts before. Physics and look have one history, and a whole drag of the mouse is one step.

**Comments and tables.** The comment lines that touch a table go with it when it is moved or removed, and a copy does not repeat them. What stands
higher up, with an empty line between, belongs to the place and stays there: it usually explains all the tables that follow.

## Where things are

| In `crates/game/src` | What it does |
|---|---|
| `bin/editor.rs`, `editor/mod.rs` | the program and its options |
| `editor/window.rs` | the window: menu, buttons, fields, questions |
| `editor/desk.rs` | what is open: its files, its fields, and what they make |
| `editor/pair.rs`, `editor/document.rs` | the two texts, undo, saving; one text, changed piece by piece |
| `editor/map.rs`, `editor/view.rs` | a generated world from above |
| `editor/course.rs` | a flat world from above, moved with the mouse |
| `editor/stage.rs` | a vehicle in three dimensions |
| `editor/vehicle.rs`, `editor/proportions.rs` | new parts and tables of a vehicle; other sizes |
| `fields/` | the fields, shared with the [parameters panel](interface.md#the-parameters-panel) |

Game and editor are two programs of one crate, so the editor draws vehicles with the code of the game. Started as `editor play`, it is
the game: *Try it in the game* does so, on a copy of the files in a temporary folder, and needs no other program beside it.

## The fields

They follow the file, as in the panel: a new key appears by itself. Four lists in `assets/docs` say what each is called, its unit and what it does:

| List | Files |
|---|---|
| [parameters.toml](../assets/docs/parameters.toml) | vehicles |
| [vehicle-look.toml](../assets/docs/vehicle-look.toml) | how they look |
| [world.toml](../assets/docs/world.toml) | worlds |
| [world-look.toml](../assets/docs/world-look.toml) | how they look |

The lists also hold the words to choose from and the **sections** of the screen. Tests fail if a key of a shipped file has no
explanation, if an explanation has no key, or if a table is in no section.

**What a file leaves out.** Most keys of a world can be left out. The fields then show its default, and the key is written
only once it is changed. Where there is a default, the explanation below the fields says it.

**Orange** is what differs from the file as it was saved, for vehicles and worlds alike, and the arrow puts it back. No world is measured by another:
`endless` is one of them, which happens to have the default everywhere.

## The three pictures

- **Generated world.** A map worked out on other threads in three passes, 128, 384 and 896 points wide: something to see in 0.3 s, all of
  it in 3 to 5 s. The old picture stays where it belongs until then.
- **Flat world.** Drawn from above with plain shapes, so that it follows each movement of the mouse. Things move by 0.5 m and turn by 15
  degrees. What moves when it is hit has a light edge and its mass beside its name; what is small is drawn larger, in its own shape. The mouse
  says where an obstacle is and how it is turned; its sizes are in the fields, as only two of the three would be seen from above. Patches are flat, and can be stretched by their edges.
  A road that is chosen shows its points. They are dragged one by one, or all together by the asphalt; where bends do not fit, nothing is written and the reason is shown. *Add a bend* puts a point in the
  middle of the straight after the chosen one, where it changes nothing until it is dragged; after the last point of a road that is not closed it makes it 50 m longer. A world with roads opens with all of them in the picture.
  In a [world of water](water.md#flat-worlds-of-water) the ground has the colour of the sea and there is a button for buoys. A new box reaches down to the bed and a new ramp is one that boats can jump from; its posts are seen only in the game.
  Water cannot be added to a flat world that is there, or taken from it: that is done in the file. When the depth is changed, ramps follow and boxes do not.
- **Vehicle.** A [session](interface.md#sessions) of the game that nobody plays, on the proving ground, or at sea if the vehicle lives on the water. While a number is
  dragged the vehicle takes it without a new start, as with the panel; it is put down again when the mouse lets go.

**What is clicked.** All that is drawn of a vehicle carries a `Source` (`view/mod.rs`), or hangs from something that does: the table it comes
from, in the look or in the physics. A click finds the nearest triangle under the mouse and opens that table; the box is drawn round
everything with the same source. A click may slide by 12 points, as a finger does on a trackpad.

The fields have a camera of their own, over that of the vehicle. It must be cleared at each frame, or old pictures stay on the screen.

## A new vehicle

A world can begin as a file that says only its kind. A vehicle cannot: nearly all its numbers are needed, and they depend on each other. *New* begins from one there is,
asks for the sizes of the hull and the mass, and works out the rest (`proportions.rs`):

| What | Goes with |
|---|---|
| springs, brakes, engines, strength of the parts | the mass, so that accelerations stay the same |
| area of wings and rotors | the mass, so that the speeds of flight stay the same |
| volume of the floats | the mass |
| places on the hull | its sizes; wheels, skids and floats keep their distance from its underside |
| outline of the top | its sizes, by itself, as it is written in shares |

The limits come from some 2000 vehicles of random sizes, made from the twelve shipped ones and driven, flown and sailed in the simulator:

| Limit | From the vehicle it begins from |
|---|---|
| each size | 0.6 to 1.6 times |
| mass, for the same volume | up to 1.5 times more or less |
| width of a car or a boat | at least 0.85 times, and it can be at most 1.6 times as tall for its width |

They hold for *New* alone. Afterwards every number can be changed, and it is up to who changes it whether the vehicle still drives.

**Add from another** copies tables that other vehicles of the same kind have and this one lacks, with their paints, if the game accepts them there: floats, an air
brake, an outboard engine. The sizes are those of the other vehicle, and may have to be adapted.

## Saving

- Only what the game would accept is saved. Buttons that would break the file, such as removing a paint in use, do nothing and say why.
- It asks before it replaces another file, or one that has changed on the disk since it was opened.
- A file is written beside the old one and then renamed, so the old one is whole until the new one is.

## Adding to it

- **A new key of a file:** its explanation in `assets/docs`, with the `least` it can be if it counts something. If it can be left out, what holds then: the defaults of `WorldConfig` and `endless.toml` for worlds, the tables at the top of `editor/vehicle.rs` or `editor/desk.rs` for the others.
- **A new table:** the same, and its name in one of the `[[sections]]`.
- **Something new that is drawn on a vehicle:** a `Source`. A test goes through everything drawn of every shipped vehicle, and fails if something
  cannot be chosen.
- **A new shape of part:** `NewPart` in `editor/vehicle.rs`, with the text that it begins as.

## What is not there

- Parts of a vehicle are moved with their numbers, not with the mouse. A section of a body is added in the file.
- The [outline](bodywork.md#the-outline-of-the-top) that things rest on does not follow the parts that are drawn: who raises a cabin raises `top` too. Its points are changed here, and added or
  taken away in the file.
- The radius of a bend is changed in the fields. What stands outside a bend stays where it is when the bend is moved.
- A road is closed in the fields, once its two ends have a radius: a new one has none there. In a world of water there is no button for roads, which would lie on the bed.
- The ground of a generated world is seen in three dimensions only in the game.
- One vehicle or world is open at a time.
- The seed is not part of the file of a world: here it is only looked at, and in the game it is chosen in the menu.
