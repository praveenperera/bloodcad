# Edges, shells, sweeps and other features

These operations change a solid or make one from outlines. Each is proven before
it is returned: the surface is closed, faces outward, and neither crosses nor
folds onto itself. What cannot be built that way fails with a `FeatureError`.
Faces that a feature leaves alone keep their [face
numbers](design.md#names-that-survive-an-edit).

```blood
fn cup() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let block = cad.box(60.0, 40.0, 30.0)?
    let upright = [cad.v3(0.0, 0.0, 15.0), cad.v3(60.0, 0.0, 15.0), cad.v3(0.0, 40.0, 15.0), cad.v3(60.0, 40.0, 15.0)]
    let soft = cad.fillet(block, block.edges_at(upright)?, 8.0)?
    let open = cad.shell(soft, soft.faces_at([cad.v3(30.0, 20.0, 30.0)])?, 1.6)?
    cad.drill(open, .{ at: cad.v3(30.0, 20.0, 0.0), radius: 2.0, mouth: .Countersink { radius: 3.0, degrees: 90.0 } })?
}
```

A `fillet`, `chamfer`, `offset` or bevel of 0 changes nothing, so one dimension of a
part can switch it off. Negative sizes and sizes too small to show are refused.

## Edges

- `fillet` rounds chosen edges with a ball, and `chamfer` replaces them by flats.
  Outer edges lose material and inner edges gain some
- An edge that goes on smoothly is worked on as a whole, also around the rim of a
  hole and where two round bodies cross. `solid.edges_at` picks whole edges by a
  point within 0.05 mm of each, and `faces_at` picks faces. A point where several
  meet is refused with `Unclear`
- The ball follows curved faces as it would roll, so the round of a stem on a bar
  has its true size. A flat is measured square to the edge
- A radius may be as large as the round corners of the rim. On the end of a rod it
  leaves half a ball
- The finders of `solid.topology()` work as well: `find_edge(...)?.chosen()` picks an
  edge by its direction, size or neighbors
- Where three or more chosen edges meet at flat faces, a piece of a ball or a flat
  joins them. Where one of them is an inner edge, or the only outer one, it goes
  first, so steps, posts and pockets can get all their edges at once
- `fillet_varying` changes the radius evenly between stops along an edge. A closed
  rim has no start for the first stop, so it is refused with `BadEdge`
- `chamfer` takes one distance, two, or a distance and an angle. The last two need
  a reference face

Refused: a round that does not fit on its faces, or that has a second wall or part
within 0.1 mm behind them (`TooLarge`), and corners between
curved faces, corners with different sizes, and corners with two inner and two
outer edges (`BadEdge`). There is no setback at corners.

## Walls

- `shell` leaves a wall inside the surface and opens the chosen faces. `hollow`
  opens none. `shell_around` puts the wall outside
- `offset` moves the whole surface. Growing rounds outer edges, and shrinking
  rounds inner ones
- `thicken` makes a plate out of faces, `move_faces` moves faces along their
  normals, and `draft` tilts them for a mold
- `remove_faces` closes holes, pockets and bosses. It cannot take away a round
  between two faces

Walls may be thicker than the rounds of the part. The distance from every new
corner point to the old surface is measured, and a wall that lost its thickness
fails with `TooLarge`. A wall that is only a little thicker than the rounds beside
an opening can fail with `Tangled`. Another thickness or radius helps.

## Sweeps

- `extrude_shaped` twists, tapers and scales, up and down from the sketch.
  `Sheet.extrude_shaped` does so on any plane, around its origin.
  [Sheets](drawings.md) go up along any way and turn around any axis in their plane.
  The twist goes over the whole height, `back` included, and starts at the lower end. So
  this blade has turned by 11.25 degrees at z = 0:

```blood
/// A blade that turns by 45 degrees between z = -5 and z = 15
fn blade() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let bar = cad.Profile.new(cad.Loop.rectangle(20.0, 2.0)?)?
    cad.extrude_shaped(bar, 15.0, .{ back: 5.0, twist: 45.0 })?
}
```

- `loft` joins outlines with the same edges at different heights. That is the short way to a block with slanted sides:

```blood
/// A cover of 60 x 40 mm at its foot and 50 x 30 mm at its top, 12 mm high
fn slanted_block() -> cad.Solid fails { cad.ShapeError } {
    let foot = cad.Profile.new(cad.Loop.rectangle(60.0, 40.0)?)?
    let top = cad.Profile.new(cad.Loop.rectangle(50.0, 30.0)?)?
    cad.loft([cad.Section.at_height(foot, 0.0), cad.Section.at_height(top, 12.0)])?
}
```

Edge joins edge, so a wall stays even from a circle to a rounded rectangle too, if both are drawn with the same edges:

```blood
/// A duct 60 mm high from a round end, 50 mm wide, to one of 80 x 40 mm. Its wall is 2 mm at every height
fn duct() -> cad.Solid fails { cad.ShapeError } {
    let sections: Vec<cad.Section> = []
    // a radius just under half the width makes a circle that still has the eight edges of the other end
    for (width, depth, radius, z) in [(50.0f64, 50.0f64, 24.99f64, 0.0f64), (80.0, 40.0, 4.0, 60.0)] {
        let outside = cad.Loop.rounded_rectangle(width, depth, radius)?
        let inside = cad.Loop.rounded_rectangle(width - 4.0, depth - 4.0, radius - 2.0)?
        sections.push(cad.Section.at_height(cad.Profile.with_holes(outside, [inside])?, z))
    }
    cad.loft(sections)?
}
```

The 2 mm are measured level. Square to a slanted wall it is thinner, here 1.9 mm. For the same wall everywhere,
also around a bend, use the `wall` of `sweep_between`, as `models/duct/` does.

- `Sheet.loft` joins [drawings](drawings.md) on planes, whatever their outlines look
  like. Every hole goes to the one at its place, and the outlines turn to where they fit.
  So it does not matter where or which way a drawing begins, or in which order its holes
  come. Points in the middle of an edge do count, as walls run from edge to edge where
  both outlines have as many:

```blood
/// An adapter from a flat nozzle, 60 x 30 mm, to a hose of 35 mm, 40 mm high with a wall of 2 mm
fn adapter() -> cad.Solid fails { cad.ShapeError, cad.DrawingError, cad.FeatureError } {
    let nozzle = cad.Loop.rounded_rectangle(60.0, 30.0, 4.0)?.drawing()?
    let hose = cad.Loop.circle(17.5)?.drawing()?
    // both ends with the same wall, one above the other
    let foot = nozzle.cut(nozzle.offset(-2.0)?)?.on(cad.Plane.named(.Xy)?)
    let top = hose.cut(hose.offset(-2.0)?)?.on(cad.Plane.named(.Xy, 40.0)?)
    foot.loft([top])?
}
```

Outlines with different edges, or with edges that fit badly, join by their share of the
way around, at the turn with the shortest walls. So a wall between them is not quite even, here 1.99 to 2.1 mm measured
level. Use the same edges at both ends, as in the duct, where the wall counts. Options
make the walls smooth through three or more drawings, or end them in a point. Smooth walls
that run past the drawings by more than `bulge`, 0.1 mm by default, are refused with `Bulges`.

- `loft_shaped` does the same for sections that you place yourself. It takes outlines and
  holes in the order they are given in, and turns each to where it fits, from whichever corner it was drawn.
  Only `loft` joins the first edge to the first edge
  With guide curves, or a direction in which the walls leave an outline, use
  [`FreeSurface.loft`](freeform.md#lofts-with-guides)
- `sweep` follows a `Wire` of lines, arcs, curves or a helix. `sweep_between`
  changes the outline on the way. Sharp corners of the path are mitered. For soft
  ones, `Wire.bent` takes the corner points and the radius of the bends. The origin of the
  outline lies on the path. `Wire.joined` puts pieces that meet at their ends in order, and
  `up` says which way sketch y points:

```blood
/// A pull handle 102 mm long and 35 mm high, of one flat bar with round corners. The bar is 14 mm wide and 6 mm thick
fn handle() -> cad.Solid fails { cad.ShapeError, cad.DrawingError, cad.FeatureError } {
    // the way of the middle of the bar: up, around, along x, around and down
    let (left, top) = (cad.v3(-48.0, 0.0, 20.0), cad.v3(-36.0, 0.0, 32.0))
    let (right, end) = (cad.v3(36.0, 0.0, 32.0), cad.v3(48.0, 0.0, 20.0))
    let way = cad.Wire.joined([
        cad.Wire.line(cad.v3(-48.0, 0.0, 0.0), left)?,
        // leaves the leg upward, and arrives level
        cad.Wire.tangent_arc(left, cad.Z_AXIS, top)?,
        cad.Wire.line(top, right)?,
        cad.Wire.tangent_arc(right, cad.X_AXIS, end)?,
        cad.Wire.line(end, cad.v3(48.0, 0.0, 0.0))?,
    ])?
    // sketch y points along `up`, so the 14 mm lie across the handle
    let bar = cad.Profile.new(cad.Loop.rounded_rectangle(6.0, 14.0, 2.0)?)?
    cad.sweep(bar, way, .{ up: cad.Y_AXIS })?
}
```

- `twist` turns the outline: `.Total` and `.Eased` over the whole path, `.PerMm`
  for each mm, `.Stops` from place to place
- `size` makes it larger and smaller: `.To` and `.EasedTo` the end, `.Stops` with
  a factor for x and y at each place. `.WidthTo` and `.ReachTo` follow a second
  path, which can have corners but no steps (`BadPath`). A handle that is thicker in
  the middle needs three stops
- `size: .Guides` takes a path for each side: `right` and `left` for the largest and smallest
  sketch x, `top` and `bottom` for y. The outline is stretched and moved until it touches them
- Smooth outlines of `sweep_between` that swing past those of the stops by more than `bulge`,
  0.1 mm by default, are refused with `Bulges`. `.Straight` and `.Eased` never swing. This is
  measured before `size` makes the outline larger
- `wall` leaves a tube. `.Inside(2.0)` keeps the outline and `.Outside(2.0)` keeps
  the passage. The wall is 2 mm measured square to its surface, also where the
  outline changes, twists or bends
- A path that ends where it starts gives a ring. The twist has to bring the outline
  back onto itself: a quarter turn works for a square
- All sides are cut into facets within the tolerance

```blood
/// A bottle of 80 mm whose four sides follow lines of their own
fn bottle() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let belly = cad.Wire.through([cad.v3(20.0, 0.0, 0.0), cad.v3(26.0, 0.0, 30.0), cad.v3(12.0, 0.0, 80.0)])?
    // the back is straight, and both flanks are alike
    let back = cad.Wire.line(cad.v3(-14.0, 0.0, 0.0), cad.v3(-10.0, 0.0, 80.0))?
    let flank = cad.Wire.through([cad.v3(0.0, 15.0, 0.0), cad.v3(0.0, 18.0, 40.0), cad.v3(0.0, 11.0, 80.0)])?
    let guides = cad.SweepGuides {
        right: .Some(belly), left: .Some(back), top: .Some(flank.clone()), bottom: .Some(flank.moved(cad.Affine.turn_z(180.0))?),
    }
    let outline = cad.Profile.new(cad.Loop.rounded_rectangle(30.0, 30.0, 8.0)?)?
    cad.sweep(outline, cad.Wire.line(cad.ORIGIN, cad.v3(0.0, 0.0, 80.0))?, .{ up: cad.Y_AXIS, size: .Guides(guides), wall: .Inside(1.6) })?
}
```

A duct with a `wall` stands on a plate with a round at its foot after
[`blend`](fields.md#smooth-joins). Give it the duct and the plate, with the passage open in both. A
`fillet` refuses the foot of a wall that changes from round to oval.

Refused, each with the place in mm along the path: a bend that is tighter than the
outline is wide, with the radius that works (`TightBend`), two corners that are too
close, or a stop too close to a corner (`ShortPiece`), a path that comes too close to
itself (`MeetsItself`), and an outline with no room for its wall, or with a neck that
the wall would close (`NoRoom`). A slot narrower than two walls just fills up. A wall goes around a sharp corner
also where the outline grows or shrinks there. A strong twist around a sharp corner
can still be refused (`UnevenWall`), above all with a thick wall around a small outline
with corners. Round that corner of the path, or twist it before or after. The same error stops a tube
that flares by more than about 45 degrees
against its path. Make the way longer, or its two ends more alike. A little less
steep, the wall can get up to a tenth thicker in the folds of the surface, but
nowhere thinner.

## Springs

- `compression_spring`, `extension_spring` and `torsion_spring` take the wire, the
  coil from the middle of the wire to the middle of the wire, and the turns that
  move. `solid()` gives the part, and `free_length`, `solid_length` and `pitch` its
  sizes
- `rise` of a compression spring is a `.Pitch` or a `.Length`. Its `ends` are
  `.Open`, `.Closed`, or cut flat to stand on: `.OpenGround` and `.ClosedGround`.
  A closed end adds one turn that is joined to the next one, because printed coils
  that only touch would do so anyway
- `shape` makes it a `.Cone` or a `.Barrel`, with the diameter at the top or halfway up.
  Turns of a cone may go into each other if its ends are open. A flat strip wound like that
  is a volute spring
- `gap` keeps the coils of the other two apart. An extension spring hangs from a
  `SpringHook` at each end, or `.None`, and a torsion spring has a straight leg
  there
- Wire is `.Round` or `.Flat`. Flat wire prints better, since a round one has no
  flat side to lie on

Refused: coils that touch, with the pitch that works (`CoilsTouch`), a coil or
hook that is too narrow for its wire (`TightBend`), and flat wire as high as its coil
is around (`TooLarge`).

`Wire.along` winds everything else. It follows a function of any number, here of the angle, within the tolerance:

```blood
/// A spring of 20 mm that lies flat when it is pushed down, as every turn fits into the one below
fn cone_spring() -> cad.Solid fails { cad.FeatureError } {
    let wire = cad.SpringWire.Flat { width: 2.0, height: 2.0 }
    // four turns from 32 to 12 mm, so each one is 2.5 mm further in than the last
    let s = cad.compression_spring(.{ wire, coil: 32.0, shape: .Cone { top: 12.0 }, turns: 4.0, rise: .Length(20.0), ends: .OpenGround })?
    s.solid()?
}

/// A springy washer for a shaft of 20 mm, with three waves of 3 mm
fn wave_washer() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let way = cad.Wire.along(0.0, 360.0, { angle =>
        let (s, c) = cad.sin_cos_degrees(angle)
        let (wave, _) = cad.sin_cos_degrees(3.0 * angle)
        cad.v3(13.0 * c, 13.0 * s, 1.5 * wave)
    })?
    cad.sweep(cad.Profile.new(cad.Loop.rectangle(4.0, 1.2)?)?, way, .{ frame: .Upright(cad.Z_AXIS) })?
}
```

The function has to be smooth. `sweep` takes the wire like any other one, so a thread on a cone is made the same way.

## Pipes with branches

- `branched_pipe` takes arms, each with a path and the width of its passage, and
  one wall. All outsides are joined before any passage is cut, so the passage is
  open from every end to every other one
- A tee is a straight arm and one that starts on its middle line. A manifold has
  more of those
- A Y has three arms that end in one place, where a ball joins them. For a soft Y
  the branches leave that place in the direction of the inlet and bend away
- `rounded_branched_pipe` rounds the crotches outside with a radius, and the passage with one
  that is larger by the wall. So the wall goes around them evenly, but it gets a little
  thinner where a round reaches an open end. Use longer arms there. A crotch gets a
  `fillet`, which is exact to the tolerance. Between two pipes of the same width, and with
  larger rounds on arms that lean by 30 degrees or more, a fillet does not fit. There it gets
  a [blend](fields.md#smooth-joins), which is within about 0.02 mm of the exact round up to a
  radius of 12 mm, and within a hundredth of a larger one. A blend takes a few seconds and
  works on several threads

Refused: an arm that starts in a narrower one, and rounds that leave less than four
fifths of the wall (`TooLarge`), an arm that does not reach the others (`Missed`), and an
open end that stays inside the wall of another arm (`Buried`).

## Springs, handles and pipes to copy

These stand in a model of [`kit`](models.md). Copy one and change its numbers:

```blood
/// A spring of 30 mm that stands on its flat ends, with four turns that move
fn spring() -> cad.Solid fails { cad.FeatureError } {
    let s = cad.compression_spring(.{ wire: .Flat { width: 3.0, height: 2.0 }, coil: 20.0, turns: 4.0, rise: .Length(30.0) })?
    s.solid()?
}

/// A handle for two screws 96 mm apart, thicker in the middle, with flat sides to print it on
fn grip() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    // the bevels lean by 45 degrees where the handle is widest, so they print without supports
    let corners = [cad.v2(-3.5, -6.0), cad.v2(3.5, -6.0), cad.v2(4.5, -4.5), cad.v2(4.5, 4.5), cad.v2(3.5, 6.0), cad.v2(-3.5, 6.0), cad.v2(-4.5, 4.5), cad.v2(-4.5, -4.5)]
    let grip = cad.Profile.new(cad.Loop.polygon(corners)?)?
    let path = cad.Wire.bent([cad.v3(-48.0, 0.0, 0.0), cad.v3(-48.0, 0.0, 28.0), cad.v3(48.0, 0.0, 28.0), cad.v3(48.0, 0.0, 0.0)], 16.0)?
    // only x grows, so the sides stay flat
    let size: cad.SweepSize = .Stops([.{ at: 0.0, x: 1.0, y: 1.0 }, .{ at: 0.5, x: 1.5, y: 1.0 }, .{ at: 1.0, x: 1.0, y: 1.0 }])
    let bar = cad.sweep(grip, path, .{ up: cad.Y_AXIS, size })?
    // holes for screws of 4 mm, which come through the door
    let first = cad.drill(bar, .{ at: cad.v3(-48.0, 0.0, 0.0), axis: cad.Z_AXIS, radius: 1.7, depth: .Some(12.0) })?
    cad.drill(first, .{ at: cad.v3(48.0, 0.0, 0.0), axis: cad.Z_AXIS, radius: 1.7, depth: .Some(12.0) })?
}

/// Joins two hoses of 20 mm to one, with soft bends and a rounded crotch
fn splitter() -> cad.Solid needs { std.tasks.Tasks } fails { cad.ShapeError, cad.DrawingError, cad.FeatureError, cad.ImplicitError } {
    let stem = cad.Wire.line(cad.ORIGIN, cad.v3(0.0, 0.0, 25.0))?
    let arms: Vec<cad.PipeArm> = []
    for side in [-1.0f64, 1.0] {
        let top = cad.v3(side * 25.0, 0.0, 85.0)
        arms.push(.{ path: cad.Wire.joined([stem.clone(), cad.Wire.tangent_arc(cad.v3(0.0, 0.0, 25.0), cad.Z_AXIS, top)?])?, bore: 16.0 })
    }
    cad.rounded_branched_pipe(arms, 4.0, .{ wall: 2.0 })?
}
```

Which way they go on the bed, and what `check` says about that:

| Part | On the bed | Supports |
| --- | --- | --- |
| Spring | On a flat end | Yes. Every coil hangs in the air, and `check` warns about it. Switch them on in OrcaSlicer |
| Handle | On its side: `.{ print: cad.Affine.turn_x(90.0) }`. A pull then runs along the layers and cannot part them | None. The two screw holes hang by 53 mm², which is fine: `most_overhang: .Some(60.0)` |
| Splitter | On its stem. The arms lean by 45 degrees at most | None. The round in the crotch is a bridge of 7 mm: `most_overhang: .Some(40.0)` |

`models/duct/` is a whole model: a duct from a round hose to a flat mouth around a bend. It takes the hose, the mouth,
the bend and the wall as dimensions, and says which bend works when one is too tight.

## Screws

- `threaded_rod` and `thread_cutter` make a screw and the tool that cuts its nut.
  `clearance` is the gap between them on each side, measured along the radius
- `thread_ridge` is the tooth alone, for a thread whose shape is given. Join it to a neck, or to the
  inside of a lid with `inward`. All sizes count at the wall. It reaches `half_width` below 0 and above its
  height, so leave room for that:

```blood
/// The neck of a jar with a thread outside, and its lid with one inside, screwed on
fn neck_and_lid() -> (cad.Solid, cad.Solid) fails { cad.ShapeError, cad.FeatureError } {
    // two turns that rise by 4 mm each. The tooth is 1.5 mm high, 3 mm wide at the wall and 0.8 mm at its crest
    let tooth = cad.RidgeOptions { depth: .Some(1.5), half_width: .Some(1.5), crest: 0.4 }
    let neck = cad.cut(cad.cylinder(15.0, 20.0)?, cad.cylinder(13.0, 22.0, .{ at: cad.v3(0.0, 0.0, -1.0) })?)?
    let outer = cad.thread_ridge(15.0, 4.0, 8.0, tooth)?.moved(cad.Affine.shift(cad.v3(0.0, 0.0, 8.0)))?

    let lid = cad.cut(cad.cylinder(19.0, 16.5, .{ at: cad.v3(0.0, 0.0, 6.0) })?, cad.cylinder(17.0, 15.5, .{ at: cad.v3(0.0, 0.0, 5.0) })?)?
    // the tooth of the lid points inward, and half a rise higher it lies between the turns of the neck
    let inner = cad.thread_ridge(17.0, 4.0, 8.0, .{ inward: true, ..tooth })?.moved(cad.Affine.shift(cad.v3(0.0, 0.0, 10.0)))?
    (cad.union(neck, outer)?, cad.union(lid, inner)?)
}
```

## Other features

- `drill` with plain, counterbored or countersunk mouths, `pocket`, `boss`,
  `stretch` and `relief`, a block with a top made from a grid of heights. On a
  slope, `drill` also clears what stands over the mouth of the hole. The axis is the
  way that the drill moves, so a hole from the top needs `cad.Z_AXIS.reversed()`:

```blood
fn plate() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let flat = cad.box(40.0, 20.0, 5.0)?
    let top = cad.v3(10.0, 10.0, 5.0)
    cad.drill(flat, .{ at: top, axis: cad.Z_AXIS.reversed(), radius: 1.7, mouth: .Countersink { radius: 3.2, degrees: 90.0 } })?
}
```

- `linear_pattern`, `grid_pattern`, `circular_pattern` and `mirror_join`
- `join_all`, `cut_all`, `boolean_steps`, and `check_boolean`, which names doubts
  before a Boolean
- `solid.halved`, `split_by`, `section` and `bodies`
- `hull` around solids, `hull_points` around the corners of a block with flat sides at any slant,
  `minkowski` with a convex tool, `polyhedron`, `roof` and `straight_skeleton`
- `resize` to a size in mm

## Accuracy

Curves become facets within the tolerance, 0.01 mm and turns of 8 degrees by default.
`cad.Tolerance.new(0.002, 4.0)?` is finer. The first number may be 0.00002 to 10 mm, the second 0.1 to 90 degrees, and
others fail with `BadTolerance`. Nearly every call that makes a curve takes a tolerance as its last
argument or in its options, so give the same one to all steps. Files get a few times larger.

**For a size that has to be exact**, use a finer tolerance and keep the numbers as they are. **For a wall that must not get
thinner than a minimum**, ask for 0.02 mm more and check it with `thinnest_wall`. That changes the size, so do it only there.

A curved wall can come out slightly thinner than asked, since the facets of its outside lie
inside of the curve. A tube cut from two cylinders lost up to 0.0096 mm with the default and
0.0019 mm with `Tolerance.new(0.002, 4.0)`. `shell` measures from the facets, and boxes with
rounded edges lost less than 0.001 mm. After `fillet` and `shell` on another shape, 0.018 mm
was seen. In a bend, the facets of a swept passage reach a little into the wall on the inner
side: 0.006 mm for a passage of 10 mm in a bend of 20 mm.

A surface that curves both ways, such as a ball, can be off by twice the tolerance: a ball of 20 mm was
0.019 mm off with the default. Where three rounds meet in a corner, `fillet` can miss the ball there by about 2.5 times the
tolerance: 0.022 mm with the default, and 0.005 mm with `Tolerance.new(0.002, 4.0)`.
[recipes.md](recipes.md#compare-a-curved-surface-with-its-true-shape) shows how to measure that.

A step that starts from facets follows those facets, not the curve they stand for, so
the errors add up. After a `fillet` and a `shell` the inside can be 0.01 mm off from the
round and another 0.01 mm from the wall. To stay within 0.01 mm over two such steps,
give both of them half of it:

```blood
fn bowl() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let fine = cad.Tolerance.new(0.005, 8.0)?
    let block = cad.box(100.0, 64.0, 28.0)?
    let soft = cad.fillet(block, block.edges_at([cad.v3(0.0, 0.0, 14.0)])?, 4.0, fine)?
    cad.shell(soft, soft.faces_at([cad.v3(50.0, 32.0, 28.0)])?, 2.0, fine)?
}
```

`verify/` compares 60 of these cases with brepjs. `stress/features_tests.blood` runs them
on parts from 1 to 400 mm with walls down to 0.4 mm and reads every result with `check`.
