# Edges, shells, sweeps and other features

These operations change a solid or make one from outlines. Each is proven before
it is returned: the surface is closed, faces outward, and neither crosses nor
folds onto itself. What cannot be built that way fails with a `FeatureError`.
A small change to a large part is proven where it changed something. A flaw that the
part had elsewhere stays, and `stl_file` refuses it if a file cannot hold it.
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

- `fillet` rounds chosen edges with a rolling ball, and `chamfer` replaces them with flats.
  Outer edges lose material and inner edges gain some
- Smoothly continuing edges are treated as one chain, including around the rim of a
  hole and where two round bodies intersect. `solid.edges_at` picks whole edges by a
  point within 0.05 mm of each, and `faces_at` picks faces. A point where several
  meet is refused with `Unclear`
- The ball follows curved faces as it would roll, so the fillet of a stem on a bar
  keeps its true size. A chamfer is measured perpendicular to the edge
- A radius can be as large as the round corners of the rim. On the end of a rod it
  leaves a hemisphere
- The finders on `solid.topology()` work as well: `find_edge(...)?.chosen()` picks an
  edge by direction, size, or neighbors
- Where three or more chosen edges meet, a spherical patch or flat joins them, even
  when a wall there is curved. If one of them is an inner edge, or the only outer one,
  it is applied first, so steps, posts, and pockets can round all their edges at once
- Where two inner and two outer edges meet, as between two crossed bars, a smooth patch
  joins the rounds. It needs flat faces around the corner, and it is for fillets only
- `fillet_each` takes a radius for each group of edges and rounds them all at once, as
  shown below. Where three edges of different sizes meet, a smooth patch joins them too.
  Where two meet beside a sharp edge, their fillets cross in a line, also around the
  outer corner of a post
- A size that does not fit is refused with `NoEdgeRoom`. The message gives the place on the edge that limits it,
  what is in the way there and the largest size that works, as shown below. `fillet_room` gives the largest radius
  and the place to a program, and searches longer on a large part
- Two curved edges that meet in a sharp corner, like the rim of half a disc, keep that
  corner between their fillets
- `fillet_varying` varies the radius linearly between stops along an edge. A closed
  rim has no start for the first stop, so it is refused with `BadEdge`
- `chamfer` takes one distance, two distances, or a distance and an angle. The last two need
  a reference face

```blood
fn soft_post() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let part = cad.union(cad.box(30.0, 30.0, 8.0)?, cad.box(12.0, 12.0, 20.0, .Corner(cad.v3(9.0, 9.0, 0.0)))?)?
    let foot = part.edges_at([cad.v3(15.0, 9.0, 8.0), cad.v3(15.0, 21.0, 8.0), cad.v3(9.0, 15.0, 8.0), cad.v3(21.0, 15.0, 8.0)])?
    let upright = part.edges_at([cad.v3(9.0, 9.0, 14.0), cad.v3(21.0, 9.0, 14.0), cad.v3(9.0, 21.0, 14.0), cad.v3(21.0, 21.0, 14.0)])?
    cad.fillet_each(part, [cad.EdgeRound { edges: foot, radius: 2.5 }, cad.EdgeRound { edges: upright, radius: 1.0 }])?
}
```

```blood
/// Rounds an edge with 8 mm, or with as much as fits
fn round_lid() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let part = cad.box(40.0, 30.0, 5.0)?
    let edge = part.edges_at([cad.v3(20.0, 0.0, 5.0)])?
    match cad.fillet_room(part, edge, 8.0)? {
        .Enough => cad.fillet(part, edge, 8.0)?
        // the side is 5 mm high, so `radius` is 5 and `at` lies on the edge
        .Limited { radius, at: _ } => cad.fillet(part, edge, radius)?
    }
}
```

```text
FeatureError.NoEdgeRoom { x: -45.971, y: 1.348, z: 0.0,
    why: the edge bends with a radius of 0.4 mm there, largest: .Even(0.4) }
```

Here a chamfer of 0.8 mm went around an outline with a corner of 0.4 mm. `edges_at` with that
point picks the edge. The size was built once, so it works. A face can
also be too narrow, or two rounds can meet. When the edge seems to have room, the fillet cannot
be built that way, and another tolerance or shape may help. `fillet_each` names the radius to
change, and `fillet_varying` a part of every radius. Where a try takes long, as on many rims at once,
the search stops early: a size a little larger may work too, or the message says that it knows none.
`fillet_room` looks until the end.

