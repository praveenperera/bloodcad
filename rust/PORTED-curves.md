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
- **A round goes on around the blunt end of a thread ridge.** Blood refuses it. The corner is one of the curved corners above, and at 110
  places in it the round is less than 0.015 mm off the lower of both balls
- **An edge ends where one of its two faces ends**, and so do faces that are moved, opened or thickened. Blood goes on over every bend of
  less than 20 degrees, also onto another flat face. In a part from a file, whose faces are not known, it stays that way. Rims with 18 or
  more flat walls get exact corners for that reason, and a fifth of the triangles. Walls and offsets still take one corner point for both
  faces there, as Blood does. A thin fan between them made more of the random walls fail
- **Wide corners.** A ball in the corner of three faces can leave an edge at a place behind the corner, as beside the cut corner of a cube.
  Blood refuses that. Here the tool goes on from there to where the edge begins. Of 590 random convex bodies and their cavities, 309 were
  refused for that reason and 1 is now, and all others match their exact bounds in 400 directions
- **A search ends.** `RollingBall::at` in Blood can run forever where the ball finds no way, and stops here after 30 steps
- The back of a tool is judged by whole patches of the result and not by single triangles, so a step as thin as a facet is no fault

### Faces that go away

`Solid::without_faces` is `remove_faces` of Blood. Its last way out, which closes a hole that a groove crosses and drills it again, is
in [PORTED-topology.md](PORTED-topology.md), as `change_edge` is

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
- **Chosen faces end at an edge**, see "an edge ends" above
- Walls from a grid use the cube root of the kernel. One of 48 steps differs by one unit in the last place for that reason

### Known limits

- The walls of faces that bend by less than 30 degrees meet in a corner without a round, which stands out by up to 4 percent of the thickness.
  Blood does the same
- Rounds at the edges of a layer are free faces. `topology` finds their cylinders, balls and rings from the triangles, and calls them not
  exact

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
| Vases, 295 | any | 295 | 0 | 0 | 6 | 0.79 |
| Vases, 98 | exact | 98 | 0 | 0 | 0 | 0.18 |
| Pipes from round to oval, 300 | any | 300 | 0 | 0 | 2 | 0.54 |
| Pipes from round to oval, 100 | exact | 100 | 0 | 0 | 0 | 0.41 |
| Handles, 300 | any | 300 | 0 | 0 | 7 | 0.26 |
| Handles, 100 | exact | 98 | 2 | 0 | 0 | 0.26 |

Blood refuses the same two handles. Both engines side
by side, with the same seeds:

| Shapes | Cases | Same triangles | Other corners in a valley |
| --- | --- | --- | --- |
| Boxes, balls and cones at random | 1,500 | 1,400 | 100 |
| Parts with steps | 400 | 400 | 0 |
| Vases | 295 | 295 | 0 |
| Pipes from round to oval | 300 | 300 | 0 |
| Handles | 300 | 193 | 0 |

The other 107 handles have a round at each flat end, which is a face with a name here. Their points are at most 1e-8 mm apart, and one of the
walls has three points more.

## Sweeps, lofts, springs and threads

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `curve_space`, `curve_function` | `wire.rs`, `wire/{curve,function}.rs` | same |
| `sweep_path`, `sweep_stations` | `sweep/{along,stations,outline}.rs` | same |
| `sweep_frames`, `sweep_laws` | `sweep/{frames,laws,guides}.rs` | same |
| `sweep_bends` | `sweep/bent.rs` | same |
| `sweep_wall` | `sweep/wall.rs`, `sweep/wall/*.rs` | same |
| `sweep_extrude` | `sweep/prism.rs` | same |
| `sweep_loft`, `sweep_match`, `sweep_rings` | `sweep/{shaped,smooth,shares,rings}.rs`, `sweep/rings/meeting.rs` | same |
| `sketch_loft`, `sketch_nest`, `sketch_walls`, `sketch_round` | `sheet/{lofts,nest}.rs`, `sweep/{joined,round}.rs`, `around.rs` | same |
| `loft_bulge` | `bulge.rs`, `flat_hull.rs` | same |
| `sketch_draft` | `sheet/{punch,drafted}.rs` | same |
| `sweep_until` | `sheet/until.rs` | same |
| `sweep_pipe` | `pipe.rs` | same, see "rounded pipes" |
| `sweep_spring` | `spring.rs`, `spring/{coil,compression,hook}.rs` | same |
| `thread` | `sweep/screw.rs` | same |
| `draft` | `offset/draft.rs` | same |
| `hull` | `hull.rs`, `hull/sums.rs`, `flat_face.rs` | same |
| `lap` | `lap.rs`, `lap/{cover,layer}.rs` | same |

