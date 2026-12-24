# Joints

Joints for 3D printing: hinges, snap fits, slides, latches, ball joints, bayonets,
lids with threads and pockets for bought parts. Each is a function that takes sizes
and a clearance, and gives both halves as solids.

```blood
/// A box and its lid on one hinge, printed flat and in one piece
fn case() -> cad.Joint fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    let j = cad.print_in_place_hinge(cad.HingeSpec { length: 40.0, pin: 5.0, leaf: 8.0, thickness: 2.4, clearance: 0.3 })?
    // your own parts lie on the bed too, and overlap the leaves
    let floor = cad.box(40.0, 30.0, 2.4, .Corner(cad.v3(0.0, -36.0, 0.0)))?
    let lid = cad.box(40.0, 30.0, 2.4, .Corner(cad.v3(0.0, 6.0, 0.0)))?
    let whole = j.join_first(floor)?.join_second(lid)?
    // the lid folds over the box with 0.3 mm to spare, also with your own parts
    whole.check()?
    whole
}
```

| Function | Makes | Stands on the bed |
| --- | --- | --- |
| `pin_hinge` | Two leaves and a pin, or a piece of wire. Folds by 180 degrees | All three lie flat |
| `box_hinge` | The same between a box of any depth and its flat lid, with a pin that snaps in, a piece of filament, a metal pin or a screw | The box upright, the lid flat beside it, the pin lying |
| `print_in_place_hinge` | The same in one print, with cones for a pin | Flat and open |
| `flat_hinge` | Two flat bars that turn beside each other, in one print. The pin is widest halfway up, and its socket is open for the other bar | Flat, at the angle `at` |
| `snap_fit` | A beam with a hook, and a housing with a ledge | On their sides, so that layers run along the beam |
| `snap_tongue` | A tongue with a hook for your own plate, and its window for your own wall | As your part does. The hook hangs over a little, and the top of the window is a bridge |
| `snap_latch` | A spring arm in front of a box, whose nose holds a flat lid shut. It is made to be opened often | Beside your wall. It bends sideways, along its layers. The nose hangs over by less than 1 mm |
| `snap_ring` | A plug with a bead, and a cap with a groove | Upright, the cap with its opening up |
| `dovetail` | A rail and a slider that stops at one end | Flat, the slider with its slot up |
| `bolt_latch` | A bolt that slides in its housing, printed in place, and a keeper | Flat |
| `ball_joint` | A ball on a stem, and a socket with fingers | The ball on its flat end, the socket with its opening up |
| `bayonet` | A plug with lugs, and a cap that turns to lock | Upright, the cap with its opening up |
| `screw_lid` | A neck with a thread, and its lid | Upright, the lid with its opening up |
| `insert_pocket` | A hole for a heat-set insert | Opening up |
| `nut_pocket` | A slot for a hex or square nut from the side, or a pocket from behind with `way: .Along`. `hex_nut` and `square_nut` know M3 to M8 | Slot: screw level, opening up. Pocket: opening up, or down with a bridge above the nut |
| `bearing_seat` | A seat for a ball bearing, such as `BEARING_608` | Opening up |
| `split_bearing_seat` | The same in a housing of two halves that part along the shaft | Both halves with the split up |

## The two halves

- Both solids of a `Joint` stand on z = 0 in their print orientation. Nothing overhangs by
  more than 45 degrees; only the flat roof of a horizontal hole bridges a gap, which
  is 0.8 times the hole's radius. `first` and `second`
  return them
- `join_first` and `join_second` attach your own part to a half, and `cut_first` and
  `cut_second` cut a shape out of it. Do not flip the half over, or it will need supports
- `place` moves the second half into its assembled position in the first. If `in_place` is true, both print
  together and are already in place
- `way_in` is how the halves assemble, and `travel` is how they move afterward
- `holds` lists the directions in which they cannot separate
- `extra` is a third part that stays with the first half, such as the pin or keeper
- `assembly` builds a tree of named parts ready for `print`. Names are prefixed with
  the joint's name so multiple joints fit into one tree
