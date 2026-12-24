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

A `Placement` rotates and translates without scaling or mirroring, so a part keeps
its exact shape. Create one with `Placement.new` from any rigid `Affine`, or with
`Placement.onto` from a plane. `a.then(b)` applies `a` first. `numbers` returns the
12 numbers of a 3MF transform.

## Assemblies

An `AssemblyNode` has a name and optional solid, local placement relative to its parent,
text metadata, and children. Names must be unique within the tree, using up to 64
lowercase letters, digits, and single dashes, starting with a letter.

- `placed_parts` returns every solid in its assembled position
- `print_parts` returns every solid in its print orientation with its bottom at
  z = 0, along with both its plate pose and assembled pose.
  `with_print_placement` rotates a part for printing
- `part_fits` checks all nearby part pairs
- `check_clearance` fails on the first pair that collides or violates your
  clearance. List pairs that are meant to touch; for those, any overlap
  thinner than the kernel can measure counts as contact

Printed parts that slide need about 0.2 to 0.4 mm clearance.

The `print` package consumes these parts without recomputation: names are
valid for `print.PartId.new`, `numbers` from both placements go directly into
`print.Pose.new`, and mesh vertices and triangles copy straight across.
`printed_project` in
[stress/printed_tests.blood](../stress/printed_tests.blood) shows the full pipeline
from an assembly tree to slicer files.

## Mates

A mate constrains one node relative to another. Pass both node names and the
constraint between them:

| Rule | Works with |
| --- | --- |
| `Coincident` | Two planes, axes or points; a plane and a point; or an axis and a point |
| `Concentric` | Two axes |
| `Distance` | Same pairs as `Coincident`, with a gap in mm. Between planes, or a plane and a point, it is signed along the normal and may be negative |
| `Angle` | Two planes, in degrees between their normals |

`solve_assembly` solves all mates simultaneously, so parts can constrain each other in a
loop. Unconstrained nodes and nodes marked with `fix` stay stationary.
The solution reports remaining degrees of freedom for each part (a box on a table has 3 of 6
left). Conflicting mates fail with the names of the two
parts with the largest residual error. When multiple solutions exist, the solver
starts from the tree's initial positions and converges to one of them.

`Solid.mate_faces` extracts the plane of a flat face or axis of a cylinder, and
`Solid.mate_edges` extracts the axis of a straight edge or circle. A curved face or
edge needs at least 12 facets around; fewer count as a flat-sided prism.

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

- Module and pressure angle are measured normal (perpendicular) to the teeth, so a helical gear is
  wider than a straight spur gear with the same tooth count
- If a drawing gives transverse values (in the plane perpendicular to the axis), set `plane` to `cad.ToothPlane.Transverse`. The
  pitch diameter is then module times teeth regardless of helix angle, and teeth are taller. Both
  gears (or a gear and its rack) must use the same `plane`. Trains and worms take it too
- Every gear rests on z = 0. There, an external gear has a tooth centered on +x, and an internal
  ring has a tooth space on +x
- Bores and ring exteriors stay round and vertical regardless of helix angle, and act as
  single cylinders for mates
- `flank_thinning` is removed from each flank. Total backlash on each side of a tooth is the sum of
  both gears' thinning along the pitch circle; for a train, `backlash` sets that total directly
- Shortest normal distance between teeth is backlash times the cosine of the pressure angle:
  0.188 mm for a 0.2 mm gap at 20 degrees. For helical teeth, multiply by the cosine of
  the helix angle too: 0.163 mm at 30 degrees. Facets widen it by up to 0.01 mm. `clearance` and
  `check_clearance` measure this shortest distance, so request less than the nominal backlash
- `GearSpec.clearance` is separate: how much deeper the root extends past the mating tip,
  in modules (0.25 at module 2 is 0.5 mm)
- Facets never narrow the gap, because they only trim material off the flanks
- Meshing external gears need opposite hands; a gear inside a ring needs the same hand
- The root follows the fillet swept by a round-tipped generating rack, avoiding
  sharp stress-concentrating corners. Internal rings get rounded roots
- Below 17 teeth at 20 degrees, that generating rack undercuts the tooth roots. The gears still
  turn freely (even 5 teeth against 30), though the teeth are thinner and have a shorter
  contact ratio. Below a `contact` of 1, teeth lose contact between meshes
  and turn unevenly. `undercut` reports how much `shift` avoids it
