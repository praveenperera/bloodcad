# Kernel: method, evidence and limits

## Method

Booleans follow Julian Smith, "Towards robust inexact geometric computation"
(2009). They only test which side of a line or plane a vertex lies on. Each
predicate's answer is exact: floats decide clear cases, and exact expansion arithmetic
(Shewchuk, 1997) decides close ones. No two answers can contradict each other, so the
result stays closed and non-self-intersecting, up to final coordinate rounding.

Coplanar faces have no intersection line. Before evaluating predicates,
vertices of the first solid therefore shift by 0.000001 mm along their
normals—outward for union, inward for cut and intersection. Faces that are flush up to
rounding then lie cleanly on one side of each other, while output coordinates still come
from the original solid.

A result can still have a flaw, so the kernel looks at every one. A flaw that one of the solids already had does
not count, since no shift takes it away. If the kernel finds a new flaw, it tries again with
another shift, and stops at the first result without one:

- **A vertex where blocks meet from all sides** has no single direction that points outward
  for every incident face. It is held fixed, and then shifted the opposite way
- **The shift is 0.00002 mm.** Two faces that nearly meet then count as one. No face moves farther than
  that, so walls and gaps that a file can hold stay. This happens only when a file cannot hold any
  result so far, and not when surfaces would then cross along their edges
- **The second solid shifts instead of the first.** A solid that touches itself along an edge
  passes through itself there when it grows. Flush faces then belong to the second solid, so
  the kernel does this only when there is no other result that a file can hold

The flaws are, from the mildest to the worst: surfaces that pass through each other by so little that every
file takes them, triangles that lost the border between two faces, results that a file holds only where they
are and maybe not after a move, and walls, gaps and edges too thin for a file. When every shift leaves one,
you get the solid with the mildest flaw, or `Tangled` when no result was sound.

A cleanup pass then removes specks and slivers below 0.00002 mm, and separate pieces that are thinner than that all
over. It also removes loose crumbs and needles thinner than 0.0002 mm that ended up inside of the material, and
hollows like that in the open. Where pieces of a flat face overlap, it extracts their outline, splits self-intersections, and
retriangulates. Cleanup can damage a wall roughly as thin as a speck; when the
kernel detects that, it retries with a speck threshold of 0.000002 mm and then 0.0000002
mm.

**Large parts and small tools.** Only the triangles next to the other solid, and those above or
below it, go through these steps. All others are copied, in the same order. The result is the
same as when all of them take part, corner for corner. This is why a triangle can be left out:

- **It cannot meet the other solid.** Its box, with room for the tiny move above, lies outside
  the space over or under the box of that solid. So no edge crosses it, and it stays or goes as
  a whole. A triangle whose corners all lie on one line is never left out, because rounding
  decides which way it faces.
- **It is known to be clean and sound.** A solid that a Boolean returns remembers that all its
  repairs came to an end and that the search for crossings, folds and films found nothing. It does so
  with a digest of its points, triangles and face numbers, so any change of them ends it. A
  repair looks only at the triangles around the corners of a triangle and of its neighbors. So
  every triangle that is new, or has a new one there, gets another look, and all others would
  get the same answer. The search for crossings, folds and films takes every new triangle
  against everything near it, old or new. Two old triangles have not moved, so they have passed.

A solid does not count as clean while a place in it is so close to a limit that rounding could
decide it another way. Moving a solid, giving its faces other numbers or reading it from a file
has the same effect. The next Boolean then looks at all of it once more.

## Faces that should meet

`1.1 + 0.6` and `1.7` differ in the last bit, so a post can miss the block beneath
it by 0.0000000000000002 mm. Because of the perturbation above, faces closer than 0.000001
mm count as meeting in all three operations, rotated or not, regardless of how
their coordinates were computed or which solid comes first.

A gap or wall between 0.000001 and 0.00002 mm is thinner than a file can hold, so it usually goes away too.
A wider one stays, but where new edges end less than 0.0001 mm apart, cleanup can take away a spot of it up to
0.00006 mm thick. The result is then exact for the input numbers, though it may not match what you
intended: a union of two separate bodies, or a hole with an invisible skin
across its floor. Check when a part must come out as one body:

- `union(base, post)?.shell_count()` counts separate shells
- `fit(base, post)` returns `Apart { gap }` (in mm) when they do not
  meet, `Overlaps`, or `Unclear` for bare contact