- A `Pocket` also provides a `cutter` to cut that pocket into your own part
- A `SnapTongue` has a `tongue` to add and a `window` to cut. Its `joint` is a small sample of both, to check or to
  print as a trial. Leave as much room behind the tongue as `swing` says
- A `SnapLatch` has an `arm` for the front wall of your box. `joint.with_latch(latch, place)` adds it to a hinge, and
  `pulled` returns the first half with the arm held open
- Next to a bearing, the shaft bore has width `hole`. With `closed`, the shaft ends in the bearing and
  that side keeps a wall

## What is checked

`Joint.check` verifies the halves using the [motion](mechanisms.md#motion) checker. It
proves that they assemble, keep their clearance across the full range of motion, and
hold in every direction of `holds`. With a latch, the lid stays clear of the arm wherever a finger or the lid itself pushes it, and has to stay shut
once the arm is at rest, also after it has slid back as far as the hinge lets it. The pin of a hinge has to go in last and
stay in, unless it is the one of `pin_hinge` that you glue. Call it again after joining your own
parts. It takes about a second in a release build and several seconds in a debug build. Round
halves check one facet of rotation on their own, and the full range once you attach parts to them; that takes
3 seconds for a 20 mm ring and up to 30 seconds for a 200 mm ring in a release build. A screw lid
takes about 2 seconds per turn until closed.

Each half has to be one piece, and a pin has to be held at both ends. `check` moves parts straight and does not tilt them.

Functions refuse unworkable dimensions, naming the parameter in the error:

- A wall under 0.8 mm (two lines of a 0.4 mm nozzle)
- A clearance under 0.05 mm, or under 0.2 mm when both halves print in place, since they
  would fuse
- Halves engaging by less than 0.3 mm, which would slip apart
- A part that bends or stretches beyond its allowed strain
- A latch that takes less than `least_force` or more than `most_force` to open, 1 and 10 N by default

## Clearance

Clearance is the smallest gap between the two halves. 0.2 mm suits most printers, and
0.3 mm is safer for print-in-place joints. First layers often spread wider,
so enable first-layer compensation in your slicer, or a flat-printed joint may
fuse along its bottom edge.

## Snap fits and strain

A snap fit must flex during assembly. Supply the brief peak strain your material allows
as a fraction, taken from your filament's data sheet; the library knows no
materials and does not guess. `Joint.strain` reports the required strain, and anything
higher is refused with `TooMuchStrain`. A longer or thinner beam, or less `grip`,
reduces strain.

| Joint | How the strain is estimated |
| --- | --- |
| `snap_fit` | A uniform straight beam: 1.5 x thickness x deflection / (length x length) |
| `snap_tongue` | The same, for the length from its foot to the hook |
| `snap_latch` | The same, for the length from the wall to the nose |
| `pin_hinge`, `box_hinge` with `.Snaps` | The same, for each prong of the pin. The prongs get as long as the strain asks for |
| `snap_ring` | The cap rim stretches around a rigid plug: bead / radius |
| `ball_joint` | Each finger bends as a beam; its curvature counts as thickness, so real fingers experience less |

`forced` returns both halves at peak deflection, including your own parts. `check` proves
that they clear each other while deflected and regain their clearance once sprung
back.

## An example of each

The example at the top shows `print_in_place_hinge`. Copy the one you need, change its
dimensions, and keep its `check`. Your own parts must overlap a half in its print orientation.

### `pin_hinge`

```blood
/// A cabinet door on a piece of 3 mm wire, or on the pin that comes as `extra`
fn cabinet() -> cad.Joint fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    let j = cad.pin_hinge(cad.HingeSpec { length: 30.0, pin: 3.0, leaf: 10.0, thickness: 2.0 })?
    let door = cad.box(30.0, 40.0, 2.0, .Corner(cad.v3(0.0, 8.0, 0.0)))?
    let whole = j.join_second(door)?
    whole.check()?
    whole
}
```

### `box_hinge`

```blood
/// A chest for pens, 60 mm deep. Box, lid and pin print apart, and the pin snaps in
fn pen_chest() -> cad.Joint fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    // 0.02 is the strain that the data sheet of the filament allows
    let j = cad.box_hinge(cad.BoxHingeSpec { length: 60.0, height: 60.0, lid: 2.0, pin: 4.0, held: .Snaps { allowed_strain: 0.02 } })?
    // the box is in front of its back wall at y = 0, and 5 mm longer than the hinge on both sides
    let chest = cad.cut(cad.box(70.0, 40.0, 60.0, .Corner(cad.v3(-5.0, -40.0, 0.0)))?, cad.box(66.0, 36.0, 60.0, .Corner(cad.v3(-3.0, -38.0, 2.0)))?)?
    // the lid lies on its outer face, with its back edge at y = 0
    let lid = cad.box(70.0, 40.0, 2.0, .Corner(cad.v3(-5.0, 0.0, 0.0)))?
    let whole = j.join_first(chest)?.join_second(lid)?
    // the pin goes in and stays, and the lid opens by 180 degrees
    whole.check()?
    whole
}
```

This is the hinge for a box that is too deep to print in one piece with its lid. The knuckles sit behind the back wall, on slopes of
45 degrees that need no supports, and end flush with the top of the shut lid. `first()` is the box, `second()` the lid, and
`extra` the pin, each lying the way it prints. The rim ends `clearance` below the lid, and the play of the pin lets the lid down onto it.
Put the hinge a few millimeters inside both ends of the box, so that the head of its pin does not stick out.

`held` says how the pin stays in. It goes in from the first knuckle, at x = 0:

| `held` | Pin | How it goes in |
| --- | --- | --- |
| `.Snaps { allowed_strain: 0.02 }` | The printed `extra`, 4 mm thick. Below 3 mm it has no room for its prongs | Push it until it clicks. To take it out, press its two prongs together at the far end |
| `.Filament` | A piece of filament, with `pin: 1.75`. Cut it 7 mm longer than the hinge | Melt a head onto one end, for example with a soldering iron, push it through, and melt the other end |
| `.Pressed { by: 0.1 }` | A metal pin without a head, 1.05 mm shorter than the hinge | Press it into the last knuckle, whose hole is `by` mm narrower and closed at its end. Printers make such holes narrower on their own, so try it on a short hinge first |
| `.Screw { hole: 2.5 }` | A screw, here for `pin: 3.0`, as long as the hinge | It cuts its thread into the last knuckle, where the hole is 2.5 mm. Stop before the head clamps the knuckles |

`pin_hinge(spec, .Some(held))` takes the same pins. The lid opens by 180 degrees and lies level behind the box. If nothing else is
in its way, it goes on to about 230 degrees, where it meets the slopes.

To keep the lid shut, add a [`snap_latch`](#snap_latch) whose `height` is that of the box, `clearance` and `lid` together.
`models/batterybox` is a box for 8 AA cells with this hinge and this latch. In a model, make a part of each solid:

| Part | How |
| --- | --- |
| Box | `design.part("box", whole.first())` |
| Lid | `design.part("lid", whole.second(), .{ place: whole.place.map() })` shuts it in the finished object |
| Pin | `design.part("pin", pin.solid, .{ place: pin.place.map() })` with `if whole.extra is .Some(pin)`. A bought pin is no part. Say `opening.holds(lid)?` in the movement then, as nothing else carries the open lid |

### `flat_hinge`

```blood
/// The arm of a lamp with a joint in its middle, printed flat and in one piece
fn folding_arm() -> cad.Joint fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    let j = cad.flat_hinge(cad.FlatHingeSpec {
        pin: 16.0, neck: 6.0, width: 10.0, reach: 20.0, thickness: 8.0, from: 0.0, to: 80.0, clearance: 0.3,
    })?
    // your own parts overlap the bars, and are not in the way at 80 degrees
    let foot = cad.box(40.0, 10.0, 8.0, .Corner(cad.v3(-55.0, -5.0, 0.0)))?
    let arm = cad.box(60.0, 10.0, 8.0, .Corner(cad.v3(15.0, -5.0, 0.0)))?
    let whole = j.join_first(foot)?.join_second(arm)?
    whole.check()?
    whole
}
```

Angles are those of the second bar, where 0 is straight on. The range from `from` to `to` cannot be wider than about 90
degrees, as the pin slips out of a socket that is open too far. A thicker `pin` or a narrower `neck` gives more:
the error `NoHold` says that the range is too wide, or the `grip` too small. For a chain or a clamp with several of them,
move the halves of each hinge to its axis and join those that belong to one bar, as `lock_clamp` in
`models/ladder/level7.blood` does. Then check all bars together with a `Motion`.

### `snap_fit`

```blood
/// A battery door that snaps shut. 0.02 is the strain that the data sheet of the filament allows
fn battery_door() -> cad.Joint fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    let j = cad.snap_fit(cad.SnapFitSpec { length: 18.0, thickness: 1.6, width: 6.0, grip: 1.0, allowed_strain: 0.02 })?
    // the door goes behind the base of the beam, the case behind the socket
    let door = cad.box(30.0, 8.0, 6.0, .Corner(cad.v3(-31.0, -3.0, 0.0)))?
    let case = cad.box(20.0, 8.0, 6.0, .Corner(cad.v3(23.0, -3.0, 0.0)))?
    let whole = j.join_first(door)?.join_second(case)?
    whole.check()?
    whole
}
```

### `snap_tongue`

```blood
/// A box of 60 x 40 x 25 mm that is open below, and a bottom plate that clicks into it with two tongues
fn click_box() -> (cad.Solid, cad.Solid) fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    let snap = cad.snap_tongue(cad.SnapTongueSpec { length: 13.0, thickness: 1.4, width: 8.0, wall: 2.0, grip: 1.2, allowed_strain: 0.02 })?
    snap.joint.check()?
    // the box sits 0.2 mm above the plate, whose top is at z = 0
    let shell = cad.cut(cad.box(60.0, 40.0, 25.0, .Corner(cad.v3(-30.0, -20.0, 0.2)))?, cad.box(56.0, 36.0, 24.0, .Corner(cad.v3(-28.0, -18.0, -0.8)))?)?
    let plate = cad.box(60.0, 40.0, 2.0, .Corner(cad.v3(-30.0, -20.0, -2.0)))?
    // the inside of the long walls is at y = 18 and y = -18
    for turn in [0.0f64, 180.0] {
        let place = cad.Affine.shift(cad.v3(0.0, 18.0, 0.0)).then(cad.Affine.turn_z(turn))
        plate = cad.union(plate, snap.tongue.moved(place)?)?
        shell = cad.cut(shell, snap.window.moved(place)?)?
    }
    (shell, plate)
}
```

### `snap_latch`

```blood
/// A flat box that prints in one piece with its lid. The latch opens with a finger, over and over
fn card_box() -> cad.Joint fails { cad.ShapeError, cad.PlacementError, cad.JointError, cad.MotionError, cad.JointFault } {
    // the lid turns over onto the box, so the axis is halfway up: the shut box is as high as the barrel, 2 x (8 / 2 + 2.2) mm
    let j = cad.print_in_place_hinge(cad.HingeSpec { length: 92.0, pin: 8.0, wall: 2.2, leaf: 12.0, thickness: 2.0, knuckles: 5, clearance: 0.3 })?
    // the rim ends 0.3 mm below the shut lid, and the front wall is at y = -69
    let tray = cad.cut(cad.box(92.0, 61.0, 10.1, .Corner(cad.v3(0.0, -69.0, 0.0)))?, cad.box(88.0, 57.0, 10.0, .Corner(cad.v3(2.0, -67.0, 2.0)))?)?
    let lid = cad.box(92.0, 61.0, 2.0, .Corner(cad.v3(0.0, 8.0, 0.0)))?
    // both numbers of the filament come from its data sheet: the strain that it takes each time, and its stiffness in MPa
    let latch = cad.snap_latch(cad.SnapLatchSpec { length: 26.0, thickness: 1.6, height: 12.4, lid: 2.0, grip: 0.9, allowed_strain: 0.02, modulus: 2400.0 })?
    let whole = j.join_first(tray)?.join_second(lid)?.with_latch(latch, cad.Placement.new(cad.Affine.shift(cad.v3(17.0, -69.0, 0.0)))?)?
    // the lid opens with the arm pulled out, and stays shut with the arm at rest
    whole.check()?
    whole
}
```

This is a latch for a lid on a hinge. It suits any flat lid, whether it prints in one piece with the box or beside it. The arm
stands on the bed in front of the wall, so its layers run along it and take the bend. The lid pushes the nose aside as
it comes down. To open it, put a finger behind the tab and pull it away from the box. `models/cardbox` is this box
as a model with sizes to choose.

`latch.force` is what the finger pulls with right at the nose, 2.2 N here, and `latch.tab_force` at the end of the tab, 1.2 N.
`latch.joint.strain` is how much the arm stretches, 0.4 percent.
`latch.hold` tells how hard the lid may push up from inside before the arm twists away, about 25 N. Compare it with what is in the
box: 200 g push with 2 N as they turn upside down, and with 20 N in a jolt of 10 g.

In a model, `design.latch(part, latch)?` puts these forces into what `check`, `ready` and the report say, with the limits that you gave:

```
  ok   latch cardbox: 1.7809 N (must be 1 to 10) at the end of its tab opens it, and 3.2 N at its nose. The lid may push up with 34.2 N
```

| To change | Do this |
| --- | --- |
| `TooMuchStrain`: the arm would break | A longer or thinner arm |
| `WrongForce` above `most`, or it is hard to open | A longer arm. Twice the length takes an eighth of the force |
| `WrongForce` below `least`, or it opens in a bag | A thicker or shorter arm, or a shorter `tab`. Twice the thickness takes eight times the force to open |
| `JointFault.Unlatched` from `check`: the lid lifts | `change` in the message names the size and what to set it to, such as `grip to 0.76`. That latch was built and passed `check`. If it names your own cut, that took away some of the nose, so change it first. If it says that no size of the latch helps, the lid ends too far behind the wall or slides too far on its hinge. `height` is the top of the shut lid above the bed, and the edge of the lid ends flush with the front wall. The hinge lets the lid slide back a little, and 0.3 mm of the grip have to be left then. A smaller `clearance` of the hinge helps |
| `JointFault.ArmLoose` from `check` | The foot needs a wall behind it. It goes on for 2 thicknesses from the start of the arm toward -x, so keep that far from a corner of the box |
| `JointFault.ArmBlocked` from `check` | Your own part or another latch is in the way of the arm or one with it, such as a base plate that is wider than the box. Leave a slot of 0.4 mm around the arm, and `latch.swing` in front of its tab, which goes out farther than the nose when a finger pulls there |
| `JointFault.Jams` from `check`, on a box that opens without the latch | A part of yours on the lid, such as a hook, meets the arm at some place of its way out. Keep it as far from the arm as the box |

```blood
/// The same latch at twice the thickness, which is refused with `WrongForce`: a finger would have to pull with 17.6 N
fn stiff_latch() -> cad.SnapLatch fails { cad.ShapeError, cad.JointError } {
    cad.snap_latch(cad.SnapLatchSpec { length: 26.0, thickness: 3.2, height: 12.4, lid: 2.0, grip: 0.9, allowed_strain: 0.02, modulus: 2400.0 })?
}
```

The level part of the nose prints without support, but `kit` warns about its overhang. `most_reach: .Some(1.0)` for that part answers it.
For an arm that is used every day, stay below half of the strain that the data sheet allows. To print in one piece with a flat
lid, the barrel of the hinge is as wide as the shut box is high. For a box deeper than about 25 mm, print the lid beside it instead, on a
[`box_hinge`](#box_hinge).

### `snap_ring`

```blood
/// A cap that snaps onto a tube and turns there
fn cap() -> cad.Joint fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    let j = cad.snap_ring(cad.SnapRingSpec { diameter: 20.0, grip: 0.5, height: 12.0, allowed_strain: 0.08 })?
    j.check()?
    j
}
```

### `dovetail`

```blood
/// A holder that slides onto a wall plate, and comes off to one side
fn wall_mount() -> cad.Joint fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    let j = cad.dovetail(cad.DovetailSpec { length: 30.0, neck: 8.0, height: 3.0 })?
    // both plates lie on the bed. The slider turns over on its way to the rail
    let wall = cad.box(32.2, 50.0, 2.0, .Corner(cad.v3(0.0, -25.0, 0.0)))?
    let holder = cad.box(32.2, 40.0, 2.0, .Corner(cad.v3(0.0, -20.0, 0.0)))?
    let whole = j.join_first(wall)?.join_second(holder)?
    whole.check()?
    whole
}
```

### `bolt_latch`

```blood
/// A door with a bolt that slides 8 mm into its keeper, the `extra`
fn bolted_door() -> cad.Joint fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    let j = cad.bolt_latch(cad.LatchSpec { travel: 8.0, width: 8.0, height: 5.0 })?
    let door = cad.box(25.0, 30.0, 3.0, .Corner(cad.v3(0.0, 8.5, 0.0)))?
    let whole = j.join_first(door)?
    whole.check()?
    whole
}
```

### `ball_joint`

```blood
/// A lamp head that swings in every direction
fn lamp() -> cad.Joint fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    let j = cad.ball_joint(cad.BallJointSpec { ball: 10.0, stem: 4.0, grip: 0.4, reach: 12.0, allowed_strain: 0.05 })?
    // the head is on the end of the stem. `join_first` adds a foot to the socket in the same way
    let head = cad.box(2.5, 2.5, 20.0, .Center(cad.v3(0.0, 0.0, 24.0)))?
    let whole = j.join_second(head)?
    whole.check()?
    whole
}
```

### `bayonet`

```blood
/// A lid that locks with a short turn
fn jar() -> cad.Joint fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    let j = cad.bayonet(cad.BayonetSpec { diameter: 30.0, grip: 1.5, height: 10.0 })?
    j.check()?
    j
}
```

### `insert_pocket`

```blood
/// A block of 20 x 20 x 12 mm for an M3 insert. Diameter, length and hole come from the maker of the insert
fn insert_block() -> cad.Solid fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    let pocket = cad.insert_pocket(cad.InsertSpec { diameter: 4.6, length: 5.7, hole: 4.0, thread: 3.0 })?
    pocket.joint.check()?
    // the pocket opens at the top of its own block, and has to open at the top of yours
    let high = pocket.joint.first().bounds().high.z
    let block = cad.box(20.0, 20.0, 12.0, .Corner(cad.v3(-10.0, -10.0, 0.0)))?
    cad.cut(block, pocket.cutter.moved(cad.Affine.shift(cad.v3(0.0, 0.0, 12.0 - high)))?)?
}
```

### `nut_pocket`

```blood
/// A block with a slot for an M4 nut, and a level hole for its screw
fn nut_block() -> cad.Solid fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    // or `cad.hex_nut(4.0)`, which knows these sizes
    let pocket = cad.nut_pocket(cad.NutSpec { across: 7.0, thickness: 3.2, screw: 4.0 })?
    pocket.joint.check()?
    let high = pocket.joint.first().bounds().high.z
    // the screw goes in at y = 0
    let block = cad.box(20.0, 15.0, 14.0, .Corner(cad.v3(-10.0, 0.0, 0.0)))?
    cad.cut(block, pocket.cutter.moved(cad.Affine.shift(cad.v3(0.0, 0.0, 14.0 - high)))?)?
}
```

The same for a nut that goes in from behind, along the screw:

```blood
/// A foot of 20 x 20 mm. The screw comes in at the top, and its M4 nut goes in from below
fn nut_foot() -> cad.Solid fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    // 6 mm of plastic between the screw and the nut
    let pocket = cad.nut_pocket(cad.NutSpec { across: 7.0, thickness: 3.2, screw: 4.0, way: .Along, grip: 6.0, tip: 1.0 })?
    pocket.joint.check()?
    let high = pocket.joint.first().bounds().high.z
    // the pocket opens upward, so it turns over and comes down to the bed
    let under = cad.Affine.turn_x(180.0).then(cad.Affine.shift(cad.v3(0.0, 0.0, high)))
    let foot = cad.box(20.0, 20.0, high, .Corner(cad.v3(-10.0, -10.0, 0.0)))?
    cad.cut(foot, pocket.cutter.moved(under)?)?
}
```

### `bearing_seat`

```blood
/// A plate with a seat for a skateboard bearing
fn wheel_mount() -> cad.Solid fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    let pocket = cad.bearing_seat(cad.BEARING_608)?
    pocket.joint.check()?
    let high = pocket.joint.first().bounds().high.z
    let plate = cad.box(50.0, 30.0, high, .Corner(cad.v3(-25.0, -15.0, 0.0)))?
    cad.cut(plate, pocket.cutter)?
}
```

### `split_bearing_seat`

```blood
/// Half of a housing around a skateboard bearing. Print it twice, turn one over and screw it onto the other
fn axle_half() -> cad.Solid fails { cad.ShapeError, cad.JointError, cad.MotionError, cad.JointFault } {
    // the shaft ends in the bearing, so the wall behind it stays closed
    let pocket = cad.split_bearing_seat(cad.BearingSpec { closed: true, ..cad.BEARING_608 })?
    pocket.joint.check()?
    // the middle of the bearing is halfway along this block and at its top
    let size = pocket.joint.first().bounds().high
    let half = cad.cut(cad.box(44.0, size.y, size.z, .Corner(cad.v3(-22.0, 0.0, 0.0)))?, pocket.cutter)?
    for x in [-17.5f64, 17.5] { half = cad.cut(half, cad.cylinder(1.7, size.z + 2.0, .{ at: cad.v3(x, size.y / 2.0, -1.0) })?)? }
    half
}
```

### `screw_lid`

```blood
/// The neck of a small bottle, and its lid. A `check` takes seconds here, so call it once your sizes are final
fn bottle() -> cad.Joint fails { cad.ShapeError, cad.JointError, cad.FeatureError } {
    cad.screw_lid(cad.ScrewLidSpec { diameter: 12.0, height: 4.5 })?
}
```

The closed lid touches neither the flange nor the rim. So that it closes on the rim and small things stay in, join a disk to the
floor of the lid that sticks out by `clearance`, as wide as the rim but clear of the thread.

## A tongue along a bent wall

`split_lap` cuts a wall in two, such as a fender or a cover that is too long for the bed. A tongue goes on from one piece
under or over the other, and bends as the wall does.

```blood
/// Both pieces of an arched cover, too long for the bed in one. Glue goes on the tongue, 10 mm long
fn long_cover() -> cad.LapPieces fails { cad.ShapeError, cad.FeatureError, cad.JointError, cad.LapError } {
    // half of a tube, 360 mm long, 60 mm wide and 3 mm thick
    let round = cad.cut(cad.cylinder(30.0, 360.0, .{ axis: cad.Y_AXIS })?, cad.cylinder(27.0, 362.0, .{ at: cad.v3(0.0, -1.0, 0.0), axis: cad.Y_AXIS })?)?
    let cover = cad.cut(round, cad.box(70.0, 362.0, 40.0, .Corner(cad.v3(-35.0, -1.0, -40.0)))?)?
    let spec = cad.LapSpec {
        at: cad.Plane.facing(cad.v3(0.0, 180.0, 0.0), cad.Y_AXIS)?,
        end: cad.Plane.facing(cad.v3(0.0, 190.0, 0.0), cad.Y_AXIS)?,
        // the inside of the cover
        faces: cover.faces_at([cad.v3(0.0, 50.0, 27.0)])?,
        thickness: 1.3,
    }
    cad.split_lap(cover, spec)?
}
```

- The piece behind the plane `at` keeps the tongue, which ends at the plane `end`. Along a bend, both planes go through its axis
- The tongue lies on the side that `faces` names. Put it where it does not show, or where water runs off it
- The gap over the tongue is `clearance`, 0.2 mm by default. The cut and the end of the tongue stay `end_gap` open, 0.3 mm. `tip_gap: .Some(1.0)` gives the end of the tongue another gap
- Holes go through the tongue and the wall over it, so screws can take the place of the glue
- Both pieces stay in place. Turn each of them for the bed yourself
- To cut a wall more than once, split one of the pieces again. Choose its `faces` on that piece

The result is measured. `LapError` says what is wrong, and where in the wall:

| Error | What to change |
| --- | --- |
| `CutMissed`, `EndMissed` | A plane passes beside the wall, the chosen side stops before `end`, or the gap at the end of the tongue leaves no wall in front of it |
| `PlanesMeet` | The planes cross in the wall, or `end` lies behind `at`. Move or turn `end` |
| `CannotFollow` | The wall bends too tightly there. Use a thinner tongue |
| `Thin` | Less than 0.8 mm are left of the tongue or of the wall over it, or nothing at all. A pocket over the tongue or a hole near the cut does this too. Beside a rim or a hole, the wall may be round, or beveled by up to 45 degrees |
| `Tight` | The pieces come closer than `clearance`. Use a finer `tolerance` |
| `Loose` | A groove or a hole cuts a piece off. Move the cut away from it |

For a flat cut through a thick part, with pins, see `design.split` in [models.md](models.md).

## Limits

- Only glue or screws hold the pieces of `split_lap` together
- A `snap_tongue` prints upright, with its layers across it, and breaks more easily than a `snap_fit` that lies on its side.
  Give it less strain than the data sheet allows
- For a hinged lid that is opened often, use a `snap_latch`. On a lid that prints flat, a `snap_tongue` stands up, with its layers across the bend
- Nothing stops the arm of a `snap_latch` when a finger pulls it farther than it has to go. At twice the way, the strain doubles too.
  Its force and hold are estimates for a stiff wall, and for an arm that is longer than it is high
- The hold of a hinge pin that is pressed or screwed in is that of the plastic, and `check` only proves that it overlaps its hole
- Nothing constrains a `snap_fit` along its width; use two, or add a guide
- Only friction keeps a `bolt_latch` closed, or a `bayonet` or `screw_lid` locked
- `screw_lid` chooses its own thread profile and lid dimensions. When a request specifies them, build both
  halves with `thread_ridge`, as [features.md](features.md#screws) shows
- `screw_lid` pitch goes up to half its diameter; a steeper thread would back-drive on its own
- Screws are required to hold the two halves of a `split_bearing_seat` together
- A heat-set insert melts into its hole wall, so both overlap in place. Your part
  around it must end flush with the block, or `check` reports the insert as blocked
- Your own parts are rigid, and `check` does not detect if one blocks the space a beam,
  finger, or rim needs to flex into. Leave clearance there
- Strain is an estimate. Print and test one before making many
