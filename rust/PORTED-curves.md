# Rounds, shells and sweeps in Rust

What became of each file of the Blood engine (`cad/`) in this area. "Same" means that both engines gave the same points and triangles, to
the last bit, and the same refusals for the same shapes: `stress digest edges FAMILY FIRST COUNT` prints them.

## Edges

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `edge`, `edge_tool` | `edge.rs`, `edge/{work,apply,tool,cut,order}.rs` | same |
| `edge_walk` | `edge/{walk,row,ways}.rs` | same |
| `edge_build` | `edge/{build,crossing}.rs` | same |
| `edge_corner`, `edge_blend` | `edge/{corner,blend}.rs` | same |
| `edge_miter` | `edge/miter.rs`, `edge/meeting.rs` | see "curved corners" |
| `edge_roll`, `edge_remake` | `edge/{roll,ball,remake,pieces}.rs` | same |
| `edge_room`, `edge_refusal` | `edge/{fit,wish,search,narrow,ground,error}.rs` | see "refusals" |
| `chosen` | `chosen.rs`, `pick.rs` | same |
| `heal`, `heal_edge` | `heal.rs`, `heal/{edge,wall,error}.rs`, `level.rs` | same, see "faces that go away" |
| `unround` | `features/{rolled,rims,unround}.rs`, `features/unround/` | same |

Models use these through `bloodcad`: `fillet`, `fillet_each`, `fillet_varying`, `fillet_room`, `chamfer`, `chamfer_from` and
`without_faces`. [docs/edges.md](docs/edges.md) shows them.

### Changed on purpose

- **Curved corners.** Rounds of different sizes, or at any angle, now meet at a sharp corner where one of the edges is curved, as on a round
  post that a wall cuts off beside its axis. Blood refuses these unless the corner is nearly square, since its tools crossed there and left
  up to 0.031 mm too much. Here the wall of each edge goes on past the corner and divides the two tools, so the lower round counts. The
  check that led to the refusal stays
- **Faces are known.** Every triangle that a round or a chamfer leaves has a recorded surface: a chamfer around a circle is a cone, and one
  between flat faces a plane. Slivers of the back of a tool, where a face bends between two facets, belong to the round beside them. Blood
  records none for them and guesses. The points stay the same but for flat pieces that are now one face and need fewer triangles
- **Refusals** name a kind of their own where Blood says "too large" for all: `NeverMeets` for the angle of a chamfer, and a place that
  picks no edge, or several, says which. The largest size that works is looked for in the same order
- **A search ends.** `RollingBall::at` in Blood can run forever where the ball finds no way, and stops here after 30 steps
- The back of a tool is judged by whole patches of the result and not by single triangles, so a step as thin as a facet is no fault

### Faces that go away

`Solid::without_faces` is `remove_faces` of Blood without its last way out: a hole that a groove crosses is closed and drilled again
there. That needs drilling, as `change_edge` does

### Tests of Blood that wait

- Those with shells, hollow parts, sweeps and thread ridges, until these are here: `edge_crumb_tests`, a part of `edge_corner_tests` and
  `edge_feet_tests`
- Those that go through a file and back, until the surfaces of files are here

### Checks

`stress edges FAMILY FIRST COUNT` judges 34 families against exact surfaces: distances to the balls and planes that the shapes are made of,
bounds, and a file read by a second program. Seeds 1 to 12:

| Families | Right | Refused | Wrong |
| --- | --- | --- | --- |
