# Free shapes

`cad.FreeSurface` is a smooth surface that runs through a grid of points. It
bends in both directions, and it only leaves the library as a solid: a plate or
wall of even thickness, a block that stands on a plane, or the inside of a closed
surface.

```blood
// a phone stand with a saddle, 60 x 40 mm. `u` and `v` go from 0 to 1
let saddle = cad.FreeSurface.along(7, 7) { u, v =>
    let (x, y) = (60.0 * u - 30.0, 40.0 * v - 20.0)
    cad.v3(x, y, 12.0 + (x * x - y * y) / 90.0)
}?
let stand = saddle.down_to(cad.Plane.named(.Xy)?)?
let plate = saddle.with_thickness(2.0)?
```

```blood
// a lampshade: five rings of 24 points, waves that grow towards the foot, and a wall of 1.2 mm
let shade = cad.FreeSurface.along(5, 24, .{ closed_rows: true }) { u, v =>
    let (s, c) = cad.sin_cos_degrees(360.0 * u)
    let (wave, _) = cad.sin_cos_degrees(360.0 * 6.0 * u)
    let radius = 45.0 - 20.0 * v * v + 2.5 * wave * (1.0 - v)
    cad.v3(radius * c, radius * s, 70.0 * v)
}?.with_thickness(1.2, .Back)?
```

