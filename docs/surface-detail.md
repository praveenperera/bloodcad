# Detail on curved faces

`Solid.raised`, `Solid.engraved`, and `Solid.pierced` apply a flat drawing to a cylinder,
cone, sphere, flat face, or any other face that `revolve` makes, such as a label around a
knob or a slot in a tube. The drawing can be text or any `Drawing` via `profiles()`. On
cylinders and cones it wraps like a sheet of paper, so lengths along the surface match the
drawing. Depth is measured perpendicular to the surface everywhere.

```blood
let knob = cad.cylinder(18.0, 10.0)?
// a place on the side, and the direction where the letters stand upright
let side = knob.skin_at(cad.v3(0.0, -18.0, 5.0), cad.Z_AXIS)?
let name = font.draw("KITCHEN", .{ size: 7.0, align: .Center })?.centered()?
let raised = knob.raised(name.profiles(), side, 0.8)?
let engraved = knob.engraved(name.profiles(), side, 0.6)?
```

`skin_at` finds the face at a place and lays the origin of the drawing there. Seen from where the drawing is read, its x runs to
the right and its y up. Around an upright part that is counterclockwise from above, as angles grow. It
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

The hole matches the drawing's dimensions on the surface and projects inward perpendicular to it, so it
narrows as it passes through a tube wall (by 3 of 15 mm here). For a screw hole, subtract a `cylinder` instead
to keep parallel walls. A drawing with a hole inside it leaves an isolated island.

## Cones

An unrolled cone is a sector of an annulus, so straight text climbs away from the edge
of the part. `Skin.bend` returns the bend radius that keeps the baseline level:

```blood
let slope = knob.skin_at(cad.v3(0.0, -16.0, 14.7), cad.Z_AXIS)?
let name = font.draw("LEVEL", .{ size: 6.0, align: .Center, bend: slope.bend() })?
```

Each letter keeps its shape and turns as a whole. The first line of the text runs
through the place, so do not center a bent text with `centered`.

## Balls

No flat drawing maps onto a sphere without distortion. On a sphere, each point keeps its distance
and direction from the origin point, while transverse distances shrink: by 4% at half a radius
from the origin, and by a fifth at 1.13 radii. A drawing extending farther is refused with
`TooSteep`. Depth stays uniform, and side walls stay perpendicular to the sphere:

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
`TooSteep`. The depth is even, square to the face. A height in the drawing is a length along the curve of the
face, not a difference in z: 20 mm up from the belly of this vase are 18 mm in z. `skin.place(cad.v2(0.0, 20.0))` gives the point.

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

For a mark of the same width everywhere, such as a line of a scale, draw it wider where the part is narrower. `Skin.place` tells
where a point of the drawing ends up, and so how far from the axis:

```blood
/// An upright stroke that is as wide at both ends as in its middle, on a face around the z axis that gets narrower
fn even_stroke(side: cad.Skin, width: f64, length: f64) -> cad.Drawing fails { cad.ShapeError } {
    let middle = side.place(cad.v2(0.0, 0.0))
    let right: Vec<cad.V2> = []
    let left: Vec<cad.V2> = []
    for i in 0..=20u64 {
        let y = (i.to_f64() / 20.0 - 0.5) * length
        let there = side.place(cad.v2(0.0, y))
        // drawn wider by as much as the face pulls it together there
        let half = width / 2.0 * std.f64.hypot(middle.x, middle.y) / std.f64.hypot(there.x, there.y)
        right.push(cad.v2(half, y))
        left.push(cad.v2(-half, y))
    }
    left.reverse()
    for p in left { right.push(p) }
    cad.Loop.polygon(right)?.drawing()?
}
```

The drawing may run over the edge to the next face if both run around the same axis and go
on into each other without a corner, as the two curves of this vase do. The raised or
engraved face then has no single shape, and is `Free`. A drawing on a cylinder goes on over
its smooth neighbors too, and so does a grip on any round face. On a cone and a ball a drawing
bends in its own way, so it has to stay on that face.

