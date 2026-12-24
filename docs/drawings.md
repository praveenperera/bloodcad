# Curves and drawings

Everything flat is made of lines, circular and elliptical arcs, and cubic Bezier
curves. They stay exact until a solid is made, which cuts them into facets.

| Type | What it is |
| --- | --- |
| `Curve` | One edge |
| `Path` | An open chain of curves, drawn like with a pen |
| `Loop` | A closed chain |
| `Profile` | One outline with its holes |
| `Drawing` | One or more profiles that lie apart. It is never empty |
| `Sheet` | A drawing on a plane in space |
| `Wire` | A chain of curves in space, such as a helix |

This frame has round corners and four screw holes:

```blood
fn frame() -> cad.Solid fails { cad.ShapeError, cad.DrawingError } {
    let plate = cad.Loop.rectangle(60.0, 40.0)?.drawing()?.fillet(6.0)?
    let ring = plate.cut(plate.offset(-5.0)?)?
    let screw = cad.Loop.circle(1.6)?.drawing()?
    let holes = screw.copies([
        cad.Affine2.shift(27.5, 0.0), cad.Affine2.shift(-27.5, 0.0),
        cad.Affine2.shift(0.0, 17.5), cad.Affine2.shift(0.0, -17.5),
    ])?
    ring.cut(holes)?.extrude(2.0)?
}
```

## Draw

- `Path.start` puts the pen down. `line_to`, `arc_through`, `tangent_arc_to`,
  `sagitta_arc_to`, `bulge_arc_to`, `ellipse_to`, `cubic_to`, `smooth_to`,
  `through` and others draw. Most have a form without `_to` that takes a
  distance from the pen
- `cut_corner` rounds, bevels or opens up the corner before the last edge. A
  dogbone lets a square part fit into a corner that a round tool cut
- `Path.close` closes the path with a line, `close_mirrored` with its mirror
  image, and `close_cut` with a cut corner
- `Loop.rectangle`, `rounded_rectangle`, `soft_rectangle`, `circle`, `ellipse`,
  `polysides`, `sector`, and `polygon` create standard shapes around the origin
- `Loop.polysides(radius, sides)` takes the circumradius (to the vertices), with the first vertex on +y. For a
  flat-to-flat size, divide half of it by `cad.sin_cos_degrees(180.0 / sides).1`: a hexagon 10 mm across flats is
  `cad.Loop.polysides(5.0 / cad.sin_cos_degrees(30.0).1, 6)`
- `rectangle` and `rounded_rectangle` also start at a corner: `cad.Loop.rectangle(130.0, 12.0, .Corner(cad.v2(-50.0, -30.0)))`
  reaches from there to x = 80 and y = -18. `.Center(place)` puts the middle somewhere else
- `Loop.sector(radius, from, to)` is a slice of a circle, counterclockwise between two angles in degrees from +x.
  A fourth number cuts out its inner radius: `cad.Loop.sector(13.0, 288.0, 25.0, 9.5)` is a piece of a ring that goes over 0°
- `Loop.rounded_rectangle(20.0, 5.0, 2.5)` makes a slot with round ends, since its corner radius is half its width
- `Path.along` follows a function, and `Loop.through` passes smoothly through
  points
- `Loop.near_points` fits a smooth outline to scanned or measured points
  with up to `noise` error, such as 0.1 mm. `Path.near_points` does the same for one
  side so an outline can keep sharp corners
- `Drawing.from_loops` sorts loose loops into outlines and holes, and
  `Drawing.filled` accepts overlapping loops, such as letters

## Change

- `join`, `cut`, and `common` combine drawings, and `join_all` and `cut_all` handle
  many at once. Lines, arcs, and Beziers stay exact