To be safe, overlap parts slightly before joining them, and extend cutting tools past
the faces they open.

## Booleans

`stress` builds pairs of shapes that tend to break mesh Booleans and runs all
three operations on each pair. Every result is judged five ways:

- The volumes of union, cut and intersection must add up
- About 56 points per pair, most of them close to a surface, must be on the
  right side. This uses solid angles, not the kernel's own test
- The mesh must be closed when it is rebuilt from bare triangles
- `check` reads the STL file and looks for open edges, crossing triangles,
  folds, where a surface lies on itself, and walls without thickness
- No film may be left: two flat faces back to back, less than 0.000001 mm apart over
  a width of 0.01 mm or more

`stress all 10000 3000` and `stress all 20000 3000` give the counts below. "Too
thin" is a sound solid that `to_stl` refuses, because rounding to 32 bits would
fold or flatten a wall, a gap or an edge. "Misnamed" is a sound solid with a piece of
surface under the number of another face.

| Family | Shapes | Pairs | Faulty | Refused | Too thin | Misnamed |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `mixed` | Random shapes at random angles | 6,000 | 0 | 0 | 0 | 0 |
| `turned-grid` | Blocks on one grid, turned so nothing is exact | 6,000 | 0 | 0 | 0 | 0 |
| `nearly-flush` | Faces 1e-3 to 1e-13 mm apart | 6,000 | 0 | 0 | 0 | 0 |
| `touching` | Contact at a corner, an edge, a face or a curve | 6,000 | 0 | 0 | 0 | 0 |
| `thin` | Needles, sheets and wedges down to a micron | 6,000 | 0 | 0 | 0 | 0 |
| `curved` | Round shapes that share an axis, a radius or a center | 6,000 | 0 | 0 | 0 | 0 |
| `echo` | A shape and its own copy, moved or turned by almost nothing | 6,000 | 0 | 0 | 76 | 0 |
| `scale` | Tiny and huge shapes, and shapes far from the origin | 6,000 | 0 | 0 | 0 | 0 |
| `corner` | Blocks that meet in one corner from all sides, against others that miss them by almost nothing | 6,000 | 0 | 0 | 0 | 0 |

### Too thin for a file

STL and 3MF files store 32-bit floats, with rounding steps up to
0.00006 mm within one meter of the origin. Rounding can collapse a thin wall,
gap, or wedge, causing a slicer to drop it or fill the wrong side. `to_stl` and
`print` therefore refuse a surface that collapses onto itself:

- Two triangles fold onto each other across a shared edge, and both are more than 0.01 mm high
- Two opposing faces lie back to back over a place more than 0.01 mm wide, even if they are not neighbors. A place may
  consist of many triangles beside each other. Narrow places with a gap between them do not add up
- A lower triangle can look like a fold in a valid part. Rounding can flip one below 0.00003 mm in any
  direction, and a sliver along a sharp edge is close to its neighbor however far the edge is open. So these count only
  if the surface also comes that close to itself over more than 0.01 mm

A wedge sharper than 0.1 degrees may pass or fail depending on its triangulation. Nearly all
refused results come from cutting a shape with a copy that is turned by less than 0.01 degrees. What is left really is a
film of 0.00005 to 0.0005 mm, so the refusal is right. The others are crescents that end in a tip about as thin. `check` detects folds by the same rule in its own code.

`check` also finds bodies in one file that overlap with their sides in the same planes, such as two boxes where one starts
0.01 mm before the other ends. Their triangles meet only along edges, as they do when bodies touch. So `check` counts how
often the surface goes around the space next to such a line, and more than once is a crossing. It names one place. In a file that is not
closed it skips this, since an open surface goes around nothing.

`check` also detects zero-thickness walls between two surfaces (such as a cavity
reaching an outer face) and reports their location. Touching bodies look identical
at the surface itself, so `check` probes slightly further: empty space on both sides is a
zero-thickness wall, while material on both sides is benign contact. Where other bodies cover
part of such a wall, the uncovered portion still counts. Two touching bodies that are both thinner
than about 0.0001 mm are also flagged as a zero-thickness wall.

`to_stl`, OBJ files, `print` and `Mesh.to_solids` refuse the same walls by one rule of their own: two faces back to back,
closer than a file can tell (0.00002 mm, or the step between two numbers across the wall far from the origin), over more than 0.01 mm of width, between two surfaces
of one body. They look at each body alone, so a body that covers such a wall does not help there.

