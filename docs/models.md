# Models

A model is a small Blood program with named dimensions and named parts. The package `kit` gives every
model the same commands. One of them builds the parts, checks them and writes the files for a slicer.

## Start

Copy the starter, a box with a lid, and give it a name of your own. Use one lowercase word, such as `mybox`:

```sh
. scripts/env.sh                                  # puts Blood on the PATH
cp -r models/starter models/mybox
sed -i 's/starter/mybox/g' models/mybox/*.blood
mkdir -p build
blood build mybox.main --dev -o build/mybox
build/mybox export --out out/mybox
```

```
mybox
  part base: 60 x 40 x 25 mm, 13632.0 mm3, plate 1
  part lid: 60 x 40 x 6 mm, 12717.4 mm3, plate 1
  ok   clearance base, lid: 0.2 mm (must be 0.18 to 0.22)
  17 of 17 checks passed
wrote out/mybox/mybox.3mf
...
```

Open `out/mybox/mybox.3mf` in OrcaSlicer. [printing.md](printing.md) describes every file.

The first build takes about ten seconds, and later ones a few. To change a size, no rebuild is needed:

```sh
build/mybox export width=80 --out out/mybox
```

File names and the order of parts stay the same, so "Reload from disk" in OrcaSlicer puts each new shape in
the place of the old one.

## Commands

| Command | What it does |
| --- | --- |
| `mybox list` | Shows every dimension with its default, range and meaning |
| `mybox check [NAME=VALUE ...]` | Builds and checks. Writes nothing |
| `mybox export --out FOLDER [NAME=VALUE ...]` | The same, and writes the files if no check failed |

| Option | |
| --- | --- |
| `--file VALUES.json` | Takes values from a file. The command line wins over it |
| `--variant NAME` | Only this variant of the file |
| `--json` | Prints a report for programs in place of text |

The exit status is 0 when all is well, 1 when a check failed or a file could not be written, and 2 when a
value or the command line is wrong. Errors and the list of written files go to stderr, the rest to stdout.

## The program

This is all of `models/starter/main.blood`, without its test:

```blood
namespace starter

/// A box with a lid that drops in
@derive(Copy) struct Sizes { width: f64, depth: f64, height: f64, wall: f64, gap: f64 }

/// How deep the lid reaches into the box
const LIP: f64 = 4.0

impl kit.Model for Sizes {
    fn id() -> str { "starter" }
    fn about() -> str { "a box with a lid that drops in" }

    fn read(mut d: kit.Dimensions) -> Sizes {
        Sizes {
            width: d.length("width", .{ default: 60.0, min: 20.0, max: 250.0, about: "outside, from left to right" }),
            // two parts of 125 mm fit behind each other on one plate
            depth: d.length("depth", .{ default: 40.0, min: 20.0, max: 125.0, about: "outside, from front to back" }),
            height: d.length("height", .{ default: 25.0, min: 10.0, max: 200.0, about: "outside, without the lid" }),
            wall: d.length("wall", .{ default: 2.0, min: 0.8, max: 5.0, about: "thickness of the walls, the floor and the lid" }),
            gap: d.length("gap", .{ default: 0.2, min: 0.05, max: 1.0, about: "space between lid and box on every side" }),
        }
    }

    fn build(s: Sizes) -> kit.Design fails { kit.Error, cad.ShapeError } {
        let (w, d, h, t) = (s.width, s.depth, s.height, s.wall)
        let base = cad.cut(block(w, d, h, 0.0)?, block(w - 2.0 * t, d - 2.0 * t, h, t)?)?
        // the lip reaches a little into the plate, so that both become one body
        let lip = block(w - 2.0 * (t + s.gap), d - 2.0 * (t + s.gap), LIP + t / 2.0, h - LIP)?
        let lid = cad.union(block(w, d, t, h)?, lip)?

        let design = kit.Design.new()
        let base = design.part("base", base)?
        // modeled where it goes, and printed upside down
        let lid = design.part("lid", lid, .{ print: cad.Affine.turn_x(180.0) })?
        // the lid rests on the box, so the gap beside the lip shows after lifting it a little
        design.clearance(base, lid, s.gap, .{ pull: cad.v3(0.0, 0.0, LIP / 2.0) })?
        design
    }
}

/// A block around the z axis that starts at height `z`
fn block(width: f64, depth: f64, height: f64, z: f64) -> cad.Solid fails { cad.ShapeError } {
    cad.box(width, depth, height, .Center(cad.v3(0.0, 0.0, z + height / 2.0)))?
}

pub fn main() -> u8 needs { std.sys.Env, std.sys.Stdio, std.sys.Fs } fails { std.sys.IoError } {
    provide { std.tasks.PoolTasks } { kit.run<Sizes>(std.os.args())? }
}
```

