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
  gears, or the gear and its rack, need the same `plane`. Trains have it too. Worms take only
  sizes square to the teeth
- Every gear stands on z = 0. There, a gear with teeth that point out has a tooth on +x, and a
  ring has a space between two teeth on +x
- A bore, and the outside of a ring, are round and straight however the teeth lean, and count as
  one cylinder for a mate
- `flank_thinning` comes off each flank. The gap on each side of a tooth is the
  thinning of both gears together, along the pitch circle. For a train, `backlash` is that gap
- The shortest distance between the teeth is that gap times the cosine of the pressure angle:
  0.188 mm for a gap of 0.2 mm at 20 degrees. With teeth that lean, multiply by the cosine of
  the lean too: 0.163 mm at 30 degrees. Facets widen it by up to 0.01 mm. `clearance` and
  `check_clearance` measure this distance, so ask them for less than the gap
- `GearSpec.clearance` is something else: how much deeper the root is than the tip of the
  other gear reaches, in modules. 0.25 at module 2 is 0.5 mm
- Facets never narrow the gap, because they only take material off the flanks
- Gears side by side need opposite hands, a gear in a ring needs the same one
- The root has the shape that a rolling rack with a round tip leaves, so there is
  no sharp corner where a tooth would crack. A ring gets round corners
- Under 17 teeth at 20 degrees, that rack cuts into the foot of the teeth. They
  turn freely, even 5 teeth against 30, but they are thinner and touch for a
  shorter time. With a `contact` below 1, the gears lose touch between two teeth
  and turn unevenly. `undercut` tells how much `shift` avoids that
- Ring teeth of full height can run into the feet of the gear inside, and
  [one of the two has to give way](#rings-that-press-on-the-feet-of-a-gear). A ring with fewer
  than about 8 teeth more than its gear collides anyway, which `check_clearance` finds
- The stress of a loaded train is an estimate for teeth without undercut or hollow feet
- Gears that lean have many facets. Build a model of a whole train with `--release`. The gearbox
  below then builds for about 20 seconds instead of 6, but each check of it needs 4 seconds of
  processor time instead of 20. Add `--release` to `blood test` for a train too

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
- To change a part, put your own in its place with `drive.wheel = mine`. `motion` then moves that one
- Many steps in a small drive are refused with `NoHold`, and so is a thin pin, as the disk would let the wheel go before the pin
  has it. The wheel could then stand in the way of the pin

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
- `check` gives `.Collides(a)` for the first collision, or `.Clear { closest: .Some(a) }` for the smallest gap. `a.gap` is in mm,
  `a.value` the position of the drive and `a.place` where it is. `check_clearance` fails instead, and
  `m.check_clearance(0.2) catch { e => fail dbg(e) }` in a test shows a sentence:
  `MotionError.Collision: base and ring meet at (5, -1, -1) when the drive is at -14`
- To find how far a joint moves until it stops, take [`play_of`](#how-far-a-part-can-go), or let the drive go further than
  that. `a.value` of the collision is the stop
- Nothing slips between two positions. The check bounds how fast each triangle
  can come closer and looks at shorter and shorter stretches until that proves the
  parts apart. If that takes too long, it fails with `Unproven` and the position
  that it reached
- Parts that touch count as meeting, even if they only slide on each other. Name
  the pairs that are meant to with `with_touching`, which leaves them out. `positions` gives places of the drive to compare
  such a pair at, with at most so many mm of movement between them
- Parts do not bend. [Joints](joints.md) that snap in also come with their bent shapes
- `collisions` gives the first contact of every pair that meets, and not only the first one

In a model of `kit`, a [movement](models.md#parts-that-move) does all this with every
`check`.

A pair of round parts with a small gap all around takes longest: a pin that turns
by 90 degrees in its hole needs about 2 seconds in a debug build. `check_clearance`
is faster than `check`, because it skips everything beyond the gap you ask for. So it also suits round parts that
turn far away from each other, such as the sun and the ring of a planetary gear: `check` looks for their smallest gap
everywhere around them, and may give up. `first_gap` tells cheaply which parts start close to each other. A movement in `kit`
does both by itself, and only looks for the smallest gap of all its parts.

A screw takes much longer, since its parts stay close everywhere. One turn of the lid in
[features.md](features.md#sweeps), with 0.2 mm to spare, needed 1.2 seconds of processor time in a
release build and 10 in a debug build. With less to spare it takes far longer. So test a motion with
`blood test mybox --release --timeout 300`. For several turns, check each in a `Motion` of its own, and give
`check_clearance` a coarser `accuracy`, such as 0.05, when the gap is much wider.

A test may run for 30 seconds. If a motion needs more after that, check half turns, or ask for a slightly smaller clearance
than the gap that you built. The proof gets much faster when it has a little to spare.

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