- Full-height internal ring teeth can interfere with the roots of the mating gear, so
  [one of the two must give way](#rings-that-press-on-the-feet-of-a-gear). A ring with fewer
  than about 8 more teeth than its pinion collides regardless, which `check_clearance` catches
- Loaded train stress is an estimate assuming teeth without undercut or hollowed roots
- Helical gears have many facets. Build full-train models with `--release`: the gearbox
  below builds in about 20 seconds instead of 6, while each check takes 4 seconds of
  CPU time instead of 20. Pass `--release` to `blood test` for gear trains too

### Rings that press on the feet of a gear

`mesh_gears` with a ring as the second gear says how much is missing, in modules. If neither is
needed, both are 0:

| Answer | Goes into | What changes |
| --- | --- | --- |
| `tip_cut` | `tip_cut` of the ring | The teeth of the ring get shorter. The gears touch as long as before |
| `foot_relief` | `foot_relief` of the gear inside | Its feet get hollow, with a slimmer tooth above the root. All tips and root circles stay where they are. `None` if no foot makes enough room |

So take `foot_relief` when a drawing gives the height of the teeth. It leaves a small gear weaker,
and under about 18 teeth the gears touch for a shorter time. If the height is free, take `tip_cut`.

With a wide gap, short teeth still pass the foot up to about 5% closer than the flanks. `foot_relief`
then stays above 0 after the `tip_cut`. Leave it, or add it too if you need all of the gap.

#### The sizes of a drawing

`planetary_gear` and `print_in_place_planetary` do this on their own. `gives_way` chooses `RingTips`,
which is the default, or `InnerFeet`. The other sizes of a drawing go in like this:

| On the drawing | In the train |
| --- | --- |
| Module across the axis | `plane: .Transverse` |
| Tips 1 module from the pitch circle | Nothing. For 0.8 modules, `tip_cut: 0.2` |
| Roots 1.25 modules from the pitch circle | `clearance: 0.25` |
| Teeth thinner than half the pitch by 0.25 mm | `backlash: 0.25` in `planetary_gear`. For a set that prints in place, give the `gap` between the teeth instead |
| Outside of the ring | `ring_wall`, counted from the pitch circle of the ring |

`BadClearance`, `RingTooTall` and `ShallowRoot` say which of these does not fit. `ShallowRoot` also
gives the `clearance` that the gap of a set needs.

```blood
/// Sun, three planets and ring of a gearbox that prints in one go, from the sizes on a drawing: 12 mm thick, 74 mm wide,
/// module 1.25 across the axis, tips 1 module and roots 1.25 modules from the pitch circles
fn gears_in_one() -> cad.Solid fails { cad.GearError, cad.ShapeError } {
    // the teeth of the sun turn by 10 degrees on the 6 mm from each face to the middle, 11.25 mm from the axis
    let degrees = std.f64.atan(11.25 * (10.0 * std.f64.PI / 180.0) / 6.0) * 180.0 / std.f64.PI
    let train = cad.PlanetarySpec {
        module_size: 1.25, plane: .Transverse, sun_teeth: 18, planet_teeth: 15, lean: .Herringbone { degrees, hand: .Right },
    }
    let set = cad.planetary_gear(cad.PlanetaryGearOptions {
        train, thickness: 12.0, clearance: 0.25, gives_way: .InnerFeet,
        // each tooth is 0.25 mm thinner than half the pitch, and the ring ends 37 mm from the axis
        backlash: 0.25, ring_wall: .Some(37.0 - 1.25 * 48.0 / 2.0), planet_bore: .Some(5.0),
    })?
    // a hexagon with 8 mm between its flat sides goes through the sun
    let (_, cosine) = cad.sin_cos_degrees(30.0)
    let key = cad.extrude(cad.Profile.new(cad.Loop.polysides(4.0 / cosine, 6)?)?, 14.0)?.moved(cad.Affine.shift(cad.v3(0.0, 0.0, -1.0)))?
    let others = [set.planet.solid.moved(p.placement.map())? for p in set.layout.planet_placements()]
    others.push(set.ring.solid.moved(set.ring_placement.map())?)
    cad.Solid.group(cad.cut(set.sun.solid, key)?, others)?
}
```

#### A train of single gears

A train of single gears goes together with `planetary_layout`. The sun stays as it is made, and
`planet_placements` and `ring_placement` turn the others so that teeth meet spaces:

```blood
/// The same kind of train from single gears, so that each one can have a size or a hole of its own
fn single_gears() -> cad.AssemblyNode fails { cad.GearError, cad.ShapeError, cad.AssemblyError } {
    let train = cad.PlanetarySpec { module_size: 1.5, sun_teeth: 12, planet_teeth: 18, planets: 3 }
    let layout = cad.planetary_layout(train)?
    let teeth = cad.GearSpec { teeth: 12, module_size: 1.5, flank_thinning: 0.1 }
    let planet = cad.GearSpec { teeth: 18, lean: teeth.lean.mirrored(), ..teeth }
    let ring = cad.GearSpec { teeth: layout.ring_teeth(), ..planet }
    // either the ring or the planets make room, and here it is the planets
    let mesh = cad.mesh_gears(cad.gear_geometry(planet)?, cad.gear_geometry(ring, .Internal)?, 5.0)?
    planet.foot_relief = mesh.foot_relief ?? { fail cad.GearError.RingTooTall }

    // the sun is taller than the others
    let sun = cad.external_gear(teeth, 9.0, .{ bore: .Some(5.0) })?
    let rim = cad.internal_gear(ring, 5.0)?
    let made = cad.external_gear(planet, 5.0, .{ bore: .Some(8.0) })?
    let tree = cad.AssemblyNode.new("train")?
        .add_child(cad.AssemblyNode.new("sun")?.with_shape(sun.solid.clone()))?
        .add_child(cad.AssemblyNode.new("ring")?.with_shape(rim.solid.clone()).with_placement(layout.ring_placement()))?
    let places = layout.planet_placements()
    for i in 0..places.len() {
        tree = tree.add_child(cad.AssemblyNode.new("planet-${i + 1}")?.with_shape(made.solid.clone()).with_placement(places[i].placement))?
    }
    tree
}
```

For two gears alone, `mesh_gears` gives the `place` of the second one. It puts a gear on the +x side
of the first, and a ring around it.

### Racks, bevel gears and worms

These come as a `GearDrive`, and `check` moves its two parts past each other by a whole tooth:

| Field | What it is |
| --- | --- |
| `first`, `second` | The two parts. The first is a gear or worm around the z axis, and stays where it is |
| `place` | Where the second part goes, with a tooth in a space of the first: `drive.second.moved(drive.place.map())?` |
| `follow` | How the second part moves for each degree that the first one turns, as a `PartMove` |
| `tooth` | The degrees from one tooth of the first part to the next |
| `contact` | The average number of teeth that touch, which should be at least 1.2 |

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

#### What to know about them

- Racks set end to end go on without a gap
- The teeth of bevel gears get smaller towards the tip of the cone, and so does the
  gap between them. The flanks are involutes on a sphere, so they turn evenly at any
  ratio. `shift` helps a small gear with few teeth
- A gear that is wider than 45 degrees has a `base` below its teeth. A slimmer one
  stands on its teeth
- `worm_drive` measures the module and the pressure angle square to the teeth, as all gears do. Tables of
  worm drives give both in the plane of the wheel: take `plane: .Transverse` for them. The axes are then half of
  module x teeth and half of `worm_diameter` apart
- The threads of a worm hang over by about 70 degrees. `worm_halves` cuts it along
  its axis, to glue or clamp on a shaft. Only the narrow flat above the shaft has to
  bridge a gap
- The wheel of a worm is a helical gear, so the teeth touch in points. That is fine
  for light loads, and wears faster than a wheel that wraps around the worm
- A set that prints in place needs herringbone teeth, which keep the gears from
  falling out. `gap` is the smallest gap between the teeth, and the roots get as deep as it needs. The set tells how far the
  gears can `play` along their axes. `check` proves the gap and that nothing falls out,
  and `print_parts` keeps the gears where they belong
- `PlanetaryGear.motion` moves a whole train by one tooth, with your own parts if you
  add them

```blood
/// A worm that turns a wheel with 24 teeth once in 24 turns, from the sizes of a table: module 2 and 20 degrees in the
/// plane of the wheel, and a worm of 20 mm. The axes are 34 mm apart
fn slow_turn() -> cad.WormDrive fails { cad.GearError, cad.ShapeError, cad.MotionError } {
    let worm = cad.worm_drive(.{
        wheel_teeth: 24, module_size: 2.0, plane: .Transverse, worm_diameter: 20.0, worm_length: 36.0, wheel_thickness: 10.0,
        flank_thinning: 0.1, wheel_bore: .Some(5.0), worm_bore: .Some(8.0),
    })?
    worm.drive.check(0.15)?
    worm
}
```

#### A worm with straight sides

`worm_drive` gives the worm the same flanks as a helical gear, which bulge a little. For flanks that are straight in a cut along
the axis, wind a tooth with straight sides around a core. Turn it with `cad.Affine.turn_y(90.0)` to lay its axis along x, and check
it against its wheel with a [`Motion`](#motion):

```blood
/// A worm with one start whose sides are straight in a cut along its axis: module 2 and 20 degrees in that cut, 20 mm
/// across at the pitch circle, 30 mm long
fn straight_worm() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let (module, middle, length) = (2.0f64, 10.0f64, 30.0f64)
    let (rise, root, tip) = (std.f64.PI * module, middle - 1.25 * module, middle + module)
    let (sine, cosine) = cad.sin_cos_degrees(20.0)
    // half of a tooth at the pitch circle, 0.1 mm thinner on each side for the gap
    let half = rise / 4.0 - 0.1
    let tooth = cad.RidgeOptions {
        depth: .Some(tip - root), half_width: .Some(half + (middle - root) * sine / cosine), crest: half - module * sine / cosine,
    }
    // one turn too many at each end, which the cut takes away
    let ridge = cad.thread_ridge(root, rise, length + 2.0 * rise, tooth)?.moved(cad.Affine.shift(cad.v3(0.0, 0.0, -rise)))?
    let core = cad.cylinder(root, length + 4.0 * rise, .{ at: cad.v3(0.0, 0.0, -2.0 * rise) })?
    cad.intersect(cad.union(core, ridge)?, cad.box(40.0, 40.0, length, .Center(cad.v3(0.0, 0.0, length / 2.0)))?)?
}
```

To line its thread up with the teeth of a wheel, let `worm_drive` do it. Give it the same sizes, and put your worm in the place of its own.
It has to start at z = 0 with the middle of a thread on +x, as `straight_worm` does:

```blood
/// The worm above with a wheel of 24 teeth, and 0.1 mm between them
fn straight_drive() -> cad.GearDrive fails { cad.GearError, cad.ShapeError, cad.FeatureError, cad.MotionError } {
    let drive = cad.worm_drive(.{
        wheel_teeth: 24, module_size: 2.0, plane: .Transverse, worm_diameter: 20.0, worm_length: 30.0, wheel_thickness: 10.0,
        flank_thinning: 0.1,
    })?.drive
    drive.second = straight_worm()?
    drive.check(0.1)?
    drive
}
```

The wheel is `drive.first`, around z. The worm `drive.second.moved(drive.place.map())?` lies beside it along y. To have the pair somewhere else, move both by
one more `cad.Affine`.

### Step drives

A `geneva_drive` turns a wheel by even steps, and holds it still while the crank goes on:

```blood
/// A wheel that a crank moves by a quarter turn at a time, on axles of 5 mm that are 40 mm apart
fn quarter_turns() -> cad.GenevaDrive fails { cad.ShapeError, cad.JointError, cad.MotionError } {
    let drive = cad.geneva_drive(.{ steps: 4, distance: 40.0, pin: 4.0, crank_bore: .Some(5.2), wheel_bore: .Some(5.2) })?
    drive.check(0.15)?
    drive
}
```

- You choose the `steps`, the `distance` between both axes and the `pin`. All other sizes follow from them. The pin enters its
  slot along the slot, so nothing knocks
- `clearance` is the gap on each side of the pin, and `gap` the one everywhere else. `wall` is the thinnest place of the
  wheel, between a slot and the hollow beside it
- Both parts print as they come, with the arm on the bed. `place` puts the wheel above the arm. Turn both over with
  `cad.Affine.turn_x(180.0)` to have the arm on top, and give the wheel an axle that ends below the arm
- `wheel_turn` tells where the wheel is for each angle of the crank. `motion` moves both for a whole turn, with your own parts
  if you add them. `check` proves the gap
- The drive works out its wheel, slots, hollows and disk, and takes no sizes for them. When a drawing gives those, draw both parts
  yourself, standing as the ones of the drive do, and put them in with `drive.crank = mine` and `drive.wheel = mine`. `motion`,
  `check` and `wheel_turn` go on working if the middle of your pin is `distance` times the sine of 180 / `steps` degrees from the axis of the
  crank. With any other length the pin knocks against the slot
- In a `kit` model, the wheel [follows](models.md#parts-that-move) the crank by the same function:
  `turning.follows(wheel, { degrees => cad.Affine.turn(drive.wheel_turn(degrees), axle) })?`
- Many steps in a small drive are refused with `NoHold`, and so is a thin pin, as the disk would let the wheel go before the pin
  has it. The wheel could then stand in the way of the pin
- The wheel has the most play when the pin is at its rim, just before a step and just after it. With 6 steps, 50 mm between the
  axes, a pin of 6 mm and a `gap` of 0.4 mm it can turn by about 3° there. The pin then pushes it into place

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
- A positive turn goes counterclockwise when the axis points at you. Around z, x goes to y. Around y, z goes to x, so what
  sticks out to +x goes down. Around x, y goes to z. For a hinge away from the origin, take
  `cad.Axis { through: cad.v3(0.0, 0.0, 5.0), direction: cad.Y_AXIS }`
- `check` returns `.Collides(a)` for the first collision, or `.Clear { closest: .Some(a) }` for the smallest gap. `a.gap` is in mm,
  `a.value` is the drive position, and `a.place` is the location. `check_clearance` fails instead, and
  `m.check_clearance(0.2) catch { e => fail dbg(e) }` in a test prints a readable message:
  `MotionError.Collision: base and ring meet at (5, -1, -1) when the drive is at -14`
- To find how far a joint moves before stopping, use [`play_of`](#how-far-a-part-can-go), or extend the drive past the stop so
  `a.value` of the collision gives the limit
- Nothing slips between samples. The checker bounds how fast each triangle
  can approach another and subdivides intervals until separation is proved.
  If subdivision takes too long, it fails with `Unproven` and the position
  reached
- Touching parts count as colliding, even when sliding along each other. List
  intended sliding pairs with `with_touching` to exclude them from continuous collision, and look at such pairs yourself: `looks` returns the drive values
  to do that at. They are close together only where faces of the two may cross, so nothing thin slips through.
  `positions` returns values that are spaced by at most a given travel distance
- Parts are rigid. [Joints](joints.md) that snap in also expose their deflected shapes
- `collisions` returns the first contact for every colliding pair, not just the first one overall

In a `kit` model, a [movement](models.md#parts-that-move) runs all of this on every
`check`.

A pair of round parts with a small gap all around takes longest: a pin turning
90 degrees in its hole needs about 2 seconds in a debug build. `check_clearance`
is faster than `check` because it skips everything beyond the requested gap. It also suits round parts that
turn far away from each other, such as the sun and the ring of a planetary gear: `check` looks for their smallest gap
everywhere around them, and may give up. `first_gap` is a cheap way to see which parts start close to each other. A movement in `kit`
uses both automatically, and only looks for the smallest gap of all its parts.

A screw takes much longer because its parts stay close everywhere. One turn of the lid in
[features.md](features.md#screws), with 0.2 mm to spare, needed 1.2 seconds of CPU time in a
release build and 10 in a debug build. With less to spare it takes far longer. Run motion tests with
`blood test mybox --release --timeout 300`. For multiple turns, check each in its own `Motion`, and pass
a coarser `accuracy` (such as 0.05) to `check_clearance` when the gap is much wider.

Tests time out after 30 seconds. If a motion needs longer, check half-turns, or pass a slightly smaller clearance
than you modeled: the proof runs much faster with some margin.

### Parts that do not move in step

The moves of a part have a fixed ratio to the drive. The slider of a crank has none, and neither has the rod between them.
Give such a part a path, with a function that says where it is:

```blood
/// How far the pin of a slider is from the middle of its crank, which is `turn` degrees from pointing at it
fn slider_at(turn: f64, crank: f64, rod: f64) -> f64 {
    let (sine, cosine) = cad.sin_cos_degrees(turn)
    crank * cosine + (rod * rod - crank * crank * sine * sine).sqrt()
}

/// The slider while the crank turns all around, in a rail that stands still. Both are modeled with the crank pointing at them
fn sliding(slider: cad.Solid, rail: cad.Solid, crank: f64, rod: f64) -> cad.Motion fails { cad.MotionError } {
    let path = cad.PartPath.new(0.0, 360.0, slider.bounds(), { turn => cad.Affine.shift(cad.v3(slider_at(turn, crank, rod) - crank - rod, 0.0, 0.0)) })?
    cad.Motion.new(0.0, 360.0)?.with_path("slider", slider, path)?.with_part("rail", rail, [])?
}
```

The function gives the place for each value of the drive, as an `Affine` that starts from where the part is modeled. A path
that jumps or stretches the part is refused. It is followed to within 0.004 mm. `models/crank` has the rod too.

### How far a part can go

`play_of` slides or turns one part until another one stops it, and tells whether it comes free at all:

```blood
/// How far a lid can shift to the side on its box, in mm, if it comes off upward
fn lid_play(lid: cad.Solid, box: cad.Solid) -> Option<f64> fails { cad.ShapeError, cad.MotionError } {
    let others = [("box", box.clone())]
    let up = cad.play_of(lid, others, .Slide { along: cad.Z_AXIS, ratio: 1.0 })?
    if up.stop is .Some(_) { return .None }
    let side = cad.play_of(lid, others, .Slide { along: cad.X_AXIS, ratio: 1.0 })?
    .Some(side.travel)
}
```

- `travel` is in mm, or in degrees for a `.Turn`. Only the sign of the ratio counts: with -1.0 the part goes the other way
- `stop` has the name of the `part` that is in the way and the `place` where the two meet. Without a `stop`, a slide has
  left all others behind after `travel` mm, and a turn went all around, which is 360 degrees
- The other parts stay where they are. To move two parts together, make them one with `union`
- A part may slide along others that it touches, from the start or on its way. One that is pressed in, or 0.02 mm deep in
  another one from the start, has a travel of 0

In a model of `kit`, [`design.play`](models.md#how-far-a-part-can-go) asks the same in every `check`.

Both look at the parts where you put them. What turns may be looser at another angle, so try a whole turn. The wheel of `quarter_turns`
has 0.8 degrees of play while the disk holds it, and 3.4 degrees just before the pin comes in:

```blood
/// How far the wheel of a step drive can turn by itself where it is loosest, in degrees
fn loosest(drive: cad.GenevaDrive) -> f64 fails { cad.ShapeError, cad.MotionError } {
    let wheel = drive.wheel.moved(drive.place.map())?
    let axle = cad.Axis { through: drive.place.map().point(cad.ORIGIN), direction: cad.Z_AXIS }
    let most = 0.0f64
    // half a turn of the crank, as the other half is its mirror image
    for i in 0..=18u64 {
        let crank = 10.0 * i.to_f64()
        let others = [("crank", drive.crank.moved(cad.Affine.turn_z(crank))?)]
        let there = wheel.moved(cad.Affine.turn(drive.wheel_turn(crank), axle))?
        let ahead = cad.play_of(there, others, .Turn { around: axle, ratio: 1.0 })?.travel
        let back = cad.play_of(there, others, .Turn { around: axle, ratio: -1.0 })?.travel
        most = most.max(ahead + back)
    }
    most
}
```

### Parts that sink

`Motion` looks at the parts where you put them, with a gap on every side. In real life a loose part lies on the one below,
and then may hit what it clears in the model. `at_rest` finds that:

```blood
/// How deep the loose parts of a mechanism sink, and how much they climb again, with its base on a table
fn settles(motion: cad.Motion) -> Vec<cad.PartRest> fails { cad.ShapeError, cad.MotionError } { motion.at_rest(["base"])? }
```

- You name the parts that are held, and which way is up. All others go straight down, as far as the upright distances
  between their faces let them. The order comes from these distances, also for chains of parts and for parts that lock into
  each other
- `sinks` is the deepest place of a part among 73 positions of the drive, and `climbs` how much higher it has to be in
  another one. The rest of the range is proven: with every part a little above its deepest place, no two may meet on the way.
  This finds a bump that only shows between two positions, if it is higher than twice the limit. Parts named with
  `with_touching` have no gap to prove it with, so it looks at them after every 0.2 mm that they move against each other
- A part with nothing under it fails with `Falls`. Parts in a press fit or with glue go together with `with_joined`,
  and have to move alike
- Nothing tilts, shifts to the side or rolls. The planets of a gearbox on its edge do, on their way around. `at_rest` has no
  answer there, and says that they climb although the gears turn

It takes one to two seconds for a hinge or a ball mount in a release build.

## What is missing

Inertia and robot description files.
