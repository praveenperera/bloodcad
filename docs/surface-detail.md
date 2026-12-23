# Detail on curved faces

`Solid.raised`, `Solid.engraved` and `Solid.pierced` put a flat drawing on a cylinder,
a cone, a ball, a flat face or any other face that `revolve` makes, such as a name around
a knob or a slot in a tube. The
drawing can be a text or any `Drawing` through `profiles()`. On a cylinder and a cone it
bends like a sheet of paper, so lengths on the surface are those of the drawing. The
depth is measured square to the surface everywhere.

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

## Bosses, pockets and holes

Any drawing works, not only letters. `pierced` goes through the wall and stops in the
space behind it, so a slot in a tube leaves the other side alone:

```blood
let tube = cad.cut(cad.cylinder(15.0, 40.0)?, cad.cylinder(12.0, 42.0, .{ at: cad.v3(0.0, 0.0, -1.0) })?)?
let front = tube.skin_at(cad.v3(0.0, -15.0, 20.0), cad.Z_AXIS)?
let slot = cad.Loop.rounded_rectangle(14.0, 5.0, 2.5)?.drawing()?
let vented = tube.pierced(slot.profiles(), front)?
let boss = tube.raised(cad.Loop.circle(4.0)?.drawing()?.profiles(), front, 2.0)?
```

The hole has the size of the drawing on the surface and goes in square to it. So it gets
narrower on the way into a tube, by 3 of 15 mm here. For a screw, cut a `cylinder` instead,
whose sides stay parallel. An area with a hole in it leaves a loose piece.

## Cones

An unrolled cone is a slice of a ring. A straight line of text leaves the edge of
the part on it and climbs. `Skin.bend` gives the radius that keeps the line level:

```blood
let slope = knob.skin_at(cad.v3(0.0, -16.0, 14.7), cad.Z_AXIS)?
let name = font.draw("LEVEL", .{ size: 6.0, align: .Center, bend: slope.bend() })?
```

Each letter keeps its shape and turns as a whole. The first line of the text runs
through the place, so do not center a bent text with `centered`.

## Balls

No flat drawing fits a ball without stretching. On a ball each point keeps its distance
and its direction from the place, and lines across get shorter: by 4% at half a radius
from the place, and by a fifth at 1.13 radii. A drawing that goes farther is refused as
`TooSteep`. The depth is even, and the walls are square to the ball:

```blood
let ball = cad.sphere(20.0)?
let top = ball.skin_at(cad.v3(0.0, 0.0, 20.0), cad.Y_AXIS)?
let star = cad.Loop.polysides(9.0, 5, -2.5)?.drawing()?
let starred = ball.engraved(star.profiles(), top, 1.0)?
```

## Barrels, rings and vases

A turned face that bulges or narrows takes drawings too. Lengths up and down along the
face are true, and so are those around it at the height of the place. Where the part is
wider, the drawing gets as much wider, and where it is narrower, it gets narrower. A
drawing that reaches a place where this is more than a factor of 1.25 is refused as
`TooSteep`. The depth is even, square to the face:

```blood
let side = cad.Path.start(cad.v2(0.0, 0.0))?
side.line_to(cad.v2(15.0, 0.0))?
side.cubic_to(cad.v2(19.0, 6.0), cad.v2(24.0, 12.0), cad.v2(24.0, 22.0))?
side.cubic_to(cad.v2(24.0, 34.0), cad.v2(14.0, 36.0), cad.v2(14.0, 48.0))?
side.line_to(cad.v2(0.0, 48.0))?
let vase = cad.revolve(cad.Profile.new(side.close()?)?)?
// the belly is at a height of 22 mm, and the place belongs to one of the two curves
let belly = vase.skin_at(cad.v3(0.0, -24.0, 21.0), cad.Z_AXIS)?
let name = font.draw("VASE", .{ size: 11.0, align: .Center })?.centered()?
let named = vase.raised(name.profiles(), belly, 1.0)?
// 20 mm farther up, where the neck begins
let neck = vase.skin_at(belly.place(cad.v2(0.0, 20.0)), cad.Z_AXIS)?
let rough = named.gripped(neck, .{ pattern: .Diamond(30.0), pitch: 2.5, depth: 0.7, length: 10.0 })?
```