| To | Use |
| --- | --- |
| Go through points that you have as rows | `FreeSurface.through(rows)` |
| Go through points from a formula | `FreeSurface.along(rows, columns) { u, v => ... }` |
| Follow a scan without its noise | `FreeSurface.near_points(rows, within)`. No point is left farther away than `within` |
| Pull with control points, weights and knots (NURBS) | `FreeSurface.from_controls(controls)` |
| Follow a path with an outline | `FreeSurface.sweep(outline, path, options)`, or `sweep_between(stops, path, options)` for one that changes. The options are those of `sweep` without `wall`, as `with_thickness` makes the wall. The path has to be smooth |
| Put a texture on it | [`whole_skin`](surface-detail.md#a-loft-a-sweep-or-a-shade) |
| Make a plate or wall | `with_thickness(thickness, side)` on the `.Front`, `.Back` or both sides (`.Middle`) |
| Make a block | `down_to(plane)` |
| Fill a closed surface | `filled()` |
| Ask for a place on it and the direction in front | `spot(along, up)`, with shares from 0 to 1 |

The front is the side from which rows run left to right and each successive row lies
above. Rings that run counterclockwise (seen from above) and climb upward have their
front on the outside.

## Rings and tips

With `closed_rows: true`, every row is a ring; do not repeat its first point. With
`closed_columns: true`, the last row wraps back to the first, and with both set, the
surface forms a torus. An open row whose endpoints meet also closes, with a seam
where they join.

The first or last row may repeat a single point to close to a pole. The surface stays
smooth across the pole if the surrounding rings are smooth. `filled()` caps a flat
end ring with a lid.

```blood
// a dome of rings, from a flat edge to one point on top
let dome = cad.FreeSurface.along(7, 16, .{ closed_rows: true }) { u, v =>
    let (s, c) = cad.sin_cos_degrees(360.0 * u)
    let (up, out) = cad.sin_cos_degrees(90.0 * v)
    cad.v3(30.0 * out * c, 20.0 * out * s, 15.0 * up)
}?.filled()?
```

## A patch across a loop

`cad.FreePatch` closes a loop of curves in space, like a skin stretched into a wire. The
loop may have any number of sides, and it need not be flat.

```blood
// a cushion on a round knob. The patch goes through two points and rests on the edge of the knob
let rim = cad.Wire.circle(20.0, .{ at: cad.v3(0.0, 0.0, 10.0) })?
let cushion = cad.FreePatch.across(rim, .{ points: [cad.v3(0.0, 0.0, 18.0), cad.v3(8.0, 3.0, 17.0)] })?
let knob = cad.union(cad.cylinder(20.0, 10.0)?, cushion.filled()?)?
```

```blood
// a wavy cover between four curves of different kinds
let (a, b, c, d) = (cad.v3(-30.0, -20.0, 0.0), cad.v3(30.0, -20.0, 0.0), cad.v3(30.0, 20.0, 8.0), cad.v3(-30.0, 20.0, 8.0))
let frame = cad.Wire.joined([
    cad.Wire.arc_through(a, cad.v3(0.0, -24.0, 10.0), b)?, cad.Wire.line(b, c)?
    cad.Wire.through([c, cad.v3(10.0, 22.0, 14.0), cad.v3(-10.0, 22.0, 4.0), d])?, cad.Wire.line(d, a)?
])?
let cover = cad.FreePatch.across(frame)?.with_thickness(2.0)?
```

| To | Use |
| --- | --- |
| Stretch a patch across a loop | `FreePatch.across(loop)` |
| Go through places or along curves inside | `points` and `guides` in the options |
| Go on without an edge from the surface around the loop | `FreePatch.meeting(loop) { place => front }`, with the direction in front of that surface |
| Make a plate or a block | `with_thickness` and `down_to`, as above |
| Make a cap for a flat face | `filled()`, then `cad.union` with the part |

A patch is a height field over the mean plane of its loop, so it cannot go vertical or
overhang perpendicular to that plane. `facing` in the options sets another projection direction. For
a cap that rises vertically off a wall, use a dome of rings instead.

Without interior constraints, the patch bends as little as possible. A single point far from the loop
pulls it up like a tent pole; more points or a guide curve make it rounder.
`meeting` matches the tangent at the loop, so it closes a hole in a bowl smoothly.

## Lofts with guides

`FreeSurface.loft` runs smoothly through a sequence of outlines. Each
outline is any `Wire`: a drawing on a plane via `Loop.on`, a circle, or a curve through points. Outlines must be
all closed or all open.

```blood
// a duct from a rounded box to a pipe that stands a bit to the side. It leaves both upright, with a wall of 1.6 mm
let box = cad.Loop.rounded_rectangle(50.0, 30.0, 6.0)?.on(cad.Plane.named(.Xy)?)
let pipe = cad.Wire.circle(12.0, .{ at: cad.v3(8.0, 0.0, 45.0) })?
let duct = cad.FreeSurface.loft([box, pipe], .{ start: .Leaning(0.0), end: .Leaning(0.0) })?.with_thickness(1.6, .Back)?
```

```blood
// a grip of four ovals with a round top. It may swell by 1 mm between them
let ovals = [
    cad.Wire.ellipse(14.0, 11.0)?, cad.Wire.ellipse(17.0, 13.0, .{ at: cad.v3(0.0, 0.0, 25.0) })?
    cad.Wire.ellipse(14.0, 12.0, .{ at: cad.v3(1.0, 0.0, 50.0) })?, cad.Wire.ellipse(16.0, 13.0, .{ at: cad.v3(2.0, 0.0, 75.0) })?
]
let grip = cad.FreeSurface.loft(ovals, .{ end: .Round(cad.v3(4.0, 0.0, 95.0)), bulge: 1.0 })?.filled()?
```

A whole model of such a grip, with named sizes and checks, is in `models/handle/`.

```blood
// a bent handle. One guide moves the whole loft along
let (low, high) = (cad.Wire.circle(8.0)?, cad.Wire.circle(8.0, .{ at: cad.v3(0.0, 0.0, 80.0) })?)
let bow = cad.Wire.arc_through(cad.v3(8.0, 0.0, 0.0), cad.v3(24.0, 0.0, 40.0), cad.v3(8.0, 0.0, 80.0))?
let handle = cad.FreeSurface.loft([low, high], .{ guides: [bow] })?.filled()?
```

```blood
// a box whose top runs into its walls. The walls start from the flat side of the cap, so that both have the same facets
let rim = cad.Loop.rounded_rectangle(60.0, 40.0, 12.0)?.on(cad.Plane.named(.Xy, 20.0)?)
let cap = cad.FreeSurface.loft([rim], .{ start: .Leaning(0.0), end: .Round(cad.v3(0.0, 0.0, 34.0)) })?.filled()?
let walls = cap.sheet(cap.faces_at([cad.v3(0.0, 0.0, 20.0)])?)?.extrude(20.0)?
let block = cad.union(cap, walls)?
```

| To | Use |
| --- | --- |
| Go on from a straight wall without an edge | `start: .Leaning(0.0)`, and the same for `end` |
| Go on from a wall with a draft | `.Leaning(degrees)`. Above 0 the loft grows wider along its way, below 0 narrower |
| Leave everywhere in one direction | `.Along(direction)` |
| End in the top of a dome | `end: .Round(place)`. A guide has to end level there |
| End in a tip | `end: .Point(place)` |
| Keep a direction for longer | `start_pull` and `end_pull`. 1 makes a cap close to an ellipse |
| Say how the sides run | `guides`: smooth curves that touch every outline and tip |
| Let the sides swell between the outlines | `bulge`: how many mm wider or narrower than all outlines, farther to the side, or past the first or the last one. 0.1 by default |
| Make a solid, or a wall | `filled()` and `with_thickness`, as above |

- For a cap on a straight part, loft only the cap, as in the last example. Lofting through
  the foot, rim, and tip creates one smooth curve that swells below the rim (by 1.8 mm for a
  20 mm radius). A cap on a part with different facets still fits, though `view` shows a thin
  line along rounded corners
- A loft that swells or dips past its outlines by more than `bulge` is refused with `Bulges`, reporting the location
  and amount. A flat top after a steep side triggers this too, since the surface overshoots the last outline and curves back
  down. With guides nothing is refused, because the guides dictate the sides. For open outlines and
  non-parallel closed ones, only the size is checked rather than how far they extend
- One guide shifts the whole loft. Between two guides it interpolates smoothly between both, so
  use four guides to widen it all around, or add more outlines
- `start` and `end` apply away from the guides. Near a guide, the surface follows the guide's tangent,
  so make sure the guide starts in the same direction
- A loft may fold back on itself (for example, a cup going up the outside, over its lip, and down inside). Place outlines closely spaced at
  the lip, because the surface interpolates smoothly from each to the next
- Outlines with the same number of corners match corner to corner; others match where closest. A sharp
  edge fades out toward an outline that has no corner there
- A wall needs a well-defined normal everywhere, so `with_thickness` refuses sharp edges with
  `Creased`. Round the outline's corners first
- Outlines cannot contain holes. Loft the outside and inside separately, then use `cad.cut`

## A pad or letters in the surface

`inlaid_along` lays a soft pad or letters into such a solid as a second piece, with the same depth everywhere. `InlayLip` makes its foot
wider than its face, so that it cannot come out: [surface-detail.md](surface-detail.md#inlays-in-a-second-material).

## Round edges

`cad.fillet` and `cad.chamfer` work on freeform solids just like any other. Rounding works best around a part with no
sharp corners, so give the part a rounded outline from above and intersect it with a larger surface:

```blood
// a rest for a wrist. The dish is larger than the part, and the outline cuts it to size
let dish = cad.FreeSurface.along(7, 7) { u, v =>
    let (x, y) = (90.0 * u - 45.0, 70.0 * v - 35.0)
    cad.v3(x, y, 14.0 + x * x / 250.0 + y * y / 300.0)
}?.down_to(cad.Plane.named(.Xy)?)?
let outline = cad.Profile.new(cad.Loop.rounded_rectangle(70.0, 50.0, 12.0)?)?
let pad = cad.intersect(dish, cad.extrude(outline, 40.0)?)?
// one place on the rim picks all of it, because it goes around without a corner
let rim = pad.edges_at([cad.v3(35.0, 0.0, 14.0 + 35.0 * 35.0 / 250.0)])?
let rounded = cad.fillet(pad, rim, 2.0)?
let foot = rounded.edges_at([cad.v3(35.0, 0.0, 0.0)])?
let rest = cad.chamfer(rounded, foot, .Even(0.8))?
```

| Edge | What to expect |
| --- | --- |
| Rim or foot of a part cut to a round outline, as above | Works. Here the rim took a round of 2 mm, and 4 mm was `NoEdgeRoom` |
| Ends of a ring or a loft, with a lid or as a wall | A bevel works up to about half of the wall. A round mostly works, but some radii fail with `Tangled`: try one that is 0.2 mm larger or smaller, or take the bevel |
| One side of the top or bottom of `down_to`, or of a plate | Works, and ends at the corner |
| The upright edges in the corners of `down_to` | Refused with `NoEdgeRoom`. Cut the part to a round outline instead |
| Between a cap and a wall that were made apart | No single edge, so `edges_at` can fail with `Unclear`. With `.Leaning(0.0)` there is nothing to round |

## How exact it is

- Points of `through` lie on the surface. Between them it follows a cubic. A
  ball of radius 25 mm from 9 rings of 16 points is off by less than 0.002 mm, and one from
  5 rings of 8 points by 0.03 mm
- A patch leaves its loop, its points and its guides by less than 0.003 mm. Along the
  loop `meeting` keeps to the given direction within about 1 degree
- A loft leaves its outlines and guides by less than 0.003 mm
- Flat triangles stay within the tolerance (0.01 mm unless you say otherwise)
- Thickness is measured square to the surface, at the rims as well. So a leaning wall
  has a leaning rim. Cut it with a box where it has to stand flat
- A surface of 100 x 100 points takes less than a second

Every solid is tested for crossings before it is returned.

## Faces

| Solid | `START_FACE` | `END_FACE` | Walls |
| --- | --- | --- | --- |
| `with_thickness` | back | front | 0 to 3: first row, last column, last row, first column |
| `down_to` | bottom | surface | 0 to 3 in the same way |
| `filled` | lid of the first row | lid of the last row | 0: the surface |
| `filled` of a patch | the flat side | none | 0: the patch |
| `with_thickness` and `down_to` of a patch | back or bottom | front or patch | one for each curve of the loop, in order |

A border that is closed or a tip has no wall.

## What is refused

| `FreeformError` | What to do |
| --- | --- |
| `TooThick` | The surface bends more tightly here than the wall allows. Use at most `radius`, put the wall on the opposite side, or space the points further apart |
| `Pinched` | The surface folds back here, or its points are collinear. Check for out-of-order points, or in a loft for a `start_pull` or `end_pull` that is too large |
| `Crosses` | The surface or its wall intersects itself here. In a loft, check for guides that cross outlines or arrive at a tip in a different order |
| `Creased` | A sharp edge where a wall has no single normal. This comes from repeated knots, degree 1, or an open row whose ends meet. A guide with a corner is refused as well; join its segments smoothly |
| `Overhang` | Seen from the plane, the surface goes vertical or overhangs here. Use `with_thickness` or `filled`, or take a smaller portion of the shape |
| `BelowFloor` | The surface reaches the plane here. Move the plane down |
| `Overlaps` | Seen from the plane, the border crosses itself. For a patch, pass a different direction in `facing` |
| `NotClosed` | `filled` requires closed rings, and each end must be flat or a single point. Loft outlines must be all closed or all open, and `.Leaning` and `.Round` require closed non-linear outlines |
| `Outside`, `Crowded` | A point or guide of a patch lies outside the loop, or directly above another point or the loop perpendicular to its mean plane |
| `Bulges` | A loft swells, dips, or overshoots its outlines here by `by` mm. Add an outline there, specify `start` or `end` tangents, loft the straight section separately, or allow it with `bulge` |
| `Astray` | A guide passes an outline or tip here without touching it (tolerance is 0.01 mm), or two guides hit every outline at the same points and split apart here |
| `Askew` | The direction returned by `meeting` here is not perpendicular to the loop (at a corner it must be perpendicular to both sides). A loft guide must be horizontal where it enters a `.Round` tip |
| `Uneven`, `Doubled` | Rows have different lengths or too few points, or consecutive rows coincide. A single-outline loft requires a tip |
| `BadDegree`, `BadKnots`, `BadWeight`, `BadSize` | A parameter is out of range. The doc comment on the variant gives the valid range |
| `TooFine` | Exceeds about a million facets; use fewer points or a coarser tolerance. From `loft` itself: outlines or guides exceed the 1536-column by 1024-row grid limit. Tolerance does not change that, so use simpler curves |
