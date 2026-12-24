# Shapes from distances, and lattices

A field stores the signed distance to the surface at every point of a regular grid,
negative inside. Shapes built this way blend, offset, and hollow cleanly without
depending on the quality of their input triangles. The surface is extracted once at the
end, slightly rounded by the grid.

```blood
// a block filled with a gyroid of 1.2 mm walls, inside of a solid wall
let part = cad.box(40.0, 40.0, 40.0)?
let gyroid = cad.Implicit.lattice(.Gyroid, cad.Graded.constant(12.0)?, cad.LatticeWall.mm(1.2)?)?
let light = part.infilled(gyroid, 1.2, cad.Sampling.cell(0.5)?)?
```

| To | Use |
| --- | --- |
| Describe a shape by its distance | `Implicit`, with `union`, `cut`, `smooth_union`, `offset`, `onion`, `sweep` and more |
| Let a number change from place to place | `Graded` |
| Make a lattice | `Implicit.lattice` for walls, `Implicit.struts` for bars along x, y and z. For exact bars between any points see [frames](features.md#frames-and-trusses) |
| Fill a solid | `Solid.infilled` with a closed wall, `Solid.latticed` without |
| Grow, hollow or combine solids | `Solid.voxel_offset`, `Solid.voxel_shell`, `voxel_union`, `voxel_cut`, `voxel_intersect` |
| Do several such steps on one grid | `Solid.sampled_on`, then `Field.union`, `Field.offset`, `Field.shell` and `Field.to_solid` |
| Join two solids with a smooth blend, and keep the rest exact | `blend` |
| Close a mesh with holes, or one that passes through itself | `Mesh.voxel_repair` |
| Tell inside from outside | `Mesh.winding_numbers`, `Mesh.surrounds` |

Prefer plain Booleans for ordinary parts, since they keep edges sharp. A pad of even depth in a curved surface, also with a foot wider
than its face, needs no field: [`inlaid`](surface-detail.md#inlays-in-a-second-material) makes it exactly.

These operations run across all CPU cores, so programs provide
`std.tasks.PoolTasks` around them. In a `kit` model, write
`layer Build: kit.Builder needs { std.tasks.Tasks }`, as [models.md](models.md) explains.

## Smooth joins

`blend` joins two solids and fills the seam between them as if a ball had been
rolled along it. It works where `fillet` refuses, and on solids from fields:

```blood
// a post on a plate, with a blend of 3 mm around its foot
let part = cad.blend(plate, post, 3.0)?
```

Only the fillet strip comes from a grid. Exact Booleans join it to the solids, so
all other faces keep their positions, edges stay sharp, and outer dimensions stay
unchanged. Where both solids end in the same plane, the blend ends flush with it.

Beside a wall that goes on above a post, the blend also fills the corner on top of
the post. To keep that top flat, name it as the last argument:

```blood
// a post beside a taller wall: the seam is filled, the top of the post stays flat
let wall = cad.box(30.0, 4.0, 30.0)?
let post = cad.box(8.0, 10.0, 20.0, .Corner(cad.v3(11.0, 3.0, 0.0)))?
let part = cad.blend(wall, post, 2.0, .None, .Some(post.faces_at([cad.v3(15.0, 9.0, 20.0)])?))?
```

The faces have to be flat and belong to one of the two solids. Beside each of them the
blend ends in its plane; elsewhere it is unchanged. Next to a chosen step, a taller part of
the same solid loses its own seam just above the step: the blend there runs out at 45 degrees. To
keep that seam down to the step, blend the taller part first, then blend the step onto the result.

- **Cell size** defaults to a tenth of the radius, or you can specify up to a quarter of it. At the default, the
  blend surface stayed within 0.015 mm of the exact ball for a 3 mm radius
- **At its rim**, the blend meets the faces about one cell early, leaving a step of up
  to a twentieth of a cell
- **Volume** added, compared with the formula, for a 3 mm radius:

  | Seam | Exact | 0.6 mm cells | 0.3 mm | 0.15 mm |
  | --- | ---: | ---: | ---: | ---: |
  | Post of radius 6 on a plate | 80.94 mm³ | 81.20 | 80.76 | 80.90 |
  | Two crossing cylinders of radius 5 | 46.96 mm³ | 46.52 | 46.96 | 46.82 |

- **Gaps fill in** where they lie between the two solids and are too narrow for the
  ball. That includes a bore below a post, so blend first and drill holes afterward. A
  cavity closed off beside the blend fills in too if the ball cannot fit inside it
- **Other edges stay unchanged.** Inner corners within a single solid get no blend.
  Where the seam runs into such a corner, the blend ends with a small flat cap, which
  is rough in a sharp corner. To avoid this, blend the parts of that solid first, then blend the next one onto it
- **Edges of the blend** are rounded by up to one cell, as everywhere on a grid. That happens where it
  ends flush with a face and where the seam crosses a sharp edge; the ridge there can show small
  teeth, which shrink with smaller cells
- **Ends that are nearly coplanar** can lose or gain up to half a cell at the end
  of the blend, though never beyond the part's outer bounds
- Solids whose surfaces do not meet are refused with `ImplicitError.Apart`. Use
  `fillet` for plain edges, since it is exact and produces fewer triangles

## Walls that the exact way refuses

`shell`, `hollow`, `shell_around`, and `offset` build the new faces from the old ones, and fail
with `NoExactWall` where that does not work, as at the sharp rim of a pipe with few facets from
another program. The error names the call to use instead.
`any_shell`, `any_hollow`, `any_shell_around`, and `any_offset` take the same arguments.
They try the exact way first, and then build the new faces on a grid. They also do so if no
file can hold the exact result, or if the exact way could take a minute or more. The result
says which way it was:

```blood
// a wall of 2.4 mm around a pipe from a circle to an oval, open at both ends
let made = cad.any_shell_around(pipe, pipe.faces_at([cad.ORIGIN, cad.v3(0.0, 0.0, 40.0)])?, 2.4)?
let note = match made.way {
    .Exact => "exact"
    .Grid { cell, error, left_out } => "cells of $cell mm, off by up to $error mm, missing: $left_out mm"
}
// made.solid is the part
```

- **Old faces stay exact.** For a wall inside the surface that is the whole outside,
  and for a wall around it the inside. Only the new faces come from the grid. For
  `any_offset` that is the whole surface
- **`error`** is a limit. No place on a new face is farther than this from its right place,
  measured from the facets of the old faces.
  It is usually below half a cell, and largest along edges, which come out rounded. For
  `any_hollow` and `any_offset` the right place is a matter of distance alone. At an open
  face it is where the wall ends, by the same rules as in `shell`. In an inner corner with
  slanted faces beside the open one those rules can leave a notch, or cover a corner of the
  opening. `error` does not tell of that, so look at such a place
- **The cells** are a quarter of the thickness, or up to half of it for a large part, and
  smaller for a thick wall on a small part. Give another size after the tolerance, half of
  the thickness at most:
  `cad.any_shell_around(pipe, open, 2.4, cad.Tolerance.standard(), .Some(0.4))`
- **`left_out`** tells how far the narrow parts that are missing reach from the new faces,
  or 0 if nothing more than a cell away is missing. A slit or a narrow end of a hollow gets
  filled if no ball with a radius of one cell fits, so the wall is thicker there. A thin
  post that shrinks can go away, and a wall around a part can lose a sharp tip at its end.
  Loose bits of a wall go away if they are smaller than 64 cells. An open face that would
  stay closed is refused, as `ImplicitError.TooThin`. Smaller cells help with all of these
- **The end of a wall around a part** lies in the plane of the open face, up to a
  twentieth of a cell short of it. Its outer edge can be off by up to a cell where it
  does not run along the grid
- **Volume**, against the exact way for 20 parts with walls of 1.2 and 2.5 mm: within
  0.7 %, and 1 % where narrow ends are missing

## How exact it is

Smaller cells bring volume closer to the formula. Halving the cell size cuts the
error to about a quarter:

| Shape | 1 mm cells | 0.5 mm | 0.25 mm |
| --- | ---: | ---: | ---: |
| Sphere, radius 10 | 0.59% | 0.15% | 0.04% |
| Cylinder, radius 8, height 20 | 0.74% | 0.19% | 0.05% |
| Cone, radius 10, height 20 | 1.31% | 0.33% | 0.08% |
| Ring, radii 10 and 3 | 2.08% | 0.52% | 0.13% |
| Capsule, radius 4 | 1.91% | 0.48% | 0.12% |
| Box, 20 x 14 x 9 | 0.83% | 0.21% | 0.05% |

- **Sharp edges and corners are rounded** by up to 0.9 of a cell. That was
  measured with `check` on a box in four directions, with three sizes of cells.
  An edge at an angle to the grid also gets small teeth
- **Tapered tips get shorter.** Material ends where it gets thinner than a cell, as
  [below](#what-is-refused)
- **Curves and flat faces** are much closer: a sphere of radius 10 is within
  0.009 mm with 0.5 mm cells
- **Lattice walls in mm** are within 3% up to a fifth of the period. A period
  that changes from place to place squeezes the pattern, and the walls still
  keep their thickness
- `LatticeWall.Level` takes the unit of brepjs, which is not a length. One unit
  makes a wall between 0.09 and 0.16 times the period. Where the period changes,
  such walls can get thinner than asked for without an error
- **Sweeps** keep their section up to and around a corner. brepjs makes them
  thicker there

## What is refused

- Grids with more than 134 million samples, refused before allocating memory. That limit
  uses 512 MB per field
- Walls, bars, and gaps thinner than two cells when requested at that size, so a
  0.4 mm wall needs 0.2 mm cells
- A solid or mesh with a wall, bar, or gap the grid would drop or break into
  pieces when the result depends on it. Two cells are always enough. Bars and
  holes below 1.64 cells are refused, and walls below 1 to 1.42 cells depending
  on orientation. A grid-aligned wall can pass thinner if sample points hit it.
  A thin tool beside the part does no harm
- A separate body or cavity smaller in volume than a two-cell-wide sphere, or a
  pointed one up to 12 cubic cells
- A pin or slot thinner than 1.64 cells and longer than one cell
- Two faces meeting at less than about 8 degrees at any cell size, which count as
  a wall getting too thin
- An offset or shell leaving such a thin wall, bar, or gap, or a shell whose walls
  leave no cavity
- Material reaching the edge of the grid. A growing field needs extra padding, which
  `Solid.voxel_offset` adds automatically
- An unbounded shape unless given bounds or intersected with a part
- An operation that leaves nothing

`Mesh.voxel_repair` with `ThinParts.LeaveOut` refuses none of the thin walls, gaps and small bodies
above, and goes on without them. That is for [scans and models from other programs](inspect.md#models-from-scan-apps-and-3d-generators).

Three kinds of small features are not refused and can vanish:

- Features protruding or recessed by less than a cell, such as fine engraving. Across 300
  random short pins, those that survived lost at most 1.1 cells of reach
- Tapered tips thinner than about one cell. The worst of 25 orientations lost 2 cells of length on
  a 30-degree wedge and 6 cells at 10 degrees. A cone lost 2.6 cells at 30 degrees and 8 cells at 10 (volumes of
  1.3 and 4 cubic cells). A flat blade can break into pieces
- A thin film or tooth left where two fields cut each other. Offsets and
  shells round the inside of such regions too

Loose fragments and closed pockets with less than half a cell's volume are dropped if they lie
within one cell of a larger surface, so they do not count as separate bodies.
They appear at sharp corners and where a lattice meets a wall. An isolated body
stays, even when an offset leaves very little of it.

A refused step leaves the field unchanged.

A field puts as many triangles on flat faces as on curved ones. [Simplify the mesh](inspect.md#fewer-triangles)
before running Booleans or exporting.

## Why the surface is sound

Every grid edge crossing between material and air gets one vertex, shared by all
surrounding cells so the mesh cannot open. Inside each cell, triangles are chosen so
none cross each other and no triangle leaves its cell.
Tests cover all 256 cell corner configurations plus random fields, and `check`
finds no faults in STL files from offsets, shells, Booleans, repairs, and lattices.

## Speed

A 100 x 100 x 100 mm block with a round hole at 0.5 mm cells (8.5 million samples),
measured in a release build on a 16-core desktop CPU with other work running:

| Step | Triangles | Time |
| --- | ---: | ---: |
| Sample the solid | | 0.4 s |
| Build the surface | 588,000 | 0.1 s |
| Fill it with a gyroid inside a wall | 5,959,000 | 0.9 to 2.5 s |
| Hollow it | 1,141,000 | 0.5 to 1.6 s |
| Grow it by 2 mm | 623,000 | 0.5 to 1.4 s |
| Repair it with a triangle missing | 588,000 | 4 to 5 s |

A pipe of 16 mm with a slanted branch, 42 mm high, takes 2 s of CPU time for a 1.2 mm wall with
0.3 mm cells.

A 3 mm blend around a radius-6 post takes 0.6 s of CPU time with 0.3 mm
cells, and 4 s with 0.15 mm, running across all cores. Only cells near
the seam count, so the time grows with its length and not with
the size of the parts or of the face they share: a 1 mm round between a disc 180 mm wide and a plate takes
10 s of CPU time with 0.1 mm cells.
