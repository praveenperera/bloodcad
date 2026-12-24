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
- **A sharp crotch around a tight bend is one curve.** Where an arm leaves a pipe at a flat angle, the ball turns fast at the tip. Blood
  takes that for a corner and builds rounds that are up to 0.8 mm off. Here the ball rolls through, and facets that are coarser than the
  tolerance count with what they do to the place of the ball, so some of these rounds are refused
- **A search ends.** `RollingBall::at` in Blood can run forever where the ball finds no way, and stops here after 30 steps
- The back of a tool is judged by whole patches of the result and not by single triangles, so a step as thin as a facet is no fault

### Faces that go away

`Solid::without_faces` is `remove_faces` of Blood. Its last way out, which closes a hole that a groove crosses and drills it again, is
in [PORTED-topology.md](PORTED-topology.md), as `change_edge` is

### Tests of Blood that wait

- Those with sweeps and thread ridges, until these are here: parts of `edge_corner_tests` and `edge_feet_tests`
- Those that go through a file and back, until the surfaces of files are here

### Checks

`stress edges FAMILY FIRST COUNT` judges 34 families against exact surfaces: distances to the balls and planes that the shapes are made of,
bounds, and a file read by a second program. Seeds 1 to 12, and 1 to 60 for arms, posts on round surfaces and cut posts:

| Shapes | Right | Refused | Wrong | Farthest off, mm |
| --- | --- | --- | --- | --- |
| Posts and bars on a plate | 755 | 13 | 0 | 0.006 |
| Rims, bosses, holes and pockets | 2,136 | 23 | 1 | 0.011 |
| Leaning posts | 465 | 15 | 0 | 0.015 |
| Lids with a dome | 144 | 0 | 0 | 0.027 |
| Feet with several corners | 1,775 | 25 | 0 | 0.007 |
| Feet on slabs with little room | 904 | 896 | 1 | 0.006 |
| Shapes that ask for too much | 459 | 337 | 0 | 0.010 |
| Arms on pipes | 3,913 | 373 | 0 | 0.042 |
| Posts on round surfaces | 162 | 78 | 0 | 0.039 |
| Posts cut off beside their axis | 1,101 | 99 | 0 | 0.018 |

Both wrong ones are the same in Blood. One pocket is right but has a triangle without area once an STL rounds it to 32 bits, and writing the
file is refused. One foot on a slab is refused though it has room. Arms may be off by more than the tolerance, as the pipes have facets of
their own that the ball rolls on.

Both engines side by side, seeds 201 to 224:

| Shapes | Cases | Other points | Other refusal | Refused by Blood | Refused by Rust |
| --- | --- | --- | --- | --- | --- |
| Posts and bars on a plate | 1,536 | 127 | 0 | 20 | 20 |
| Rims, bosses, holes and pockets | 4,320 | 29 | 0 | 44 | 44 |
| Leaning posts | 960 | 10 | 0 | 41 | 41 |
| Feet with several corners | 3,600 | 517 | 3 | 70 | 67 |
| Feet on slabs with little room | 3,600 | 35 | 8 | 1,672 | 1,672 |
| Shapes that ask for too much | 1,152 | 12 | 1 | 679 | 679 |

The other points come from the faces that are known now, and from curved corners. The other refusals are three rounds that Blood does not
build, and sizes that differ in the last places looked at

## Walls, plates and offsets

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `offset`, `offset_layer` | `offset.rs`, `offset/{build,layer,plan,wedge,error}.rs` | same, see "corners in a valley" |
| `offset_slab`, `offset_strip`, `offset_tip` | `offset/{slab,strip,tip}.rs` | same, see "slabs that run through themselves" |
| `offset_solve` | `offset/{fit,levels}.rs`, `level.rs` | same |
| `offset_even`, `offset_proof` | `offset/{even,proof,convex}.rs` | same |
| `shell`, `any_shell`, `wall_*` | `shells.rs`, `shells/{grid,left,level,miss,reach,room}.rs` | same |

Models use these through `bloodcad`: `shell`, `hollow`, `shell_around`, `offset`, `thicken`, `move_faces`, `move_all_faces`, and `any_shell`,
`any_hollow`, `any_shell_around` and `any_offset`, which go over a grid where no exact wall exists. [docs/shells.md](docs/shells.md) shows
them.

### Changed on purpose

- **Corners in a valley.** Where facets of round faces turn a little along one line, as between two balls that overlap, the place at the full
  depth over all of them can lie far to the side. Blood takes it, so the wall is up to 6 percent too thick beside it, or refused. Here such a
  corner goes through the middle of its facets. Corners between flat faces stay as they are
- **Slabs that run through themselves.** A slab that goes twice along one side makes Blood refuse the whole wall. It is parted into halves
  here, like slabs with other folds. 24 of 1,500 random walls are built for that reason
- **Walls know about a grid.** A wall or a round over faces from a grid is no more exact than they are, and one from a grid also counts what
  that had to leave out, so a check that needs it more exact answers `not_clear`
- **Large trees are split another way**, as in the rest of the kernel, so some hulls of many facets come in another order. With the split of
  Blood, 300 of 300 random walls from a grid have the same triangles
- Walls from a grid use the cube root of the kernel. One of 48 steps differs by one unit in the last place for that reason

### Known limits

- The walls of faces that bend by less than 30 degrees meet in a corner without a round, which stands out by up to 4 percent of the thickness.
  Blood does the same
- Rounds at the edges of a layer are free faces. `topology` finds their cylinders, balls and rings from the triangles, and calls them not
  exact

### Tests of Blood that wait

Those with a handle or a pipe from round to oval, which need sweeps and lofts: a part of `offset_even_tests`, `shell_tests`, `any_shell_tests`
and `any_shell_parts_tests`. `faces tilt` waits for drafts

### Checks

`stress shells` builds walls inside, around and on both sides, and looks at places of both surfaces against the distance to the old one. "Any"
may go over a grid, "exact" may not. The last column is the farthest miss as a share of the error that a wall says it can have

| Shapes | Kind | Right | Refused | Wrong | From a grid | Share of the error |
| --- | --- | --- | --- | --- | --- | --- |
| Boxes, balls and cones at random, 500 | any | 1,500 | 0 | 0 | 3 | 0.65 |
| Parts with steps, 300 | any | 300 | 0 | 0 | 0 | 0.02 |
| Parts with steps, 300 | exact | 300 | 0 | 0 | 0 | 0.02 |
| Domes, 300 | any | 300 | 0 | 0 | 0 | 0.37 |
| Domes, 300 | exact | 300 | 0 | 0 | 0 | 0.37 |
| Vases that are turned, 130 | any | 130 | 0 | 0 | 2 | 0.18 |

Vases with smooth sides wait for lofts. Both engines side by side, with the same seeds:

| Shapes | Cases | Same triangles | Other corners in a valley |
| --- | --- | --- | --- |
| Boxes, balls and cones at random | 1,500 | 1,400 | 100 |
| Parts with steps | 400 | 400 | 0 |
| Vases that are turned | 58 | 58 | 0 |