- `widths` reports the thinnest and widest stroke, narrowest gap, and smallest hole,
  along with their locations. See [text.md](text.md#strokes-and-gaps)
- `offset` moves all edges outward, or inward when negative. Regions merge, split,
  and disappear as needed. `CornerJoin` chooses `.Round`, `.Bevel`, or `.Miter` for sharp corners
- `fillet` and `chamfer` round or bevel every eligible corner, and `cut_corners_where`
  cuts only the corners you select
- A distance or radius of 0 leaves the drawing unchanged, so a zero clearance
  needs no special case
- `thin_parts(width)` finds regions narrower than `width`, such as
  letter strokes a nozzle cannot print.
  [Drawing.widths](text.md#strokes-and-gaps) returns the thinnest stroke width instead
- `cut_parts` works like `cut` but returns each piece as its own drawing. It also
  works when pieces meet at a corner. A piece that wraps around a hole and meets itself at
  a point stops 0.001 mm short of closing
- `moved` takes an `Affine2`: `shift`, `turn_about`, `scale`, `mirror`, or
  `stretch`. `copies` builds a pattern

`area`, `bounds`, `edge_length`, `distance`, `side_of`, and `svg_path` inspect
a drawing. A `Curve` can be measured, split, trimmed, offset, and intersected with another curve.

## Make a solid

- `Drawing.extrude` extrudes upward from the x-y plane
- `Drawing.on(plane)` produces a `Sheet`, which supports `extrude`, `extrude_by` for a
  slanted extrusion, `extrude_shaped` for twist, taper, or end scaling
  (with a taper, holes widen where the outer outline shrinks),
  `extrude_to` for a prism up to the next surface of a solid, `revolve`, and `loft`
  to other sheets. [features.md](features.md) shows a loft from a flat nozzle to a round hose
- `Solid.sheet` extracts the outline of flat faces, for a lip or pocket that
  follows them. `Sheet.fitted` stretches a drawing over a face
- `Solid.shadow` projects the outline of a whole part as seen from one side, including
  through-holes. It encloses all undercuts, so a part drops straight into
  a pocket cut from its shadow, as in the tray below. `Solid.section` takes the cross-section at
  one height
- `Solid.punch` cuts a sheet into a solid, all the way through or to a depth, with optional
  drafted walls. Positive `draft` narrows the hole as it goes deeper, offsetting the outline
  inward at each depth. Negative `draft` widens it, as in the slot below. `join` controls how
  diverging walls meet at a corner: `.Miter` keeps it sharp

```blood
/// A plate of 40 x 30 x 8 mm with a slot along x, 8 mm wide at the top and 5 mm deep. Its walls lean out by 15 degrees
fn slotted() -> cad.Solid fails { cad.ShapeError, cad.DrawingError } {
    let plate = cad.box(40.0, 30.0, 8.0, .Center(cad.v3(0.0, 0.0, 4.0)))?
    let top = cad.Plane.named(.Xy, 8.0)?
    // longer than the plate, so that the slot is open at both ends
    let slot = cad.Loop.rectangle(50.0, 8.0)?.drawing()?.on(top)
    plate.punch(slot, .{ depth: .Some(5.0), draft: -15.0, join: .Miter })?
}
```

```blood
/// A screwdriver of 110 mm that lies along x, with its axis on z = 0
fn screwdriver() -> cad.Solid fails { cad.ShapeError } {
    let grip = cad.cylinder(10.0, 50.0, .{ at: cad.v3(-50.0, 0.0, 0.0), axis: cad.X_AXIS })?
    let shaft = cad.cylinder(3.0, 61.0, .{ at: cad.v3(-1.0, 0.0, 0.0), axis: cad.X_AXIS })?
    cad.union(grip, shaft)?
}

/// A tray that holds it up to its middle, with 0.3 mm of room around it and 2 mm under it
fn tool_tray() -> cad.Solid fails { cad.ShapeError, cad.DrawingError } {
    let tool = screwdriver()?
    let seen = tool.shadow(cad.Plane.named(.Xy)?)?.drawing()
    let b = seen.bounds()
    let block = cad.box(b.width() + 10.0, b.height() + 10.0, 12.0, .Center(cad.v3(b.center().x, b.center().y, -6.0)))?
    // a gap for a finger, through the wall beside the grip
    let gap = cad.Loop.circle(9.0)?.drawing()?.moved(cad.Affine2.shift(-25.0, 10.0))?
    block.punch(seen.offset(0.3)?.join(gap)?.on(cad.Plane.named(.Xy)?), .{ depth: .Some(10.0) })?
}
```

- `Plane.named(.Xz)` and the other names lie at the origin. `at` puts one somewhere else, and `moved` takes it along with
  an `Affine`, so a drawing for one side fits the others too:

```blood
/// A box of 40 x 40 x 20 mm with a window in every side
fn windows() -> cad.Solid fails { cad.ShapeError, cad.DrawingError } {
    let part = cad.box(40.0, 40.0, 20.0, .Center(cad.v3(0.0, 0.0, 10.0)))?
    part = cad.cut(part, cad.box(36.0, 36.0, 20.0, .Center(cad.v3(0.0, 0.0, 12.0)))?)?
    let window = cad.Loop.rounded_rectangle(20.0, 8.0, 2.0)?.drawing()?
    // 5 mm behind the front, which faces -y. The windows go out through the wall
    let front = cad.Plane.named(.Xz)?.at(cad.v3(0.0, -15.0, 11.0))?
    for degrees in [0.0f64, 90.0, 180.0, 270.0] {
        part = cad.cut(part, window.on(front.moved(cad.Affine.turn_z(degrees))?).extrude(10.0)?)?
    }
    part
}
```

## Limits

- An offset or `as_arcs` turns ellipses and Beziers into smooth chains of arcs
  within 0.0001 mm. Lines and circles stay exact
- Outlines that meet in a single corner fail with `Touching`, because the solid
  would hang together along a line. The error holds the place, and so does
  `Unclear`
- An offset leaves out steps shorter than 0.00008 mm where it fails with them. A row of such steps keeps its shape
- Points closer than 0.00002 mm become one. Combining drawings can also remove
  slots and strips thinner than 0.00005 mm and holes smaller than 0.0001 mm.
  Strips thinner than about 0.0001 mm can be refused with `Unclear`, as facets on both
  sides would cross or the strip would close along its length. Between round edges with a
  radius of 1 m the limit is about 0.001 mm
- A drawing holds up to 500,000 points, which is about 10,000 round holes of 3 mm.
  More fail with `TooManyPoints`, which names the count and the limit. Holes with
  few sides, such as a honeycomb, need far fewer points
- A sheet is always flat. For a boss, a pocket or a hole on a cylinder, a cone or a ball,
  see [surface-detail.md](surface-detail.md)
- `Sheet.loft` needs the same number of outlines in every sheet, and as many
  holes in each as in the one it goes to. Bodies that would run through each
  other between two sheets fail with `Tangled`
- A drafted hole cannot close up, split apart, or hit an interior post on its
  way down. A widening hole cannot consume a post or the material between
  its arms. Such holes fail with `Nothing` or `Touching`. Beveled and mitered
  corners can also fail with `Unclear` once a short adjacent wall disappears
- `Curve.gap` is accurate to within a ten-millionth of the shorter curve's length
- `near_points` rounds corners, accepts up to 10,000 points, and does not filter out
  outliers. Too much `noise` flattens details, and small loops shrink

[kernel.md](kernel.md) reports how often random hard drawings fail.
