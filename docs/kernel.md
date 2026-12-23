# Kernel: method, evidence and limits

## Method

The Booleans follow Julian Smith, "Towards robust inexact geometric computation"
(2009). Ties between faces that lie on each other are settled by a tiny imagined
shift. The output is closed by construction, so rounding can move a surface but
not tear it.

A cleaning step then removes specks and slivers. Where pieces of a flat face
overlap, it keeps their outline, cuts it where it crosses itself and fills it
again.

## Booleans

`stress` builds pairs of shapes that tend to break mesh Booleans and runs all
three operations on each pair. Every result is judged four ways:

- The volumes of union, cut and intersection must add up
- About 56 points per pair, most of them close to a surface, must be on the
  right side. This uses solid angles, not the kernel's own test
- The mesh must be closed when it is rebuilt from bare triangles
- `check` reads the STL file and looks for open edges, crossing triangles, and
  folds, where two triangles that share an edge lie on each other

`stress all 10000 3000` and `stress all 20000 3000` give the counts below. "Too
thin" is a sound solid that `to_stl` refuses, because rounding to 32 bits would
fold a wall, a gap or an edge. "Misnamed" is a sound solid with a piece of
surface under the number of another face.

| Family | Shapes | Pairs | Faulty | Refused | Too thin | Misnamed |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `mixed` | Blocks, cylinders, balls, rings at random angles | 6,000 | 0 | 0 | 2 | 0 |
| `turned-grid` | Blocks with shared faces, turned so nothing is exact | 6,000 | 0 | 1 | 1 | 15 |
| `nearly-flush` | Shared faces that miss by 1e-13 to 1e-3 mm | 6,000 | 1 | 0 | 2 | 10 |
| `touching` | Contact at a corner, an edge, a face or a tangent | 6,000 | 0 | 0 | 0 | 3 |
| `thin` | Slabs, rods and wedges down to 0.001 mm | 6,000 | 0 | 0 | 1 | 0 |
| `curved` | Equal cylinders, balls and rings on or through each other | 6,000 | 0 | 0 | 2 | 0 |
| `echo` | A shape and its copy, turned by up to 1 degree and moved by up to 0.1 mm | 6,000 | 1 | 18 | 230 | 0 |
| `scale` | Sizes from 0.1 to 300 times, up to about 10 m from the origin | 6,000 | 0 | 0 | 2 | 0 |

**A damaged result is an error, not a solid.** After each operation the kernel
looks for triangles that pass through each other or fold back onto a neighbor,
and fails with `Tangled`. That takes about 30% of the time of the Boolean. In
the runs above it refused 19 pairs. With the test switched off, the judge finds
the same 19 damaged.

Two faulty results got through. Their triangles cross by about 0.00002 mm, the
size below which the test does not look. A finer test would refuse sound solids. No
result had a wrong volume, a point on the wrong side or an open mesh. The pairs
are built to be hard, so ordinary parts should do better, but that rate has not
been measured.

**Face numbers.** The judge picks 24 spots on each result and looks for the input
face that each one names. In 47,972 of the 48,000 pairs every spot lay on its
face, 0.00003 mm off at most. In the other 28 two flush faces, equal only up to
rounding, folded over each other. The kernel then fills both as one patch, and
the border between them moves. The surface itself is right.

Run `check FILE.stl` on every part before printing it.

## Drawings

A drawing Boolean cuts all curves where they meet, counts how often each operand
goes around both sides of every piece, and joins the pieces that lie between
inside and outside. An offset is the same with a band along every edge.

`stress drawings` makes pairs of drawings and runs join, cut, common, both
offsets and both corner cuts on each. It compares areas, checks about 38 points
per pair by summing angles, and lets `check` read the file of every solid. This is
`stress drawings all 30000 3000`:

| Family | Drawings | Pairs | Faulty |
| --- | --- | ---: | ---: |
| `grid` | Blocks and round bars on a common grid | 3,000 | 0 |
| `turned` | The same, turned so nothing is exact | 3,000 | 0 |
| `flush` | Shared edges that miss by 1e-10 to 0.1 mm | 3,000 | 5 |
| `walls` | Frames with walls from 0.4 to 0.6 mm | 3,000 | 0 |
| `sizes` | Large and small shapes in one drawing | 3,000 | 1 |
| `bent` | Ellipses, dented polygons and smooth curves | 3,000 | 2 |

In all 8 a step failed with an error, though a result exists. Most have a strip or
an arc far thinner than a printer can show. No area and no point was wrong, and no
solid was damaged. Besides these, 748 results were refused because outlines met in a
single corner.

## Limits

- **Curves are facets.** The default is within 0.01 mm. There are no exact
  curved solids, no NURBS and no STEP
- **Details below 0.00002 mm are removed.** Walls and gaps close to that size
  are what `Tangled` and `FoldedTriangles` refuse most often
- **Coordinates end at 1 km from the origin.** Stay far below. An STL file holds
  32-bit numbers, so at 1 m a coordinate moves in steps of 0.00006 mm
- **A result that touches itself** along an edge or at a point is a valid solid
  here, but `to_stl` refuses it, because the file cannot express it. That
  happened for 677 results above, mostly for `turned-grid`
- **Holes that nearly touch** are compared as facets. Curves that cross by less
  than the chord can pass in a `Profile`. A sweep with a finer tolerance then
  fails with `SelfCrossing`
- **Flat ellipses** turn faster than the tolerance says at their two tips. The
  chord holds everywhere
- **A drawing with a strip thinner than about 0.01 mm** can be refused with
  `SelfCrossing`, as the facets on both sides would cross
- **`loft`** needs the same number of edges in every section and refuses
  sections in the wrong order. A loft twisted until its walls pass through each
  other fails with `Tangled`
- **`chamfer_edge` and `fillet_edge`** handle one straight convex edge between
  two flat faces
- **`Loop.inset`** keeps every edge, and refuses when one would vanish or a sharp
  corner touches an arc. `Drawing.offset` has neither limit
- **`Sketch`** solves up to a few dozen points numerically, starting from a guess
- **The test for crossings** misses surfaces that cross at nothing but edges and
  corners, and crossings below 0.00002 mm
- **`check`** does not report overlaps along shared planes in a single file.
  `check parts` does, for named parts, by looking 0.0002 mm below seven spots of
  every triangle. A thinner overlap, or one that misses all spots, stays unseen
- **Large meshes are slow to make.** A cylinder with 40,000 triangles takes about
  2 seconds in a release build

## Speed

On a 16-core desktop processor with other work running, in a release build:

| Step | Time |
| --- | ---: |
| Build and check the bassinet, 12 Booleans, 6,740 and 1,680 triangles | 0.13 s |
| 24,000 stress pairs with their judge, on all cores | 25 s |

Tested on Linux x86-64 only.
