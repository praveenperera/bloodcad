# Recipes

Answers to what comes up in most parts. The test suite builds every function here.

## Many holes at once

Draw them all and cut once. A plate with 100 holes took 3 seconds this way, compared with more than 40 seconds using a separate cut for each
hole. The holes may overlap:

```blood
/// A plate with 7 x 4 holes of 5 mm, 10 mm apart
fn perforated() -> cad.Solid fails { cad.ShapeError, cad.DrawingError } {
    let plate = cad.Loop.rounded_rectangle(80.0, 50.0, 4.0)?.drawing()?
    let places: Vec<cad.Affine2> = []
    // both counters start at zero, and the holes lie evenly around the middle
    for i in 0..7u64 { for j in 0..4u64 { places.push(cad.Affine2.shift((i.to_f64() - 3.0) * 10.0, (j.to_f64() - 1.5) * 10.0)) } }
    let holes = cad.Loop.circle(2.5)?.drawing()?.copies(places)?
    plate.cut(holes)?.extrude(3.0)?
}
```

One drawing holds up to 500,000 points, which is about 10,000 round holes of 3 to 5 mm. Exceeding that fails with `TooManyPoints`, which
reports the count and limit. To fit more, draw each hole with fewer sides: `cad.Loop.polysides(2.5, 16)?` instead of a
circle puts 16 vertices around it.

In a honeycomb, each row shifts by half a step from the previous one, and rows are closer together than holes within
a row. Replacing the hexagons with circles in the same loop produces staggered round holes:

```blood
/// A disk of 60 mm with 19 six-sided holes, 8 mm between their flat sides and 1.6 mm of material between them
fn honeycomb() -> cad.Solid fails { cad.ShapeError, cad.DrawingError } {
    let (across, step) = (8.0f64, 9.6f64)
    let (_, cosine) = cad.sin_cos_degrees(30.0)
    let places: Vec<cad.Affine2> = []
    // rows of 3, 4, 5, 4 and 3 holes. For a rectangle, shift every second row by half a step instead
    for row in -2..=2i64 {
        let count = 5 - row.abs()
        for i in 0..count { places.push(cad.Affine2.shift((i.to_f64() - (count - 1).to_f64() / 2.0) * step, row.to_f64() * step * cosine)) }
    }
    // `polysides` takes the radius to the corners, and the first corner lies on +y. So flat sides face along x here
    let hole = cad.Loop.polysides(across / 2.0 / cosine, 6)?.drawing()?
    cad.Loop.circle(30.0)?.drawing()?.cut(hole.copies(places)?)?.extrude(3.0)?
}
```

A slot with round ends is a rounded rectangle whose radius is half of its width:

```blood
/// A plate with three slots of 24 x 4 mm, 10 mm apart
fn slotted() -> cad.Solid fails { cad.ShapeError, cad.DrawingError } {
    let slot = cad.Loop.rounded_rectangle(24.0, 4.0, 2.0)?.drawing()?
    let slots = slot.copies([cad.Affine2.shift(0.0, -10.0), cad.Affine2.shift(0.0, 0.0), cad.Affine2.shift(0.0, 10.0)])?
    cad.Loop.rectangle(60.0, 40.0)?.drawing()?.cut(slots)?.extrude(3.0)?
}
```

## A part that finds its faces at every size

A model often needs a face from an earlier step, such as rounding where a wall meets a plate or mounting a peg on that wall. Give
each feature a name while it is still its own solid, then look up the face by that name. It stays the same face when the width,
hole count, or corner radius changes:

