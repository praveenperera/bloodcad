# Recipes

Answers to what comes up in most parts. The test suite builds every function here.

## Many holes at once

Draw them all, and cut once. A plate with 100 holes took 3 seconds this way, and more than 40 with a cut for each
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

One drawing holds 500,000 points, which is about 10,000 round holes of 3 to 5 mm. More fail with `TooManyPoints`, which
names the count and the limit. Then draw each hole with fewer sides: `cad.Loop.polysides(2.5, 16)?` in place of the
circle has its 16 corners on it.

In a honeycomb, each row moves by half a step against the one before, and the rows are closer together than the holes in
a row. With a circle in place of the six sides, the same loop gives staggered round holes:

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

## A round part

`revolve` turns one half of the cross section around the z axis. In the drawing, x is the distance from that axis and y
the height, so no point may have an x below zero:

```blood
/// A sleeve with a hole of 12 mm that narrows from 20 mm at the bottom to 16 mm at the top
fn sleeve() -> cad.Solid fails { cad.ShapeError } {
    let half = cad.Loop.polygon([cad.v2(6.0, 0.0), cad.v2(10.0, 0.0), cad.v2(8.0, 30.0), cad.v2(6.0, 30.0)])?
    cad.revolve(cad.Profile.new(half)?)?
}
```

Start at x = 0 for a part without a hole. `Sheet.revolve` turns a drawing around any other axis.

## A bevel or a round on one end only

`extrude_beveled` bevels both ends. For one end, extrude without a bevel and then take the edges of that end. One point
picks a whole rim when the outline has no sharp corners, as in a circle or a rounded rectangle:

```blood
/// A disk of 36 x 14 mm with a bevel of 1.5 mm around its top
fn capped() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let disk = cad.cylinder(18.0, 14.0)?
    cad.chamfer(disk, disk.edges_at([cad.v3(18.0, 0.0, 14.0)])?, .Even(1.5))?
}
```

With sharp corners, give a point on each side of the outline. `fillet` rounds the same way. Cut grooves and holes
afterwards, so that the bevel does not have to follow them.

## A screw hole from the top

`at` is the mouth of the hole, and `axis` the way that the drill moves. From the top that is downward:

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

The hole goes all the way through. `depth: .Some(4.0)` ends it earlier. For a cap screw, take
`.Counterbore { radius, depth }`.

## Finer curves

