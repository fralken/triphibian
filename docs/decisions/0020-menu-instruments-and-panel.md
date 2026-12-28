# 0020. Bevy draws the game, egui its tools, and a session can be built again

Status: accepted

## Context
Vehicle, world and conditions were options of the command line, and the instruments were lines of text. Two things were wanted: a menu and
instruments that look like those of a game, and a way to change any number of a vehicle while driving. Later there is an editor to
make. Games made from this project will copy parts of it.

Bevy has its own interface, with basic widgets. `egui` is a library for tools, drawn anew from the data at every frame. The same menu and the
same panel of twenty numbers were made with both.

| | Bevy | `egui` |
|---|---|---|
| Look | ours to decide | that of a tool, which can be dressed up to a point |
| Panel with fields, groups and scrolling | about three times the code | short, and always in step with the data |
| Cost per frame while shown | 0.55 ms | 0.27 ms |
| Dependencies | none | one, to be updated with Bevy |

The second question was how to change vehicle or world without starting the program again. In a trial a session was taken down and built again
100 times: 0.13 s each in the generated world, with the same number of entities, meshes, materials and images at the end.

## Decision
- **Bevy for what the player sees:** menu, pause, instruments, help. **`egui` for the tools of who builds:** the parameters panel, later the editor.
- **One style for both**, in `style.rs`: letters, colours, sizes and ground. `egui` is dressed like the rest.
- **The letters are a file of the project**, Fira Sans, and not those that come with `egui`: menu and instruments must not depend on it.
- **Sessions.** What builds something runs in `NewSession` or `NewVehicle` instead of `Startup`; before that, all that was drawn is
  despawned. A choice is read and checked in full before anything is taken down.
- **The panel shows the file**, not a list of fields made by hand, and each change goes through the checks of the file.
- **A vehicle can be replaced while it moves.** Each force model copies the state it needs from the one it replaces.
- **Explanations are data**, in `assets/docs/parameters.toml`, beside the files they explain.
- **No new driving keys.** The panel opens from the menu.

## Alternatives
- **Everything in Bevy.** One system to know. But the panel, and much more the editor, would be mostly code that keeps fields and data
  in step.
- **Everything in `egui`.** Also one system, and less code. But the instruments and the menu would be written again for the same screen, a late
  release of `bevy_egui` would stop the whole game instead of one tool, and games could not copy them without it.
- **Feathers**, the widgets of Bevy for editors. It has a good field for numbers, and is worth another look if `egui` becomes a burden. It
  has its own style too, and does not keep fields and data in step either.
- **Other libraries for interfaces.** Those that follow this version of Bevy build on its interface, so they do not change the choice.
- **Starting the program again for each session.** Simple, but the window goes away, and a choice that is wrong ends the game.
- **State of the force models as a list of numbers**, saved and loaded. Copying from a model of the same type is shorter and checked
  by the compiler.
- **Explanations in a page of `docs`, read by the program.** Code should not depend on the layout of a page.
- **Explanations in the comments of the Rust structures.** It takes one more dependency, and names and units would still be elsewhere.

## Consequences
- There are two ways to draw on the screen. The rule for which one is short: who is it for?
- New systems must follow the rules of sessions in [interface.md](../interface.md#sessions); a test checks the main ones.
- `bevy_egui` must be updated together with Bevy.
- The physics did not change: the reference results are the same.