Rename `Sizes` and `block` as you like. `read` and `build` keep their names and signatures, and `fails` must be
exactly as it is here.

Solids come from the package `cad`, in millimeters and degrees:

| Call | Gives |
| --- | --- |
| `cad.box(x, y, z)?` | A box with its lowest corner at the origin. `.Center(cad.v3(x, y, z))` or `.Corner(...)` as a fourth input puts it elsewhere |
| `cad.cylinder(radius, height)?` | Stands on the origin and rises along z |
| `cad.cone(bottom_radius, top_radius, height)?` | The same, for a cone or a countersink |
| `cad.sphere(radius)?`, `cad.torus(ring_radius, tube_radius)?` | Around the origin |
| `cad.extrude(profile, height)?` | Raises an outline. `examples/bracket/` draws one |
| `cad.union(a, b)?`, `cad.cut(a, b)?`, `cad.intersect(a, b)?` | Joins, takes `b` out of `a`, or keeps what both share |
| `cad.chamfer(solid, edges, .Even(size))`, `cad.fillet(solid, edges, radius)` | Breaks or rounds edges, where `solid.edges_at([at])` picks the edge that passes the point `at`. They fail with `cad.FeatureError`, like everything in [features.md](features.md) |
| `solid.moved(cad.Affine.shift(cad.v3(x, y, z)))?` | Moves, turns or mirrors |

A cylinder and a cone take a last input `.{ at: cad.v3(x, y, z), axis: cad.X_AXIS, centered: true }`, where you may leave
out any of the three. `at` is the middle of the lower face, or of the whole shape with `centered`. A sphere and a torus
take `.{ at: ... }` for their center.

| For moving and angles | Gives |
| --- | --- |
| `cad.Affine.shift(cad.v3(x, y, z))` | A move |
| `cad.Affine.turn_x(degrees)`, `turn_y`, `turn_z` | A turn around an axis through the origin, counterclockwise when you look from the tip of the axis. So `turn_x(20.0)` leans the top of an upright part toward -y |
| `first.then(next)` | Both, one after the other |
| `map.vector(v)`, `map.point(p)` | A direction, or a point, after the turn or move |
| `cad.sin_cos_degrees(degrees)` | The pair `(sine, cosine)` |

[mechanisms.md](mechanisms.md) describes gears, and mates that place one part against another, and
[features.md](features.md) describes shells, rounds, threads, sweeps and patterns. Everything else is in
this list. Make it before you write a model, since it needs a workspace without errors:

```sh
blood map --sig 'cad.*' > build/cad.txt
```

Blood is not Rust in all places. Every `let` may change, there is no `let mut` and no `as`, and a count becomes a
number with `to_f64()`. This drills as many holes as a dimension says:

```blood
let plate = block(s.width, 20.0, 4.0, 0.0)?
for i in 0..s.holes {
    let x = (i.to_f64() + 0.5) * s.width / s.holes.to_f64() - s.width / 2.0
    plate = cad.cut(plate, cad.cylinder(2.0, 6.0, .{ at: cad.v3(x, 0.0, -1.0) })?)?
}
```

Two rules for shapes:

- Let solids overlap a little before you join them, and let a tool stick out of the solid that it cuts. Faces that only
  meet leave separate bodies or thin skins.
- Curves are flat facets on the inside of the true curve, within 0.01 mm. Two round surfaces of the same size can
  leave tiny ledges between their facets, so start a countersink a little inside of its hole.

If you call a step that fails with another kind of error, such as `cad.SketchError` or `cad.FeatureError`, turn it
into one that `build` may give:

```blood
let solved = sketch.solve() catch { e => fail kit.no_shape("sketch", "$e") }
let edges = leg.edges_at([cad.v3(5.0, 0.0, 0.0)]) catch { e => fail kit.no_shape("leg", "$e") }
leg = cad.chamfer(leg, edges, .Even(1.0)) catch { e => fail kit.no_shape("leg", "$e") }
```

## Dimensions

| In `read` | Gives | A user may write |
| --- | --- | --- |
| `d.length(name, .{ default, min, max, about })` | `f64` in mm | `60`, `60.5mm` |
| `d.angle(name, .{ default, min, max, about })` | `f64` in degrees | `45`, `45deg` |
| `d.count(name, .{ default, min, max, about })` | `u64` | `4` |
| `d.switch(name, .{ default, about })` | `bool` | `on`, `off`, `true`, `false` |