On a barrel and on a cylinder one drawing may go nearly all the way around, such as a band with
an opening of 0.3 mm. It has to be shorter than `Skin.turn_length`, or it is
refused as `OverlapsItself`. For a pattern without
ends use a grip or a texture with `.Around`.

## Free shapes

`Solid.raised_along` and `Solid.engraved_along` project a drawing along a plane's
normal and offset the underlying surface in that direction. This works on any surface that
is not too steep, including spheres:

```blood
let front = cad.Plane.named(.Xz, 40.0)?
let done = ball.raised_along(name.profiles(), front, 1.0)?
// done.solid, done.longest_stretch and done.least_depth
```

Where the surface leans, the drawing gets longer by `longest_stretch` at most, and
the detail gets thinner. `least_depth` is its smallest thickness square to the surface.
A stretch above 1.25 is refused as `TooSteep`. To allow more, such as 1.6, give it behind the height, or for
`engraved_along` behind the wall: `ball.raised_along(name.profiles(), front, 1.0, 1.6)?` and
`ball.engraved_along(name.profiles(), front, 1.0, .None, 1.6)?`.

## Inlays in a second material

`Solid.inlaid` and `Solid.inlaid_along` lay a drawing into a part as a piece of its own, for
a soft pad or letters in another color. One call gives the body and the inlay. They share one
surface, so there is no gap between them and no overlap, and together they look like the part.
The inlay ends flush with the surface and has the same depth everywhere, square to it. A lip
under the surface, `InlayLip`, makes the foot wider than the face and keeps the inlay in the body:

```blood
// a handle, 34 x 26 mm wide in the middle and slimmer at the ends
let cuts: Vec<cad.Section> = []
for i in 0..=8u64 {
    let z = 10.0 * i.to_f64()
    let slim = (z - 40.0) * (z - 40.0) / 500.0
    cuts.push(cad.Section.at_height(cad.Profile.new(cad.Loop.ellipse(17.0 - slim, 13.0 - slim)?)?, z))
}
let handle = cad.loft_shaped(cuts, .{ ruled: false })?
let front = cad.Plane.new(cad.v3(0.0, -30.0, 40.0), cad.X_AXIS, cad.Y_AXIS.reversed())?
let pad = cad.Loop.rounded_rectangle(14.0, 50.0, 4.0)?.drawing()?
// 3 mm deep. From 1.8 mm below the surface it is 1 mm wider all around
let soft = handle.inlaid_along(pad, front, 3.0, .Some(cad.InlayLip { width: 1.0, below: 1.8 }))?
```

- `inlaid` takes a place from `skin_at`, as `engraved` does. Its sides go in square to the
  surface, so an inlay in a round part gets narrower on the way in.
- `inlaid_along` projects the drawing along the normal of a plane, as `engraved_along` does. Its
  sides go straight back, so from the front it keeps the outline of the drawing. It also goes over
  edges between faces that lean by less than the stretch it allows. The depth is measured from
  each face, and both floors meet in a sharp corner. Under a valley that corner lies farther from
  the edge than the depth, by 15% for two slopes of 30 degrees. On a cone with a tip narrower
  than the inlay is deep, use `inlaid`, as `inlaid_along` says `TooDeep` there.
- A wide drawing on a round part soon leans too much at its sides, which is `TooSteep`. Allow a longer stretch than 1.25 behind the lip and the wall:
  `handle.inlaid_along(pad, front, 3.0, .None, .None, 1.6)?`. `inlaid` wraps the drawing around the part instead.
- A lip must not cut a piece of the body loose, such as the middle of a small ring. That is
  refused as `Loose`. A narrower lip helps.
