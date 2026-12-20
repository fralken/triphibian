# 0001. Rapier for bodies and contacts, our own force models

Status: accepted

## Context
The project should teach how a vehicle simulator works, and also be good to use. Writing a whole
physics engine would take most of the effort; using one for everything would hide what matters.

## Decision
Rapier provides integration, contacts, joints and soft bodies. Everything that makes a vehicle
behave as it does (tyres, suspension, drivetrain, wings, propellers, buoyancy) is written here.
A small core of our own, `miniphysics`, shows how integration and constraints work and is compared
with Rapier; the game does not use it. Rapier's ready-made vehicle controller is not used.

## Consequences
Less code to maintain and a shorter path to something drivable. We depend on a young feature
(soft bodies), so assumptions about it are kept as tests.
