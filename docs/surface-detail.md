# Detail on curved faces

`Solid.raised` and `Solid.engraved` put a flat drawing on a cylinder, a cone or a
flat face, such as a name around a knob. The drawing can be a text or any
`Profile`. It bends like a sheet of paper, so lengths on the surface are those
of the drawing, and the depth is measured square to the surface.

```blood
let knob = cad.cylinder(18.0, 10.0)?
// a place on the side, and the direction where the letters stand upright
let side = knob.skin_at(cad.v3(0.0, -18.0, 5.0), cad.Z_AXIS)?
let name = font.draw("KITCHEN", .{ size: 7.0, align: .Center })?.centered()?
let raised = knob.raised(name.profiles(), side, 0.8)?
let engraved = knob.engraved(name.profiles(), side, 0.6)?
```

`skin_at` finds the face at a place and lays the origin of the drawing there. It
works outside of a part and in a hole. The same skin fits every part made from
this one, so several drawings can share it.

Give all areas that belong together in one call. They are kept apart from each
other, and the part is only cut once.

## Cones

An unrolled cone is a slice of a ring. A straight line of text leaves the edge of
the part on it and climbs. `Skin.bend` gives the radius that keeps the line level:

```blood
let slope = knob.skin_at(cad.v3(0.0, -16.0, 14.7), cad.Z_AXIS)?
let name = font.draw("LEVEL", .{ size: 6.0, align: .Center, bend: slope.bend() })?
```

Each letter keeps its shape and turns as a whole. The first line of the text runs
through the place, so do not center a bent text with `centered`.

## Balls and free shapes

No flat drawing fits a ball without stretching. `Solid.raised_along` and
`Solid.engraved_along` project it along the normal of a plane instead, and move
the surface below it in that direction:

```blood
let front = cad.Plane.new(cad.v3(0.0, -40.0, 0.0), cad.X_AXIS, cad.Y_AXIS.reversed())?
let done = ball.raised_along(name.profiles(), front, 1.0)?
// done.solid, done.longest_stretch and done.least_depth
```

Where the surface leans, the drawing gets longer by `longest_stretch` at most, and
the detail gets thinner. `least_depth` is its smallest thickness square to the surface.
A stretch above 1.25 is refused, unless you allow more.

## What is refused

| `DetailError` | Meaning |
| --- | --- |
| `OverlapsItself` | The drawing is longer than one turn. `Skin.turn_length` tells how long that is |
| `AreasMeet` | Two areas overlap, or meet when they bend |
| `TooDeep` | The detail reaches the axis of the part |
| `ThroughWall` | The cut is as deep as the `wall` that you named, or deeper |
| `OffFace` | The drawing runs over an edge, a hole or under a step, or the cut comes out on the other side. In a coarse hole, also a height that stays below the facets |
| `Blocked` | More material lies over the place, and the cut would hit it |
| `TooSteep` | The surface leans too much for a projection |
| `CannotUnroll` | A ball, a ring or a free shape. Project instead |
| `NoFace`, `NoDirection` | The place is not on one face, or "up" points out of it |

A cut that leaves a thin wall is only refused if you name the wall, since the part
does not know how thick it should be.

## Faces

The outer face of raised areas and the floor of engraved ones know their surface: a
cylinder or cone, moved by the depth. `END_FACE` and `START_FACE` number them
for each area, counted behind the faces of the part.