### A damaged result is an error, not a solid

After each operation the kernel
checks for triangles that intersect each other or fold back onto a neighbor,
failing with `Tangled` if retrying cleanup with a finer speck does not fix it. It also
refuses a skin: two opposing faces less than 0.000001 mm apart
over a width of 0.01 mm or more. A skin barely affects volume, so only an explicit search
catches it. A wedge tip is equally thin, but its sides diverge, so it passes.

### Multi-step parts

Individual Booleans can succeed and still
leave a flaw when a third operation lands on their faces. `stress arrays` tests such
parts: pockets, posts, ribs, and holes ending flush with earlier faces, in any
order, sequentially or pre-unioned, axis-aligned or rotated, with coordinates
computed three different ways to vary trailing bits. Volume, surface area, and closed-shell count
are checked independently on a voxel grid. Results for `stress arrays all 1 10000`:

| Family | What | Steps | Parts | Wrong | Refused |
| --- | --- | ---: | ---: | ---: | ---: |
| `pockets` | A room in a block, and pockets flush with its sides and floor | 55,985 | 10,000 | 0 | 0 |
| `bosses` | Posts and ribs that touch the sides of a room | 47,687 | 10,000 | 0 | 0 |
| `bores` | Round holes flush with the floor of a room | 55,985 | 10,000 | 0 | 0 |
| `blocks` | Blocks joined, cut and kept in any order | 37,686 | 10,000 | 0 | 0 |

### Face numbers

The judge picks 24 spots on each result and looks for the input
face that each one names. A spot counts as misnamed when it lies more than 0.0001
mm from that face, or looks another way and is wider than that. The surface itself
is right in these cases. They come from flush faces, equal only up to rounding, that folded over
each other. The kernel fills both as one patch, and the border between them can
move. The kernel notices when a new triangle covers more than one face, and tries another shift.

### With nothing left out

`stress chains` makes the three Booleans of each pair above, and then
joins, cuts and intersects the first solid eight times with a few such tools, which come back
again and again. It also plants triangles whose corners all lie on one line, and joins and cuts
that part with small blocks. Each step runs twice, once as always and once with nothing left
out, and both have to give the same corners, triangles and face numbers. In
`stress chains all 500000 1500` and `stress chains all 2000000 6000` they did in all 1,350,000
steps. `stress cuts ball 998 200` does the same with 200 pits, one after the other, in a ball of
997,002 triangles, and `stress cuts lattice 997 200` in a lattice of 999,312. No cut differed.

`blood run tests.main -- both-ways` does this for the Booleans inside the other features. It copies the
code, turns on `BOTH_WAYS` in `cad/boolean.blood`, and runs the tests of `cad`, `kit` and `stress` and
some of the campaigns below: skins, sweeps, pipes, springs, pockets, grilles, shadows and fewer triangles.
A normal build has no trace of it. Add `cad`, `kit`, `stress`, `features` or `simplify` to run only those parts. It takes a
few times as long as the same work without it, so a whole run of the checks leaves it out.

### Fewer triangles

`stress simplify all 1000 180` takes triangles away from solids of
these families and from fields made of them, each within a random distance. Code that
shares nothing with the search measures how far the surfaces are apart in both
directions, and `check` reads each file. 4,978 solids went from 21,622,840 to 4,889,958
triangles, with no fault. `stress simplify gaps` puts two bodies 0.05 to 0.8 mm apart and
allows up to four times that distance. Of 8,000 gaps, none lost more than half of its width.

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
| `flush` | Shared edges that miss by 1e-10 to 0.1 mm | 3,000 | 0 |
| `walls` | Frames with walls from 0.4 to 0.6 mm | 3,000 | 0 |
| `sizes` | Large and small shapes in one drawing | 3,000 | 1 |
| `bent` | Ellipses, dented polygons and smooth curves | 3,000 | 0 |

In the one, `to_stl` refused a solid that has arcs of 0.002 mm on a part of 400 mm. No area and no
point was wrong, and no solid was damaged. Besides this, 745 results were refused, nearly all because
outlines met in a single corner, and a few because a wall or neck was thinner than 0.0001 mm.

