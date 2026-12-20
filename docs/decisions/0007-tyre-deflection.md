# 0007. Tyres are built on tread deflection

Status: accepted

## Context
The textbook slip ratio and slip angle divide by the speed of the car. They blow up as the car
stops, which makes a parked car jitter or creep, and usually calls for a second model at low speed.

## Decision
Each tyre keeps the deflection of its tread as state, fed by the slip speed and carried away by
rolling over a relaxation length. Slip is the deflection divided by that length, so nothing is
divided by the speed. The grip curve is a one-shape-parameter magic formula, combined in a friction
circle. The wheel speed is integrated implicitly against the tyre.

## Consequences
One model covers standing, crawling and sliding, and a car holds on a slope by itself. Forces
build up over a short distance, as in real tyres. The model needs added damping at low speed and a
limit on the deflection kept while not sliding. It is simpler than a full tyre model: no
self-aligning torque, camber or temperature.
