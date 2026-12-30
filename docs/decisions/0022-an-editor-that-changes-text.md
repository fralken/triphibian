# 0022. The editor is a second program that changes text

Status: accepted

## Context
Vehicles and worlds are text files ([decision 0015](0015-vehicles-and-worlds-from-files.md)), made to be read and written by hand, with comments that
explain the numbers. The parameters panel changes numbers while driving, but writes nothing, and knows only vehicles. An editor
was wanted for vehicles, generated worlds and flat worlds.

Two things were uncertain and tried first: whether a program can write these files without spoiling them, and whether a second program can
draw with the code of the game.

- `toml_edit` gave all 36 shipped files back byte for byte. Each of their 4390 values was changed alone: one line changed each time, and no comment was lost.
- With the crate of the game as a library, a second program drew its vehicles and worlds with hardly a change in the game.

## Decision
- **The text is the only copy** of what is open. Every change is made in it, and what is on the screen is read from it by the code that reads files for the game.
- **A program of its own in the crate `game`**, a library with private modules and two programs. *Try it in the game* starts the
  same program again as the game.
- **`egui` for the window**, as for the parameters panel ([decision 0020](0020-menu-instruments-and-panel.md)), and the same fields.
- **Fields, names, explanations, words to choose from and sections are data**, in `assets/docs`, one list for each kind of file.
- **Numbers are compared with the saved file**, which shows what was changed. Defaults are told in words.
- **What is drawn says which table it comes from** (`Source`), so that a click leads to its numbers.
- **Worlds from above, vehicles in three dimensions.** A flat world drawn from above follows the mouse at once; the game shows the rest.
- **New vehicles begin from another** and follow a few rules of proportion, within limits found in the simulator.
- **Headings in flat worlds are those of the compass**, 90 for east. They used to count to the left; the shipped files had only 0 and 180.

## Alternatives
- **An editor inside the game**, one more item of its menu. But whoever plays would carry it along, and a mistake in the editor would end the drive.
- **A crate of its own.** The modules of the game that draw would have to be public, and the compiler would no longer say what nobody uses.
- **Structures in memory, written out when saving.** The usual way. Comments, order and what was left out would be lost, and there would be a second way to read each file.
- **A list of commands for undo.** Each change would need its opposite. The texts before take a few kilobytes.
- **Moving parts of a vehicle with handles in the picture.** Much code for something that three numbers do, with the vehicle following them.
- **Comparing worlds with `endless`.** Tried first. It is one world of the list, and nothing said why it should measure the others; the defaults are not even read from its file.
- **An empty vehicle to begin from.** Nearly all its numbers are needed and hang together: with twice the mass on the same springs a car sits on the ground.
- **Sizes with a mouse for boxes and ramps.** Seen from above, only two of three; and a longer ramp gets higher without showing it.

## Consequences
- A file can go back and forth between the editor and a text editor.
- Every key needs an explanation, and everything drawn a source. Tests ask for both.
- The rules of proportion hold within their limits and for the kinds of vehicle there are. A new force model needs a rule there.
- Tests that call functions did not find what a person did at once: clicks that slid, and an old picture that stayed on the screen. What is about the
  mouse is now tested with presses and releases, as they come from the system.