Models use these through `bloodcad`: `Drawing::{sweep, extrude_shaped, extrude_beveled, extrude_to}`, `Solid::{sweep_between, loft, punch,
draft, pipe, rounded_pipe, threaded_rod, thread_cutter, thread_ridge, hull, hull_of_points, grown_by, polyhedron, halved, split_lap}`,
`Wire::{bent, helix, along, tangent_arc}`, `CompressionSpring`, `ExtensionSpring` and `TorsionSpring`. [docs/sweeps.md](docs/sweeps.md) and
[docs/springs.md](docs/springs.md) show them.

### Changed on purpose

- **Rounded pipes.** The rounds in the crotches have a face each, so a flat end is one face and has fewer triangles. Points differ by at most
  8e-12 mm, 12 of 29,435 in two pipes
- **Free walls are known.** Along a helix or a free curve the walls are on record as free surfaces, unless they are flat. `topology` looked
  for cylinders in all of their facets, which took 5.7 s for a coil of 33,000 triangles and takes 2 ms now
- **Rings lean over beside sharp corners.** Blood leaves the rings out that the miter reaches past, so its walls run straight over that
  stretch, up to 0.54 mm off whatever tolerance is asked for. Here the rings turn by and by from square to the miter. Bars that have no room
  for that are refused, and others that Blood refuses are built
- **Outer corners that grow blunt.** Where the outline changes along the path, a corner that needs a round at one stop may need none at the
  next one. The wall follows both, where Blood gives one that is too thick
- **`Bending` turns evenly between bends.** On straight stretches it has no bend to look at, and jumped there from one to the next
- **A thread ridge with too many steps is refused** with `TooFine`. The check of Blood for that comes after the work and never answers
- **Refusals say what was missed.** `FacesMissed` of a lap, `Degenerate` for a polyhedron with too few points or faces, `TooLarge` for a
  bevel. A lap that runs out of its budget says so and does not claim that the tongue cannot follow the wall
- A hand is `Hand` and not a flag, a lap has its three gaps in `LapGaps`, and options are structs with the values of Blood as defaults
- **A thread cutter is in step with its rod.** The cutter of Blood reaches past its hole by 1% of the pitch and takes its groove along, so one
  flank loses that much of the gap, and more goes to the facets. A fine thread touched its rod. Here the groove stays where the rod has it,
  and the facets of the cutter lie around the true thread, so half of the clearance is left between all flanks
- **Refusals name limits that work.** The length of a piece between two sharp corners was 0.1% too short to be taken. Where several bends or
  pieces are refused, the radius or length is enough for all of them. The pitch at which the coils of a spring
  touch took the neighbor for a straight wire, which was up to 0.2% of the wire too little for a coil hardly wider than it
- **Smooth sweeps with equal outlines.** Blood divides by how far two outlines are apart to find the rings between them. For equal ones that is
  the rounding of the last digits, so most of these sweeps were refused with `TooFine`

### Known limits

- **The inner side of a sharp corner.** Of 152 random bars that twist or change their size 148 are within 0.03 mm of a build that is ten times
  finer, and the worst is 0.1 mm off. The walls of a tube there are as thick as asked, measured to the two faces that meet at the miter. To
  the nearest point of the inner surface it can be up to 0.28 mm more, never less