The default is finer than a printer can show, so it is right for nearly all parts. The facets of a round face lie up to
0.01 mm inside of the true curve. When the request gives **exact sizes**, keep them and give a finer tolerance to each
call that makes a curve. Extra material would make the part wrong. Only when a wall is a **minimum**, you may instead ask
for 0.02 mm more:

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
curves cost time and can fail with `TooFine`. [features.md](features.md#accuracy) has the measured numbers.

## Measure a part

`check` prints the thinnest wall of each part and where it is. To measure an STL file, build the program in
`examples/measure`:

```sh
blood build measure.main --dev -o build/measure
build/measure out/bitstand/parts/stand.stl --faces
```

```
size: 109.6 x 18.95 x 25 mm, from (-54.8, -9.475, 0) to (54.8, 9.475, 25)
flat, faces (0, 0, -1), middle (0, 0, 0), 2069.1137 mm2
outer round, radius 3 mm, axis through (51.8, 6.475, 12.5) along (0, 0, 1), 117.7257 mm2
```

`--faces` lists each face: how high a floor lies, the radius of holes and rounded corners, where their axes are, and the
angle of a cone. A second file adds the distance between both parts, or how much material they share. Take both from
`assembled/`, where every part lies in its place in the finished object. In `parts/` they lie the way they print.

When a request has many numbers, compare all of them in one run. `examples/facts` is a whole program that does so for the
part of `examples/bracket`:

```sh
blood build bracket.main --dev -o build/bracket
build/bracket                   # writes bracket.stl
blood build facts.main --dev -o build/facts
build/facts bracket.stl
```

```
ok     whole angle: 90.000, asked for 90.000
ok   radius of the inner corner: 6.000, asked for 6.000
ok   thickness of the plate: 5.000, asked for 5.000
ok   room around a screw of 4 mm: 0.249, asked for 0.250
```

Copy it for a part of your own, and write the numbers of the request into the function `measured`. The exit status is 1
when one of them is wrong:

```sh
cp -r examples/facts models/standfacts
sed -i 's/facts/standfacts/g' models/standfacts/*.blood
```

| To find | The program shows |
| --- | --- |
| The size, and where the part lies | `part.bounds()`, with `low`, `high` and `size()` |
| The thickness of a wall at a place | `material(part, from, to)` |
| The depth of a pocket, the height of a step | `place(faces, direction, a, b)` for both faces |
| Holes, rounded corners, the angle of a cone | `find_faces` and `surface()` |
| The gap between two parts | `cad.closest_points(a, b).distance` |

[inspect.md](inspect.md#measuring) lists what else can be measured. In a test, the same calls take
`made.solid("stand")?` in place of a file: [models.md](models.md#test).

`clearance` in a model checks the shortest gap between two parts. This also finds a lid that sits off center. It
moves the lid by half of the gap to each side, which must leave the other half:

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

In a test, `has_even_gap(made.solid("base")?, made.solid("lid")?, 0.2, 2.0)?` asks it for the starter. With files, take
both from `assembled/`.

To see a number while you work, wrap it in `dbg(...)`, as in `let volume = dbg(part.volume())`, and run the test with
`blood test bitstand --show-output`. There is no `print` function. A program writes text with
`std.sys.Stdio.eprintln("...")`, and names `std.sys.Stdio` after `needs`.

A wall counts where two faces are within 30 degrees of parallel. So the check says `a sharp edge` where they meet, as
at the tip of a wedge or in the corner of a letter. That hides the thinnest wall elsewhere, so look at a cut then.

## Is this overhang fine?

`kit` warns, and names the place with the part turned the way it prints, when more than 1 mm² of it faces down within 40 degrees of level, since it cannot know what holds it.
These usually print without supports. They are common rules for PLA and a 0.4 mm nozzle, not tests of this project:

| What hangs | Supports |
| --- | --- |
| The top of a round hole that lies on its side, up to about 8 mm wide | None. It sags a little, so give a screw 0.2 mm more room |
| A wider round hole on its side | Yes, or turn the part, or give the hole a roof at 45 degrees, as `teardrop` below does. Up to about 20 mm it also prints without either when it may be rough and a little too low at the top |
| A rounded edge that starts level on the bed, up to a radius of about 5 mm | None. Each layer reaches out by less than 1 mm over the one below. The lowest millimeter gets rough. For a clean edge, bevel it at 45 degrees |
| The underside of a thread, up to about 60 degrees from upright and 1.5 mm wide | None. Each layer rests on most of the last. The underside gets rough. No print has shown this yet |
| A ledge up to 1 mm wide | None |
| A flat roof held at both ends or all around, up to about 20 mm across, such as the end of a blind hole | None, it is a bridge. Its underside is rough |
| A flat roof held at one side, or a wide one in the middle of nowhere | Yes, or turn the part, or bevel it at 45 degrees |
| The ceiling of a sealed hollow | They cannot come out. Open the hollow, or make its ceiling a cone or an arch |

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

When it is fine, say so in the model, with a little more than the area that the warning names. Then a new overhang still
shows: `design.part("bracket", solid, .{ most_overhang: .Some(60.0) })?`. Tell the person what you accepted.

When `check` adds a `tip` for the part, that way up needs far less support, so try it first.

When it needs supports, tell the person to switch them on for that part in OrcaSlicer: choose the part, open the tab
"Support" and tick "Enable support". They are off in the usual profiles, and no file of BloodCAD switches them on.

## What to do about mid-air

`mid-air` names an edge or a point that starts with nothing below it, such as the lowest edge of a bar whose sides lean 45
degrees. The first line of it hangs in the air. It is no overhang, or one of at most 1 mm² such as a blunted tip, so OrcaSlicer
neither warns nor adds supports.

| What starts in the air | What to do |
| --- | --- |
| An edge between two posts, up to about 20 mm | It may print as a bridge, but a line on a sharp edge has little to hold on to. A flat of 1 mm along the edge helps, and then counts as an overhang |
| An edge or a point with a free end | Turn the part, reach it with a slope from the part or the bed, or paint a support there in OrcaSlicer |

When it is fine, say so with `most_mid_air: .Some(1)`. These are common rules too, not tests of this project.
