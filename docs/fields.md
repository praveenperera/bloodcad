# Shapes from distances, and lattices

A field holds the distance to the surface at every place of a regular grid,
negative inside. Shapes made this way blend, grow and get hollow without any
trouble from the triangles they started with. The surface is built once at the
end, and it is rounded a little by the grid.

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
| Make a lattice | `Implicit.lattice` for walls, `Implicit.struts` for bars |
| Fill a solid | `Solid.infilled` with a closed wall, `Solid.latticed` without |
| Grow, hollow or combine solids | `Solid.voxel_offset`, `Solid.voxel_shell`, `voxel_union`, `voxel_cut`, `voxel_intersect` |
| Do several such steps on one grid | `Solid.sampled_on`, then `Field.union`, `Field.offset`, `Field.shell` and `Field.to_solid` |
| Join two solids with a smooth blend, and keep the rest exact | `blend` |
| Close a mesh with holes | `Mesh.voxel_repair` |
| Tell inside from outside | `Mesh.winding_numbers`, `Mesh.surrounds` |

Prefer the plain Booleans for ordinary parts. They keep edges sharp.

These steps run on all processor cores, so a program provides
`std.tasks.PoolTasks` around them. In a model of `kit`, write
`layer Build: kit.Builder needs { std.tasks.Tasks }`, as [models.md](models.md) says.

## Smooth joins

`blend` joins two solids and fills the seam between them, as if a ball had been
pressed along it. It works where `fillet` refuses, and for solids from fields:

```blood
// a post on a plate, with a blend of 3 mm around its foot
let part = cad.blend(plate, post, 3.0)?
```

Only the filling comes from a grid. The exact Booleans join it to the solids, so
all other faces keep their place, edges stay sharp and the outer size stays the
same. Where both solids end in the same plane, the blend ends flush with it.

- **The cells** are a tenth of the radius, unless you give a size of up to a quarter of it. With that, the
  surface of the filling was within 0.015 mm of the ball for a radius of 3 mm
- **At its rim** the filling runs into the faces about one cell early. A step of up
  to a twentieth of a cell stays there
- **Volume** added, against the formula, for a radius of 3 mm:

  | Seam | Exact | 0.6 mm cells | 0.3 mm | 0.15 mm |
  | --- | ---: | ---: | ---: | ---: |
  | Post of radius 6 on a plate | 80.94 mm³ | 81.20 | 80.76 | 80.90 |
  | Two crossing cylinders of radius 5 | 46.96 mm³ | 46.52 | 46.96 | 46.82 |

- **Gaps fill up** where they lie between the two solids and are too narrow for the
  ball. That includes a bore below a post, so join first and cut holes after it. A
  cavity that closes beside the filling fills up too, if the ball does not fit in it
- **Other edges stay as they are.** Inner corners of one solid alone get no blend.
  Where the seam runs into such a corner, the blend stops with a small flat end, and
  that is rough in a sharp corner. To avoid it, blend the parts of that solid first, and then the next one onto it
- **Edges of the filling** are rounded by up to a cell, as everywhere on a grid. That is where it
  ends flush with a face, and where the seam crosses a sharp edge. The ridge there can get small
  teeth. Smaller cells make them smaller
- **Ends that are almost in one plane** can lose or gain up to half a cell at the end
  of the blend, but never beyond the outer size of the part
- Solids whose surfaces do not meet are refused, as `ImplicitError.Apart`. Use
  `fillet` for plain edges, as it is exact and makes fewer triangles

## Walls that the exact way refuses

`shell`, `hollow`, `shell_around` and `offset` put the old faces back together, and fail
with `TooLarge` or `Tangled` where that does not work. `any_shell`, `any_hollow`,
`any_shell_around` and `any_offset` take the same arguments. They try the exact way
first, and then build the new faces on a grid. They also do so if no file can hold
the exact result, or if it is clear that the exact way would take minutes, as for a
pipe that goes from a circle to a long oval. The result says which way it was:

```blood
// a pipe with a branch, open at the top, with a wall of 1.2 mm
let made = cad.any_shell(pipes, pipes.faces_at([cad.v3(0.0, 0.0, 18.0)])?, 1.2)?
let note = match made.way {
    .Exact => "exact"
    .Grid { cell, error, left_out } => "cells of $cell mm, off by up to $error mm, missing: $left_out mm"
}
// made.solid is the part
```

- **Old faces stay exact.** For a wall inside the surface that is the whole outside,
  and for a wall around it the inside. Only the new faces come from the grid. For
  `any_offset` that is the whole surface
