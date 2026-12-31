# Rapier evaluation

Checked with `rapier3d-f64` 0.36.1 and the `enhanced-determinism` feature. Every answer is a test
in [`crates/sim/tests/rapier_spike.rs`](../crates/sim/tests/rapier_spike.rs):

```sh
cargo test -p triphibian-sim -- --nocapture --test-threads=1
```

## Questions

| Question | Answer | Test |
|---|---|---|
| Do soft bodies collide with heightfields? | **No** | `soft_body_falls_through_a_heightfield` |
| Do soft bodies work with `f64`? | Yes | `soft_body_rests_on_a_triangle_mesh` |
| Is the triangulation the same as ours? | Yes | `mesh_matches_our_height_sampler` |
| Are runs with `enhanced-determinism` repeatable? | Yes, on one machine | `replay_is_bit_identical` |
| Can we push single nodes of a soft body? | Yes | `force_on_one_particle_conserves_momentum` |
| Do rays hit soft bodies? | Yes, ignoring node thickness | `rays_hit_a_soft_body` |

### Soft bodies and heightfields

A soft body passes through a heightfield and falls freely, while a rigid box rests on the same
collider. Soft contacts are only generated against composite shapes, which a heightfield is not.

A triangle mesh built from the same grid works:

| Check | Result |
|---|---|
| at rest | nodes stay one radius above the ground |
| sliding on bumpy ground at 16 m/s | no node sinks |
| dropped at 25 and 50 m/s | no tunnelling |
| crossing the seam between two meshes | same path as on one mesh, within millimetres |
| height seen by rays against our sampler | differs by less than 1e-14 m |

See [decision 0003](decisions/0003-terrain-colliders.md).

### Determinism

Two identical runs give identical bits on the same binary and machine. Equality across platforms,
which `enhanced-determinism` is meant to give, has not been tested.

## Pitfalls found

**Sleeping swallows gentle forces.** A force stays applied until it is reset, but a body that
moves slowly is put to sleep and its velocity zeroed, even while being pushed
(`sleeping_swallows_a_gentle_force`). Vehicles must be built with `can_sleep(false)`.

**User forces persist.** They must be reset at the start of every step
(`user_forces_persist_until_reset`).

**A flush edge stops a fast box.** A ramp made of a solid slab, its lip level with the ground,
halts a box driving at it at 25 m/s as a wall would, although the slope is 12°. The box meets the
end face of the slab before touching the slope. A slab carried on below the ground, or a mesh of
the upper surface alone, lets it climb (`a_flush_ramp_lip_stops_a_fast_box`). Edges that vehicles
drive onto must be buried.

**A ray along the seam between two meshes can miss both.** Found with a plane on a runway that
runs along `x = 0`, where the nose wheel's ray fell exactly on the edge shared by two terrain
chunks, and the wheel lost the ground for one step. The ground query now casts again from a point
a ten-millionth of a metre aside when the first cast finds nothing
(`a_ray_along_a_seam_of_the_terrain_still_hits`).

**Rays ignore node thickness.** A ray stops on the surface through the node centres, while
contacts act one node radius further out: 3 cm on the [bodywork](bodywork.md) of a vehicle.

**Nodes have a thickness.** The cuboid preset used here gives its nodes a radius of 0.35 m, so the
collision surface lies that far outside the lattice. Vehicle hulls must set the radius
explicitly.

**Elastic cells push back.** A lattice with solid cells keeps its volume: crushed, it threw the nose of
a car off. Springs alone, with a permanent set, stay where they are pushed.

**A soft body cannot be replaced while it touches something.** Taking it out and putting a new one in its place
in the same step trips an assertion of the engine. Repairing a vehicle calls `reset_plasticity` and moves the nodes back
instead.

**A ray that starts inside a solid hits it at distance 0.** The strut of a wheel that a crushed nose had
let into a wall stood on the inside of the wall and threw the car over. Such a hit is no ground.

**Contacts can be changed before they are solved.** `PhysicsHooks::modify_solver_contacts` may clear them, which is how a [part that
bends](bodywork.md#parts-that-bend) gives way. The collider must ask for it (`ActiveHooks`), and the engine may call it from several threads, in any order.

**The filter of contact pairs is asked twice in a step**, the second time by the continuous detection. It holds back a rigid body and not the soft
body around it, and the two then jerk by 20 to 30 g. The parts refuse the second call.

**One more collider can move the last digits.** Even without mass it may change how the centre of mass of a body is rounded: 1e-9 m after 10 s.

**Contacts must not be looked for between two steps.** `detect_collisions` outside a step does not tell the engine of bodies that are new, and does not
untie those that are gone: it loses track of which bodies touch. Only its debug assertions say so. To show rays where something is now, `broad_phase.set_aabb` is enough.

**A body that was moved by hand remembers.** Piles put back in place, at rest, fell by themselves one time in six. Made anew they stand.

**Round does not stand on round.** A tower of cylinders falls by itself. With a square foot inside each, a pyramid of ten stands.

**Ground that comes back wakes what lies on it.** So it is not taken away.

**A solid wheel catches on the seams** between two terrain meshes, so wheels do not collide with the group of the terrain.

## Cost

One step, one body, on an Intel i9-8950HK (`step_cost`):

| Body | 16 m mesh | 128 m mesh |
|---|---|---|
| rigid box | 0.010 ms | 0.011 ms |
| soft box, 30 nodes | 0.65 ms | 0.69 ms |

The soft body costs about 60 times more, and the cost comes from the body, not from the size of
the mesh. At 240 steps per second it takes roughly 16% of one core. The bodywork of a vehicle, made of springs
without cells, costs less: see [bodywork.md](bodywork.md#cost).