`build` only sees values inside their ranges. An unknown name, a wrong unit or a value outside the range is
refused, and one run lists all of them:

```
error: width: "45deg" is an angle, but this is a length, from 20 to 250 mm
error: wall: "9" is outside its range, from 0.8 to 5 mm
```

`read` runs twice, first to learn the ranges and then to hand out the checked values. So it only reads, and a
range must not depend on another value. For such a limit, refuse in `build` and name the dimension to change:

```blood
let walls = s.wall * 2.0
if walls >= s.width {
    fail kit.bad_combination("wall", "both walls take ${std.text.fmt_f64_fixed(walls, 1)} mm, and the box is only ${s.width} mm wide")
}
```

When a step of `cad` fails, `kit` puts each changed dimension back to its default to find the one that breaks
the shape, and says so.

## Parts

Model each part where it goes in the finished object. `design.part(id, solid, options)` adds it and returns a name
for `clearance`. An id has lowercase letters, digits and single dashes, such as `stop-left`. For a part that is there
twice, call `part` twice with the same solid, two ids, and a `place` for each. The options and their defaults are:

| Option | Default | Meaning |
| --- | --- | --- |
| `plate` | `1` | The number of the plate. Do not leave out a number |
| `print` | no turn | Turns the part the way it prints. It then drops onto the bed by itself |
| `place` | no move | Moves the part to its place in the finished object, for a part that is modeled somewhere else, or used twice |
| `spot` | in rows | `.Some(cad.v2(x, y))` puts the origin of the part there, from the middle of the bed |
| `bodies` | `1` | How many separate bodies the part has |
| `least_contact` | `10.0` | The least area on the bed in mm² |
| `most_overhang` | none | The largest overhang in mm². With this, more of it fails. Without, more than 1 mm² warns |

`print` and `place` take a `cad.Affine` that turns and moves. Both start from the part as you modeled it, and neither
changes the other. A mirrored part is a new solid: `solid.moved(cad.Affine.mirror(plane))`.

`kit.Design.new()` takes a bed of 256 x 256 mm and 256 mm high. For another printer, use
`kit.Design.new(kit.Bed.new(220.0, 220.0, 250.0)?)`.

`design.clearance(first, second, gap, options)` asks for a gap, measured as the shortest distance between the two
parts in the finished object. Parts that rest on each other have a gap of zero there. Then give `pull`, a move
that takes the second part off its seat but leaves it in the gap, such as 2 mm up for a lip that is 4 mm deep. In a
slot that leans, pull along the slot: `cad.Affine.turn_x(20.0).vector(cad.v3(0.0, 0.0, 2.0))`.
`within` is how far the gap may be off, 0.02 mm by default. Facets of curves need that much.

## Checks

All checks run before the first file is written, also for all variants. If one fails, nothing is written. They look
at the parts as the files hold them, where every point is rounded by about 0.00001 mm.

| Check | Measures | Limit | Otherwise |
| --- | --- | --- | --- |
| `closed` | Open edges and flat triangles, as in the file | 0 | fails |
| `crossing` | Triangles that pass through each other or lie folded together | 0 | fails |
| `bodies` | Separate bodies in a part | `bodies` | fails |
| `bed` | How far the part sticks out of the printer's space, in mm | 0 | fails |
| `contact` | Area on the bed in mm² | at least `least_contact` | fails |
| `overlap` | Material that two parts share in the finished object, in mm³ | 0 | fails |
| `clearance` | A gap that you asked for, in mm | `gap` ± `within` | fails |
| `plate-gap` | Gap between the closest parts on a plate, in mm | at least 1 | **only warns**, but fails if they touch |
| `hollows` | Sealed hollows in a part | 0 | **only warns** |
| `overhang` | Area above the bed that faces down within 40 degrees of level, in mm² | 1 | **only warns**, but fails above `most_overhang` |

`overlap` looks at every pair of parts, without being asked. Contact is fine, and so is an overlap less than 0.001 mm
deep. Parts that touch on several sides, such as a peg that fills its hole, fail without a number, since contact
cannot be told from a thin overlap there. Leave a gap.

A failed check names the parts, the measured value and the limit, and says where on the part it is. Places on a single part
count from the origin of the part as it lies on the bed, before it moves to its spot:

