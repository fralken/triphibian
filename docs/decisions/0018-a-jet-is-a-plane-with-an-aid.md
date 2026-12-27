# 0018. A jet is a plane with another engine and an aid between stick and surfaces

Status: accepted

## Context
A jet is wings, wheels and controls like those of the plane, but nearly four times as fast. The force on a control surface grows
with the square of the speed. With the stick on the surfaces, as in the plane, the trial aircraft pulled 16 g at 200 m/s with the
stick right back, and with the stick let go it climbed into a loop by itself. A stick moved by keys is always
right back or let go.

## Decision
- **No new kind.** A plane has exactly one of `[engine]`, a propeller, and `[jet]`.
- **The thrust follows from momentum**: the engine pushes by how much faster it throws the air out than it came in, so the
  thrust falls in a straight line with the speed. A propeller of a given power loses it as 1/v.
- **A stabiliser moves the surfaces.** The stick asks for a rate of turning, limited by load and by angle of attack, and the aid
  finds the travel of the elevator that gives it. It is a table of the file, `[stabiliser]`, that any plane can have.
- **It is a force model that pushes nothing.** It comes first and changes `Step::controls`, which the simulation hands on
  from one model to the next. The models after it do not know that it is there, and what is asked (`controls`)
  stays apart from what the surfaces did (`moved`), which is what is drawn.
- **No new keys.** Space opens the air brake together with the wheel brakes, and the wheels fold and come out by themselves,
  by the speed.

## Alternatives
- **Weaker control surfaces.** Then there is no control left at the speeds of landing.
- **Travel that shrinks with the speed.** It limits the load, but an aircraft let go still leaves its path. The ailerons
  do work this way: roll needs no more.
- **An aid inside the wing model.** Every strip would have to know the whole aircraft.
- **A key for the wheels.** One more thing to forget, on a keyboard that is already full.
- **Legs that shorten to nothing** instead of a place to fold to. The wheels would end under a wing half as thick
  as they are, and stick out.

## Consequences
- The files, the behaviour and the references that existed did not change.
- One set of gains serves from 60 to 250 m/s, scaled by the pressure of the air. Halved or doubled, the
  loads stay within 1 g of these.
- A helicopter can use the same place in the chain for an aid of its own.
- Left out: supersonic flight, lift that grows near the speed of sound, flaps, afterburner, fuel, two engines.
