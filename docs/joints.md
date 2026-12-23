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
| `print_in_place_hinge` | The same in one print, with cones for a pin | Flat and open |
| `flat_hinge` | Two flat bars that turn beside each other, in one print. The pin is widest halfway up, and its socket is open for the other bar | Flat, at the angle `at` |
| `snap_fit` | A beam with a hook, and a housing with a ledge | On their sides, so that layers run along the beam |
| `snap_tongue` | A tongue with a hook for your own plate, and its window for your own wall | As your part does. The hook hangs over a little, and the top of the window is a bridge |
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
- Next to a bearing, the shaft bore has width `hole`. With `closed`, the shaft ends in the bearing and
  that side keeps a wall

## What is checked

`Joint.check` verifies the halves using the [motion](mechanisms.md#motion) checker. It
proves that they assemble, keep their clearance across the full range of motion, and
hold in every direction of `holds`. Call it again after joining your own
parts. It takes about a second in a release build and several seconds in a debug build. Round
halves check one facet of rotation on their own, and the full range once you attach parts to them; that takes
3 seconds for a 20 mm ring and up to 30 seconds for a 200 mm ring in a release build. A screw lid
takes about 2 seconds per turn until closed.

Functions refuse unworkable dimensions, naming the parameter in the error:

- A wall under 0.8 mm (two lines of a 0.4 mm nozzle)
- A clearance under 0.05 mm, or under 0.2 mm when both halves print in place, since they
  would fuse
- Halves engaging by less than 0.3 mm, which would slip apart
- A part that bends or stretches beyond its allowed strain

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
- No joint here is a latch for a hinged lid that is opened often. On a lid that prints flat, a `snap_tongue` stands up, with its layers across the bend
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