Refused: fillets of different sizes around the outer corner between a curved wall and a
flat one that meet at another angle than 90 degrees (`BadEdge`); a fillet that does not
fit on its faces, or has a second wall or part within 0.1 mm behind them (`NoEdgeRoom`); two
radii on one edge, also if one is 0, which includes a rim that goes on smoothly around its
bends (`BadEdge`); and a chamfer at a corner with two inner and two outer edges
(`BadEdge`). A filling that would stand out past the side of a slab, because its edge ends beside a corner of the
slab, has `NoEdgeRoom` as well. There is no setback at corners. A fillet also has `NoEdgeRoom` in the narrow side of a
crotch, where a ball of that size would cut back into its own fillet. On a 24 mm pipe with
an 18 mm arm leaning 45 degrees, 5 mm fits and 7 mm does not. In a still narrower crotch,
a large fillet can fail with `NoEdgeRoom` although the ball fits, and a smaller one works. So can
the foot of a post that leans: 9 of 240 random ones did.
On a rounded rim under a dome, the radius has to be smaller than that of the corners of the walls.
An arc that ends at the sides of a part can be refused at any size. Work the full circle, then
cut it to width.

The foot of a screw post may stand on the round between a floor and a wall. The ball has to fit
between the post and the wall: 3 mm of air above a round of 6 mm take a foot of 1.2 mm.
Two feet are refused with `BadEdge`: that of a post which only just touches a wall or leans into
it, because the edge fades out there, and that around the blunt ends of a thread ridge. Round the
flanks of the ridge alone, or `blend` the ridge or the post with the wall.