`stress strokes` opens the capitals and digits of a bold font: it shrinks each
letter by 20 distances up to 1.97 mm, grows it again and takes the result away
from the letter. All 720 cases come out right, and `Drawing.thin_parts` finds
something exactly where `Drawing.widths` measures a stroke that is too thin. In 63
cases two parts that are cut off meet in a corner of the letter, so `cut` refuses
them and `cut_parts` returns them one by one.

`stress grilles 71` cuts 5,041 holes into a plate, once as a honeycomb and once
with round holes of twelve sides. Both come out as one sound solid of the right
volume. With the standard tolerance, a plate with 5,041 round holes of 3 mm has
988,048 triangles.

`stress plates all 0.01 8` lays plates and walls over blocks, rods, cones, tubes, steps,
domes, balls, rings, bent pipes and leaning sides, outside and inside, from 0.5 mm to
more than their smallest side. It compares each volume with a formula and lets `check` read
the file. A plate that does not fit has to be refused. All of them come out right, also with
the coarse tolerance `0.1 15` and the fine one `0.003 4`. Where a round turns over before the full
depth, as deep in a dome, a plate may be refused, but it is never wrong.

`stress hollows any|exact vases|domes|pipes|handles|steps 1 100` puts walls of 0.8 to 3 mm in and around parts that
people print: vases, boxes with a dome, pipes from round to oval, handles and walls over open steps. It
measures each wall itself, between its corners too. One that is off by more than 0.05 mm is wrong, and on a grid the
error that comes with the wall may be added. `any` calls `any_shell` and the calls like it, `exact` calls `shell` and
those like it. Of 1,500 parts with `any`, 1,481 walls were exact and 16 came from a grid, 10 of them for
handles. Three seeds gave no vase. Two exact walls were 0.052 mm too thick along a line, at the tip of an oval pipe
much sharper than its wall. Nineteen of 20 took less than 5 s. Fifteen took more than 10 s, four of them
large vases on a grid with 29 to 93 s.

`stress pockets` cuts one drawing of each pair into a block with walls that lean
by 0.0001 to 40 degrees. It compares the volume with the offsets of the drawing at 40
depths and lets `check` read the file. In `stress pockets all 50000 3000` none of
18,000 was faulty: 14,567 had the right volume and a clean file, and 2,947 were
refused because they close up, come apart or have a short wall beside a cut
corner. For 486 the drawing touches itself at one of the depths, so there was
nothing to compare with.

`stress skins` raises, engraves or cuts such a drawing on the wall of a tube, a funnel
or a hollow ball, outside or inside and turned any way. It compares the volume with
integrals along the outline, which share no code with the walls, and lets `check` read
the file. In `stress skins all 1000 3000` none of 9,000 had a wrong volume or a bad
file: 8,839 were right, and 135 seeds gave no drawing. The other 26 were refused with
`AreasMeet`. In 24 of them two areas lie closer than 0.02 mm, or an outline has a notch
with no angle at its tip. The other two are one frame of 0.1 mm that could have worked.

`stress outlines` lofts random drawings on planes turned any way. Half of them go to a smaller
copy that is drawn from other corners, the other way around, with its holes in another order
or on a plane that looks back, which has to give an exact frustum. The others go from a star to
another star, an ellipse or a rounded rectangle. There the volume has to be that of walls the
test makes itself, after it has tried 1,440 turns for the shortest. In `stress outlines all
10000 5000` all of the 9,431 pairs that could be drawn were right and had a clean file.

`stress shadows all 200000 6000` looks at 54,000 random pairs of solids from a random side. It tries 300 points
around each shadow against every triangle, and reads the file of a plate cut from it. Of the 16 million points
none was wrong. 3 shadows were refused with `Unclear`, all of two copies of one solid that lie almost on each other.

## Limits

- **Curves are facets.** The default is within 0.01 mm. There are no exact
  curved solids and no NURBS. A STEP file that is written has the same facets
- **Details below 0.00002 mm are removed.** Walls and gaps close to that size
  are what `Tangled` and `FoldedTriangles` refuse most often
- **Coordinates end at 1 km from the origin.** Stay far below. An STL file holds
  32-bit numbers, so at 1 m a coordinate moves in steps of 0.00006 mm
- **A result that touches itself** along an edge or at a point is a valid solid
  here, but `to_stl` refuses it, because the file cannot express it. That
  happened for 768 results above, mostly for `turned-grid`
- **Holes that nearly touch** are compared as facets, and as curves only when the
  facets cross. So curves that cross by less than the chord can pass in a
  `Profile` where their facets do not. A sweep with a finer tolerance then fails
  with `SelfCrossing`