The drawing may run over the edge to the next face if both run around the same axis and go
on into each other without a corner, as the two curves of this vase do. The raised or
engraved face then has no single shape, and is `Free`. A drawing on a cylinder goes on over
its smooth neighbors too, and so does a grip on any round face. On a cone and a ball a drawing
bends in its own way, so it has to stay on that face.

## Free shapes

`Solid.raised_along` and `Solid.engraved_along` project a drawing along the normal of a
plane, and move the surface below it in that direction. This works on any surface that
leans little enough, also on a ball:

```blood
let front = cad.Plane.named(.Xz, 40.0)?
let done = ball.raised_along(name.profiles(), front, 1.0)?
// done.solid, done.longest_stretch and done.least_depth
```

Where the surface leans, the drawing gets longer by `longest_stretch` at most, and
the detail gets thinner. `least_depth` is its smallest thickness square to the surface.
A stretch above 1.25 is refused, unless you allow more.

## Drawings that follow the edge

`Solid.face_outline_at` unrolls the outer edge of a flat or round face into a drawing
with true lengths. Change the drawing and put it back, for a border or a frame:

```blood
let side = part.face_outline_at(cad.v3(0.0, -10.0, 8.0), cad.Z_AXIS)?
let border = side.outline().to_owned().drawing()?.offset(-1.0)?
let frame = border.cut(border.offset(-1.5)?)?
let framed = part.raised(frame.profiles(), side.skin(), 0.5)?
```

A face that goes all the way around is cut open on the far side of the part. A whole
cylinder gives a rectangle, and a whole cone a slice of a disk. Openings in the face
are left out, but `Solid.sheet` draws flat faces with theirs. Round edges come as short
straight lines between the points of the part.

`FaceOutline.fitted` stretches a drawing over the face, so that the square from (0, 0) to
(1, 1) covers the box around the unrolled outline.

## Wires on a face

`Path.on_skin` and `Loop.on_skin` lay a path on the surface as a wire, for a rib or a
groove along it. A slanted line around a cylinder becomes a helix, also for many turns.
`Skin.place` gives a single point, also at a height over the surface. A path on a
cylinder, a cone or a ball stays on that surface past the end of the face, as if it went on. It does
not follow a smooth neighbor as a drawing can:

```blood
let rod = cad.cylinder(10.0, 30.0)?
let around = rod.skin_at(cad.v3(0.0, -10.0, 5.0), cad.Z_AXIS)?
let climb = cad.Path.start(cad.v2(0.0, 0.0))?
climb.line_to(cad.v2(120.0, 20.0))?
let way = climb.on_skin(around)?
let groove = cad.cut(rod, cad.sweep(cad.Profile.new(cad.Loop.circle(1.0)?)?, way)?)?
// the point 5 mm to the right of the place, 2 mm over the surface
let above = around.place(cad.v2(5.0, 0.0), 2.0)
```

## Grips

`Solid.gripped` cuts grooves into a band around a cylinder, a cone, a ball or any
other turned face, such as a knob, or into the wall of a hole:

```blood
let side = knob.skin_at(cad.v3(0.0, -18.0, 17.0), cad.Z_AXIS)?
let grip = knob.gripped(side, .{ pattern: .Diamond(30.0), pitch: 2.0, depth: 0.6, length: 14.0 })?
// grip.solid, and grip.pitch, which is 1.98 mm here because 57 grooves fit
```

| `GripPattern` | Grooves |
| --- | --- |
| `.Straight` | Along the axis |
| `.Diagonal(30.0)` | Rise to the right by 30 degrees from the axis, or to the left with -30 |
| `.Diamond(30.0)` | Both ways, with a pyramid between them |

- The pattern closes around the part, so a whole number of grooves has to fit.
  `Grip` tells the number, and the pitch and lean that came out.
- On a cone, a barrel or a ball the pitch changes with the distance from the axis.
  `narrowest_pitch` and `widest_pitch` tell how much. The depth stays even.