```blood
/// A bracket: a plate with a row of holes, a wall with a rounded foot, and a peg on the wall
fn bracket(width: f64, holes: u64, corner: f64) -> cad.Solid fails { cad.ShapeError, cad.FeatureError, cad.FaceNameError } {
    let outline = cad.Loop.rounded_rectangle(width, 40.0, corner)?
    let plate = cad.extrude(cad.Profile.new(outline)?, 5.0)?.named("plate")?
    // each feature gets its name while it is a solid of its own
    let wall = cad.box(width - 2.0 * corner - 4.0, 6.0, 31.0, .Corner(cad.v3(2.0 + corner - width / 2.0, 10.0, 4.0)))?.named("wall")?
    let part = cad.union(plate, wall)?
    let foot = part.named_edges(cad.feature("wall").side(0, 4), cad.feature("plate").end())?
    let part = cad.fillet(part, foot, 3.0)?.with_new_faces_named("foot", part)?
    let tools: Vec<cad.Solid> = []
    for i in 0..holes {
        let x = ((i.to_f64() + 0.5) / holes.to_f64() - 0.5) * (width - 10.0)
        tools.push(cad.cylinder(2.5, 7.0, .{ at: cad.v3(x, -8.0, -1.0) })?.named("holes")?)
    }
    let part = cad.cut_all(part, tools)?
    // the peg starts 1 mm inside of the wall, wherever the front of the wall is
    let cad.Surface.Flat { through, outward } = part.named_surface(cad.feature("wall").side(0, 4))? else { fail cad.FeatureError.NotFlat }
    let peg = cad.cylinder(4.0, 13.0, .{ at: cad.v3(0.0, through.y + 1.0, 25.0), axis: outward })?.named("peg")?
    cad.union(part, peg)?
}
```

