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

`stress all 10000 3000` and `stress all 20000 3000` give the seeds below. They
were not used to find the faults fixed so far.

| Family | Shapes | Pairs | Faulty |
| --- | --- | ---: | ---: |
| `mixed` | Blocks, cylinders, balls, rings at random angles | 6,000 | 2 |
| `turned-grid` | Blocks with shared faces, turned so nothing is exact | 6,000 | 0 |
| `nearly-flush` | Shared faces that miss by 1e-13 to 1e-3 mm | 6,000 | 5 |
| `touching` | Contact at a corner, an edge, a face or a tangent | 6,000 | 0 |
| `thin` | Slabs, rods and wedges down to 0.001 mm | 6,000 | 1 |
| `curved` | Equal cylinders, balls and rings on or through each other | 6,000 | 2 |
| `echo` | A shape and its copy, turned by up to 1 degree and moved by up to 0.1 mm | 6,000 | 250 |
| `scale` | Sizes from 0.1 to 300 times, up to about 10 m from the origin | 6,000 | 1 |

**A Boolean can return a damaged solid without an error.** That happened in 258
of these 48,000 pairs, about 1 in 190. 255 have folds only, and 3 also have
crossing triangles. In 3 more pairs the STL writer refused the result because of
a flat triangle. No result had a wrong volume, a point on the wrong side or an
open mesh. The pairs are built to be hard, so ordinary parts should do better,
but that rate has not been measured.

Run `check FILE.stl` on every part before printing it.

## Limits

- **Curves are facets.** The default is within 0.01 mm. There are no exact
  curved solids, no NURBS and no STEP
- **Details below 0.00002 mm are removed.** Walls and gaps close to that size
  can come out folded, which is what most `echo` faults are
- **Coordinates end at 1 km from the origin.** Stay far below. An STL file holds
  32-bit numbers, so at 1 m a coordinate moves in steps of 0.00006 mm
- **A result that touches itself** along an edge or at a point is a valid solid
  here, but `to_stl` refuses it, because the file cannot express it. That
  happened for 1,832 results above, mostly for `curved`
- **Holes that nearly touch** are compared as facets. Curves that cross by less
  than the chord can pass in a `Profile`. A sweep with a finer tolerance then
  fails with `SelfCrossing`
- **Flat ellipses** turn faster than the tolerance says at their two tips. The
  chord holds everywhere
- **`loft`** needs the same number of edges in every section and refuses
  sections in the wrong order. A strongly twisted loft can still cross itself
  without an error
- **`chamfer_edge` and `fillet_edge`** handle one straight convex edge between
  two flat faces
- **`Loop.inset`** moves lines and circular arcs, and refuses when an edge would
  vanish or a sharp corner touches an arc
- **`Sketch`** solves up to a few dozen points numerically, starting from a guess
- **`Mesh.to_solid`** does not search for triangles that pass through each other
- **`check`** does not report overlaps along shared planes in a single file.
  `check parts` does, for named parts, by looking 0.0002 mm below seven spots of
  every triangle. A thinner overlap, or one that misses all spots, stays unseen
- **Large meshes are slow to make.** A cylinder with 40,000 triangles takes about
  2 seconds in a release build

## Speed

On a 16-core desktop processor with other work running, in a release build:

| Step | Time |
| --- | ---: |
| Build and check the bassinet, 12 Booleans, 6,740 and 1,648 triangles | 0.13 s |
| 24,000 stress pairs with their judge, on all cores | 25 s |

Tested on Linux x86-64 only.