- **`error`** is a limit. No place on a new face is farther than this from its right place.
  It is usually below half a cell, and largest along edges, which come out rounded. For
  `any_hollow` and `any_offset` the right place is a matter of distance alone. At an open
  face it is where the wall ends, by the same rules as in `shell`. In an inner corner with
  slanted faces beside the open one those rules can leave a notch, or cover a corner of the
  opening. `error` does not tell of that, so look at such a place
- **The cells** are a quarter of the thickness, or up to half of it for a large part, and
  smaller for a thick wall on a small part. Give another size after the tolerance, half of
  the thickness at most:
  `cad.any_shell(pipes, open, 1.2, cad.Tolerance.standard(), .Some(0.2))`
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

Smaller cells bring the volume closer to the formula. Half the cell leaves about
a quarter of the error:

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

- A grid of more than 134 million places, before it takes memory. That many
  take 512 MB for each field
- Walls, bars and gaps thinner than two cells, when the shape was asked for with
  that size. So a wall of 0.4 mm needs cells of 0.2 mm
- A solid or mesh with a wall, bar or gap that the grid would lose or break into
  pieces, where the result depends on it. Two cells are always enough. Bars and
  holes below 1.64 cells are refused, and walls below 1 to 1.42 cells, depending
  on their direction. A wall along the grid may pass when it is thinner, if the
  samples hit it. A thin tool beside the part does no harm
- A separate body or cavity with less volume than a ball two cells across, and a
  pointed one of up to 12 cells of volume
- A pin or slot below 1.64 cells of thickness that is more than a cell long
- Two faces that meet at less than about 8 degrees, with any size of cells. They
  count as a wall that gets too thin
- An offset or shell that leaves such a thin wall, bar or gap, and a shell whose
  walls leave no cavity
- Material that reaches the rim of the grid. A field that grows needs more
  padding, and `Solid.voxel_offset` adds it by itself
- A shape without end, unless it gets bounds or is shared with a part
- An operation that leaves nothing

Three kinds of small pieces are not refused and can vanish:

- One that sticks out or cuts in by less than a cell, such as fine engraving. Of 300
  random short pins, the ones that were kept lost at most 1.1 cells of their reach
- The end of a tapered tip, below a thickness of about one cell. The worst of 25
  directions lost 2 cells of the length of a wedge of 30 degrees, and 6 cells at 10
  degrees. A cone lost 2.6 cells at 30 degrees and 8 cells at 10, which is a volume of
  1.3 and 4 cubic cells. A flat blade can come out in several pieces
- A film or tooth that is left over where two fields cut each other. Offsets and
  shells round the inside of such places too

Loose crumbs and closed pockets below half the volume of a cell are left out of the
result if they are within a cell of a larger surface, so they do not count as bodies.
They come from sharp corners and from places where a lattice meets a wall. A body that
stands alone stays, also when an offset leaves little of it.

A step that is refused leaves the field as it was.

A field gives flat faces as many triangles as round ones. [Take most of them
away](inspect.md#fewer-triangles) before Booleans or an export.

## Why the surface is sound

Every edge of the grid between material and air gets one point. All cells around
that edge share it, so nothing can open. Inside each cell the triangles are
chosen so that none passes through another, and a triangle never leaves its cell.
A test tries every one of the 256 ways to fill the corners of a cell, and others
try random fields. The package `check` finds no fault in the STL files of
offsets, shells, Booleans, repairs and lattices.

## Speed

A block of 100 x 100 x 100 mm with a round hole, with cells of 0.5 mm, which are
8.5 million places. Measured on a 16-core desktop processor with other work
running, in a release build:

| Step | Triangles | Time |
| --- | ---: | ---: |
| Sample the solid | | 0.4 s |
| Build the surface | 588,000 | 0.1 s |
| Fill it with a gyroid inside a wall | 5,959,000 | 0.9 to 2.5 s |
| Hollow it | 1,141,000 | 0.5 to 1.6 s |
| Grow it by 2 mm | 623,000 | 0.5 to 1.4 s |
| Repair it with a triangle missing | 588,000 | 4 to 5 s |

Two crossing cylinders of 20 x 50 x 35 mm take 4 to 6 s of processor time for a wall of
1.2 mm with cells of 0.3 mm.

A blend of 3 mm around a post of radius 6 takes 0.6 s of processor time with 0.3 mm
cells, and 4 s with 0.15 mm. All cores share most of it. Its grid spans the
place where the bounds of both solids overlap, so a small radius between two large
parts can need larger cells.
