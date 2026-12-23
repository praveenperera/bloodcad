# Assemblies, mates, gears and motion

This part of the library puts printed parts together, checks that they fit, and
hands each one to the printer.

```blood
fn gearbox() -> cad.AssemblyNode
fails { cad.GearError, cad.ShapeError, cad.AssemblyError, cad.ClearanceError, cad.MateError, cad.MateFailure } {
    let train = cad.PlanetarySpec { module_size: 1.5, sun_teeth: 18, planet_teeth: 18 }
    // 0.3 mm between the teeth
    let gears = cad.planetary_gear(cad.PlanetaryGearOptions { train, thickness: 8.0, backlash: 0.3, sun_bore: .Some(6.0) })?
    // a plate under the gears, whose pin goes through the sun
    let plate = cad.union(cad.cylinder(40.0, 3.0)?, cad.cylinder(2.7, 14.0)?)?
    let tree = gears.assembly("gearbox")?.add_child(cad.AssemblyNode.new("plate")?.with_shape(plate))?

    // the top of the plate is 3 mm up and faces the underside of the gears, 0.4 mm away
    let top = cad.Plane.facing(cad.v3(0.0, 0.0, 3.0), cad.Z_AXIS)?
    let under = cad.Plane.facing(cad.ORIGIN, cad.Z_AXIS.reversed())?
    let mates = tree.mates().fix("plate")?
    for name in ["sun", "planet-1", "planet-2", "planet-3", "ring"] {
        mates = mates.add_mate("plate", name, .Distance { pair: .PlanePlane { stays: top, moves: under }, gap: 0.4 })?
    }
    let whole = tree.posed(mates.solve_assembly()?)?
    whole.check_clearance(0.2, [])?
    whole
}
```

## Placements

A `Placement` turns and moves without stretching or mirroring, so a part keeps
its shape. Make one with `Placement.new` from any rigid `Affine`, or with
`Placement.onto` from a plane. `a.then(b)` does `a` first. `numbers` gives the
12 numbers of a 3MF transform.

## Assemblies

An `AssemblyNode` has a name and may have a solid, a placement in its parent,
text as metadata, and children. Names are unique in the tree. They have up to 64
lowercase letters, digits and single dashes, and start with a letter.

- `placed_parts` gives every solid where it sits in the finished object
- `print_parts` gives every solid the way it prints, with its underside at
  z = 0, its place on the plate and its place in the finished object.
  `with_print_placement` turns a part for printing
- `part_fits` compares all parts that are near each other
- `check_clearance` fails for the first two parts that collide or come closer
  than you ask. Name the pairs that are meant to touch. For those, an overlap
  thinner than the kernel can measure counts as contact

Printed parts that slide need about 0.2 to 0.4 mm.

The package `print` takes these parts without any recalculation. The names are
valid for `print.PartId.new`, `numbers` of both placements goes into
`print.Pose.new`, and the points and triangles of the mesh are copied over.
`printed_project` in
[stress/printed_tests.blood](../stress/printed_tests.blood) shows the whole step
from a tree to the files for a slicer.

## Mates

A mate moves one node against another. Take the names of both, and what has to
hold between them:

| Rule | Works with |
| --- | --- |
| `Coincident` | Two planes, axes or points, a plane and a point, an axis and a point |
| `Concentric` | Two axes |
| `Distance` | The same pairs as `Coincident`, with a gap in mm. Between planes, or a plane and a point, it counts along the normal and may be negative |
| `Angle` | Two planes, in degrees between the directions that they face |

`solve_assembly` solves all mates together, so parts may hold each other in a
loop. A node that no mate moves stands still, and so does one that you `fix`.
The solution tells how each part can still move: a box on a table has 3 of 6
freedoms left. Mates that cannot all hold are refused with the names of the two
parts that miss by the most. If several positions are possible, the solver
starts from where the tree has the parts and takes one of them.

`Solid.mate_faces` reads the plane of a flat face or the axis of a cylinder, and
`Solid.mate_edges` the axis of a straight edge or a circle. A round face or
edge needs at least 12 facets around, or it counts as a prism with flat sides.

## Gears

`external_gear` and `internal_gear` make involute gears with straight, helical or
herringbone teeth. `mesh_gears` tells where the second gear goes, and how many
teeth touch on average. `planetary_gear` makes a whole train.

- Module and pressure angle are measured square to the teeth. A helical gear is
  therefore wider than a straight one with the same number of teeth
- `flank_thinning` comes off each flank. The gap on each side of a tooth is the
  thinning of both gears together. For a train, `backlash` is that gap
- Facets never narrow the gap, because they only take material off the flanks
- Gears side by side need opposite hands, a gear in a ring needs the same one
- The root has the shape that a rolling rack with a round tip leaves, so there is
  no sharp corner where a tooth would crack. A ring gets round corners
- Under 17 teeth at 20 degrees, that rack cuts into the foot of the teeth. They
  turn freely, even 5 teeth against 30, but they are thinner and touch for a
  shorter time. With a `contact` below 1, the gears lose touch between two teeth
  and turn unevenly. `undercut` tells how much `shift` avoids that
- Ring teeth of full height can run into the root of the gear inside.
  `mesh_gears` gives the `tip_cut` that the ring needs, and `planetary_gear` uses
  it. A ring with fewer than about 8 teeth more than its gear collides anyway,
  which `check_clearance` finds
- The stress of a loaded train is an estimate for teeth without undercut

## Motion

A `Motion` moves parts with one drive, such as the angle of a hinge, and checks
every position on the way:

```blood
// whether two gears turn by a whole tooth without touching, with 0.05 mm to spare
fn turns_freely(first: cad.Gear, second: cad.Gear, mesh: cad.GearMesh) fails { cad.ShapeError, cad.MotionError } {
    let tooth = 360.0 / first.geometry.spec().teeth.to_f64()
    cad.Motion.new(0.0, tooth)?
        .with_part("first", first.solid, [.Turn { around: cad.Axis {}, ratio: 1.0 }])?
        .with_part("second", second.solid.moved(mesh.place.map())?, [mesh.follow])?
        .check_clearance(0.05)?
}
```

- Each part turns or slides by its own ratio to the drive. A screw does both,
  which `screw_moves` gives from its lead. A planet turns around its own axis
  first and then with its carrier. A part without moves stands still
- `check` gives the first collision with its place, or the smallest gap with its
  place and the position of the drive. `check_clearance` fails instead
- Nothing slips between two positions. The check bounds how fast each triangle
  can come closer and looks at shorter and shorter stretches until that proves the
  parts apart. If that takes too long, it fails with `Unproven` and the position
  that it reached
- Parts that touch count as meeting, even if they only slide on each other. Name
  the pairs that are meant to with `with_touching`, which leaves them out
- Parts do not bend. [Joints](joints.md) that snap in also come with their bent shapes

A pair of round parts with a small gap all around takes longest: a pin that turns
by 90 degrees in its hole needs about 2 seconds in a debug build. `check_clearance`
is faster than `check`, because it skips everything beyond the gap you ask for.

## What is missing

Inertia and robot description files.