On an inner edge between two solids that you joined yourself, [blend](fields.md#smooth-joins)
may still work where the fillet has `NoEdgeRoom`. Call it with the two solids instead of
`union`. It does not help on outer edges, or on edges within a single solid.

## Walls

- `shell` leaves a wall inside the surface and opens the chosen faces. `hollow`
  opens none. `shell_around` puts the wall outside
- `offset` moves the whole surface. Growing rounds outer edges, and shrinking
  rounds inner ones
- `stretch` moves everything in front of a plane and makes the walls between longer or
  shorter. The solid has to run straight there. `stretch_face` moves one flat face and
  finds that place behind it, so rounds and holes at the end of a part keep their size:

```blood
fn longer(part: cad.Solid) -> cad.Solid fails { cad.FeatureError, cad.FaceNameError } {
    let end = part.choose_named(cad.feature("plate").side(2, 8))?
    cad.stretch_face(part, end, 5.0)?
}
```

- `thicken` makes a plate out of faces, `move_faces` moves faces along their
  normals, and `draft` tilts them for a mold
- `remove_faces` closes holes, pockets, slots and grooves, and takes bosses, fillets and
  chamfers away. More ways to change a finished part, also one from a file, are in
  [inspect.md](inspect.md#change-a-finished-part)

Walls may be thicker than the part's fillets. The distance from every new
corner point to the old surface is measured, so a wall that loses thickness is never
returned. `TooLarge` means that there is no such wall, as it leaves no room inside or
nothing of the part. `thicken` also gives it for a plate that would reach past its faces,
come out on the other side or into a hollow, or lose thickness.

`NoExactWall` from `shell`, `hollow`, `shell_around`, or `offset` means that the wall may exist, but
cannot be put together from the old faces. It says why, and which call builds it on a grid:

```text
FeatureError.NoExactWall { why: WallTrouble.Uneven { x: -1.04, y: 14.14, z: -0.36, by: -0.04 },
    instead: cad.any_shell_around(part, open, 2.4) }
```

- `Uneven`: around this place the wall would be `by` mm too thick, or too thin if negative
- `Beyond`: at this place it would come out beside an open face
- `Apart`: the pieces over the single faces do not join

Where the wall would close an opening, the call that it names fails with `ImplicitError.TooThin`. If the part is too
large for so thin a wall on a grid, `instead` says to make the wall thicker or to work on a piece.

These functions do not go over to a grid by themselves, because the result is then slightly off, and
a `Solid` could not tell by how much. `any_shell`, `any_hollow`, `any_shell_around`, and
`any_offset` try the exact way first and do say it, see
[fields.md](fields.md#walls-that-the-exact-way-refuses).

## Sweeps

### Twist, taper and slant

- `extrude_shaped` twists, tapers, and scales up and down from the sketch.
  `Sheet.extrude_shaped` does the same on any plane, around its origin.
  [Sheets](drawings.md) extrude along any direction and revolve around any axis in their plane.
  Twist spans the full height, `back` included, starting at the lower end. This blade
  has therefore turned by 11.25 degrees at z = 0:

```blood
/// A blade that turns by 45 degrees between z = -5 and z = 15
fn blade() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let bar = cad.Profile.new(cad.Loop.rectangle(20.0, 2.0)?)?
    cad.extrude_shaped(bar, 15.0, .{ back: 5.0, twist: 45.0 })?
}
```

### Up to a surface

- `Sheet.extrude_to` goes up to the next surface of a solid, whatever its shape and height there. It ends 0.2 mm inside, so
  that `union` makes one piece. A negative `into` leaves a gap, for a part of its own. That gap is measured along the way, so it is narrower beside
  a surface that leans:

```blood
/// A cap with a domed roof, from which two posts hang down to 4 mm above the ground
fn domed_cap() -> cad.Solid fails { cad.ShapeError, cad.DrawingError, cad.FeatureError } {
    let outside = cad.intersect(cad.cylinder(25.0, 30.0)?, cad.sphere(60.0, .{ at: cad.v3(0.0, 0.0, -40.0) })?)?
    let inside = cad.intersect(cad.cylinder(23.0, 31.0, .{ at: cad.v3(0.0, 0.0, -1.0) })?, cad.sphere(58.0, .{ at: cad.v3(0.0, 0.0, -40.0) })?)?
    let cap = cad.cut(outside, inside)?
    let posts = cad.Loop.circle(3.0)?.drawing()?.copies([cad.Affine2.shift(14.0, 0.0), cad.Affine2.shift(-14.0, 0.0)])?
    cad.union(cap, posts.on(cad.Plane.named(.Xy, 4.0)?).extrude_to(cap)?)?
}
```

### Lofts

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

The 2 mm wall is measured horizontally. Perpendicular to a slanted wall it is thinner, 1.9 mm here. For a uniform wall everywhere,
including around a bend, use the `wall` option of `sweep_between`, as `models/duct/` does.

A loft from a square to a circle bends the sides of the square at once, since each of them turns into a quarter of the circle.
For flat sides that get narrower between corners that grow, draw both ends as a rounded rectangle:

```blood
/// A mouth 25 mm high from a square of 22 mm to a circle of 22 mm, whose sides stay flat
fn square_to_round() -> cad.Solid fails { cad.ShapeError } {
    // a corner of 0 or of half the width would change the number of edges
    let square = cad.Profile.new(cad.Loop.rounded_rectangle(22.0, 22.0, 0.005)?)?
    let circle = cad.Profile.new(cad.Loop.rounded_rectangle(22.0, 22.0, 10.995)?)?
    cad.loft([cad.Section.at_height(square, 0.0), cad.Section.at_height(circle, 25.0)])?
}
```

- `Sheet.loft` joins [drawings](drawings.md) on planes regardless of their outline shapes.
  Each hole pairs with the one matching its position, and outlines rotate to align.
  It does not matter where or in which direction a drawing starts, or what order its holes
  appear in. Mid-edge vertices do count, since walls run edge-to-edge when
  both outlines have the same number of edges:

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

Outlines with different edge counts, or edges that align poorly, match by perimeter fraction
at the rotation that gives the shortest walls. A wall between them is therefore not quite uniform, here 1.99 to 2.1 mm measured
horizontally. Use the same edges at both ends, as in the duct above, when wall thickness matters. Options
smooth the walls through three or more drawings or cap them to a point. Smooth walls
that overshoot the drawings by more than `bulge` (0.1 mm by default) are refused with `Bulges`.

- `loft_shaped` does the same for sections you place yourself. It takes outlines and
  holes in the order given, and rotates each to align regardless of its starting corner.
  Only `loft` always joins the first edge to the first edge. Sections can stand on any plane, as in
  [a spring with an upright wire](#springs)
  For guide curves or controlled tangent directions leaving an outline, use
  [`FreeSurface.loft`](freeform.md#lofts-with-guides)
### Along a path

- `sweep` follows a `Wire` of lines, arcs, curves, or a helix. Sharp path corners are mitered; for rounded
  bends, `Wire.bent` takes corner points and a bend radius. The outline's origin
  lies on the path, and the outline is always square to it, so it leans where the path climbs.
  `Wire.joined` chains segments that meet end-to-end, and `up` sets which way sketch y points. Sketch x then points to
  the left, as you look along the path with `up` above you: on a path along +x with `up` along +z, it is +y:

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

### From one outline to the next along a path

- `sweep_between` goes from one outline to the next, each `at` its share of the path. `.Straight` changes evenly with the
  distance along the path and leaves an edge at every stop, and `.Eased` starts and ends slowly there. Corners are joined as in
  `loft_shaped`
- `twist` rotates the outline: `.Total` and `.Eased` over the whole path, `.PerMm`
  per millimeter, and `.Stops` between stations. `.Stops` runs smoothly through them, so it is slow or fast between two.
  `.EvenStops` turns at an even rate from each to the next, as a track that leans more and more into its bend
- `size` scales it along the path: `.To` and `.EasedTo` to the end, and `.Stops` with
  x and y factors at each station, or `.EvenStops` for straight sides between them. `.WidthTo` and `.ReachTo` follow a second
  path, which can have corners but no steps (`BadPath`). A handle that is thicker in
  the middle needs three stops
- `size: .Guides` takes a path for each side: `right` and `left` for the largest and smallest
  sketch x, `top` and `bottom` for y. The outline is stretched and moved until it touches them
- Smooth outlines in `sweep_between` that swing past their stops by more than `bulge`
  (0.1 mm by default) are refused with `Bulges`. `.Straight` and `.Eased` never overshoot.
  This is measured before `size` scales the outline
- `wall` creates a tube. `.Inside(2.0)` preserves the outer outline and `.Outside(2.0)` preserves
  the inner passage. The 2 mm wall is measured perpendicular to its surface, including where the
  outline changes, twists, or bends. In a cut square to the path, a wall that leans by 9 degrees therefore shows as 2.025 mm.
  At a sharp corner of the path or the outline both faces stay sharp, so from edge to edge the wall is thicker: 2.83 mm
  at a right angle. Round the corner to keep it even there
- A closed path produces a ring. The twist must bring the outline
  back onto itself: a quarter turn works for a square
- All sides are tessellated into facets within the tolerance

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

### What a sweep refuses, and the foot of a duct

To round the foot of a duct on a plate, join both with the passage open and `fillet` the edge between them.
That works for a duct from round to oval too, straight or in a bend.

Refused, each reporting the location in mm along the path: a path that turns straight back (`TurnsBack`); a bend tighter than the
outline is wide, along with the minimum working radius (`TightBend`); two corners too
close together, or a stop too close to a corner (`ShortPiece`); a path that comes too close to
itself (`MeetsItself`); and an outline without room for its wall, or with a neck the
wall would close (`NoRoom`). A slot narrower than two walls simply fills in. A wall also goes around a
sharp corner where the outline grows or shrinks. A strong twist around a sharp corner
can still be refused (`UnevenWall`), above all with a thick wall on a small outline with corners;
round that corner of the path, or twist before or after it. The same error stops a tube that flares by more than about 45 degrees
against its path; make the path longer or its two ends more similar. Slightly below
that angle, the wall can thicken by up to a tenth in surface folds. With a
tolerance of 0.02 mm or finer (0.01 is the default) it gets thinner by no more than a few hundredths
of a mm, where its facets cut across a curve. Coarser facets cut deeper.

## Springs

- `compression_spring`, `extension_spring`, and `torsion_spring` take the wire cross-section, the
  coil diameter measured from wire center to wire center, and the number of active turns.
  `solid()` builds the part, and `free_length`, `solid_length`, and `pitch` return its
  dimensions
- `rise` of a compression spring is a `.Pitch` or a `.Length`. Its `ends` are
  `.Open`, `.Closed`, or ground flat to stand on: `.OpenGround` and `.ClosedGround`.
  A closed end adds one turn fused to the next one, because printed coils
  that only touch would fuse anyway
- `shape` makes it a `.Cone` or a `.Barrel`, with the diameter at the top or halfway up.
  Turns of a cone may nest inside each other if its ends are open. A flat strip wound that way
  is a volute spring
- `gap` keeps coils apart on extension and torsion springs. An extension spring hangs from a
  `SpringHook` at each end (or `.None`), and a torsion spring has a straight leg
  at each end
- Wire is `.Round` or `.Flat`. Flat wire prints better, since round wire has no
  flat face to rest on

Refused: coils that touch, with the minimum working pitch (`CoilsTouch`); a coil or
hook too tight for its wire (`TightBend`); and flat wire as tall as its coil
circumference (`TooLarge`).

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

The wire of all these springs is square to its path, so its sides lean by a few degrees. For upright sides, place the cuts yourself.
A `cad.Section` is an outline and an `Affine`, which puts it on any plane:

```blood
/// A spring of three turns whose wire of 2 x 3 mm stands upright all the way
fn upright_spring() -> cad.Solid fails { cad.ShapeError } {
    let wire = cad.Profile.new(cad.Loop.rectangle(2.0, 3.0)?)?
    let cuts: Vec<cad.Section> = []
    // every 4 degrees, 12 mm from the axis, and 6 mm higher after each turn
    for i in 0..=270u64 {
        let degrees = 4.0 * i.to_f64()
        let (s, c) = cad.sin_cos_degrees(degrees)
        // x of the outline points away from the axis, y up, and the last point is the place of its origin
        let place = cad.Affine.from_columns(cad.v3(c, s, 0.0), cad.v3(0.0, 0.0, 1.0), cad.v3(s, -c, 0.0), cad.v3(12.0 * c, 12.0 * s, degrees / 60.0))?
        cuts.push(cad.Section { profile: wire.clone(), place })
    }
    cad.loft(cuts)?
}
```

## Pipes with branches

- `branched_pipe` takes arms, each with a path and bore width, and
  a single wall thickness. All exteriors are joined before any bore is cut, leaving the passage
  open from every end to every other
- A tee is a straight arm with another starting on its centerline. A manifold has
  several of those
- A Y has three arms meeting at one point, joined by a sphere. For a swept Y,
  the branches leave that point along the inlet direction and bend away
- `rounded_branched_pipe` rounds the outer junctions with a radius, and the inner passage with a radius
  larger by the wall thickness. The wall therefore stays even around them, though it thins slightly
  where a round reaches an open end; use longer arms there. Each junction gets a
  `fillet`, exact to the tolerance. Between two pipes of the same width, and where the
  round is too large for the narrow side of a leaning arm, a fillet does not fit and it uses
  a [blend](fields.md#smooth-joins) instead, which stays within about 0.04 mm of the exact round up to a
  12 mm radius, and within a hundredth of larger radii. Only the tip in the narrow side of a slanted arm is
  further off, as a ball of that radius does not fit there: 0.7 mm for a 10 mm round on an arm at 45 degrees.
  A blend takes a few seconds and uses multiple threads

Refused: an arm starting in a narrower one, or rounds leaving less than four
fifths of the wall (`TooLarge`); an arm that does not reach the others (`Missed`); and an
open end that stays inside another arm's wall (`Buried`).

## Springs, handles and pipes to copy

These fit inside a [`kit`](models.md) model. Copy one and adjust its numbers:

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

How they orient on the bed, and what `check` reports:

| Part | On the bed | Supports |
| --- | --- | --- |
| Spring | On a flat end | Yes. Every coil overhangs in mid-air, and `check` warns about it: `supports: .Some(.Everywhere)` |
| Handle | On its side: `.{ print: cad.Affine.turn_x(90.0) }`. Any pull then runs along the layers instead of separating them | None. The two screw holes are small enough to print without |
| Splitter | On its stem. The arms lean by 45 degrees at most | None. The round in the junction is a 7 mm bridge |

`models/duct/` is a complete model: a duct from a round hose to a flat mouth around a bend. It takes the hose, mouth,
bend, and wall as dimensions, and reports the minimum working bend when one is too tight.

## Screws

- `threaded_rod` and `thread_cutter` create a screw and the cutting tool for its nut.
  `clearance` is the radial gap between them on each side
- `thread_ridge` creates the thread tooth alone, for custom thread profiles. Join it to a neck, or to the
  inside of a lid with `inward`. `depth` is the height of the tooth over the wall. `half_width` is half of its width at the
  wall, and `crest` is half of the flat at its tip. The middle of the tooth starts at z = 0 on +x and
  climbs counterclockwise to the full height. Half of its width sticks out below and above, so leave room for that. Both ends are cut
  off flat, without a slope that runs out:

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

## Frames and trusses

`rod` is one round bar between two points. `frame` takes points, the bars between them
by the numbers of their points from 0, and a radius, and makes one solid with a ball around
each point:

```blood
fn truss() -> cad.Solid fails { cad.ShapeError, cad.FrameError } {
    // the points below have the numbers 0 to 4, and those above 5 to 8
    let points: Vec<cad.V3> = []
    for i in 0..5u64 { points.push(cad.v3(20.0 * i.to_f64(), 0.0, 1.2)) }
    for i in 0..4u64 { points.push(cad.v3(20.0 * i.to_f64() + 10.0, 0.0, 18.2)) }
    let bars: Vec<(u64, u64)> = []
    for i in 0..4u64 {
        bars.push((i, i + 1))
        bars.push((i, i + 5))
        bars.push((i + 5, i + 1))
        if i < 3 { bars.push((i + 5, i + 6)) }
    }
    // the lower bars are cut flat 1.2 mm below their middle, so that the truss stands on the bed
    let room = cad.box(100.0, 10.0, 30.0, .Corner(cad.v3(-10.0, -5.0, 0.0)))?
    cad.frame(points, bars, .Even(2.0), .{ trim: .Some(room) })?
}
```

- The radius is `.Even(2.0)` for all bars, or `.Each(radii)` with one for each bar. A ball is
  a seventh larger than its thickest bar, or as large as `ball` says
- `trim` keeps what lies inside of a solid. Cut the bars in line with the sides of a
  panel, or give a truss a flat side for the bed
- Bars may cross each other between their ends, and join there. A bar that passes one of the
  points has to end at it
- Bars side by side have to overlap or leave a gap, by 0.01 mm or more. Exactly two radii
  apart they only touch, and no file can hold that
- The result has to be one body, after the trim if there is one. `apart: true` allows
  several, for example posts that two plates join later
- Errors name the bar or the point, as in `FrameError.SamePlace { first: 3, second: 8 }`
- 300 bars take about 5 seconds of CPU time in a `--release` build and 20 with `--dev`. Most
  triangles are in the balls, so coarser facets such as
  `tolerance: cad.Tolerance.new(0.05, 15.0)?` make it two to four times as fast

A lattice between two skins is a frame with its points in rows:

```blood
fn panel() -> cad.Solid fails { cad.ShapeError, cad.FeatureError, cad.FrameError } {
    let points: Vec<cad.V3> = []
    let bars: Vec<(u64, u64)> = []
    // 4 by 4 cells of 12 mm, 16 mm high. Each has a point in its middle, and bars from there to its 8 corners
    for z in [2.0f64, 18.0] { for x in 0..5u64 { for y in 0..5u64 {
        points.push(cad.v3(12.0 * x.to_f64(), 12.0 * y.to_f64(), z))
    } } }
    for x in 0..4u64 { for y in 0..4u64 {
        let middle = points.len()
        points.push(cad.v3(12.0 * x.to_f64() + 6.0, 12.0 * y.to_f64() + 6.0, 10.0))
        for end in [0u64, 25] { for corner in [0u64, 1, 5, 6] { bars.push((middle, end + 5 * x + y + corner)) } }
    } }
    // the bars stop inside of the skins and in line with their sides
    let room = cad.box(48.0, 48.0, 18.0, .Corner(cad.v3(0.0, 0.0, 1.0)))?
    let core = cad.frame(points, bars, .Even(1.2), .{ trim: .Some(room), tolerance: cad.Tolerance.new(0.05, 15.0)? })?
    cad.join_all([core, cad.box(48.0, 48.0, 2.0)?, cad.box(48.0, 48.0, 2.0, .Corner(cad.v3(0.0, 0.0, 18.0)))?])?
}
```

`Implicit.struts` in [fields.md](fields.md) fills any solid with bars along x, y and z, and
can change their radius from place to place. A frame is exact and has fewer triangles.

**What prints without supports.** `cad.rod_lean(from, to)` is how far a bar leans from
upright. It has to be at most the limit of the printer, often 45 to 50 degrees. The bars of
the truss lean by 30 degrees, and those of the panel by 47. Level bars print as bridges
from one point to the next, so keep them short, 20 mm here. The lowest ones need a flat side
on the bed, as in the truss.

The lower end of a bar also has to stand on something. A V that hangs between two posts
starts in the air at its tip, however steep its bars are. `solid.air_starts(40.0)` lists such
places. The truss and the panel have none.

`solid.overhang(40.0)` measures the result, and counts from level: this is what
leans by more than 50 degrees from upright. In the truss that is the underside of the three
upper bars, and in the panel the upper skin between the bars. The balls add nothing.

## Other features

- `drill` with plain, counterbored or countersunk mouths, `pocket`, `boss`,
  and `relief`, a block with a top made from a grid of heights. On a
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

Curves become facets within the tolerance, 0.01 mm and 8 degrees per step by default.
`cad.Tolerance.new(0.002, 4.0)?` is finer. The first value may be 0.00002 to 10 mm and the second 0.1 to 90 degrees;
values outside those ranges fail with `BadTolerance`. Calls that make a solid with curves take a tolerance as their last
argument or in their options, so pass the same one to every step. Outlines take none, as in `Loop.circle` and `Loop.rounded_rectangle`:
their curves are exact, and `extrude` or `revolve` makes the facets. Files get a few times larger.

**For an exact dimension**, use a finer tolerance and keep the nominal sizes unchanged. **For a wall that must not drop
below a minimum**, add 0.02 mm and verify it with `thinnest_wall`. That changes the size, so use it only there.

A curved wall can come out slightly thinner than requested because its outer facets lie
inside the true curve. A tube cut from two cylinders lost up to 0.0096 mm with the default and
0.0019 mm with `Tolerance.new(0.002, 4.0)`. In a bend, facets of a swept passage intrude slightly into the
inner wall: 0.006 mm for a 10 mm passage in a 20 mm bend.

A doubly curved surface, such as a sphere, can be off by twice the tolerance: a 20 mm sphere was
0.019 mm off with the default. Where three rounds meet at a corner, `fillet` can miss the sphere there by about 2.5 times the
tolerance: 0.022 mm with the default, and 0.005 mm with `Tolerance.new(0.002, 4.0)`.
A fillet along a bent edge is off by up to 1.5 times the tolerance, plus what the facets of the faces beside it are off.
The feet of 240 random leaning posts were at most 0.017 mm off with the default. An 8 mm foot around uprights of 0.3 mm was
0.0103 mm off, and 0.001 mm with `Tolerance.new(0.001, 5.0)`.
[recipes.md](recipes.md#compare-a-curved-surface-with-its-true-shape) shows how to measure that.

`shell` and `offset` put the new surface at the right distance from the true round face, not from
its facets. That works for rods, cones, balls and rings, and for a `fillet` along a straight edge
between flat faces, around the rim of a rod or hole, and at a corner of a block. A bowl with
rounded edges and a 2 mm wall has its inside exactly in place, and the wall is 1.995 mm in the
middle of its facets. A pointed cone that grows gets a ball around its tip, and one that shrinks
keeps a sharp tip.

`offset` and `shell` keep what is left of a thin part, down to about the tolerance. A loose part or
closed gap thinner than 0.012 mm at the default, or 0.04 mm beside coarse facets, is dropped
when something thicker is left. A part or gap that was already that thin always stays.

Behind a round in an inner corner the facets grow with the radius. A 1.2 mm wall behind a 2 mm round
has its inside at 3.2 mm, so its facets stray 1.6 times as far, up to 0.016 mm.

Other round faces have no simple surface, such as the fillet where two rods cross or anything
read from a file. A step that starts there follows the facets, so errors add up: 0.01 mm for
each step. To stay within 0.01 mm across two such steps, give both half the tolerance:

```blood
fn pipe_tee() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let fine = cad.Tolerance.new(0.005, 8.0)?
    let bar = cad.cylinder(3.0, 16.0, .{ centered: true, axis: cad.X_AXIS, tolerance: fine })?
    let tee = cad.union(bar, cad.cylinder(2.0, 10.0, .{ tolerance: fine })?)?
    let soft = cad.fillet(tee, tee.edges_at([cad.v3(2.0, 0.0, 3.0)])?, 0.6, fine)?
    let ends = soft.faces_at([cad.v3(-8.0, 0.0, 0.0), cad.v3(8.0, 0.0, 0.0), cad.v3(0.0, 0.0, 10.0)])?
    cad.shell(soft, ends, 0.6, fine)?
}
```

`verify/` compares 70 of these cases with brepjs. `stress/features_tests.blood` runs them
on parts from 1 to 400 mm with walls down to 0.4 mm and reads every result with `check`.