- On a ball the grooves run around the axis that the skin points along.
- `length` is the whole band, with the place in its middle. At each end the grooves
  get shallower and narrower over 1 mm, or over the length in `.RunOut(3.0)`.
- With `high: .Open`, the grooves run straight through the upper end of the part. Make the band
  reach a little past it. `low` is the other end.
- Nothing stands out, so the part still fits where it did. The crests lie about
  0.03 mm below the old surface. `Grip.crest` tells how far.

## Textures

`Solid.raised_texture` and `Solid.engraved_texture` put a height map on a face, from 0 for
the lowest place to 1 for the highest:

```blood
// from numbers, or from a gray picture, black as 0 and white as 1
let bumps = cad.HeightMap.stretched(rows)?
let map = files.read_height_map(png)?
let t = knob.raised_texture(map, side, .{ span: .Around(8), height: 12.0, relief: 0.6 })?
// t.solid, t.cell, t.triangles, t.overhang
```

- `.Width(20.0)` makes a patch. `.Around(8)` goes around a cylinder, a cone, a ball or any
  face that `revolve` makes, with 8 copies. They fit if the left edge of the map fits its
  right edge.
- `fade: 3.0` lets the relief run out over 3 mm from each edge, down to a step of
  `Texture.margin`.
- `cell` is the resolution, 0.4 mm if you name none. Finer parts of the map are averaged, and
  `Texture.cell` tells the size that came out.
- Cells join into larger triangles where no height changes by more than the `tolerance`, 0.01 mm
  if you name none. A tolerance of 0.03 mm makes a smaller file.
- `most_triangles` limits the textured face, to 200,000 if you name none. A larger one is
  refused as `TooFine`, so take a coarser tolerance or larger cells.
- The whole texture stays at least 0.01 mm off the old surface, and a little more on a round
  one, so its lowest places are not flush with it. `Texture.margin` tells how far.
- `read_height_map(png, .Brightness)` takes a picture in color by how bright it looks, and
  `.Red`, `.Green` or `.Blue` takes one of its colors. Without that, color is refused with
  `NotGray`, as such a picture often holds something else than heights. A photo becomes
  higher where it is lighter, and shadows become dents.
- Pictures are PNG files of up to 16 million pixels. Save a photo as PNG first. Transparent
  pixels are refused. Of 16 bits per color, and for how solid a pixel is, the upper 8 count.

### A whole vase, ball or ring

`whole_skin_at` lays a skin over a turned face from end to end, also over neighbors that
join it without a corner. Its `length` is the height for a texture that covers all of it:

```blood
let side = cad.Path.start(cad.v2(0.0, 0.0))?
side.line_to(cad.v2(20.0, 0.0))?
side.cubic_to(cad.v2(24.0, 14.0), cad.v2(30.0, 22.0), cad.v2(30.0, 40.0))?
side.cubic_to(cad.v2(30.0, 62.0), cad.v2(18.0, 66.0), cad.v2(18.0, 84.0))?
side.line_to(cad.v2(18.0, 100.0))?
side.line_to(cad.v2(0.0, 100.0))?
let vase = cad.revolve(cad.Profile.new(side.close()?)?)?
let all = vase.whole_skin_at(cad.v3(0.0, -18.0, 92.0), cad.Z_AXIS)?
// open ends cut through the rims, so no edge of the old side is left there
let relief = vase.engraved_texture(waves, all.skin, .{
    span: .Around(6), height: all.length, relief: 1.2, low: .Open, high: .Open
})?
let (least, largest) = (relief.least_cell(), relief.largest_cell())   // 0.24 and 0.4 mm wide
```

- Along the side the map is true to its size. Around the axis it is as wide as the face there:
  `least_cell` and `largest_cell` tell how much, and `Texture.scale` says the same as factors.
  No cell gets larger than `cell`.
- A ball or a dome closes at its top. All of the map becomes one height there.
- A ring closes both ways, so the top edge of the map has to fit its bottom edge as well.
- An `.Open` end may cut through a rim, but not into a hole, a bore or a cavity behind it. That is
  refused with `OffFace(place)`.
