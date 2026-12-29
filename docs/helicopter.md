# The helicopter

A helicopter is held up by one large rotor and steered by leaning it. It can stand still in the air, which no other vehicle here
can, and without help it falls over within seconds. This page explains the rotor, the aid that makes it
flyable from a keyboard, and what was measured. All its numbers are in [`helicopter.toml`](../assets/vehicles/helicopter.toml). There is
also one [on floats](#on-floats).

## Flying it

```sh
cargo run --release -p triphibian-game -- --vehicle helicopter                            # from the ground
cargo run --release -p triphibian-game -- --vehicle helicopter --altitude 100 --wind 8    # standing still in the wind
```

| Keys | Ask for | Let go |
|---|---|---|
| W, S | a climb of up to 8 m/s, a descent of up to 6 | it holds its height |
| arrows | a tilt: up to 25° ahead or back, 40° to the sides | it stops over the ground, and stays there |
| A, D | a turn, at up to 80°/s | it keeps its heading |

W and S spring back to the middle: there is no lever to leave somewhere, as in the plane. **To land** hold S. It slows down by itself near
the ground. Once it stands, the arrows do nothing until it is asked to climb. To stop sooner from high speed, pull the stick back (Down)
instead of letting go. The controls are in the [README](../README.md#flying-the-helicopter).

## What pushes it

| Model | What it does |
|---|---|
| `Hold` (`forces/hold.rs`) | the aid: pushes nothing, changes the controls the others see |
| `Rotor` (`forces/rotor.rs`) | the main rotor with its engine, and the tail rotor |
| `Foil` | tailplane and fin, the same strips as on a [plane](airplane.md) |
| `Drag`, `Floating` | the air on the cabin, the [water](water.md) under it |

There are no wheels. The skids, in place of which there may be [floats](#on-floats), are two solid boxes without springs. The boom is one more box, and the rotor two thin
ones, crossed, so that it hits what it reaches. The cabin can be [dented](bodywork.md), and tailplane and
fin [bend](bodywork.md#parts-that-bend). The tail rotor gives way to what it touches.

## The rotor

The blades are not followed one by one. At 400 turns a minute they move 10° in a step of 1/240 s, too far to work out
the air on them. The rotor is a **disc** that pushes air down, and two things must agree:

- **The blades** push harder the steeper they are set, and less the faster the air already comes down through them.
- **The air** drawn down gets its speed from that push, as momentum.

With `Ω` the speed of the rotor, `R` its radius, `A` the area of the disc, `σ` the share of it that blades cover, `θ` their pitch,
`tip = Ω R`, `u` the speed of the air drawn down, `w` that of the disc along its own axis, and `μ` that along the disc, over `tip`:

```text
T = ½ σ a · (θ (⅓ + ½ μ²) − ½ (u + w) / tip) · ρ A tip²        a = 5.7
u → T / (2 ρ A √(v_along² + (w + u)²))                         in about 0.1 s
```

The push is kept between −0.06 and 0.16 of `σ ρ A tip²`: beyond that the blades stall.

**The engine** has to supply

```text
P = T (1.15 u + w)  +  σ c / 8 · ρ A tip³ (1 + 4.65 μ²)        c = 0.011
    draw the air down, climb     turn the blades
```

A governor gives this power, and a little more or less to keep the rotor at its speed. When the engine is at its limit the
rotor slows down, and the governor lowers the blades until it recovers. So power is a limit that can be felt.

**By hand:** 1100 kg weigh 10 791 N on a disc of 78.5 m². The air comes down at `√(T / 2ρA)` = 7.49 m/s, which takes 92.9 kW. The blades
take 38.9 more. That makes 131.8 kW, 60 % of the 220 there are, and is what the model gives within 1 %.

**Steering.** The stick leans the disc by up to 12°, and with it the push. The hub also resists being bent, with a moment of
`stiffness` times the lean. That matters when the rotor does not lift: a rotor that hangs free turned over in 7 of 24 runs of random keys.

**The hull turns the other way.** The engine turns the blades to the left, seen from above, and the hull to the right. The tail rotor
holds it with a push to the side, and more or less of that push turns the nose. It is driven by the main rotor, and weakens with it.

### What follows, with no rule of its own

- **It hangs 2.5° to the left** when it stands still, because the tail rotor pushes it to the right.
- **It lifts more with some speed**, as the disc then meets more air to push.
- **Without an engine it does not drop.** The air coming up keeps the rotor turning, and it comes down at 11 m/s.

Two things have a formula of their own. **Near the ground** less air can be drawn down, by the share `(R / 4h)²` with the
disc `h` above it, within 2.5 radii: there it needs less power. **With speed** the disc leans away from where it is going, by
`(8/3 θ − 2 (u + w) / tip) μ`, because the blades going forwards meet the air faster than those coming back. It also lags behind the hull
as that turns, which steadies it.

## The aid

With the stick on the rotor itself the helicopter leans over by 30° within 8 s of letting go, and spirals to the ground.
Before it was built, trials gave a simulated pilot four levels of help. The pilot saw everything a quarter of a second late, had only keys, and had to stay over a spot
for a minute:

| Stick asks for | Let go for 30 s | Presses a minute, calm and in 8 m/s of wind | A slower pilot |
|---|---|---|---|
| the lean of the disc (no aid) | falls | 465, 856 | crashes |
| a rate of turning | drifts 180 m | 117, 286 | stays within 5 m |
| a tilt | drifts 180 m | 285, 460 | stays within 5 m |
| **a tilt, and let go it stops** | **stays within 1.5 m** | **58, 88** | stays within 5.5 m |

The last one is `[hold]`. It works in layers, each asking the next for something:

```text
speed over the ground → tilt asked     0.11 rad for each m/s, and what has built up against the wind; only with the stick let go
tilt asked            → rate asked     3 · (asked − tilt)
rate asked            → stick          6 · I / (m g h + stiffness) / cyclic · (asked − rate), and what has built up
climb asked           → lever          0.10 for each m/s missing, and what has built up
turn asked            → tail rotor     the same way; when fast, the rate that goes with the bank
```

- **The gains follow from the file**: mass `m`, inertia `I`, height `h` of the rotor over the centre of mass. One 2.5 times as heavy flew with no
  tuning. `strength` multiplies those of the tilt; halved or doubled, it still stays within 2.2 m.
- **Height comes before speed.** At the limit of the engine the aid takes tilt away. Without that, full forwards flew it into the ground.
- **Near the ground** it sinks no faster than 0.6 m/s, plus 0.45 for each metre under the skids. Water counts as ground.
- **On the ground** the disc stays level and the blades flat, or a stick held to the side would turn it over.
- **Heading**: with A and D let go it keeps the course, with the tail rotor when slow and with a little bank when fast.

Like the stabiliser of the jet it is a force model that comes first ([decision 0019](decisions/0019-a-helicopter-is-a-fourth-kind.md)). To fly without it, delete the `[hold]` table: the lever then sets the
pitch of the blades, and springs back to the middle too.

## On floats

[`seacopter.toml`](../assets/vehicles/seacopter.toml) is a larger helicopter with three blades, of 1400 kg and 320 kW, on two floats instead of
skids. A helicopter has one or the other. Like a [seaplane](airplane.md#on-floats), one on floats **lives on the water**: it starts there, and `T`
takes it back there if it is aground. It can still land anywhere.

```sh
cargo run --release -p triphibian-game -- --vehicle seacopter --world archipelago
```

The floats are those of the seaplane without their step: a helicopter needs no speed to leave the water. Their bottom
is flat from end to end, so that it also stands level on land. The aid is the same, with the same strength.

| Check | Calm | Waves of 0.3 m | Waves of 1 m |
|---|---|---|---|
| afloat for 40 s, nothing touched: leans at most | 1.3° | 5.2° | 9.4° |
| and drifts, pushed by the tail rotor | 16 m | 15 m | 15 m |
| S held to the water: touches at | 0.81 m/s | 0.61 m/s | 0.37 m/s |
| the same still moving at 6 m/s: leans at most | 12° | 14° | 12° |

It takes off again from all of these, stands on slopes of 0.2, and flies like the other: 222 km/h, and within 1.4 m of a spot for 30 s
in wind. On the water the arrows and A and D do nothing until it climbs, so to turn it, lift off a little.

## Measured

`cargo test --release -p triphibian-sim --test helicopter -- --nocapture --test-threads=1`

| Check | Result |
|---|---|
| let go for 30 s, calm or in 8 m/s of wind | within 2.1 m, height within 0.2 m |
| power, standing in the air and on the ground | 60 %, 18 % |
| simulated pilot with keys | within 1.8 m; within 5.4 m if slow |
| full forwards | 222 km/h, height within 4 m, heading within 2.5° after 40 s |
| let go at that speed | stops in 26 s and 753 m |
| climb | 8.0 m/s |
| A or D held for 10 s | 804°, and 0.9 m away from the spot |
| S held to the ground, level or on slopes up to 0.2, with or without wind | touches at 0.2 to 0.64 m/s, and stays |
| S held over water | touches at 0.78 m/s, floats with 3° of bank, takes off again |
| random keys for 30 s | never past 46° of pitch and 49° of bank |
| turned over near the ground | comes to rest, or recovers |
| no engine | 11.3 m/s down, rotor at 1.06 of its speed |
| one step | 0.01 to 0.02 ms, and 0.17 for bodywork that dents |

The `lab` has `helicopter-hover`: it climbs, flies forwards and is let go.

## In the game

The instruments show the speed, height above the sea and above the ground, climb rate, power of the engine and speed of the rotor in %, and the
heading. **The speed is that over the ground**, not the airspeed of a plane: in wind it reads 0 while the helicopter stands over a spot.

With `--altitude` it starts standing still in the air. `T` puts it upright where it is, or on the nearest dry land if it is in
the water. The camera follows from behind and does not lean with it, or the view would dive at every start.

**How it is drawn.** Rotors, boom, skids, tailplane and fin are where the physics has them. The disc is seen to lean, and the blades have the width that
`solidity` gives. The colours and the number of blades are in the `[helicopter]` table of
[`helicopter.look.toml`](../assets/vehicles/helicopter.look.toml). At 6.7 turns a second single blades can still be seen, so there are blades and a
faint disc together. With `F` a white arrow shows the thrust of the rotor.

**How it sounds.** Each blade that goes by beats the air, some 13 times a second, louder the more the rotor lifts. The engine is heard quietly under it.

## Simplifications

- No rotor sinking into its own wash, a real danger in a fast vertical descent: the speed of the air is only kept within bounds there.
- Leaning the disc one way does not lean it the other way too, as it does on a real one.
- The tail rotor is a push at a point. The legs of the skids touch nothing.
- Nothing breaks: turned over, the rotor goes on turning unharmed. There is no way to stop the engine in the game.
- Afloat, it drifts at 0.5 m/s, pushed by the tail rotor.
- No dust or spray blown up by the rotor, and no loads on a rope.