- **Flat ellipses** turn faster than the tolerance says at their two tips. The
  chord holds everywhere
- **A strip between curves thinner than the chord** gets up to 32 times as many
  facets as the tolerance asks for, which is enough down to about 0.0001 mm. Below
  that it can be refused with `SelfCrossing`. A twisted strip needs a tolerance finer
  than it is thick, or it fails with `Tangled`
- **`loft`** needs the same number of edges in every section and refuses
  sections in the wrong order. A loft twisted until its walls pass through each
  other fails with `Tangled`
- **Edges, shells, sweeps and other features** have limits of their own in
  [features.md](features.md)
- **`Loop.inset`** keeps every edge, and refuses when one would vanish or a sharp
  corner touches an arc. `Drawing.offset` has neither limit
- **`Sketch`** solves up to a few dozen points numerically, starting from a guess
- **Booleans** do not see surfaces of one solid that cross at nothing but edges and corners. `Solid.self_crossing`
  does, and every other operation that can bend a surface through itself asks it
- **A Boolean can return a solid that `to_stl` refuses**, when what is left really is too thin for a file.
  It does not fail there, because the next Boolean may join the thin part to something thicker
- **A Boolean can still refuse with `Tangled`** where faces miss each other by about 0.000001 mm. This happened in 4 of
  140,000 steps with blocks made to miss like that
- **`check parts`** can miss thin overlaps of two parts. Below seven spots of every triangle, and where
  triangles cross, it tries a ball that has to fit into both solids, 0.0004 mm across,
  or 0.001 mm for bodies of one part. A thinner overlap, or one that misses all spots,
  stays unseen. A body of 0.03 mm that is barely thick enough can miss them. `print`
  searches everywhere, and refuses such bodies before it writes the file
- **Many cuts one after the other** still copy the part each time, 0.2 to 0.3 seconds for a
  million triangles. Use one `cut_all` with all tools when no cut depends on the one before. It
  takes a seventh to a third of the time
- **A face at an angle with thousands of narrow strips around it is slow to cut.** A bore
  through an upright cylinder with 10,000 strips takes 0.2 seconds, and through one that is turned
  every way about 4 seconds. The normal tolerances give a few hundred strips

## Speed

On a 16-core desktop processor with other work running, in a release build:

| Step | Time |
| --- | ---: |
| Build and check the bassinet, 12 Booleans, 6,740 and 1,680 triangles | 0.13 s |
| 24,000 stress pairs with their judge, on all cores | 25 s |

Large parts, as processor time on one core and not as time on the clock. The 200 pits are those of `stress cuts`: round
tools with radii from 0.6 to 1.6 mm that go 1 mm deep and run into each other. The times contain making the part.

| Step | Time | Memory |
| --- | ---: | ---: |
| Make a ball of 100,000 triangles and cut it by its copy | 0.4 s | 85 MB |
| The same with 1,000,000 triangles | 5.4 s | 630 MB |
| Make a ball of 1,000,000 triangles and cut 200 pits into it, one after the other | 42 s | 610 MB |
| The same with a lattice of 1,000,000 triangles | 52 s | 580 MB |
| Make the ball and cut the 200 pits with one `cut_all` | 6 s | 560 MB |
| Make the lattice and cut the 200 pits with one `cut_all` | 17 s | 640 MB |
| Make the ball, write it as a 3MF and read that again | 5 s | 420 MB |
| Join 1,000 separate balls of 2,000 triangles each with `join_all` | 30 s | 900 MB |
| Join 1,000 balls that touch their neighbors | 19 s | 800 MB |
| Bore through an upright cylinder with 10,000 strips | 0.2 s | 33 MB |
| Cut 300 holes into a plate, one after the other | 3.4 s | 27 MB |

Tested on Linux x86-64 only.

## Separate parts and imported transforms

Use `Solid.group(first, rest)` to keep the triangles of separate parts in one
solid. Each pair must have a proven gap. Contact, overlap or an uncertain gap
returns `Tangled`. Use a union to join overlapping parts.

`Affine.from_columns(x, y, z, origin)` rejects nonfinite components and flat
maps. `columns()` returns the same four vectors in order. `V2.is_finite()` and
`V3.is_finite()` check the components without applying the modeling limits.
The independent checker exposes STL triangles in file order with `Mesh.triangles()`.