- A raised texture cannot have `.Open` ends. Leave some space to the end of the part.
- `TooDeep(place)` tells where the relief is deeper than the surface is round, so that it
  would fold into itself.
- A patch on a ball shrinks away from its place, as a drawing does. One on a cone or a cylinder
  is true to its size everywhere.

## What a nozzle can print

`Nozzle` tells before you print whether a detail survives a line of 0.4 mm in layers
of 0.2 mm, or of another size with `Nozzle.new`:

```blood
let nozzle = cad.Nozzle.standard()
let letters = nozzle.legibility(name)?              // strokes_hold, gaps_hold, widths
let relief = nozzle.relief(0.6, .Upright)           // depth_shows, ledges_hold
let print = nozzle.grip(grip)                       // depth_left, overhang, holds
let waves = nozzle.texture(t, .Upright)             // detail_left, depth_shows, overhang, holds
```

`widths` has the thinnest and the widest stroke and the narrowest gap, with their places.
[text.md](text.md#strokes-and-gaps) tells how they are measured.

| Check | Passes when |
| --- | --- |
| `strokes_hold`, `gaps_hold` | A round line fits into every stroke and every gap, no letter breaks or joins its neighbor, a tip loses at most two lines, a notch at most five, and all corners together less than a tenth of the area |
| `depth_shows` | The detail is at least two layers deep on a face that looks up, or half a line on an upright face |
| `ledges_hold` | Letters on an upright face stand out by two lines at most, 0.8 mm here. Farther out their lower side needs support |
| `holds` for a grip | After the line has rounded crests and grooves, half of the depth and 0.2 mm are left, and no flank leans out by more than 45 degrees |
| `holds` for a texture | The depth shows, at least half of the ups and downs is left after the line has rounded them, and nothing on an upright face leans out by more than 45 degrees |

The first is geometry. The others are rules of thumb, which no print has tested yet.
[examples/knob](../examples/knob) uses all of them.

The part stands upright for these checks, with the up direction of the skin upwards. So
the lean of a cone counts too: one that gets wider towards the top leaves less room for
flanks, and one that gets narrower leaves more.

## What is refused

Errors about a drawing carry the place on the part where it does not fit, in mm.

| `DetailError` | Meaning |
| --- | --- |
| `OverlapsItself(place)` | The drawing is longer than one turn. `Skin.turn_length` tells how long that is |
| `AreasMeet(place)` | Two areas overlap, or meet when they bend |
| `TooDeep(place)` | The detail reaches the axis or the center of the part, or folds into itself over a sharp bend. For `pierced`, there is material as far as the axis |
| `ThroughWall` | The cut is as deep as the `wall` that you named, or deeper |
| `OffFace(place)` | The drawing runs over an edge, a hole or under a step, or the cut comes out on the other side. In a coarse hole, also a height that stays below the facets |
| `Blocked(place)` | More material lies over the place, or close behind the wall of a hole, and the cut would hit it |
| `TooSteep(place)` | The surface leans too much for a projection, or a drawing goes too far around a ball, or to a place on a turned face that is 1.25 times wider or narrower |
| `CannotUnroll` | A free shape. Project instead. Also an unrolled edge of a ball or a bulging face |
| `AcrossCut` | The edge of a face winds back and forth across the line where it is cut open. Another place moves that line |
| `CannotClose` | A grip, a texture around, or `whole_skin_at` on a flat face |
| `BadTexture` | A height map with uneven rows or numbers outside 0 to 1, or a texture without a size or with a `fade` over more than half of it |
| `BadPitch`, `BadBand`, `BadLean` | Fewer than 6 grooves, run-outs longer than the band, or a lean outside 5 to 85 degrees |
| `NoFace`, `NoDirection` | The place is not on one face, or "up" points out of it |

A grip with an `Open` end is not checked for holes and steps below it.

A cut that leaves a thin wall is only refused if you name the wall, since the part
does not know how thick it should be.

## Faces

The outer face of raised areas and the floor of engraved ones know their surface: a
cylinder, cone, ball or turned curve, moved by the depth. `END_FACE` and `START_FACE` number them
for each area, counted behind the faces of the part. The floor of a grip is
`START_FACE` too, but has no exact surface.
