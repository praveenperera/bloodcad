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
        mates = mates.add_mate("plate", "gearbox-$name", .Distance { pair: .PlanePlane { stays: top, moves: under }, gap: 0.4 })?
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

```blood
/// Gears with 18 and 30 teeth of module 2, 8 mm thick, each in its place. The smaller one turns around the z axis
fn gear_pair() -> (cad.Solid, cad.Solid) fails { cad.GearError, cad.ShapeError } {
    // 0.1 mm off each flank of both gears leaves 0.2 mm on each side of a tooth
    let spec = cad.GearSpec { teeth: 18, module_size: 2.0, flank_thinning: 0.1 }
    let small = cad.external_gear(spec, 8.0, .{ bore: .Some(6.0) })?
    let large = cad.external_gear(cad.GearSpec { teeth: 30, ..spec }, 8.0, .{ bore: .Some(8.0) })?
    // 48 mm from axis to axis, and turned so that a tooth stands in a space
    let mesh = cad.mesh_gears(small.geometry, large.geometry, 8.0)?
    (small.solid, large.solid.moved(mesh.place.map())?)
}
```

- Module and pressure angle are measured square to the teeth. A helical gear is
  therefore wider than a straight one with the same number of teeth
- If a drawing gives them across the axis, set `plane` to `cad.ToothPlane.Transverse`. The
  pitch diameter is then module times teeth whatever the lean, and the teeth are taller. Both
  gears, or the gear and its rack, need the same `plane`. Trains and worms take only sizes
  square to the teeth
- `flank_thinning` comes off each flank. The gap on each side of a tooth is the
  thinning of both gears together, along the pitch circle. For a train, `backlash` is that gap
- The shortest distance between the teeth is that gap times the cosine of the pressure angle:
  0.188 mm for a gap of 0.2 mm at 20 degrees. With teeth that lean, multiply by the cosine of
  the lean too: 0.163 mm at 30 degrees. Facets widen it by up to 0.01 mm. `clearance` and
  `check_clearance` measure this distance, so ask them for less than the gap
- `GearSpec.clearance` is something else: how much deeper the root is than the tip of the
  other gear reaches, in modules. 0.25 at module 2 is 0.5 mm
- Before you turn them, an outer gear has a tooth on +x, and a ring a space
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

### Racks, bevel gears and worms

These come as a `GearDrive`: two parts, the place of the second one, how it follows
the first, and `check`, which moves them past each other by a whole tooth.

```blood
/// A motor gear that lifts a rack, with 0.2 mm between the teeth along the rack
fn lift() -> cad.GearDrive fails { cad.GearError, cad.ShapeError, cad.MotionError } {
    let gear = cad.external_gear(cad.GearSpec { teeth: 14, module_size: 2.0, flank_thinning: 0.1 }, 8.0, .{ bore: .Some(5.0) })?
    let drive = cad.mesh_rack(gear, cad.gear_rack(cad.RackSpec { teeth: 20, module_size: 2.0, flank_thinning: 0.1 }, 8.0)?)?
    drive.check(0.15)?
    drive
}
```

| Function | Makes | Prints |
| --- | --- | --- |
| `gear_rack`, `mesh_rack` | A straight, helical or herringbone rack for a gear | Lying, teeth sideways. No support up to a lean of 45 degrees |
| `bevel_gears` | Two gears whose axes meet at 10 to 170 degrees | On the wide end, no support |
| `worm_drive` | A worm with 1 or more starts and its wheel | The wheel lying, no support. The worm needs support, `worm_halves` do not |
| `print_in_place_planetary` | A sun, planets and ring that print together | Flat, no support |

- Racks set end to end go on without a gap
- The teeth of bevel gears get smaller towards the tip of the cone, and so does the
  gap between them. The flanks are involutes on a sphere, so they turn evenly at any
  ratio. `shift` helps a small gear with few teeth
- A gear that is wider than 45 degrees has a `base` below its teeth. A slimmer one
  stands on its teeth
- The threads of a worm hang over by about 70 degrees. `worm_halves` cuts it along
  its axis, to glue or clamp on a shaft. Only the narrow flat above the shaft has to
  bridge a gap
- The wheel of a worm is a helical gear, so the teeth touch in points. That is fine
  for light loads, and wears faster than a wheel that wraps around the worm
- A set that prints in place needs herringbone teeth, which keep the gears from
  falling out. `gap` is the smallest gap between the teeth. The set tells how far the
  gears can `play` along their axes. `check` proves the gap and that nothing falls out,
  and `print_parts` keeps the gears where they belong
- `PlanetaryGear.motion` moves a whole train by one tooth, with your own parts if you
  add them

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
- A positive turn goes counterclockwise when the axis points at you. For a hinge away from the origin, take
  `cad.Axis { through: cad.v3(0.0, 0.0, 5.0), direction: cad.Y_AXIS }`
- `check` gives `.Collides(a)` for the first collision, or `.Clear { closest: .Some(a) }` for the smallest gap. `a.gap` is in mm,
  `a.value` the position of the drive and `a.place` where it is. `check_clearance` fails instead
- To find how far a joint moves until it stops, let the drive go further than that. `a.value` of the collision is the stop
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

A screw takes much longer, since its parts stay close everywhere. One turn of the lid in
[features.md](features.md#sweeps), with 0.2 mm to spare, needed 7 seconds of processor time in a
release build. A debug build had not finished after 50 seconds. So test a motion with
`blood test mybox --release --timeout 300`. For several turns, check each in a `Motion` of its own, and give
`check_clearance` a coarser `accuracy`, such as 0.05, when the gap is much wider.

A test may run for 30 seconds. If a motion needs more after that, check half turns, or ask for a slightly smaller clearance
than the gap that you built. The proof gets much faster when it has a little to spare.

### Parts that do not move in step

Every move in a `Motion` has a fixed ratio to the drive. The slider of a crank has none, so give the model a dimension
`turn` and place the parts by it:

```blood
/// How far the pin of a slider is from the middle of its crank, which is `turn` degrees from pointing at it
fn slider_at(turn: f64, crank: f64, rod: f64) -> f64 {
    let (sine, cosine) = cad.sin_cos_degrees(turn)
    crank * cosine + (rod * rod - crank * crank * sine * sine).sqrt()
}
```

- Prove what does have a ratio with a `Motion` for each pair: the crank in its bearing by a turn, and the slider in its
  rail by a slide over the whole stroke. The rod turns on two pins, which makes two
  more pairs
- For the rest, run `kit.faults` in a test with `turn=0`, `turn=15` and so on. That checks each position, and nothing
  between them, so take steps that are small beside the gaps

**Gravity closes gaps.** `kit` and `Motion` look at the parts where you put them, with a gap on every side. In real
life a loose part lies on the one below. So also check the mechanism with each part sunk onto the next.

## What is missing

Inertia and robot description files.
