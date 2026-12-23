# Joints

Joints for 3D printing: hinges, snap fits, slides, latches, ball joints, bayonets
and pockets for bought parts. Each is a function that takes sizes and a clearance,
and gives both halves as solids.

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
| `snap_fit` | A beam with a hook, and a housing with a ledge | On their sides, so that layers run along the beam |
| `snap_ring` | A plug with a bead, and a cap with a groove | Upright, the cap with its opening up |
| `dovetail` | A rail and a slider that stops at one end | Flat, the slider with its slot up |
| `bolt_latch` | A bolt that slides in its housing, printed in place, and a keeper | Flat |
| `ball_joint` | A ball on a stem, and a socket with fingers | The ball on its flat end, the socket with its opening up |
| `bayonet` | A plug with lugs, and a cap that turns to lock | Upright, the cap with its opening up |
| `insert_pocket` | A hole for a heat-set insert | Opening up |
| `nut_pocket` | A slot for a hex or square nut from the side. `hex_nut` and `square_nut` know M3 to M8 | Screw level, slot open at the top |
| `bearing_seat` | A seat for a ball bearing, such as `BEARING_608` | Opening up |

## The two halves

- Both solids of a `Joint` stand on z = 0 the way they print. Nothing leans out by
  more than 45 degrees. Only the flat roof of a level hole has to bridge a gap, which
  is 0.8 times as wide as the radius of the hole. `first` and `second`
  give them
- `join_first` and `join_second` add your own part to a half, and `cut_first` and
  `cut_second` cut a shape out of it. Do not turn the half over, or it will need support
- `place` puts the second half into the first one. If `in_place` is true, both print
  together and are in place already
- `way_in` is how the halves go together, and `travel` how they move after that
- `holds` lists the directions in which they cannot come apart
- `extra` is a third part that stays with the first half: the pin or the keeper
- `assembly` makes a tree of named parts that `print` can write. The names start with
  that of the joint, so several joints fit into one tree
- A `Pocket` also has a `cutter`, to cut the same pocket into your own part

## What is checked

`Joint.check` moves the halves with the check for [motion](mechanisms.md#motion). It
proves that they go together, that they keep their clearance over the whole range, and
that they stop in every direction of `holds`. Call it again after you join your own
parts. It takes about a second in a release build and several in a debug build. Round
halves turn by one facet only, but by the whole range once you add to them. That takes
3 seconds for a ring of 20 mm and up to 30 for one of 200 mm, in a release build.

A function refuses sizes that do not work, and the error names the size:

- A wall under 0.8 mm, which is two lines of a 0.4 mm nozzle
- A clearance under 0.05 mm, or under 0.2 mm if both halves print at once, as they
  would fuse
- Halves that overlap by less than 0.3 mm, so that they would slip apart
- A part that bends or stretches too far

## Clearance

The clearance is the smallest gap between both halves. 0.2 mm suits most printers, and
0.3 mm is safer for joints that print in place. The first layer often comes out wider,
so turn on the correction for that in your slicer, or a joint that prints flat may
stick at its lowest edge.

## Snap fits and strain

A snap fit has to bend on its way in. You give the strain that your material allows
for a moment, as a share, from the data sheet of your filament. The library knows no
materials and does not guess. `Joint.strain` is what the joint needs, and a joint that
needs more is refused with `TooMuchStrain`. A longer or thinner beam, or less `grip`,
needs less.

| Joint | How the strain is estimated |
| --- | --- |
| `snap_fit` | A straight beam of one thickness: 1.5 x thickness x deflection / (length x length) |
| `snap_ring` | The rim of the cap stretches around a stiff plug: bead / radius |
| `ball_joint` | Each finger bends as a beam. Its curve counts as thickness, so real fingers need less |

`forced` gives both halves in their most bent state, with your own parts. `check` proves
that they pass each other like that, and that they have their clearance once they spring
back.

## Limits

- Nothing holds a `snap_fit` along its width. Use two, or a guide
- Nothing but friction keeps a `bolt_latch` closed or a `bayonet` locked
- An insert melts into the wall of its hole, so both overlap in place. Your own part
  around it must end level with the block, or `check` calls the insert blocked
- Your own parts do not bend, and `check` does not look for one that stands where a beam,
  a finger or a rim has to bend to. Leave room there
- Strain is an estimate. Print one and try it before you make many
- Lids with threads are not here yet
