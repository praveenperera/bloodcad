# Recipes

Answers to what comes up in most parts. `scripts/test-guide.sh` builds every function here.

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

The default is finer than a printer can show, so it is right for nearly all parts. A round wall can lose up to about
0.02 mm to it. Where the wall is a minimum, ask for that much more, or make the curves finer:

```blood
/// A tube whose wall of 0.8 mm comes out at most 0.002 mm thinner
fn exact_tube() -> cad.Solid fails { cad.ShapeError } {
    // 0.002 mm between curve and facets, which turn by up to 4 degrees
    let fine = cad.Tolerance.new(0.002, 4.0)?
    let outside = cad.cylinder(8.0, 20.0, .{ tolerance: fine })?
    cad.cut(outside, cad.cylinder(7.2, 22.0, .{ at: cad.v3(0.0, 0.0, -1.0), tolerance: fine })?)?
}
```

[features.md](features.md#accuracy) has the measured numbers.

## Measure a part

`check` prints the thinnest wall of each part and where it is. To measure an STL file, or the distance between two
parts, build the program in `examples/measure`:

```sh
blood build measure.main --dev -o build/measure
build/measure out/bitstand/parts/stand.stl
```

```
size: 109.6 x 18.95 x 25 mm, from (-54.8, -9.475, 0) to (54.8, 9.475, 25)
```

A second file adds the distance between both, or how much material they share. The files in `parts/` lie the way they print, so export two parts in
their places before you compare them, or measure in a test, as [models.md](models.md#test) shows. For other numbers, a
program of your own reads the file. Its first argument is `std.os.args()[0]`, as the name of the program is not in
that list. [inspect.md](inspect.md#measuring) lists what can be measured:

```blood
/// How far apart the axes of the two upright holes of 5 mm are, in a file that `export` wrote
fn hole_spacing(path: str) -> f64
needs { std.sys.Fs } fails { std.sys.IoError, cad.ImportError, cad.ShapeError, cad.InspectError } {
    let part = cad.read_stl(std.sys.Fs.read(path)?)?.to_solid()?
    let holes = part.topology()?.find_faces(cad.face_finder().cylinder().with_radius(2.5))?.all()?
    let places: Vec<cad.V2> = []
    for hole in holes {
        // `through` is any point on the axis, so its height says nothing about an upright hole
        if hole.kind() is .Cylinder { axis, hollow: true, .. } { places.push(cad.v2(axis.through.x, axis.through.y)) }
    }
    assert places.len() == 2
    places[0].minus(places[1]).len()
}
```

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

In a test, `has_even_gap(made.solid("base")?, made.solid("lid")?, 0.2, 2.0)?` asks it for the starter. With two files,
load both parts from their places in the finished object.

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
| A ledge up to 1 mm wide | None |
| A flat roof held at both ends or all around, up to about 20 mm across, such as the end of a blind hole | None, it is a bridge. Its underside is rough |
| A flat roof held at one side, or a wide one in the middle of nowhere | Yes, or turn the part, or bevel it at 45 degrees |
| The ceiling of a sealed hollow | They cannot come out. Open the hollow, or make its ceiling a cone or an arch |

When it is fine, say so in the model, with a little more than the area that the warning names. Then a new overhang still
shows: `design.part("bracket", solid, .{ most_overhang: .Some(60.0) })?`. Tell the person what you accepted.

When `check` adds a `tip` for the part, that way up needs far less support, so try it first.

When it needs supports, tell the person to switch them on for that part in OrcaSlicer: choose the part, open the tab
"Support" and tick "Enable support". They are off in the usual profiles, and no file of BloodCAD switches them on.

## What to do about mid-air

`mid-air` names an edge or a point that starts with nothing below it, such as the lowest edge of a bar whose sides lean 45
degrees. The first line of it hangs in the air. It is no overhang, so OrcaSlicer neither warns nor adds supports.

| What starts in the air | What to do |
| --- | --- |
| An edge between two posts, up to about 20 mm | It may print as a bridge, but a line on a sharp edge has little to hold on to. A flat of 1 mm along the edge helps, and then counts as an overhang |
| An edge or a point with a free end | Turn the part, reach it with a slope from the part or the bed, or paint a support there in OrcaSlicer |

When it is fine, say so with `most_mid_air: .Some(1)`. These are common rules too, not tests of this project.
