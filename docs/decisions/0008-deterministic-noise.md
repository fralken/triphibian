# 0008. The world is a pure function built on our own noise

Status: accepted

## Context
A seed must give the same world on every run and every machine: replays, tests and shared seeds
depend on it. Noise crates may change their output between versions, and the sine, cosine and power
of the standard library may differ between platforms in the last bit.

## Decision
The generator is our own gradient noise, and uses only integer arithmetic, additions,
multiplications, divisions, `floor` and square roots. Runway directions come from a table of eight.
The world is a pure function of the seed and the position, with nothing stored. `GENERATOR_VERSION`
is raised whenever the result changes, and a test pins a few heights.

## Consequences
Worlds are identical everywhere without depending on `libm`, and any place can be asked for in any
order. There is no erosion or river network, which need to look at a whole region at once. Anything
computed from a neighbourhood, such as the slope, costs several evaluations.
