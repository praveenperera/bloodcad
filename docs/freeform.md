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
| Make a plate or wall | `with_thickness(thickness, side)` on the `.Front`, `.Back` or both sides (`.Middle`) |
| Make a block | `down_to(plane)` |
| Fill a closed surface | `filled()` |
| Ask for a place on it and the direction in front | `spot(along, up)`, with shares from 0 to 1 |

The front is the side from which rows run to the right and the next row lies
above. Rings that run counterclockwise, seen from above, and go up have their
front outside.

## Rings and tips

With `closed_rows: true` every row is a ring. Do not repeat its first point. With
`closed_columns: true` the last row leads back to the first one, and with both the
surface is a ring like a torus. An open row whose ends meet closes as well, with an
edge where it meets.

The first or last row may be one point again and again. The surface closes
there and is smooth across it, if the rings around it are. `filled()` closes a flat
ring at an end with a lid.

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

A patch is a height over the mean plane of its loop. So it cannot stand upright or
hang over, seen square to that plane. `facing` in the options sets another direction. For
a cap that leaves a wall upwards, take a dome of rings instead.

Without anything inside, the patch bends as little as it can. One point far from the loop
pulls it up like the pole of a tent. More points or a guide make it rounder.
`meeting` keeps the bend at the loop, so it closes a hole in a bowl exactly.

## How exact it is

- Points of `through` lie on the surface. Between them it follows a cubic. A
  ball of radius 25 mm from 9 rings of 16 points is off by less than 0.002 mm, and one from
  5 rings of 8 points by 0.03 mm
- A patch leaves its loop, its points and its guides by less than 0.003 mm. Along the
  loop `meeting` keeps to the given direction within about 1 degree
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
| `TooThick` | The surface bends more tightly at this place than the wall allows. Take at most `radius`, put the wall on the other side, or move the points there apart |
| `Pinched` | The surface folds back at this place, or its points lie on one line. Look for points in the wrong order |
| `Crosses` | The surface or its wall runs into itself at this place |
| `Creased` | A sharp edge, where a wall has no direction. It comes from repeated knots, a degree of 1, or an open row whose ends meet |
| `Overhang` | Seen from the plane, the surface is upright or leans over here. Use `with_thickness` or `filled`, or a lower share of the shape |
| `BelowFloor` | The surface reaches the plane here. Move the plane down |
| `Overlaps` | Seen from the plane, the border crosses itself. For a patch, name another direction in `facing` |
| `NotClosed` | `filled` needs rings, and each end must be flat or one point |
| `Outside`, `Crowded` | A point or guide of a patch lies outside of the loop, or right above another one or the loop, seen square to its mean plane |
| `Askew` | The direction that `meeting` gives at this place is not square to the loop. In a corner it has to be square to both sides |
| `Uneven`, `Doubled` | Rows of different lengths or too few points, or a row that lies on the next one |
| `BadDegree`, `BadKnots`, `BadWeight`, `BadSize` | A number is out of its range. The comment on the variant says which one works |
| `TooFine` | More than about a million pieces. Use fewer points or a coarser tolerance |