- **`Bending` through an inflection** turns over there, as the bend does. The walls of random paths are 0.07 to 0.38 mm off at such places
- Sweeps, lofts and punches do not record the surfaces of their walls. `topology` finds them from the triangles and calls them not exact

### Checks

`stress sweeps` compares volume, sections, walls and openings with what the options say. A refusal has to name a place, and the size that it
names has to work. Blood gives the same three numbers for ducts, necks, tight bends, springs and both kinds of pipes. Its sweeps are 1,196
right and 304 refused. The last three rows are judged in Rust only

| Shapes | Seeds | Right | Refused | Wrong |
| --- | --- | --- | --- | --- |
| Sweeps | 1,500 | 1,194 | 304 | 2 |
| Ducts | 300 | 281 | 19 | 0 |
| Necks | 2,000 | 1,423 | 577 | 0 |
| Bends that are too tight | 1,000 | 1,000 | 0 | 0 |
| Springs | 600 | 593 | 7 | 0 |
| Pipes with branches | 400 | 400 | 0 | 0 |
| Pipes with round crotches | 100 | 97 | 3 | 0 |
| Outlines that follow guides | 1,500 | 1,157 | 343 | 0 |
| Lofts | 1,500 | 1,322 | 178 | 0 |
| Outlines that change | 1,500 | 1,004 | 493 | 3 |

The five wrong ones are walls beside a sharp corner that are 0.12 to 0.26 mm thicker than asked, by the distance to the nearest point. That is
the known limit at the inner side of such a corner, and none is too thin. Nine sweeps and nine changing outlines that Blood builds are
refused here, as the corner leaves the rings no room, and 9 and 47 that it refuses are built.

Both engines side by side, by `stress digest sweeps` and `stress digest made`. Before the three changes at corners and bends above, lofts,
guides, changing outlines, sweeps, ducts, necks and bends gave 4,577 results, solids and refusals among them, and all were the same. With
them, 400 tight bends, 300 necks and 16 ducts still are. Of 580 sweeps and changing outlines 231 are the same, 198 have the same triangles
under other face numbers, and 151 differ. And

| Shapes | Seeds | Results | Different |
| --- | --- | --- | --- |
| Prisms that twist, scale and lean | 600 | 1,200 | 0 |
| Holes from drawings | 600 | 600 | 0 |
| Prisms up to a surface | 600 | 600 | 0 |
| Threads, cutters and ridges | 600 | 1,800 | 0 |
| Drafts | 600 | 600 | 0 |
| Laps | 400 | 774 | 0 |
| Hulls and sums | 200 | 1,199 | 0 |
| Paths | 400 | 1,200 | 0 |
| Springs | 300 | 300 | 0 |
| Pipes with branches | 100 | 100 | 0 |
| Pipes with round crotches | 4 | 4 | 2, see "rounded pipes" |

Trees are split another way here, see above. These runs used the split of Blood, which changes the order of facets and nothing else

## Sketches, shadows and scanned outlines

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `sketch` | `sketch.rs`, `sketch/solve.rs` | see "rules" |
| `sketch_shadow` | `shadow.rs`, `drawing/seen.rs` | same method |
| `sketch_wire`, `Sheet.wires`, `Solid.sheet` | `sheet/wires.rs` | same method |
| `path_noisy` | `path/noisy.rs`, `path/noisy/{band,beziers}.rs` | same method. Of 900 random rows of points 717 come out bit for bit, the others within 3e-10 mm |
| `path_text` | `path/svg.rs` | same |

Models use these through `bloodcad`: `Sketch`, `SketchRule`, `Solid::{shadow, outline}`, `Wire::{area_inside, near_points, ring_near_points}`,
`Loop::near_points`, `Path::near_points` and `Drawing::svg_path`. [docs/sketches.md](docs/sketches.md) shows them.

### Changed on purpose

- **Rules of a sketch are values.** `SketchRule` has a case for each rule, and a conflict gives back the rule that is farthest from being met