- Print both as bodies of one part, each with its own filament, as
  [printing.md](printing.md#several-filaments) shows.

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

The grooves are V-shaped and meet in a sharp ridge, so `pitch` and `depth` set their angle: about
120 degrees for a pitch of 2 mm and a depth of 0.6 mm. A grip leaves no flat land between them. For
that, draw one groove and its land as a height map, and engrave it as a [texture](#textures):

```blood
// grooves of 90 degrees, 1.2 mm wide, one every 3 mm: 1 is the land and 0 the bottom
let line: Vec<f64> = [((0.03 * (i.to_f64() + 0.5) - 1.5).abs() / 0.6).min(1.0) for i in 0u64..100]
let groove = cad.HeightMap.new([line.clone(), line])?
let ribbed = knob.engraved_texture(groove, side, .{ span: .Around(38), height: 20.0, relief: 0.6, cell: 0.15 })?
```

The rest of this section is about `gripped`:

- The pattern closes around the part, so a whole number of grooves has to fit.
  `Grip` tells the number, and the pitch and lean that came out.
- On a cone, a barrel or a ball the pitch changes with the distance from the axis.
  `narrowest_pitch` and `widest_pitch` tell how much. The depth stays even.
- On a ball the grooves run around the axis that the skin points along.
- `length` is the whole band, with the place in its middle. At each end the grooves
  get shallower and narrower over 1 mm, or over the length in `.RunOut(3.0)`.
- With `high: .Open`, the grooves run straight through the upper end of the part. Make the band
  reach a little past it. `low` is the other end.
- A groove is a V with a sharp bottom, and straight grooves meet at their crests. So `pitch` and `depth` set the angle between its
  flanks: twice the arctangent of `pitch / (2.0 * depth)`, which is 118 degrees for a pitch of 2 mm and a depth of 0.6 mm.
- Nothing stands out, so the part still fits where it did. The crests lie about
  0.03 mm below the old surface. `Grip.crest` tells how far.

For a V of another angle, or for grooves that lie apart, sweep the V along a line on the face:

```blood
/// Cuts eight upright grooves into a vase, around a place on its front. They are 1 mm deep and 2 mm wide, a V of 90 degrees
fn with_grooves(vase: cad.Solid, front: cad.Skin) -> cad.Solid fails { cad.ShapeError, cad.DrawingError, cad.DetailError, cad.FeatureError } {
    let line = cad.Path.start(cad.v2(0.0, -10.0))?
    line.line_to(cad.v2(0.0, 10.0))?
    let way = line.on_skin(front)?
    // the path runs along y = 0 of this outline, and the tip lies 1 mm inside. The front faces -y
    let vee = cad.Profile.new(cad.Loop.polygon([cad.v2(0.0, -1.0), cad.v2(2.0, 1.0), cad.v2(-2.0, 1.0)])?)?
    let tool = cad.sweep(vee, way, .{ up: cad.Y_AXIS.reversed() })?
    let tools: Vec<cad.Solid> = []
    for i in 0..8u64 { tools.push(tool.moved(cad.Affine.turn_z(45.0 * i.to_f64()))?) }
    cad.cut_all(vase, tools)?
}
```

A groove cut this way goes in at full depth from end to end.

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

- `.Width(20.0)` creates a patch. `.Around(8)` wraps around a cylinder, a cone, a sphere, or any
  face that `revolve` makes, with 8 tiled copies, which join seamlessly if the map's left and right
  edges match.
- `fade: 3.0` tapers the relief over 3 mm from each edge, down to the surface. Without a fade, the texture
  ends in a small wall.
- `cell` sets the resolution (0.4 mm by default). Finer map details are averaged, and
  `Texture.cell` reports the resulting cell size.
- Cells merge into larger triangles where no height changes by more than the `tolerance`
  (0.01 mm by default). A tolerance of 0.03 mm makes a smaller file.
- `most_triangles` caps the textured face of the finished part at 200,000 triangles by default; exceeding it fails
  with `TooFine`, so choose a coarser tolerance or a larger `cell`.
- The texture stays at least 0.01 mm off the original surface, so its lowest points are never
  flush with it. Only where it runs out over a `fade` does it go through the surface. On a curved surface the offset grows by twice the `tolerance` and by how far the
  facets of the part lie below it: 0.05 mm by default, but 0.15 mm at a tolerance of 0.05 mm.
  `Texture.margin` reports it.
- `read_height_map(png, .Brightness)` converts a color image by luminance, and
  `.Red`, `.Green`, or `.Blue` reads a single channel. Without a channel mode, color images fail with
  `NotGray`, since color images usually do not encode height. In a photo, brighter regions become
  higher and shadows become dents.
- Images must be PNG files of up to 16 million pixels (convert photos to PNG first). Transparent
  pixels are refused. For 16-bit channels and alpha values, only the upper 8 bits are used.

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
- A ball or a dome closes at its top. All of the map becomes one height there. A side that ends in a
  sharp point cannot take a texture up to it, because the relief is deeper than the point is wide.
- Only faces that one `revolve` made join into one skin. After a `union`, each part keeps its own.
- After a cut, the skin covers what is left of the face around the place.
- A ring closes both ways, so the top edge of the map has to fit its bottom edge as well.
- An `.Open` end may cut through a rim, but not into a hole, a bore or a cavity behind it. A wall
  that is thinner than the relief is refused with `OffFace(place)` as well, also next to the rim.
  So is a hollow like a funnel that leaves less of the rim than the relief, since the rim would get lower.
- A raised texture cannot have `.Open` ends. Leave some space to the end of the part.
- `TooDeep(place)` tells where the relief is deeper than the surface is round, so that it
  would fold into itself.
- `models/vase/` is a whole model: a hollow vase of 100 mm with a picture in its wall, which a light
  inside shows. It takes about 60,000 triangles. For your own picture, read it with `read_height_map`.
- A patch on a ball shrinks away from its place, as a drawing does. One on a cone or a cylinder
  is true to its size everywhere.

### A loft, a sweep or a shade

A texture also goes on a [free surface](freeform.md). The solid does not know its surface there,
so keep the surface, make the solid from it, and lay the skin on the surface:

```blood
let shade = cad.FreeSurface.along(9, 48, .{ closed_rows: true }) { u, v =>
    let (s, c) = cad.sin_cos_degrees(360.0 * u)
    let (wave, _) = cad.sin_cos_degrees(360.0 * 4.0 * u)
    let radius = 20.0 + 2.0 * wave * v
    cad.v3(radius * c, radius * s, 40.0 * v)
}?
let on = shade.whole_skin()?
let lamp = shade.with_thickness(3.0, .Back)?.engraved_free_texture(waves, on, .{
    span: .Around(6), height: on.size().y, relief: 1.2, low: .Open, high: .Open
})?
let narrow = lamp.least_cell()   // 0.36 mm wide, and largest_cell() is 0.4 mm wide
```

- `whole_skin` covers all of the surface, and `skin_at(along, up)` takes a place by its shares of the
  way, from 0 to 1, as `spot` does. The right of the map runs along the rows, seen from outside.
  Where the surface ends in a curved edge, make the texture 0.03 mm smaller than `size`.
- `size` has the lengths of the row and of the column through the place. On those two lines the map is
  true to its size. Elsewhere it gets longer or shorter both ways, since no sheet fits such a surface.
  `Texture.scale` has the factors of the least and the largest cell, and how far a cell leans out of
  its right angle.
- For the other face of a wall, name its `height` over the surface. With `with_thickness(3.0, .Back)`
  the inside of the shade is `shade.whole_skin(-3.0)`.
- For a loft use `FreeSurface.loft`, and for a sweep `FreeSurface.sweep` or `sweep_between`. The solids
  of `loft_shaped` can lie farther from these surfaces. More than 0.1 mm is refused with `OffFace` or
  `NoFace`.
- `Creased(place)` tells where the surface has a sharp edge. A texture fits beside it, not over it.

## What a nozzle can print

`Nozzle` checks before printing whether a detail will survive the lines of a 0.4 mm nozzle: 0.45 mm wide, as OrcaSlicer
draws them by default, in 0.2 mm layers. Use `Nozzle.new` for other sizes:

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
| `strokes_hold`, `gaps_hold` | Every stroke has `least_stroke`, 0.5 mm here. A round line fits into every gap, no letter breaks or joins its neighbor, a tip loses at most two lines, a notch at most five, and all corners together less than a tenth of the area |
| `depth_shows` | The detail is at least two layers deep on a face that looks up, or half a line on an upright face |
| `ledges_hold` | Letters on an upright face stand out by two lines at most, 0.9 mm here. Farther out their lower side needs support |
| `holds` for a grip | After the line has rounded crests and grooves, half of the depth and 0.2 mm are left, and no flank leans out by more than 45 degrees |
| `holds` for a texture | The depth shows, at least half of the ups and downs is left after the line has rounded them, and nothing on an upright face leans out by more than 45 degrees |

`least_stroke` is a ninth more than the line, since OrcaSlicer [leaves out](orcaslicer.md#several-filaments) strokes that are
not wider than it. `least_stroke_on_bed` is 0.55 mm here. `kit` uses the same two numbers for its `body-width` check.

The first is geometry. The others are rules of thumb, which no print has tested yet.
[examples/knob](../examples/knob) uses all of them.

The part stands upright for these checks, with the up direction of the skin upwards. So
the lean of a cone counts too: one that gets wider towards the top leaves less room for
flanks, and one that gets narrower leaves more.

## What is refused

Errors about a drawing carry the place on the part where it does not fit, in mm.

| `DetailError` | Meaning |
| --- | --- |
| `OverlapsItself(place)` | The drawing exceeds one full wrap. `Skin.turn_length` returns the circumference |
| `AreasMeet(place)` | Two regions overlap, or collide once wrapped |
| `TooDeep(place)` | The feature reaches the axis or center of the part, or folds into itself over a sharp bend, or a freeform surface ends too early for an inlay of that depth. For `pierced`, solid material extends all the way to the axis |
| `Creased(place)` | A texture reaches over a sharp edge of a free surface |
| `ThroughWall` | The cut reaches or exceeds the specified `wall` thickness |
| `OffFace(place)` | The drawing crosses an edge, hole, or step, or exits the opposite side. On a coarse hole, this can also happen if the height stays below the chordal facets |
| `Blocked(place)` | Extra material lies over the region or closely behind a hole wall where the cut would hit it |
| `Loose(place)` | The lip of an inlay cuts a piece out of the body |
| `TooSteep(place)` | The surface slopes too steeply for projection, the drawing wraps too far around a sphere, or it reaches a place on a turned face that is 1.25 times wider or narrower |
| `CannotUnroll` | A freeform surface (project instead), or an unrolled edge on a sphere or a bulging face |
| `AcrossCut` | The face boundary winds back and forth across the unwrap seam. Choosing another origin point moves that seam |
| `CannotClose` | A grip, a wrapped texture, or `whole_skin_at` on a flat face, or a free surface whose rows do not close |
| `BadTexture` | A height map with uneven rows or values outside 0 to 1, or a texture with no size or with a `fade` over more than half of it |
| `BadPitch`, `BadBand`, `BadLean` | Fewer than 6 grooves, run-outs longer than the band, or an angle outside 5 to 85 degrees |
| `NoFace`, `NoDirection` | The point does not lie on a single face, or "up" points off the surface |

A grip with an `Open` end is not checked for holes and steps below it.

A cut that leaves a thin wall is only refused if you name the wall, since the part
does not know how thick it should be.

## Faces

The outer face of raised areas and the floor of engraved ones know their surface: a
cylinder, cone, ball or turned curve, moved by the depth. `END_FACE` and `START_FACE` number them
for each area, counted behind the faces of the part. The floor of a grip is
`START_FACE` too, but has no exact surface.