With a corner of 0, the plate has 4 sides instead of 8. `cad.feature("plate").side(0, 8)` then fails with `OtherSides` rather than
silently matching another side. [inspect.md](inspect.md#names) lists what else named faces can do.

## A round part

`revolve` rotates half a cross-section around the z axis. In the drawing, x is the distance from that axis and y is
the height, so no point may have a negative x:

```blood
/// A sleeve with a hole of 12 mm that narrows from 20 mm at the bottom to 16 mm at the top
fn sleeve() -> cad.Solid fails { cad.ShapeError } {
    let half = cad.Loop.polygon([cad.v2(6.0, 0.0), cad.v2(10.0, 0.0), cad.v2(8.0, 30.0), cad.v2(6.0, 30.0)])?
    cad.revolve(cad.Profile.new(half)?)?
}
```

Start at x = 0 for a solid part without a hole. `Sheet.revolve` revolves a drawing around any other axis. A `Path` draws a half-profile with
curved sides:

```blood
/// A peg of 20 mm with half a ball on top, 15 mm high
fn peg() -> cad.Solid fails { cad.ShapeError } {
    let slant = 10.0 * cad.sin_cos_degrees(45.0).0
    let half = cad.Path.start(cad.v2(0.0, 0.0))?
    half.line_to(cad.v2(10.0, 0.0))?
    half.line_to(cad.v2(10.0, 5.0))?
    // through a point on the way to the end
    half.arc_through(cad.v2(slant, 5.0 + slant), cad.v2(0.0, 15.0))?
    // `close` draws the last line, here down the axis
    cad.revolve(cad.Profile.new(half.close()?)?)?
}
```

Draw a round wall in one piece, also where the part changes above it. Two solids that share one, such as a ball on a peg that is as wide,
have the corners of their flat pieces at different places. `union` then leaves a seam that shows on the print.

## A domed top

On a round part, it is an arc in the half that `revolve` turns, as above. On any other part, cut the block with a large ball. The radius
follows from how far the corners are from the middle, and how much lower they are:

```blood
/// A block of 60 x 40 mm whose top bulges, 11 mm high in the middle and at least 6 mm at the corners
fn domed_block() -> cad.Solid fails { cad.ShapeError, cad.DrawingError } {
    let (width, depth, side, rise): (f64, f64, f64, f64) = (60.0, 40.0, 6.0, 5.0)
    let reach = std.f64.hypot(width, depth) / 2.0
    let radius = (reach * reach + rise * rise) / (2.0 * rise)
    let block = cad.Loop.rounded_rectangle(width, depth, 6.0)?.drawing()?.extrude(side + rise)?
    cad.intersect(block, cad.sphere(radius, .{ at: cad.v3(0.0, 0.0, side + rise - radius) })?)?
}
```

## A bevel or a round on one end only

`extrude_beveled` bevels both ends. For one end only, extrude plain and then chamfer the edges on that end. One point
picks the entire rim when the outline has no sharp corners, as with a circle or rounded rectangle:

```blood
/// A disk of 36 x 14 mm with a bevel of 1.5 mm around its top
fn capped() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let disk = cad.cylinder(18.0, 14.0)?
    cad.chamfer(disk, disk.edges_at([cad.v3(18.0, 0.0, 14.0)])?, .Even(1.5))?
}
```

With sharp corners, pass a point on each side of the outline. `fillet` works the same way. Cut grooves and holes
afterward so the bevel does not have to follow them.

## A screw hole from the top

`at` is the mouth of the hole, and `axis` is the drill direction. From the top, that points downward:

```blood
/// A plate with a hole for a flat head screw of 4 mm
fn countersunk() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let plate = cad.box(30.0, 30.0, 5.0)?
    // 0.25 mm of room around the screw, and a cone of 90 degrees for a head of 8 mm
    cad.drill(plate, .{
        at: cad.v3(15.0, 15.0, 5.0), axis: cad.Z_AXIS.reversed(), radius: 2.25, mouth: .Countersink { radius: 4.2, degrees: 90.0 },
    })?
}
```

The hole goes all the way through; `depth: .Some(4.0)` makes it blind. For a cap screw, use
`.Counterbore { radius, depth }`.

## Finer curves

The default is finer than a printer can reproduce, so it works for nearly all parts. The facets of a curved face lie up to
0.01 mm inside the true curve. When a request gives **exact sizes**, keep those numbers and pass a finer tolerance to each
call that makes facets of a curve; adding extra material would distort the part. An outline such as `cad.Loop.circle` or
`cad.Loop.rounded_rectangle` keeps its true arcs and takes no tolerance. The `extrude`, `revolve` or `loft` after it does.
Only when a wall is a **minimum** may you instead add 0.02 mm:

```blood
/// A tube whose wall of 0.8 mm comes out at most 0.002 mm thinner
fn exact_tube() -> cad.Solid fails { cad.ShapeError } {
    // 0.002 mm between curve and facets, which turn by up to 4 degrees
    let fine = cad.Tolerance.new(0.002, 4.0)?
    let outside = cad.cylinder(8.0, 20.0, .{ tolerance: fine })?
    cad.cut(outside, cad.cylinder(7.2, 22.0, .{ at: cad.v3(0.0, 0.0, -1.0), tolerance: fine })?)?
}
```

The first number goes from 0.00002 to 10 mm, the second from 0.1 to 90 degrees. Others fail with `BadTolerance`. Very fine
curves cost time and can fail with `TooFine`. The values above make about four times as many triangles as the default, so use
[a release build](models.md#dev-or-release) with them. [features.md](features.md#accuracy) has the measured numbers.

## Measure a part

`check` prints the thinnest wall of each part and where it is. To measure an STL or 3MF file:

```sh
./bloodcad.sh measure bitstand/print/parts/stand.stl --faces
```

```
size: 109.6 x 18.95 x 25 mm, from (-54.8, -9.475, 0) to (54.8, 9.475, 25)
flat, faces (0, 0, -1), middle (0, 0, 0), 2069.1137 mm2
outer round, radius 3 mm, axis through (51.8, 6.475, 0) along (0, 0, 1), 117.7257 mm2
```

In a clone without a folder of your own, `blood build measure.main --dev -o build/measure` makes the same program, and
`build/measure FILE.stl --faces` runs it.

`--faces` lists each face: floor heights, hole and corner radii, axis locations, and cone
angles. Passing a second file adds the distance between both parts, or how much material they share. Take both files from
`assembled/`, where parts sit in their assembled positions; in `parts/` they are oriented for printing.

To see what a part from someone else consists of, use `--features`. It lists holes, slots, pockets, bosses, rounds and
chamfers:

```sh
./bloodcad.sh measure bitstand/print/parts/stand.stl --features
```

```
8: hole, 6.95 mm, blind, 23 mm deep, flat floor, at (45.325, 0, 25) along -z
9: round, radius 3 mm, 25 mm long, at (-53.921, -8.596, 12.5) along z
```

`view PART.stl -o OUT.png --features` draws the same numbers into the picture. [inspect.md](inspect.md#features-of-a-part)
shows how a program picks one of them, and lists what is not found.

When a request has many numbers, verify them all in one run. `check facts` takes them as plain lines, one for each fact, and needs no
program for it. [facts.md](facts.md) lists what a line can say. In a clone of this repository, such as the folder `bloodcad` of
your designs:

```sh
cd bloodcad
. scripts/env.sh
mkdir -p build out
blood build bracket.main --dev -o build/bracket
build/bracket                   # writes bracket.stl
cat > out/bracket.txt <<'END'
bounds 0 0 0 to 40 50 30
tunnels 2
solid along y at 20 15 from 0 to 5
hole d 4.5 along x at 22 15, 40 15 from 0 to 2.75 through
hole d 4.5 to 9 along x at 22 15, 40 15 from 2.75 to 5
edge round 6 at 5 5 15
END
build/check facts bracket.stl out/bracket.txt
```

```
ok      5 hole d 4.5 to 9 along x at 22 15, 40 15 from 2.75 to 5
          all 2 are there, the first at 22, 15 from 2.604 to 5
ok      6 edge round 6 at 5 5 15
          at 5, 5, 15, 2.485 mm inside of the corner
all 7 facts hold
```

For the few facts that no line can say, write a test in your design with the calls below: [models.md](models.md#test). For a part that
comes as a file, start from a copy of `examples/measure`, which reads STL files:

| To find | The program shows |
| --- | --- |
| The size, and where the part lies | `part.bounds()`, with `low`, `high` and `size()` |
| The thickness of a wall at a place | [`material(part, from, to)`](#measure-a-groove-in-a-round-face) |
| The depth of a pocket, the height of a step | `place(faces, direction, a, b)` for both faces. It gives the middle of each, so subtract their `z` |
| Holes, rounded corners, the angle of a cone | `find_faces` and `surface()` |
| The box around one face | `face.bounds()`, for a `Face` from `find_face` |
| Whether a hole is open, or a rib is there | `part.contains(cad.v3(x, y, z))`, at a few points that have to be inside or outside |
| The width and height of a bend | [`cuts_along`](#measure-along-a-bend) |
| The depth and width of a groove or a letter in a round face | [`groove_size`](#measure-a-groove-in-a-round-face) |
| The gap between two parts | `cad.closest_points(a, b).distance` |
| The width, rise, turns and hand of a thread | [`thread_sizes`](#measure-a-thread) |
| How far a curved surface is from its formula | [`farthest_off`](#compare-a-curved-surface-with-its-true-shape) |

[inspect.md](inspect.md#measuring) lists what else can be measured. In a test, the same calls take
`made.solid("stand")?` in place of a file: [models.md](models.md#test).

`clearance` in a model checks the shortest gap between two parts. The helper below also catches an off-center lid by
shifting it half a gap to each side and verifying the other half remains:

```blood
/// Whether a lid has the same gap to a box on all four sides
///
/// `lift` takes it off its seat, by more than the gap and less than the depth of its lip
fn has_even_gap(base: cad.Solid, lid: cad.Solid, gap: f64, lift: f64) -> bool fails { cad.ShapeError } {
    for (x, y) in [(0.5f64, 0.0f64), (-0.5, 0.0), (0.0, 0.5), (0.0, -0.5)] {
        let there = lid.moved(cad.Affine.shift(cad.v3(x * gap, y * gap, lift)))?
        if (cad.closest_points(base, there).distance - gap / 2.0).abs() > 0.02 { return false }
    }
    true
}
```

In a test, `has_even_gap(made.solid("base")?, made.solid("lid")?, 0.2, 2.0)?` checks the starter model. For exported files, take
both from `assembled/`.

To inspect a value while debugging, wrap it in `dbg(...)` (such as `let volume = dbg(part.volume())`) and run the test with
`./bloodcad.sh test bitstand`. There is no `print` function. A program writes text with
`std.sys.Stdio.eprintln("...")` and lists `std.sys.Stdio` after `needs`.

A wall is measured where two faces are within 30 degrees of parallel. Where two faces meet directly, such as a wedge tip or the
corner of a letter, the check reports `a sharp edge`. It also reports the thinnest wall across all faces that do not meet that way.

The shortest path through a solid can be slightly shorter than this wall measurement. The check measures from faces, and where two round
passages cross, the nearest points lie on facet edges: it reported 2.505 mm for 2.5 mm. For the minimum wall
between two holes, measure the two cutting solids directly: `cad.closest_points(first, second).distance`.

## Compare a curved surface with its true shape

Express the distance from a point to the true surface as a formula, then evaluate it across points on the part:

```blood
/// How far the surface of a part is from its true shape, where `off` is the distance of a point from that shape
///
/// It looks at seven points of every triangle: its corners, and the middle of its sides and of itself. Flat pieces miss a
/// curve most near these, so the result is close to the largest distance. It is no proof, and large triangles can hide more
fn farthest_off(part: cad.Solid, off: cad.V3 -> f64) -> f64 {
    let (points, corners) = (part.points(), part.corners())
    let worst = 0.0f64
    for t in 0..part.triangle_count() {
        let (a, b, c) = (points[corners[3 * t]], points[corners[3 * t + 1]], points[corners[3 * t + 2]])
        for p in [a, b, c, a.plus(b).times(0.5), b.plus(c).times(0.5), c.plus(a).times(0.5), a.plus(b).plus(c).times(1.0 / 3.0)] {
            worst = worst.max(off(p).abs())
        }
    }
    worst
}

/// How far a point is from a block of 40 x 30 x 20 mm around the origin with rounds of 4 mm: its surface lies 4 mm
/// around a smaller block
fn off_pebble(p: cad.V3) -> f64 {
    let half = cad.v3(16.0, 11.0, 6.0)
    p.minus(p.low(half).high(half.times(-1.0))).len() - 4.0
}
```

`farthest_off(part, { p => off_pebble(p) })` returns the error in mm. For a 10 mm radius sphere around `middle`, the
formula is `p.distance_to(middle) - 10.0`. For a rod along z with that radius, it is `(p.x * p.x + p.y * p.y).sqrt() - 10.0`, on
its cylindrical face only (excluding points at its ends). Expect up to the tolerance on a rod, twice as much on a sphere (which curves
both ways), and up to 2.5 times as much [where rounds meet](features.md#accuracy).

It looks only at the faces that are there, so it does not notice a missing hole or rib. Test for those with
`part.contains(point)`, inside the rib and in the middle of the hole.

## Measure along a bend

A cut square to the path of a pipe or a handle shows its true width there:

```blood
/// The width and height of a part in cuts square to a path, from its start to its end
///
/// The width counts across `up` and the path, and the height along `up`
fn cuts_along(part: cad.Solid, path: cad.Wire, up: cad.Direction, cuts: u64) -> Vec<(f64, f64)> fails { cad.ShapeError, cad.FeatureError } {
    let found: Vec<(f64, f64)> = []
    for i in 0..cuts {
        // from the middle of the first piece to that of the last one, as a cut at the very end finds nothing
        let share = (i.to_f64() + 0.5) / cuts.to_f64()
        let ahead = path.tangent(share)?
        let across = cad.Direction.new(up.vector().cross(ahead.vector()))?
        let size = part.section(cad.Plane.new(path.at(share)?, across, ahead)?)?.drawing().bounds()
        found.push((size.width(), size.height()))
    }
    found
}
```

`part.section(plane)` gives the cut itself. `drawing()` has its area and outlines too. A plane has no end, so where a part comes back
past the same plane, cut away its other leg first.

## Measure a groove in a round face

This works for a stroke of an engraved letter too:

```blood
/// How many mm of the way from one place to another run through material
priv fn material(part: cad.Solid, from: cad.V3, to: cad.V3) -> f64 fails { cad.ShapeError } {
    let way = to.minus(from)
    let needle = cad.cylinder(0.01, way.len(), .{ at: from, axis: cad.Direction.new(way)? })?
    let shared = cad.intersect(part, needle) catch { cad.ShapeError.Nothing => return 0.0, _ => ? }
    way.len() * shared.volume() / needle.volume()
}

/// How deep and how wide a groove is in a round part around the z axis with this `radius`, at an angle around it and a height
fn groove_size(part: cad.Solid, radius: f64, degrees: f64, z: f64) -> (f64, f64) fails { cad.ShapeError } {
    let (s, c) = cad.sin_cos_degrees(degrees)
    let (out, across) = (cad.v3(c, s, 0.0), cad.v3(-s, c, 0.0))
    // from 5 mm inside the part to its old surface. What is missing there is the depth
    let outside = cad.v3(0.0, 0.0, z).plus(out.times(radius))
    let depth = 5.0 - material(part, outside.minus(out.times(5.0)), outside)?
    // to both sides, halfway down. This has to stay inside the part, and reach past the groove
    let middle = outside.minus(out.times(depth / 2.0))
    let width = 4.0 - material(part, middle.minus(across.times(2.0)), middle.plus(across.times(2.0)))?
    (depth, width)
}
```

## Measure a thread

Thin needles parallel to the axis slice each turn of a thread into a separate segment:

```blood
/// What a thread around the z axis measures, `radius` mm from that axis
@derive(Copy) struct ThreadSizes {
    /// Of the tooth along the axis
    width: f64
    /// From one turn to the next, along the axis
    rise: f64
    /// To within a twelfth
    turns: f64
    right_handed: bool
}

/// From where to where a part has material on an upright line beside the z axis, from low to high
///
/// A thin needle goes through the part, and each piece of it is one turn of the thread
fn turns_along(part: cad.Solid, radius: f64, degrees: f64) -> Vec<(f64, f64)> fails { cad.ShapeError } {
    let (sine, cosine) = cad.sin_cos_degrees(degrees)
    let all = part.bounds()
    let needle = cad.cylinder(0.01, all.size().z + 2.0, .{ at: cad.v3(radius * cosine, radius * sine, all.low.z - 1.0) })?
    let shared = cad.intersect(part, needle) catch { cad.ShapeError.Nothing => return [], _ => ? }
    let found: Vec<(f64, f64)> = [(b.bounds().low.z, b.bounds().high.z) for b in shared.bodies()]
    found.sort_by({ a, b => a.0.cmp(b.0) })
    found
}

/// Measures a thread, or gives `None` where it has less than two turns
///
/// Take a `radius` between the foot and the crest of the tooth, so that the needles meet nothing else
fn thread_sizes(part: cad.Solid, radius: f64) -> Option<ThreadSizes> fails { cad.ShapeError } {
    let (here, further) = (turns_along(part, radius, 45.0)?, turns_along(part, radius, 135.0)?)
    if here.len() < 2 || further.is_empty() { return .None }
    let (low, high) = here[0]
    let rise = here[1].0 - low
    // a quarter turn further, a right-handed thread is a quarter of its rise higher, and another one three quarters
    let higher = (further[0].0 - low) / rise
    let pieces = 0u64
    for i in 0..12u64 { pieces += turns_along(part, radius, 15.0 + 30.0 * i.to_f64())?.len() }
    .Some(ThreadSizes { width: high - low, rise, turns: pieces.to_f64() / 12.0, right_handed: higher - higher.floor() < 0.5 })
}
```

For a thread around a 30 mm neck with a 1.5 mm tall tooth, `thread_sizes(part, 15.75)?` measures at mid-tooth.
Sample near the wall for the root width, and near the crest for the crest width. Transform the part first if
its axis is not the z axis.

## Is this overhang fine?

`kit` looks at what faces downward within 40 degrees of horizontal. It says nothing when all of that prints without supports:

- a ledge up to 0.6 mm wide, or 1 mm where it is no longer than 10 mm, as in letters 0.8 mm deep
- a level bridge up to 20 mm long that is held at both ends
- a horizontal round hole up to 8 mm wide, plain or countersunk

It warns when more than 1 mm² of the rest is left, and reports the largest place in print orientation. A ledge or a round edge that is a
little over these limits may still print, so the first matching row says what to do. These are common rules for PLA and a 0.4 mm nozzle, not tests of this project:

| What hangs | What it needs |
| --- | --- |
| A horizontal round hole, up to 8 mm wide | None. It sags slightly, so give a screw 0.2 mm extra clearance |
| A horizontal round hole, 8 to 20 mm wide | None if a rough, slightly flat top is acceptable. Otherwise add a 45-degree roof, as `teardrop` below does |
| A horizontal round hole, wider than 20 mm | A 45-degree roof, or supports |
| A rounded edge or barrel resting on the bed, radius up to 5 mm | None. Each layer extends less than 1 mm past the one below, though the bottom millimeter gets rough. For a clean edge, bevel at 45 degrees |
| The same with a larger radius | Cut a flat with 45-degree sides below it, or use supports |
| A ledge held at one side, up to 1 mm wide | None |
| A ledge held at one side, 1 to 3 mm wide, such as a snap-fit hook | Bevel its underside at 45 degrees. Left horizontal, it droops |
| A ledge held at one side, wider than 3 mm | Bevel it at 45 degrees, reorient the part, or use supports |
| A flat roof supported at both ends or all around, up to 20 mm across, such as the end of a blind hole | None, it prints as a bridge. Its underside is rough |
| A flat roof supported at both ends or all around, wider than 20 mm | Supports, or reorient the part |
| A flat roof on separate points, such as lattice tips | Connect the points with beams first so the roof becomes bridges. Otherwise use supports |
| The underside of a thread, up to 60 degrees from vertical and 1.5 mm wide | None. Each layer rests on most of the previous one, though the underside gets rough. No print has shown this yet |
| The ceiling of a sealed hollow | Supports cannot be removed. Open the hollow, or make its ceiling a cone or arch |

```blood
/// A block with a hole of 14 mm on its side that prints without supports
fn teardrop() -> cad.Solid fails { cad.ShapeError, cad.DrawingError } {
    let radius = 7.0f64
    // a square on its corner, whose upper sides leave the circle at 45 degrees
    let half = radius * cad.sin_cos_degrees(45.0).0
    let roof = cad.Loop.polygon([cad.v2(0.0, 0.0), cad.v2(half, half), cad.v2(0.0, 2.0 * half), cad.v2(-half, half)])?.drawing()?
    let hole = cad.Loop.circle(radius)?.drawing()?.join(roof)?
    // seen from the front, with y of the drawing going up
    cad.Loop.rectangle(30.0, 30.0)?.drawing()?.cut(hole)?.on(cad.Plane.named(.Xz)?).extrude(20.0)?
}
```

When you accept an overhang that `check` warns about, record it in the model with slightly more than the area that the line starts with. That is all
that hangs, also what prints without supports, so any new overhang still
shows up: `design.part("bracket", solid, .{ most_overhang: .Some(60.0) })?`. Tell the person what you accepted.

In a model with dimensions the area changes with the size. Give `most_reach` instead: how far the overhang may reach out from the
walls that carry it. That is the width of a ledge, and half the length of a bridge, since walls carry both of its ends. A roof
that slopes counts from its lower wall alone, which is there first, and one that sags in the middle fails any limit. The
`overhang` warning says how far the part reaches now.

```blood
// the slot is a bridge, 12 mm from wall to wall, however long the rail is
let rail = cad.cut(block(30.0, length, 20.0, 0.0)?, block(12.0, length + 2.0, 24.0, -12.0)?)?
let _ = design.part("rail", rail, .{ most_reach: .Some(6.0) })?
```

A limit for a bridge also accepts a ledge half as wide, so look at the part once before you accept a long bridge.

When `check` prints a `tip` for the part, that orientation needs far less support, so try it first.

When a part needs supports, let the model ask for them: `design.part("arm", solid, .{ supports: .Some(.Everywhere) })?`. Supports are
off in default profiles, and this turns them on for that part in the 3MF file. `.Some(.FromBed)` leaves no marks on the part itself,
but reaches only what hangs over the bed. [models.md](models.md#supports-and-a-brim) has the details.

## A tall part on a small foot

`foot` warns about a part that is tall for what it stands on, such as a pole, or a thin wall on its edge. The nozzle can knock it off the bed
or shake it, long before it is done. The first row that fits says what to do. These are common rules too, not tests of this project:

| What stands there | What to do |
| --- | --- |
| It can print lying down | Turn it with `print`. It gets stronger too, since a load then runs along the layers |
| It has to stand, and an extra 5 mm around it is easy to cut off | `brim: .Some(.Width(5.0))`, or `.Some(.Auto)` to leave the width to the slicer |
| The foot must stay clean, or the part is higher than about ten times the width of its foot | Model a wider foot, or a rib to break off, or print it in pieces with `split` |

A brim holds the foot, and does nothing about a thin part that sways higher up.

`foot` also warns about a part whose weight is beside its foot, such as a hook that stands or a bent pipe, which tips over by itself.
Turn it first. If it has to stand that way, supports below what reaches out hold it, and so does a brim of the width that the warning names.

## A holder for a spool or a roll on a rod

A spool, a roll, a reel or a wheel turns on a holder with a rod through its hole. Measure what turns: the width of its hole, how wide it
is, and how far it reaches from its axis when it is full. These are common rules, not tests of this project:

| Question | What to do |
| --- | --- |
| How thick is the rod? | Thinner than the hole by 1 mm or more. It turns on one line at the top of the rod, so it does not have to fit. A hole in cardboard is rarely round |
| Which way does the rod print? | Lying. A load across a rod that stood on the bed pulls its layers apart. A flat along its underside, as wide as 0.7 of its thickness, lets it lie without support |
| One end or two? | A rod held at both ends carries more. With one free end, make it thick where it leaves the wall, with a [round](features.md#edges) around its foot |
| What keeps it on the rod? | An end that is larger than the hole, at least 2 mm on each side. One of them has to come off or stay open, or the rod lies in two notches that are open at the top |
| Does it turn? | The axis is farther from every wall than what turns reaches, and 2 mm more. Between its sides and the holder is 1 mm on each side |
| Does it tip over? | The weight has to stay above the foot, also while somebody pulls on it. [A tall part on a small foot](#a-tall-part-on-a-small-foot) has more |

In a test, let a plain ring of the size of what turns take its place, and ask for the smallest distance: `cad.fit(holder, ring)` is
`.Apart` with a `gap` if they do not meet.

## A large flat part whose corners lift

Plastic shrinks as it cools, and that can pull the corners of a large flat part off the bed. `check` does not look for it, so think of it
when a part is long, thin and flat on the bed. The material counts first: by Prusa, [ABS](https://help.prusa3d.com/article/abs_2058) warps
significantly and wants an enclosure, and [PETG](https://help.prusa3d.com/article/petg_2059) warps little and suits large models.

| What helps | How sure that is |
| --- | --- |
| A brim: `brim: .Some(.Width(5.0))`, or `.Some(.Auto)` to leave the width to the slicer | It enlarges the first layer. [Prusa](https://help.prusa3d.com/article/skirt-and-brim_133969) advises 3 mm or more |
| A shorter part, such as two pieces that `split` makes | Measured: longer parts warped more, and thin ones above all |
| Not as thin a part, where the use allows it | Measured: with the same outline, 3.5 mm thick parts warped more than 15 mm thick ones |
| Round upright corners instead of sharp ones | Only a hint. The corners of thin parts came out a little better with rounds, but the bottom of the parts did not warp clearly less |

The measurements are from [a study](https://doi.org/10.1115/MSEC2020-8526) of flat blocks 140 and 170 mm long in ABS and PLA, and from the older
one that it compares with. They say nothing about PETG, and this project printed none of this.

## What to do about mid-air

`mid-air` flags an edge or point starting with nothing below it, such as the bottom edge of a bar whose sides lean at 45
degrees. Its first printed line hangs in the air. It is not an overhang (or is at most 1 mm², like a blunted tip), so OrcaSlicer may not
warn about it. With `supports` on, it held most such places in our tests, but it left out some edges with steep sides and some short
ones. So the warning stays, and names what to look at in the preview.

| What starts in the air | What to do |
| --- | --- |
| An edge between two posts, up to about 20 mm | It may print as a bridge, though a line on a sharp edge has little to anchor to. A 1 mm flat along the edge helps, and then counts as an overhang |
| An edge or point with a free end | Reorient the part, connect it with a slope from the part or bed, or give it `supports: .Some(.Everywhere)` and look in the preview whether one stands there. If not, paint it in OrcaSlicer |

When it is acceptable, record it with `most_mid_air: .Some(1)`. These are common rules too, not tests of this project.