```
  FAIL overlap base, lid: 19.2 mm3 (must be at most 0) of shared material in the finished object, inside 60 x 40 x 0.05 mm around (0, 0, 24.975)
```

The text shows only clearances and checks that did not pass. `--json` shows all.

## Variants

One file can hold several sets of values. `dimensions` count for all variants, and each variant adds its own. Both
are optional. Values are numbers, `true`, `false`, or text with a unit:

```json
{
  "dimensions": { "gap": 0.25 },
  "variants": {
    "small": { "width": 40, "depth": 30 },
    "large": { "width": 120, "depth": 80, "wall": "2.5 mm" }
  }
}
```

```sh
build/mybox export --file models/mybox/variants.json --out out/mybox-sizes
```

Each variant gets a folder with its name, here `out/mybox-sizes/small/` and `out/mybox-sizes/large/`, with the same
file names in each.

## The report

`export` writes `report.json` beside the files, and `--json` prints the same form to stdout:

```json
{
  "format": "kit-report",
  "version": 1,
  "model": "mybox",
  "result": "passed",
  "variants": [
    {
      "name": null,
      "result": "passed",
      "dimensions": [{ "name": "width", "value": 60.0, "unit": "mm", "is_default": true }],
      "parts": [{ "id": "base", "plate": 1, "size_mm": [60.0, 40.0, 25.0], "volume_mm3": 13632.0, "triangles": 28 }],
      "checks": [
        {
          "check": "clearance", "outcome": "passed", "parts": ["base", "lid"],
          "measured": 0.2, "at_least": 0.18, "at_most": 0.22, "unit": "mm", "text": "wanted 0.2 mm, ..."
        }
      ]
    }
  ]
}
```

- `result` is `passed`, `failed` when a check failed, or `refused`. A refused run has no `variants`, but `problems` with
  a `kind`, a `subject` such as the dimension, and a `reason`.
- `outcome` is `passed`, `warning` or `failed`. `measured` is null when there is no number.
- `name` is null when the values come from no variant.

## Revisions

- Keep part ids, plates and the order of the calls to `part` when you change a model. OrcaSlicer finds a part by the
  name of its file and its place in the list, so another order would give a part the settings of another one. `export`
  refuses it for a folder with an earlier version. `part-order.json` remembers every part that the folder ever had,
  since a project that you saved long ago still has the settings of a part that is gone.
- Add new parts last, on the last plate. The same goes for a part that a switch turns on.
- Rows are laid out again when a plate gets another part or a part gets another size. Give every part on the plate a
  `spot` if they must stay where they are, for example beside a part that a switch turns on.
- `export` deletes nothing. The file of a part that is gone stays in `parts/`, and `export` lists it as left over from
  an earlier run. Do not print it. The projects and `parts.json` no longer have the part.
- Keep the origin of a part in the same place on it, since that is where a reload puts it.
- `export` never replaces a file that something else changed, such as a project saved by OrcaSlicer. Save yours under
  another name.

## Test

`kit.make` builds and checks a model in a test. The starter ends with one:

```blood
test "the box and its lid have exact volumes and fit" {
    provide { std.tasks.PoolTasks } {
        let made = kit.make<Sizes>(["width=80"])?
        assert made.passed()
        let parts = made.parts()
        assert (parts[0].volume - (80.0 * 40.0 * 25.0 - 76.0 * 36.0 * 23.0)).abs() < 1e-6
    }
}
```

`blood test mybox` runs it. Each of `made.parts()` has `id`, `plate`, `size` (with `.x`, `.y` and `.z`, the way it prints),
`volume` and `triangles`. `made.checks()` has every check. Facets make round parts a little smaller than the exact
formula, so compare those within a tolerance such as 0.5 percent.

## In a workspace of your own

Put this repository into a folder of your workspace, name the packages in `workspace.blood`, and copy the starter next
to it:

```blood
Workspace { members: ["mybox", "bloodcad/cad", "bloodcad/check", "bloodcad/print", "bloodcad/kit"] }
```

In `mybox/package.blood`, the paths become `../bloodcad/cad` and `../bloodcad/kit`. Run `blood pkg lock` once, since
`print` uses Blood's `zip` package.

## Limits

- The checks look at shapes. They know nothing about strength, wall thickness, or whether a gap fits after printing.
- Dimensions are numbers and switches. There are none for text or for a choice from a list.
- A press fit that overlaps on purpose is refused.
- Rows of parts are simple. Use `spot` to nest parts closer.
- There are no pictures of the parts yet.
