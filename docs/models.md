# Models

A model is a small Blood program with named dimensions and named parts. The `kit` package gives every
model the same commands, including one that builds the parts, checks them, and writes files for a slicer.

## Start

`./bloodcad.sh new mybox` starts one in a folder of your own, from a box with a lid, and `./bloodcad.sh ready mybox` runs
everything before a print. [start.md](start.md#start) has both from the first command. Say what you are making in `id` and
`about` of `mybox/main.blood`.

In a clone of this repository, or in any other Blood workspace, you can do the same by hand:

```sh
. scripts/env.sh                                  # puts Blood on the PATH, in this shell only
cp -r models/starter models/mybox
sed -i 's/starter/mybox/g' models/mybox/*.blood
mkdir -p build
blood build mybox.main --release -o build/mybox
build/mybox export --out out/mybox
```

```
printer: no profile, so its bed, fits and allowances are defaults. Nobody has measured them on your printer
mybox
  part base: 60 x 40 x 25 mm, 13632.0 mm3, plate 1, thinnest wall 2 mm at (27, -18, 1)
  part lid: 60 x 40 x 6 mm, 12717.4 mm3, plate 1, thinnest wall 2 mm at (-30, -20, 1)
  ok   clearance base, lid: 0.2 mm (must be 0.18 to 0.22), sliding
  23 checks passed
wrote out/mybox/mybox.3mf
...
```

Open `out/mybox/mybox.3mf` in OrcaSlicer. [printing.md](printing.md) describes every file.

Look at `pictures/overview.png` first. It has the finished object and every part, each from above, from below and cut open. The same
things have larger pictures of their own, with more sides: `pictures/assembled.png` shows the finished object, `pictures/plate-1.png`
a plate on its bed, and `pictures/parts/base.png` one part oriented for printing. Of more than 12 parts, the overview has the first 12, and `export` says so. Overhangs counted by the check are
orange. When a picture shows a problem, `export` prints a line starting with `look at`. That is not a failed check: a
press-fit pair, for instance, shows as a collision. [pictures.md](pictures.md) explains how to read the pictures.

The first build takes about a minute of CPU time, and later ones about 5 seconds. On a busy
machine you may wait longer. Changing a size needs no rebuild:

```sh
build/mybox export width=80 --out out/mybox
```

File names and part order stay the same, so "Reload from disk" in OrcaSlicer puts each new shape in
the place of the old one.

## Commands

Every model is a program with these commands. `./bloodcad.sh check mybox width=80` builds it and calls the second one, and
`ready` calls the third. Both pass on all values and options.

| Command | What it does |
| --- | --- |
| `mybox list` | Shows every dimension with its default, range and meaning |
| `mybox check [NAME=VALUE ...]` | Builds and checks. Writes nothing |
| `mybox check --ends [NAME=VALUE ...]` | Checks each dimension at the [ends of its range](#the-ends-of-the-ranges) |
| `mybox export --out FOLDER [NAME=VALUE ...]` | The same, and writes the files if no check failed |

| Option | |
| --- | --- |
| `--file VALUES.json` | Reads values from a file. Command-line arguments override it |
| `--variant NAME` | Uses only this variant from the file |
| `--printer PROFILE.json` | Uses fits, allowances, and bed size from your printer profile, as [printers.md](printers.md) describes |
| `--step` | With `export`, also writes `mybox.step` for a CAD program: the finished object, with a named and colored body for each part. Its curves are [flat facets](step.md) |
| `--json` | Prints a JSON report for programs instead of text |
| `--fresh` | Only for `export`: replaces all files of an earlier version, even when parts were renamed or removed. See [Revisions](#revisions) |

### Dev or release

Build with `--release`, unless you need `dbg`, which prints nothing there. `./bloodcad.sh` does so by itself, and when a test
fails it runs the test once more with `--dev`, so that `dbg` shows its values. Both builds write the same files, but a release
build runs three to twelve times faster:

| Processor time | Dev | Release |
| --- | --- | --- |
| First build | 18 s | 60 s |
| Build after a change | 3 s | 5 s |
| `check` of a lattice of 64 bars | 34 s | 9 s |
| `check` of a gearbox of five gears | 19 s | 4 s |
| `check` of a grille with 1,129 holes | 14 s | 4 s |
| `check` of a crank with its movement | 18 s | 2 s |
| `check` of a cap with a thread in 240,000 triangles | 24 s | 7 s |

In one real project, the tests of a part took 108 s in dev and 9 s in release. So the 40 seconds that the first release
build takes longer come back after a few runs, or at once with a slow test. Dev is the better choice for a small program
that you run only once. Passing a dimension on the command line, such as `check width=80`, needs no rebuild at all. `export` prints nothing until it finishes.

The exit status is 0 when all checks pass, 1 when a check fails or a file cannot be written, and 2 when a
value or the command line is wrong. Errors and the list of written files go to stderr, and everything else goes to stdout.

## The program

This is all of `models/starter/main.blood`, without its tests:

```blood
namespace starter

/// A box with a lid that drops in
@derive(Copy) struct Sizes { width: f64, depth: f64, height: f64, wall: f64, fit: kit.Fit }

/// How deep the lid reaches into the box
const LIP: f64 = 4.0

impl kit.Model for Sizes {
    fn id() -> str { "starter" }
    fn about() -> str { "a box with a lid that drops in" }

    fn sizes(mut d: kit.Dimensions) -> Sizes {
        Sizes {
            width: d.length("width", .{ default: 60.0, min: 20.0, max: 250.0, about: "outside, from left to right" }),
            // two parts of 125 mm fit behind each other on one plate
            depth: d.length("depth", .{ default: 40.0, min: 20.0, max: 125.0, about: "outside, from front to back" }),
            height: d.length("height", .{ default: 25.0, min: 10.0, max: 200.0, about: "outside, without the lid" }),
            wall: d.length("wall", .{ default: 2.0, min: 0.8, max: 5.0, about: "thickness of the walls, the floor and the lid" }),
            fit: d.fit("fit", .{ default: .Sliding, about: "how tight the lid sits in the box" }),
        }
    }
}

layer Build: kit.Builder {
    fn build(chosen: kit.Chosen, printer: kit.Printer) -> kit.Design
    fails { kit.Error, cad.ShapeError, cad.DrawingError, cad.FeatureError } {
        let s = chosen.read<Sizes>()?
        let (w, d, h, t) = (s.width, s.depth, s.height, s.wall)
        // on every side, as the printer in use needs it
        let gap = printer.gap(s.fit)
        let base = cad.cut(block(w, d, h, 0.0)?, block(w - 2.0 * t, d - 2.0 * t, h, t)?)?
        // the lip reaches a little into the plate, so that both become one body
        let lip = block(w - 2.0 * (t + gap), d - 2.0 * (t + gap), LIP + t / 2.0, h - LIP)?
        let lid = cad.union(block(w, d, t, h)?, lip)?

        let design = kit.Design.new(printer)
        let base = design.part("base", base)?
        // modeled where it goes, and printed upside down
        let lid = design.part("lid", lid, .{ print: cad.Affine.turn_x(180.0) })?
        // the lid rests on the box, so the gap beside the lip shows after lifting it a little
        design.clearance(base, lid, s.fit, .{ pull: cad.v3(0.0, 0.0, LIP / 2.0) })?
        design
    }
}

/// A block around the z axis that starts at height `z`
fn block(width: f64, depth: f64, height: f64, z: f64) -> cad.Solid fails { cad.ShapeError } {
    cad.box(width, depth, height, .Center(cad.v3(0.0, 0.0, z + height / 2.0)))?
}

pub fn main() -> u8 needs { std.sys.Env, std.sys.Stdio, std.sys.Fs } fails { std.sys.IoError } {
    provide { std.tasks.PoolTasks, Build } { kit.run<Sizes>(std.os.args())? }
}
```

Rename `Sizes`, `Build`, and `block` as you like. `sizes` declares the dimensions. The layer holds `build`, which makes the
parts, and `main` and each test pass the layer alongside `std.tasks.PoolTasks`. Both functions must keep their names and signatures. Only the list after `fails` in `build` is yours, as [the next section](#steps-that-fail) explains.

### Shapes

Solids come from the `cad` package, in millimeters and degrees:

| Call | Gives | Fails with |
| --- | --- | --- |
| `cad.box(x, y, z)?` | A box with its lowest corner at the origin. `.Center(cad.v3(x, y, z))` or `.Corner(...)` as a fourth argument places it elsewhere | `cad.ShapeError` |
| `cad.cylinder(radius, height)?` | Stands on the origin and rises along z | `cad.ShapeError` |
| `cad.cone(bottom_radius, top_radius, height)?` | Same as above, for a cone | `cad.ShapeError` |
| `cad.drill(solid, .{ at: cad.v3(x, y, z), axis: cad.Z_AXIS.reversed(), radius, mouth: .Countersink { radius, degrees: 90.0 } })?` | A screw hole from the top, with a cone for the head. Omit `mouth` for a plain hole, and add `depth: .Some(d)` for a blind hole | `cad.FeatureError` |
| `cad.sphere(radius)?`, `cad.torus(ring_radius, tube_radius)?` | Centered on the origin | `cad.ShapeError` |
| `cad.Loop.circle(radius)?`, `cad.Loop.rounded_rectangle(x, y, radius)?` and others | An outline around the origin. [drawings.md](drawings.md) has more | `cad.ShapeError` |
| `cad.extrude(cad.Profile.new(loop)?, height)?` | Extrudes an outline | `cad.ShapeError` |
| `loop.drawing()?.extrude(height)?` | Same with a drawing, which can have holes: `drawing.cut(other)?`, `drawing.join(other)?` | `cad.ShapeError`, and `cad.DrawingError` for `cut` and `join` |
| `cad.union(a, b)?`, `cad.cut(a, b)?`, `cad.intersect(a, b)?` | Joins, subtracts `b` from `a`, or keeps what both share | `cad.ShapeError` |
| `cad.join_all(solids)?`, `cad.cut_all(solid, tools)?` | Same over a list of solids at once, which is much faster than applying them one by one | `cad.FeatureError` |
| `cad.chamfer(solid, edges, .Even(size))?`, `cad.fillet(solid, edges, radius)?` | Bevels or rounds edges, where `solid.edges_at([at])?` picks the edge passing through `at`. [features.md](features.md) has more | `cad.FeatureError` |
| `solid.moved(cad.Affine.shift(cad.v3(x, y, z)))?` | Moves, turns or mirrors | `cad.ShapeError` |
| `solid.bounds()` | The bounding box as a `cad.Bounds`, with corners `low` and `high`, and `size()` | |

A cylinder and a cone take an optional last argument `.{ at: cad.v3(x, y, z), axis: cad.X_AXIS, centered: true }`, where any
of the three fields may be omitted. `at` is the center of the lower face, or of the whole shape when `centered` is true. The type of these
options is `cad.RoundOptions`. A sphere and a torus take `.{ at: ... }` for their center.

| For moving and angles | Gives |
| --- | --- |
| `cad.Affine.shift(cad.v3(x, y, z))` | A translation |
| `cad.Affine.turn_x(degrees)`, `turn_y`, `turn_z` | A rotation around an axis through the origin, counterclockwise when looking from the tip of the axis. `turn_x(20.0)` leans the top of an upright part toward -y |
| `first.then(next)` | Both transforms, applied in order |
| `map.vector(v)`, `map.point(p)` | A direction or point after the transform |
| `cad.sin_cos_degrees(degrees)` | The pair `(sine, cosine)` |

Put many holes into one drawing and cut it once, which is faster still: [recipes.md](recipes.md#many-holes-at-once).

[mechanisms.md](mechanisms.md) describes gears and mates that place one part against another, and
[features.md](features.md) describes shells, rounds, threads, springs, pipes, sweeps, and patterns. For everything else, `scripts/guide.sh` finds the
calls for a word, and prints one with its options, as in `scripts/guide.sh cad.cylinder`.

### What differs from Rust

Blood differs from Rust in several places. Every `let` is mutable, there is no `let mut` and no `as`, and counts convert
with `to_f64()`. A growing list needs an explicit type, as below. `let tools = [first]` has a fixed length, and calling `push`
on it fails with `no method .push`. This drills as many holes as a dimension specifies:

```blood
let tools: Vec<cad.Solid> = []
for i in 0..s.holes {
    let x = (i.to_f64() + 0.5) * s.width / s.holes.to_f64() - s.width / 2.0
    tools.push(cad.cylinder(2.0, 6.0, .{ at: cad.v3(x, 0.0, -1.0) })?)
}
let plate = cad.cut_all(block(s.width, 20.0, 4.0, 0.0)?, tools)?
```

### Two rules for shapes

Two rules for shapes:

- Let solids overlap slightly before joining them, and let a cutting tool stick out past the solid it cuts. Faces that only
  touch leave separate bodies or thin skins.
- Curves are flat facets on the inside of the true curve, within 0.01 mm. Two round surfaces of the same size can
  leave tiny ledges between their facets. `cad.drill` makes a hole and its countersink as one tool.

## Steps that fail

A `?` propagates a step's error, and `kit` then refuses the run. List the error types `build` can return after
its `fails`. The starter lists the three common ones, and listing an unused one does no harm. Any `cad` error a
shape can produce may appear there, including `cad.SketchError`, `cad.GearError`, `cad.FontError`, `cad.DetailError`, or
`cad.ImportError`. If one is missing, the compiler names it.

The user sees the error name. `kit` also resets each changed dimension to its default to find which one
breaks the shape, and reports it:

```
error: mybox: a step gave no shape: cad.FeatureError.NoEdgeRoom { x: 10.0, y: 0.0, z: 6.0, why: a face beside the edge is only 6.0 mm wide there, largest: radius 6.0 }. It works with radius at its default, 3 mm. The cause may still be another number of that step, such as its tolerance. `kit.step("NAME", try CALL)?` names the step
```

Which dimension helps is only a hint. An error of `cad` does not know which call it came from, so name the steps that may fail. Write
`try` before the call, and `?` after `kit.step`:

```blood
/// A box whose upright edges are round
fn soft(width: f64, round: f64) -> cad.Solid fails { kit.Error, cad.ShapeError, cad.FeatureError } {
    let box = cad.box(width, 40.0, 25.0)?
    let upright = box.edges_at([cad.v3(0.0, 0.0, 12.5), cad.v3(width, 0.0, 12.5)])?
    kit.step("the round corners", try cad.fillet(box, upright, round))?
}
```

With a `round` of 80 mm the message is then `the round corners: it gave no shape: cad.FeatureError.NoEdgeRoom { x: 60.0, y: 0.0, z: 12.5, why: the rounds or chamfers of two edges meet there, largest: radius 30.0 }`.

`kit.step` takes a call with one type of error. With more, the compiler says that `try` wraps exactly one failure. For a function of
your own such as `soft`, name the calls inside of it. For a call of `cad`, such as `skin_at`, give the reason yourself:

```blood
/// The face at the front of a block, for a pattern
fn front(block: cad.Solid, at: cad.V3) -> cad.Skin fails { kit.Error } {
    block.skin_at(at, cad.Z_AXIS) catch { _ => fail kit.no_shape("the pattern", "the block has no face at that place") }
}
```

When words of your own help more, catch that error, name the step with `kit.no_shape`, and let all other errors
propagate with `_ => ?`. This layer from `models/nameplate/main.blood` does that:

```blood
layer Build: kit.Builder {
    fn build(chosen: kit.Chosen, printer: kit.Printer) -> kit.Design
    fails { kit.Error, cad.ShapeError, cad.DrawingError, cad.FontError, cad.TextError } {
        let p = chosen.read<Plate>()?
        // this message helps more than the bare error. The other errors go on as they are
        let words = letters(p.font, p.text, p.size) catch {
            cad.FontError.NotAFont => fail kit.no_shape("letters", "the file is not a TTF or OTF font")
            _ => ?
        }
        let (low, high) = (words.bounds().low, words.bounds().high)
        let outline = cad.Loop.rounded_rectangle(high.x - low.x + 2.0 * MARGIN, high.y - low.y + 2.0 * MARGIN, 3.0)?
        let plate = cad.extrude(cad.Profile.new(outline)?, THICK)?
        let design = kit.Design.new(printer)
        // the letters begin or end 1 mm away from the face of the plate, so that no skin stays between them
        match p.lettering {
            .Raised => { let _ = design.part("plate", cad.union(plate, standing(words, THICK - 1.0, THICK + p.relief)?)?)?; }
            .Engraved => { let _ = design.part("plate", engraved(plate, words, p.relief)?)?; }
            // flush with the face, in a filament of their own
            .Inlaid => {
                let base = kit.Body.new("base", engraved(plate, words, p.relief)?, .Some(kit.filament(1, "white", WHITE)?))
                let inlay = kit.Body.new("letters", standing(words, THICK - p.relief, THICK)?, .Some(kit.filament(2, "blue", BLUE)?))
                let _ = design.part_of_bodies("plate", [base, inlay])?
            }
        }
        design
    }
}
```

A step that fails in only one way needs no list: `catch { e => fail kit.no_shape("sketch", "$e") }`.

For lattices, infill, and other multi-threaded work, write `layer Build: kit.Builder needs { std.tasks.Tasks }`.

## Files that a model needs

A font, outline, or imported part comes from a file requested in `sizes`. Here is how the nameplate does it:

```blood
/// From the folder of this model
const FONT: str = "../../fonts/inter/Inter-Bold-subset.ttf"
```

| Where | What to write |
| --- | --- |
| In the struct | `font: kit.File` |
| In `impl kit.Model` | `fn folder() -> str { "models/nameplate" }`, the folder of the model, seen from where you run the program |
| In `sizes` | `font: d.file(FONT)`, always, whatever the dimensions are |
| In `build` | `p.font.bytes()`, for `cad.Font.parse`, `cad.read_dxf` or `files.read_svg` |

`kit` reads every file once, before building anything. A missing or unreadable file stops the run with
status 2. `list` shows where files must live, and the report includes the SHA-256 of each so it updates with the file even when the
shape does not. `build` itself has no access to files.

## Dimensions

| In `sizes` | Gives | A user may write |
| --- | --- | --- |
| `d.length(name, .{ default, min, max, about })` | `f64` in mm | `60`, `60.5mm` |
| `d.angle(name, .{ default, min, max, about })` | `f64` in degrees | `45`, `45deg` |
| `d.count(name, .{ default, min, max, about })` | `u64` | `4` |
| `d.number(name, .{ default, min, max, about, unit })` | `f64`, for anything other than a length or angle | `2.5`, `2.5turns` with `unit: "turns"` |
| `d.switch(name, .{ default, about })` | `bool` | `on`, `off`, `true`, `false` |
| `d.fit(name, .{ default, about })` | `kit.Fit` | `press`, `snug`, `sliding`, `loose` |
| `d.text(name, .{ default, max_len, about })` | `str`, one line | `Workshop`, `"two words"` |
| `d.choice(name, .{ default, among, about })` | a value of your enum | a name from the list |

Dimension names use lowercase letters, digits, and single dashes, and must start with a letter, such as `lip-height`.
Underscores are refused.

A number can have up to six decimal places. Its `unit` appears in `list`, the report, and every message. Omit it for a ratio.

A text value has no leading or trailing spaces and at least one character (unless `may_be_empty: true`). Invisible characters
are refused. If the model's font lacks a character, the refusal names it.

For a choice, define an enum without fields and list its values in `among`. Users write their names in lowercase
with dashes, so `TwoLines` becomes `two-lines`:

```blood
/// How the letters look
@derive(Copy, std.Show) enum Lettering { Raised, Engraved }
```

```blood
text: d.text("text", .{ default: "Workshop", max_len: 20, about: "on the plate" }),
lettering: d.choice("lettering", .{ default: .Raised, among: [.Raised, .Engraved], about: "whether the letters stand out or go in" }),
```

`build` only sees values inside their ranges. An unknown name, a wrong unit or a value outside the range is
refused, and one run lists all of them:

```
error: width: "45deg" is an angle, but this is a length, from 20 to 250 mm
error: wall: "9" is outside its range, from 0.8 to 5 mm
```

`sizes` runs twice: first to collect the ranges and then to hand out the checked values. It must therefore only read, and a
range cannot depend on another value. For cross-dimension limits, refuse in `build` and name the dimension to change:

```blood
let walls = s.wall * 2.0
if walls >= s.width {
    fail kit.bad_combination("wall", "both walls take ${std.text.fmt_f64_fixed(walls, 1)} mm, and the box is only ${s.width} mm wide")
}
```

## Parts

Model each part where it goes in the finished object. `design.part(id, solid, options)` adds it and returns a handle
for `clearance`. An id uses lowercase letters, digits, and single dashes, such as `stop-left`. To use the same solid
twice, call `part` twice with the same solid, two ids, and a `place` for each. The options and their defaults are:

| Option | Default | Meaning |
| --- | --- | --- |
| `plate` | where there is room | `.Some(2)` keeps the part on plate 2. Do not skip a number |
| `print` | no turn | Rotates the part for printing. It then drops onto the bed automatically |
| `place` | no move | Moves the part to its assembled position, for a part modeled elsewhere or used twice |
| `spot` | where there is room | `.Some(cad.v2(x, y))` places the part's origin there, relative to the center of the bed. Defaults to plate 1 without a `plate` |
| `bodies` | `1` | How many separate bodies the part has. A sign with letters on it has 1, even when they are `kit.Body` values |
| `body_gap` | `.Sliding` | The minimum gap between those bodies, as a fit or as `.Gap(0.3)`. See [below](#parts-that-print-linked-in-one-piece) |
| `least_contact` | `10.0` | The minimum contact area on the bed in mm² |
| `most_overhang` | none | The maximum overhang in mm². When set, anything larger fails, also what prints without supports. Without it, more than 1 mm² that may need supports warns |
| `most_reach` | none | How far an overhang may reach out from the walls that carry it, in mm. When set, anything farther fails, and the area has no limit unless `most_overhang` gives one. It [fits all sizes](recipes.md#is-this-overhang-fine) of a model |
| `bed` | none | The name of a flat face to place on the bed, such as `.Some(cad.feature("lid").end())`, instead of `print`. [inspect.md](inspect.md#names) explains how faces get names. Refused if part of the solid extends below it |
| `most_mid_air` | none | How many places may start in mid-air. When set, more than this fails. Without it, any one warns |
| `least_width` | none | The minimum width of walls, ribs and strokes in mm, seen from above. When set, anything narrower fails. Without it, anything under 0.5 mm warns, or 0.55 mm on the bed. For a wall of one line that you want, give its width, such as `.Some(0.4)`. `.Some(0.0)` allows everything |
| `supports` | the slicer decides | `.Some(.Everywhere)` turns supports on for this part, `.Some(.FromBed)` lets them stand only on the bed, and `.Some(.Off)` turns them off. See [below](#supports-and-a-brim) |
| `brim` | the slicer decides | `.Some(.Auto)` lets the slicer choose a brim for this part, `.Some(.Width(5.0))` asks for one of that width, from 0.5 to 100 mm, and `.Some(.Off)` for none |
| `relief` | `.No` | `.ByPrinter` narrows the first layer by the printer's relief value. `.By(0.2)` sets a fixed amount |
| `filament` | slot 1 | Which filament slot it prints with; see [Several filaments](#several-filaments) |

`print` and `place` take a `cad.Affine` transform. Both start from the part as modeled, and neither
affects the other. A mirrored part is a new solid: `solid.moved(cad.Affine.mirror(plane))`.

Parts are distributed across as few plates as the layout finds, with 5 mm between them, and 10 mm between two that ask for supports. They keep the order of the model,
rotating by 90 degrees or trading places only when that saves a plate. The last part of a model therefore stays last in the files
too, unless an earlier plate takes it and saves a plate. The layout is good, not always optimal, and
treats every part as a bounding rectangle.
`kit.Design.new(printer)` takes the printer passed to `build`, with its bed size. A different bed size goes in the
[printer profile](printers.md).

### Supports and a brim

Most profiles of slicers print no supports. A part that needs them says so in the model, and the 3MF files tell OrcaSlicer, for this
part only:

```blood
// a top of 60 x 40 mm on a stem, as it stands
let table = cad.union(block(20.0, 20.0, 30.0, 0.0)?, block(60.0, 40.0, 4.0, 28.0)?)?
let _ = design.part("table", table, .{ supports: .Some(.Everywhere) })?
let _ = design.part("pole", block(8.0, 8.0, 80.0, 0.0)?, .{ brim: .Some(.Width(5.0)), place: cad.Affine.shift(cad.v3(60.0, 0.0, 0.0)) })?
```

- `supports` answers the `overhang` warning. With `.FromBed` the check still warns when more than 1 mm² hangs over the part itself and something may need supports,
  since no support can stand there. A `most_overhang` or `most_reach` keeps its limit either way.
- `mid-air` still warns, because a slicer may leave out an edge or a point. Look at those places in the preview.
- A `foot` warning means that the part may come loose or fall over while it prints. There is one at most, and it says which of the two reasons it has:
  - The part is tall for its foot. `brim` answers it, and so does `print` with the part lying down. Loose pins of a `split` part have
    an automatic brim already.
  - The weight is beside the foot, as on a hook or a bent pipe, so the part tips over by itself. `supports` that hold what reaches out answer
    it, and so does a brim of the width that the warning names. `.Auto` does not, since the slicer may then print none. The limits come from
    failed prints in [a study](https://doi.org/10.1007/s12008-021-00786-w). A part that sticks well to the bed may print with less.
- Say `.Off` only when the part must not have any, even if the person has supports or a brim on for everything else. An `overhang` or a `foot` still warns.
- Without these options, no file mentions supports or a brim, and the settings of the slicer decide.
- Where supports stand all around the foot, OrcaSlicer prints them in place of the brim.
- A brim ends where the next part or its brim begins. Parts that `kit` places have room for a `.Width`. With `spot`, that is up to you, and
  `plate-gap` warns when it is too little. It also ends at the edge of the bed, where a part that nearly fills the bed leaves less room.
- A person who chose the support type "manual" in OrcaSlicer gets none, whatever the file says.
  [orcaslicer.md](orcaslicer.md#supports-and-a-brim-from-the-file) says what was tested.

## Several filaments

A filament is a slot in OrcaSlicer, with a human-readable name and color. `cad.Color.hex` needs `cad.InspectError` in the `fails` of `build`:

```blood
let white = kit.filament(1, "PLA white", cad.Color.hex("#F0F0F0")?)?
let red = kit.filament(2, "PLA red", cad.Color.hex("#C01020")?)?
let _ = design.part("stand", stand, .{ filament: .Some(white.clone()) })?
```

For two filaments in one part, make each one a body. Bodies touch without sharing material, so cut the inlay out of the base:

```blood
let bodies = [kit.Body.new("plate", cad.cut(plate, letters)?, .Some(white.clone())), kit.Body.new("letters", letters, .Some(red.clone()))]
let _ = design.part_of_bodies("sign", bodies)?
```

To print specific faces in another color, paint them. The body needs a filament for each color it shows:

```blood
let top = tile.faces_at([cad.v3(0.0, 0.0, 3.0)])?
let painted = tile.painted().with_color(cad.Color.hex("#F0F0F0")?).with_face_color(top, cad.Color.hex("#C01020")?)?
let _ = design.part_of_bodies("tile", [kit.Body.painted("tile", painted, [white, red])])?
```

- The color of the whole solid needs a filament too, even when every face has another color. The inside prints with it
- The slicer decides how deep a painted color goes. Make letters a separate body when their depth matters
- OrcaSlicer shows painted faces only from the all-plates project file, `sign.3mf` here. `plate-1.3mf` and `assembly.3mf`
  lose them there. Bodies keep their filaments in all files
- A painted body refuses a filament that neither a face nor the whole solid shows
- A slot maps to one filament across the whole design. Giving it a different name or color elsewhere is refused, naming both parts
- A part or body without a filament prints with slot 1. `filament` in the options of `part_of_bodies` applies to
  bodies that have none, and is refused when all already have one
- The checks inspect the part as a whole. In addition, `closed` and `crossing` inspect each body, `overlap` finds
  material that two bodies share, and `body-width` looks at each body for strokes that are too narrow
- The pictures show the colors. A part or body without a filament uses slot 1's color if another one defines it. OrcaSlicer needs the filaments configured in the same slots, as
  [printing.md](printing.md#several-filaments) explains

## Fits

`design.clearance(first, second, fit, options)` checks for a gap, measured as the shortest distance between two parts
in the finished object. `fit` is `.Press`, `.Snug`, `.Sliding`, or `.Loose`, with sizes from the printer profile. Use `.Gap(0.5)` for a
fixed gap in millimeters that does not depend on the printer.

The check does not create the gap. Ask the printer for the same value when modeling the parts:

| Call | Gives |
| --- | --- |
| `printer.gap(.Sliding)` | The gap on one side, so a peg is twice this narrower than its hole |
| `printer.hole(8.0)` | The diameter to model for an 8 mm vertical round hole, since holes print slightly undersized |

```blood
// a pin of 8 mm that slides in an upright hole
let bore = printer.hole(8.0 + 2.0 * printer.gap(.Sliding))
let plate = cad.cut(block(20.0, 20.0, 10.0, 0.0)?, cad.cylinder(bore / 2.0, 12.0, .{ at: cad.v3(0.0, 0.0, -1.0) })?)?
let plate = design.part("plate", plate)?
let pin = design.part("pin", cad.cylinder(4.0, 10.0)?)?
design.clearance(plate, pin, .Sliding, .{ hole: true })?
```

| Option of `clearance` | Default | Meaning |
| --- | --- | --- |
| `pull` | no move | Moves the second part before measuring. See below |
| `within` | `0.02` | How far the gap may be off, in mm. Facets of curves need that much |
| `hole` | `false` | The gap is in a hole from `printer.hole`, so half of the hole allowance comes on top |
| `sides` | `.Closest` | Where to measure. `.Closest` is only the place where the two are closest. `.Around(cad.Z_AXIS)` also gives a `side-gap` for each of the four sides, and `.Along(cad.X_AXIS)` for two |

The smallest gap cannot tell whether a lid sits in the middle. With `sides`, the check moves the second part each way until it meets the first
one, and the gap on every side has to be right. Along a slanted wall that way is longer than the gap.

Parts that rest on each other have a gap of zero. Pass `pull` to lift the second part off its seat while
leaving it inside the gap, such as 2 mm up for a 4 mm deep lip. In a slanted slot, pull along the slot:
`cad.Affine.turn_x(20.0).vector(cad.v3(0.0, 0.0, 2.0))`.

`rests_on` checks that they do rest on each other:

```blood
// a shelf that lies on its bracket. A rib of the bracket keeps it in place
let bracket = cad.union(block(60.0, 40.0, 20.0, 0.0)?, block(40.0, 4.0, 30.0, 0.0)?)?
let shelf = cad.cut(block(60.0, 80.0, 6.0, 20.0)?, block(40.4, 4.4, 8.0, 19.0)?)?
let bracket = design.part("bracket", bracket)?
let shelf = design.part("shelf", shelf)?
design.rests_on(shelf, bracket)?
design.clearance(bracket, shelf, .Gap(0.2), .{ pull: cad.v3(0.0, 0.0, 2.0) })?
```

It slides the first part down until it meets the second one, and fails if that takes more than 0.05 mm. Another limit is
`within`, and `down` takes another direction, as for a hook on a wall. Only these two parts count, and whether
the upper one would tip over there does not. `.Gap(0.0)` is refused, because it would let the parts overlap slightly and
would not notice a gap.

**Press fits** may overlap. With `.Press`, or a negative gap such as `.Gap(-0.05)`, two parts may share material up to
the requested depth, plus `within`. Every other pair of parts still must not overlap. Depth is
measured straight across the shared material from twelve points on each of its triangles. That is exact where flat walls
face each other and close for round ones. In a corner where two pressed walls meet, parts overlap slightly deeper
than the number says. This says nothing about assembly force or whether the part will crack.

The bodies of a part that [prints in one piece](#parts-that-print-linked-in-one-piece) have their own check. A press fit is
always between separate parts.

`relief: .ByPrinter` in a part's options narrows its first layer, since it spreads on the bed. The offset runs
around the outer outline and every hole. Fits are measured afterward, and any region too narrow for it is
refused. Leave it out if your slicer does the same. The pictures omit it because it is too small to see.

## Parts that print linked in one piece

Hinges, chains, and gearboxes can come off the bed ready to move. Group their bodies into one part and specify how many there are:

```blood
/// A wheel of 32 mm that turns on a pin with a wide foot and a wide head, 10 mm high. Both print together
fn spinner() -> cad.Solid fails { cad.ShapeError } {
    // the wheel starts 0.6 mm further out than the pin, so the gap is 0.42 mm where both lean by 45 degrees
    let room = 0.6f64
    let pin = cad.Loop.polygon([cad.v2(0.0, 0.0), cad.v2(8.0, 0.0), cad.v2(5.0, 3.0), cad.v2(5.0, 7.0), cad.v2(8.0, 10.0), cad.v2(0.0, 10.0)])?
    let wheel = cad.Loop.polygon([
        cad.v2(8.0 + room, 0.0), cad.v2(16.0, 0.0), cad.v2(16.0, 10.0), cad.v2(8.0 + room, 10.0), cad.v2(5.0 + room, 7.0), cad.v2(5.0 + room, 3.0),
    ])?
    cad.Solid.group(cad.revolve(cad.Profile.new(pin)?)?, [cad.revolve(cad.Profile.new(wheel)?)?])?
}
```

```blood
let _ = design.part("spinner", spinner()?, .{ bodies: 2, body_gap: .Gap(0.3) })?
```

`check` then reports how close any two bodies come, and where. The text output shows the closest pair:

```
  ok   body-gap spinner body 1 around (0.005, 0, 5), spinner body 2 around (0.005, 0, 5): 0.4206 mm (must be at least 0.28) at (-5.392, 6.1097, 0.1487), where these bodies come closest
```

- `Solid.group` refuses bodies that touch or overlap
- `body-gap` fails below the part's `body_gap`, minus 0.02 mm for curve facets. Without one, it expects a
  `.Sliding` fit
- `first-layer` warns when first-layer spread leaves less than 0.03 mm between two bodies. It gives the location, and
  only warns because many slicers narrow the first layer themselves. `relief: .ByPrinter` or a bevel on the bed opens the gap
- For bodies that move against each other, a [movement](#parts-that-move) with `.{ gap: 0.3 }` checks the gap along the full travel
- Leave 0.3 to 0.5 mm. Horizontal faces need more than vertical ones, since the first line above a gap sags into it
- Every body must start on the bed, or on a support you can still reach
- For a file of each body, name the bodies: `design.part_of_bodies("spinner", [kit.Body.new("pin", pin), kit.Body.new("wheel", wheel)], .{ bodies: 2, body_gap: .Gap(0.3) })?`.
  `assembled/spinner.pin.stl` and `assembled/spinner.wheel.stl` then share the origin of the finished object, and the checks and the 3MF file stay the same
- With `design.part`, `export` writes them as one file, `parts/spinner.stl`, and they keep their relative positions in the slicer. `parts.json` lists
  `"pieces": 2` for it, so `check parts` refuses a file with [a different count](printing.md#check-a-folder)

To check an exact gap between two bodies, identify each with a point well inside it, in its assembled position:

```blood
let hinge = design.part("hinge", cad.union(left, right)?, .{ bodies: 2 })?
design.clearance(hinge.body_at(cad.v3(-20.0, 0.0, 2.0)), hinge.body_at(cad.v3(20.0, 0.0, 2.0)), .Gap(0.3))?
```

[joints.md](joints.md) has hinges, slides and ball joints that come like this.

## Parts that move

Parts can fit in the model and still jam in the hand because gravity closes the gaps left between them. Describe how
the parts move, and `check` and `export` test for that:

```blood
let turning = design.movement("turning", .Degrees(0.0, 360.0))?
// the base lies on a table. All others lie loose on it and on each other
turning.holds(base)?
turning.moves(disc, [.Turn { around: cad.Axis {}, ratio: 1.0 }])?
turning.follows(rod, { degrees => c.rod_at(degrees) })?
turning.follows(slider, { degrees => cad.Affine.shift(cad.v3(c.reach(degrees) - c.reach(0.0), 0.0, 0.0)) })?
design.moves(turning)?
```

Call `movement` after adding all parts. `.Degrees(from, to)` or `.Millimeters(from, to)` drives the movement,
with 0 at the modeled position. Each `check` then reports two things:

```
  ok   movement disc, rod: 0.1899 mm at 302.8 degrees, around (9.4592, -15.4, 16.8). No parts come closer to each other in `turning`
  FAIL rest rod, base: 0.4 mm (must be at most 0.05) to climb at 15.0 degrees of `turning`, as modeled, where base is in its way around (27.6777, 8.5864, 11.4). Gravity closes the gaps of the model: disc sinks 0.4 mm onto base, rod sinks 0.8 mm onto disc, slider sinks 0.4 mm onto base
```

- `movement` moves the parts as modeled. No two parts may meet at any position along the travel.
- `rest` first lets every loose part sink straight down until it rests on another one, including through a chain of parts. In
  the example, the disc and the rod each have 0.4 mm below them, so the rod ends 0.8 mm lower. From there, nothing may
  lift a part by more than `climb`, which defaults to 0.05 mm.

| Call | What it says |
| --- | --- |
| `moves(part, [...])` | The part turns or slides evenly, by `ratio` degrees or mm per unit of the drive. `cad.Axis {}` is the z axis. Any other line has a point and a direction: `cad.Axis { through: cad.v3(0.0, 0.0, 5.0), direction: cad.Y_AXIS }` |
| `follows(part, { value => ... })` | Any other path. The function returns the `cad.Affine` moving the part from its modeled position to its position at `value` |
| `holds(part)` | Keeps the part fixed in place, such as a table under a base or screws. At least one part needs it |
| `joins([a, b])` | Glue or screws rigidly join these parts, so they must move together. A `.Press` fit or negative `clearance` gap does this automatically. The list takes its parts, so pass `a.clone()` for one that you use again |
| `bends(part, shape)` | The part has this shape during the movement, such as a box while a finger holds its [latch](#a-latch-in-the-way-of-its-lid) open |
| `touches(a, b)` | These two are modeled without a gap between them, or slip in a press fit. They may overlap by up to 0.05 mm, or as far as a press fit allows. `check` looks at them after every 0.1 mm of relative motion where their faces may cross, or less often when that takes more than 2880 looks, and reports the step size. A catch that they pass in less than that can stay unseen |
| `stands("standing", cad.Y_AXIS)` | An orientation in which the object is used, given by its upward direction. Add one per orientation. Without any, it stands as modeled |
| `skips_rest("reason")` | Skips `rest` and warns with the reason. It cannot fail, so it takes no `?` |

Parts you do not name stay in place and sink like the others. `design.movement(id, drive, options)` accepts
`.{ gap: 0.2 }` for the minimum gap all moving parts must keep, and `.{ climb: 0.1 }`.

A print-in-place part with several bodies, such as a hinge, moves by its bodies. Identify each one with a point
inside it, in its assembled position:

```blood
folding.holds(hinge.body_at(cad.v3(-20.0, 0.0, 2.0)))?
folding.moves(hinge.body_at(cad.v3(20.0, 0.0, 2.0)), [.Turn { around: axis, ratio: 1.0 }])?
```

`export` also renders the object at the ends of each movement (or in the middle of a full turn), as
`pictures/moves/turning-end.png`. `models/crank` is a complete example: a crank that pushes a slider.

What `rest` does not know:

- Parts only settle straight down. They do not tilt, shift sideways, or roll into a gap. A planetary gearbox on its edge has
  such parts: each planet rests on the sun above the axis and on the ring below it, rolling from one to the other. `rest`
  then reports that the planets climb and fails, even though the gears turn. Use `skips_rest` there, and test the real part.
- A rod whose two pins sink by different amounts tilts in real life and may jam. Here it stays level on the higher one.
- It knows nothing about friction or weight. A drive may push a part up a smooth slope, and `rest` still fails if the part
  rises by more than `climb`. If that lift is intentional, pass a larger `climb`, up to 10 mm.
- Only gravity closes gaps, in the orientations you list. A clamp or spring pushes parts along its own direction. To test
  what that closes, add a `stands` pointing opposite the push.
- It samples a part's lowest resting position at 73 points of the drive. A dip passed between samples is not seen.
  A lift is detected anywhere, though between samples only above twice `climb`. Parts named with `touches`
  are checked every 0.2 mm of relative travel, so a lift shorter than that stays hidden.
- Round parts have facets, which can lift a part by about 0.01 mm, and more where it rests on a steep slope, such as a ball
  hanging in a narrow ring. A finer `Tolerance` helps.

### A latch in the way of its lid

A latch is in the way of its lid until a finger pulls it aside. `bends` gives a part another shape for one movement, here the box
with its arm pulled out, as `cad.Joint.pulled` returns it:

```blood
opening.holds(box.body_at(in_box))?
opening.bends(box.body_at(in_box), whole.pulled())?
opening.moves(box.body_at(in_lid), [.Turn { around: axis, ratio: 1.0 }])?
```

The shape has to share most of the part, and what bends has to keep its volume. The movement then does not see the part at rest, so call `check` of the joint in
your model as well: it proves that the latch keeps the lid shut. `models/cardbox` does both.

### How far a part can go

`design.play` slides or rotates a part until another one stops it. Use it to verify that a lid comes off, a slider stays in its
rail, or a knob hits a stop:

```blood
// the lid is held by its screw, and comes off upward without it. To the side it shifts by 0.5 mm at most
design.play(lid, .Along(cad.Z_AXIS), .AtMost(1.0))?
design.play(lid, .Along(cad.Z_AXIS), .Free, without: [screw.clone()])?
design.play(lid, .Along(cad.X_AXIS), .Locked(0.5), without: [screw.clone()])?
```

`check` tells how far it goes, and what stops it where:

```
  ok   play lid: 0.6 mm (must be at most 1) towards +z, until it meets screw at (3.1734, 2.435, 23.8)
  ok   play lid: 4 mm towards +z, and then it is free
  ok   play lid: 0.4 mm (must be at most 0.5) towards +x, until it meets box at (18, 12.6, 16)
  ok   play lid: 0.4 mm (must be at most 0.5) towards -x, until it meets box at (-18, 12.6, 20)
```

| Reach | The part |
| --- | --- |
| `.Free` | Is not stopped. A slide takes it out of the object, and a turn goes all around |
| `.AtMost(1.0)` | Is stopped before it has gone farther than this |
| `.AtLeast(90.0)` | Is not stopped before it has gone this far |
| `.Locked(0.5)` | Goes no farther than this, neither this way nor back. That makes two checks |

- `.Along(direction)` slides, with reach in mm. `.Around(axis)` rotates counterclockwise as seen from the tip of the
  axis, with reach in degrees. `cad.Z_AXIS.reversed()` goes the opposite way
- `with: [knob.clone()]` lists parts that move along with it, and `without` lists parts already removed. All other parts act as obstacles.
  A print-in-place part with multiple bodies moves by its bodies, using `hinge.body_at(...)` as in a movement
- Only the position that you model is tested. For a part that turns, a test can try [a whole turn](mechanisms.md#how-far-a-part-can-go)
- Other parts stay fixed, and nothing settles first. A part moves in a single straight line or circle: a part that
  must tilt or turn on its way out will not register as free
- A press fit from `clearance` holds: neither part moves unless the other is in `with`
- A part may touch and slide along other parts, including ones it reaches along the way. A part stops it when the two overlap by
  0.02 mm anywhere. After first contact, the two are sampled every 0.2 mm, so a bump
  thinner than that may be missed. Before first contact, nothing is missed
- Parts are rigid, so a snap fit stops where its hook meets the edge

## Parts larger than the bed

`design.split(id, solid, seams)` cuts a part along planes and adds the resulting pieces as parts, with alignment joints:

```blood
let whole = cad.box(600.0, 60.0, 40.0)?
let pieces = printer.pieces_for(600.0)
let seams = kit.even_seams(whole, cad.X_AXIS, pieces, .Pins(.{ diameter: 8.0, depth: 12.0 }))?
let beam = design.split("beam", whole, seams)?
```

This creates `beam-1`, `beam-2`, and `beam-3`, plus the pins `beam-pin-1` and so on. Each cut's pins appear right after its
second piece, so adding another cut at the end appends its parts at the end too. The pieces then change size, and if they no
longer fit on the same plate, `export` asks for a new folder. `beam.pieces` and `beam.pins` hold the handles for additional clearances. `models/channel` is a complete example: a 615 mm curved channel with screw holes near its cuts.

- `even_seams` splits into pieces of equal length. For another position or angle, create a seam directly:
  `kit.Seam { at: cad.Plane.facing(cad.v3(x, y, z), direction)?, joint: .Flat }`, where the direction is `cad.X_AXIS` or
  `cad.Direction.new(cad.v3(1.0, 0.5, 0.0))?`. Seams may cross.
- `printer.pieces_for(length)` returns how many pieces fit on the bed along its shorter side, with 5 mm to spare at both ends.
  Dovetails and `fixed` pins protrude from a piece, so pass the joint too: `printer.pieces_for(length, joint)`.
- Pieces are numbered along the normal of the first seam, then the second.
- Seams are flat and need a thick part. A thin bent wall, such as a fender, gets a tongue with
  [`cad.split_lap`](joints.md#a-tongue-along-a-bent-wall).
- Assemble the pieces from the last seam to the first.
- The fourth argument is `.{ part, prints }`. `part` sets shared options for every piece, and `prints` sets each piece's print orientation
  in piece order.

| Joint | What it does |
| --- | --- |
| `.Flat` | Flat faces only, for gluing |
| `.Pins(.{ diameter, depth, count, wall, fit, hole, fixed })` | Round pins across the cut, `count` at each interface where two pieces touch and `depth` into each piece. They are separate parts and print upright, with an automatic brim. With `fixed: true`, they are part of the piece behind the plane instead |
| `.Dovetails(.{ slide, width, depth, count, wall, fit })` | Tails that lock the pieces together. The piece in front of the plane slides in along `slide`. The slots are closed at that end, stopping the piece in place |

"In front of the plane" is the side its normal points toward. The program chooses joint locations automatically. Both joint types keep `wall`
material around them (defaulting to 1.5 mm for pins and 2 mm for dovetails). Where the part is too thin for that, the
cut is refused with the seam, location, and available room. Move the seam or use smaller joints. Beside a
dovetail, a hole narrower than half of `wall` can be missed.

A tail slides in from the nearest open space along `slide` (such as a frame window), so there must be an opening at least
as long as the tail. Dovetails need a gap and cannot use `.Press`.

The gap comes from `fit` (defaulting to `.Snug`), and every joint gets its `clearance` check. With `hole: true`,
pin holes also get the hole allowance, which is meant for vertical holes. A horizontal hole gets a small roof that the
`overhang` check counts. Up to 8 mm wide it prints without supports, and `check` does not warn. For a wider one, set `most_reach` in
`part` to half of its width. The end of a dovetail leans at 45 degrees, so it needs no supports when `slide` points straight
down or up.

## Checks

All checks run before the first file is written, including across all variants. If any check fails, nothing is written. Checks inspect
the parts as stored in the exported files, where every coordinate is rounded by about 0.00001 mm. Only `fill`, `slide`, and dovetail gaps
are checked before that rounding.

| Check | Measures | Limit | Otherwise |
| --- | --- | --- | --- |
| `closed` | Open edges and flat triangles, as in the file, and walls, gaps and edges too thin for it | 0 | fails |
| `crossing` | Triangles that pass through each other or lie folded together. The text gives a place | 0 | fails |
| `bodies` | Separate bodies in a part | `bodies` | fails |
| `body-gap` | The smallest gap between two bodies of one part, in mm. Each pair that is too close has its own line | `body_gap` of the part, `.Sliding` | fails |
| `first-layer` | What the spread of the first layer leaves of the gap between such bodies, in mm | at least 0.03 | **only warns** |
| `bed` | How far the part sticks out of the printer's space, in mm | 0 | fails |
| `contact` | Area on the bed in mm². A round part on its side has next to none, and `least_contact: 0.0` accepts that | at least `least_contact` | fails |
| `foot` | How firmly each separate body stands for its height: the width of the square foot that would hold as well against a push from the weakest side, in mm. A rule of thumb, and not a test in a print | 5 mm up to 25 mm high, 10 mm up to 50, 15 mm up to 132 and 20 mm up to 314. None with a `brim`. When the weight is beside the foot, the check instead gives how far the part can lean until it falls over, in degrees, and wants 5, or 10 for a body more than 30 mm wide | **only warns** |
| `body-width` | The narrowest wall, rib or stroke of each body, in mm, seen from above in cuts between its flat faces, and near both ends where walls lean. Pointed ends, wedges such as those between the strokes of a letter in a wall, and thin floors do not count. The text says when the place belongs to something wider, and by how much it sticks out. OrcaSlicer may leave out thinner ones without a message, see [orcaslicer.md](orcaslicer.md#several-filaments) | 0.5, and 0.55 for one that starts on the bed, or `least_width` | **only warns**, but fails below `least_width` |
| `overlap` | Material that two parts share in the finished object, in mm³. Also that of two bodies of one part. For pressed parts, how deep they overlap, in mm | 0, or what the model says | fails |
| `clearance` | A gap that you asked for, in mm. An overlap counts below zero | the gap ± `within` | fails |
| `side-gap` | The same gap on one side, for a clearance with `sides` | the gap ± `within` | fails |
| `rests-on` | How far a part may still go down until it meets the one that it [rests on](#fits), in mm. Less than 0.02 mm of the other one does not hold it | `within`, 0.05 | fails |
| `fill` | Material of a split part that none of its pieces and pins has, in mm³ | the gaps of its joints | fails |
| `slide` | Material in the way of a dovetail while it slides in, in mm³ | 0 | fails |
| `movement` | The smallest gap between parts of a [movement](#parts-that-move), in mm, to within 0.05. For parts that meet, how deep they go into each other | `gap`, or no contact | fails |
| `rest` | How far a part has to climb in a movement after all have sunk onto each other, in mm | `climb`, 0.05 | fails |
| `play` | How far a part [can go](#how-far-a-part-can-go) one way before another one stops it, in mm or degrees | the reach that you ask for | fails |
| `latch` | What a finger needs to open a [latch](joints.md#snap_latch) that `design.latch(part, latch)?` names, in N at the end of its tab. The text gives the force at the nose, and how hard the lid may push up | `least_force` to `most_force` of the latch | cannot fail, as `snap_latch` refuses others |
| `plate-gap` | Gap between the closest parts on a plate, in mm | at least 1, 6 between two parts that ask for supports, or the width of the brims that the two ask for | **only warns**, but fails if they touch |
| `hollows` | Sealed hollows in a part. The text gives the volume, size and place of the largest ones | 0 | **only warns** |
| `overhang` | Area above the bed that faces down within 40 degrees of level, in mm². The text says how much of it may need supports, counts those places and describes the largest. [What prints without](recipes.md#is-this-overhang-fine) passes | 1. None with `supports`, or when all of it prints without | **only warns**, but fails above `most_overhang`. Without a limit with `most_reach` |
| `overhang-reach` | How far an overhang reaches out from the walls that carry it, in mm, seen from above. A bridge counts half its length. What is within the first layer lies on the bed, as for `mid-air`, and reaches nowhere. Left out without `most_reach` | `most_reach` | fails, and also for an overhang that starts in the air, as a roof that sags between its walls |
| `mid-air` | Points and edges that start in the air between steep sides, also with a flat of up to 1 mm². They are no overhang, and a slicer may not mark them or may leave them without a support. The text gives the length, place and air below of the longest ones. Room below 0.2 mm is no air, or below the first layer of the printer when that is thinner | 0 | **only warns**, but fails above `most_mid_air` |

`overlap` checks every pair of parts automatically. Contact is fine, and so is an overlap less than 0.001 mm
deep. Parts that touch on several sides, such as a peg filling its hole, fail without a number because contact
cannot be distinguished from a thin overlap there. Leave a gap, or specify a press fit.

### A check that failed

A failed check names the parts, the measured value, and the limit, and reports where on the part it occurs. Coordinates on a single part
are relative to the part's origin as it lies on the bed, before it moves to its spot:

```
  FAIL overlap base, lid: 19.2 mm3 (must be at most 0) of shared material in the finished object, inside 60 x 40 x 0.05 mm around (0, 0, 24.975)
```

Text output shows only clearances, parts that rest on each other, body gaps, movements, plays, latches, and checks that did not pass. `--json` shows all checks.

### A better way to print

When `overhang`, `mid-air`, `contact`, or `bed` does not pass for a part, `check` also searches for a better print orientation and suggests what to
pass in `design.part` options:

```
  tip  table: with `print: cad.Affine.turn_x(180.0)` it needs no support, instead of support for 67680 mm3
```

A tip is advice only; it does not change any outcome or count. It appears when another orientation fits the bed, stands, and has enough
contact while the current one does not, or when it needs at most half the support and saves at least 10% of the
part's volume, or when nothing starts in mid-air anymore. For a part with `relief`, it counts the remaining contact area afterward. It inspects geometry only, so keep the current orientation when layer direction matters for strength.
[inspect.md](inspect.md#which-way-up-to-print) explains how orientations are compared.

## Variants

One file can hold multiple sets of values. `dimensions` apply to all variants, and each variant adds its own. Both
are optional. Values are numbers, `true`, `false`, or strings with a unit:

```json
{
  "dimensions": { "fit": "loose" },
  "variants": {
    "small": { "width": 40, "depth": 30 },
    "large": { "width": 120, "depth": 80, "wall": "2.5 mm" }
  }
}
```

```sh
build/mybox export --file models/mybox/variants.json --out out/mybox-sizes
```

In a folder of your own: `./bloodcad.sh ready mybox --file mybox/variants.json`, which writes to `mybox/print/`.

Each variant gets a folder with its name, here `out/mybox-sizes/small/` and `out/mybox-sizes/large/`, with the same
file names in each.

## The ends of the ranges

A model that works with its defaults may break at the sizes that somebody else needs. One command tries them:

```sh
build/mybox check --ends
```

In a folder of your own, that is `./bloodcad.sh check mybox --ends`.

```
mybox, each dimension at the ends of its range
  ok   as given: 23 checks passed
  ok   width=20: 23 checks passed
  ok   width=250: 23 checks passed
...
  12 builds: 12 passed
  ok   width=20 depth=20 height=10 wall=0.8: 23 checks passed
  ok   width=250 depth=125 height=200 wall=5: 23 checks passed
  together: all 48 pairs of ends in 9 builds
  Values between the ends, and three or more ends together, can still go wrong
```

It first moves one dimension at a time. Numbers go to their smallest and largest value, and switches, fits and choices through
all of theirs. Texts and files stay as they are. The others keep their defaults, or what `NAME=VALUE`, `--file` and
`--variant` give them.

| Line | Meaning |
| --- | --- |
| `ok` | It was built, and no check complains |
| `WARN` | A check warns. For the sizes as given, its line follows |
| `FAIL` | A check fails, or a step gives no shape. Repair the model, or make the range smaller |
| `no` | The model refuses the size with `kit.bad_combination`. That is an answer, so it is no failure |

Then it moves them together: all numbers at their smallest, all at their largest, and after that every pair of ends of two
dimensions. Many pairs share one build, so the 48 above need only 9. Ends that fail alone are left out until you repair
them. One that the model refuses alone is tried too, as it may be fine beside another one. If a pair is refused with the words that
one of its ends got alone, there is no line for it. You see a line for all low and
all high, and for what goes wrong:

```
  FAIL wall=3 slot=3 rib=3: rib: nothing to stand on
  no   wall=3 slot=1: refused, slot: no room
```

As long as builds are left, such a line names only dimensions that it takes: leave any one out, and it is gone. You can give them to
`check` as they are. The last lines say how many of the pairs were tried. The limit is 40 builds. `--builds 80` raises it, and
`--builds 0` moves one dimension at a time only.

At the end, each warning has one line, with how many sizes have it. The words are those of the first one:

```
  WARN body-width box, at 3 of 21 sizes, first with wall=0.8: 0.42 mm (must be at least 0.5) wide at the narrowest place...
  WARN foot box, as above at 15 of 21 sizes, worst with height=200 (5.2 mm, must be at least 14.1)
```

`as above` stands for a warning that the sizes as given have too. `worst` names the size where it is farthest from its limit.
`ready` shows only the lines that tell something new: a warning that the given sizes do not have, or one that gets worse.

The exit status is 1 if there is a `FAIL`. With `--json`, the report has the format `kit-ends` and lists the `ends`, each with
its `dimension`, `value`, `result` (`passed`, `failed` or `refused`), the `problem` if there is no object, and the `checks` that did
not pass. The first one has no `dimension`: there, all of them have the values under `dimensions`. Under `together` are the
`builds`, the `pairs`, the `pairs_tried`, how many builds `warned_again` about the same, and as `sets` the lines from above, each with its `dimensions`.

Three sizes that only fail together can stay unseen, and so can a value between the ends. Put the ones that matter, such as
the widest box with the thinnest wall and the most holes, into a [file with variants](#variants).

## The report

`export` writes `report.json` beside the files, and `--json` prints the same form to stdout:

```json
{
  "format": "kit-report",
  "version": 1,
  "model": "mybox",
  "result": "passed",
  "printer": { "name": null, "values": [{ "name": "fits_mm.sliding", "value": 0.2, "from": "default" }] },
  "files": [],
  "variants": [
    {
      "name": null,
      "result": "passed",
      "dimensions": [{ "name": "width", "value": 60.0, "unit": "mm", "is_default": true }],
      "filaments": [],
      "parts": [{ "id": "base", "plate": 1, "slots": [1], "bodies": [{ "id": "base", "slots": [1], "volume_mm3": 13632.0 }], "size_mm": [60.0, 40.0, 25.0], "volume_mm3": 13632.0, "triangles": 28, "first_layer_relief_mm": null, "decides_supports": false, "thinnest_wall": { "size_mm": 2.0, "at": [27.0, -18.0, 1.0] }, "sharp_edge_at": null, "better_print": null }],
      "checks": [
        {
          "check": "clearance", "outcome": "passed", "parts": ["base", "lid"],
          "measured": 0.2, "at_least": 0.18, "at_most": 0.22, "unit": "mm",
          "fit": "sliding", "text": "wanted 0.2 mm for a sliding fit, ..."
        }
      ]
    }
  ]
}
```

- `result` is `passed`, `failed` (when a check failed), or `refused`. A refused run omits `variants` and includes `problems`, each with
  a `kind`, a `subject` such as the dimension, and a `reason`.
- `outcome` is `passed`, `warning`, or `failed`. `measured` is null when there is no numeric value.
- `thinnest_wall` gives its size and location, with the part oriented for printing around the origin. It is null for a part
  without two nearly parallel faces, such as a pyramid. For a part with `relief`, it excludes the first layer,
  which is thinner by twice `first_layer_relief_mm`.
- `sharp_edge_at` is a location where two faces meet, as on a wedge, or null. Such faces do not count as a wall against each other.
- `filaments` lists the `slot`, `name`, and `color` of each filament chosen by the model. `slots` lists which slots a part and
  each of its `bodies` print with, including `1` for those without an explicit filament.
- `decides_supports` is true when the model settles how the part prints: it asks for supports, or turns them off and limits what hangs out, with `most_reach` or `most_overhang`.
- `better_print` is the tip for a part, with `print` code to paste and a `text` summary, or null when there is none.
- A variant's `name` is null when values do not come from a named variant.
- `files` lists the `path`, `sha256`, and size in `bytes` of each file the model needs.
- `printer` lists every printer setting, `from` either a `profile` or an unmeasured `default`. `fit` is null
  for clearances specified in millimeters.

## Revisions

- Keep part ids, plates, and the order of `part` calls when changing a model. OrcaSlicer matches a part by its
  file name and position in the list, so changing the order would apply one part's settings to another. `export`
  refuses to overwrite a folder from an earlier version if the order changes or a part has another name. While no OrcaSlicer
  project uses the files, such as those of a starter that you turned into your own part, `--fresh` replaces them all, and
  the parts go where a new layout puts them. It removes only files that `export` wrote and nobody changed since. `part-order.json` remembers every part the folder ever had,
  since an older saved project still holds settings for removed parts.
- Add new parts last. They go on the last plate, or on a new plate after it. The same applies to a part toggled by a switch.
  Give it a `plate` after all others if the remaining files must stay in order without it, even when it could fit in a gap on
  an earlier plate.
- Exporting into the same folder keeps every part where it was as long as it still fits, even when a fresh layout would
  use fewer plates. A part that grows too large moves to another open spot on its plate; if none fits, the plates are
  re-laid out keeping the same parts on each. If a plate can no longer hold its parts, `export` refuses and you should
  write to a new folder.
- Give a part a `spot` if it must stay fixed regardless of changes to other parts.
- Without `--fresh`, `export` never deletes files. Files for removed parts remain in `parts/` and `assembled/`, and `export` lists them
  as left over from an earlier run. Do not print them. The project files and `parts.json` no longer reference them.
- Keep a part's origin in the same place on the part, since that is where a reload anchors it.
- `export` never overwrites a file modified by another program, such as a project saved by OrcaSlicer. Save yours under
  another name.
- Two exports into one folder at the same time do not mix: the second one says that another export is writing, and changes nothing.
  Some network drives know no locks and cannot tell, so run one at a time there.

## Test

The starter ends with two tests. The first one measures the parts, and the second one tries a size that must be refused:

```blood
test "the box and its lid have exact volumes and fit" {
    provide { std.tasks.PoolTasks, Build } {
        // prints what is wrong, which `make` alone does not
        assert dbg(kit.faults<Sizes>(["width=80"])) == []
        let made = kit.make<Sizes>(["width=80"])?
        let parts = made.parts()
        assert (parts[0].volume - (80.0 * 40.0 * 25.0 - 76.0 * 36.0 * 23.0)).abs() < 1e-6
        assert (parts[1].volume - (80.0 * 40.0 * 2.0 + 75.6 * 35.6 * 4.0)).abs() < 1e-6
    }
}

test "a wall that leaves no room is refused" {
    provide { std.tasks.PoolTasks, Build } {
        assert kit.faults<Sizes>(["wall=9"]) == ["wall: \"9\" is outside its range, from 0.8 to 5 mm"]
    }
}
```

```sh
blood test mybox --release --timeout 300
```

`./bloodcad.sh test mybox` runs the same.

| Call | Gives |
| --- | --- |
| `kit.faults<Sizes>(values)` | Everything that is wrong, as texts: refused values, a step that gave no shape, failed checks. Empty when nothing is. For a long message, `[0].contains("range")` tests a piece of it |
| `kit.make<Sizes>(values)?` | The model, to measure it |
| `made.parts()` | A list of the parts with `id`, `plate`, `size` (with `.x`, `.y` and `.z`, the way it prints), `volume`, `triangles` and the thinnest `wall` |
| `made.solid("lid")?` | A part where it goes in the finished object, to [measure](inspect.md#measuring) its walls, or its distance to another one |
| `made.checks()` | Every check. To refuse warnings too, add `assert !made.checks().to_vec().any({ c => c.outcome != .Passed })` |

Both take a second argument for a custom printer from `kit.Printer.parse(text)?`. A model with files takes them as a third argument, from
`kit.files_of<Sizes>()?` (with `std.sys.Host` in `provide`) or from `kit.File.new(path, bytes)`.

- **Time limit.** Each test times out after 30 seconds, which a large model or busy machine can exceed. `--timeout 300`
  raises the limit. A dev build runs the same tests up to twelve times slower, so go there only for `dbg`.
- **A name shared with `cad`**, such as `chain`, fails with `ambiguous`. Pass the path instead: `blood test models/chain`.
- **Values from a release build.** `dbg` prints nothing there, so build with `--dev` to see it, as `./bloodcad.sh test` does after a failure. A test cannot write with `std.sys.Stdio`. But an `assert` that
  fails prints both sides, so `assert part.volume() == -1.0` shows the volume. Take it out again afterward.
- **A helper calling `kit.make`** needs `kit.Error, kit.Problems` after `fails`.
- **`returned error unknown (tag 2)`** means a `?` in the test failed, and Blood does not report which error. For a model,
  `dbg(kit.faults<Sizes>(values))` prints it. For your own function, write
  `let part = strap(2.0) catch { e => fail dbg(e) }`, and the test prints the line and `ShapeError.Degenerate`.
- **`is public and tested, but no production code reaches it`** from `blood lint` means a helper is only used by tests.
  Mark it `priv fn`.
- **A number in a string**, as in `"$width mm"`, may format as `3` or `3.0`. Use
  `${std.text.fmt_f64_fixed(width, 1)}` when a test compares the text.
- **Round parts** are slightly smaller than the exact formula because their facets lie inside the curve. Compare them within
  0.5 percent: `(volume / (std.f64.PI * r * r * h) - 1.0).abs() < 0.005`. Twisted walls can come out slightly larger instead.

## In a workspace of your own

Models can live outside this repository, with this repository placed in a sibling folder.
[start.md](start.md#start) has the command that sets this up, and [what it writes](start.md#by-hand).

## Limits

- The checks only inspect geometry. They know nothing about mechanical strength or whether a gap fits after printing. For that, measure
  your printer with [the calibration plate](printers.md).
- `check` prints each part's thinnest wall without judging it, since a thin wall may be intentional.
  [recipes.md](recipes.md#measure-a-part) explains what counts as a wall. In a test, `made.parts()` exposes it as `wall`, and
  `Solid.thinnest_wall` measures any other solid.
- A user cannot pass a different file to a model, such as another font; the model specifies it.
- A split part is cut along planes only. Its alignment joints are not rated for load, so glue them if they carry one.
- The layout only rotates parts by 90 degrees. A piece that only fits diagonally across the bed does not count as fitting.
- The layout does not nest one part inside another's bounding box. Use `spot` to pack parts closer.
- A failed check writes no pictures, since nothing is exported on failure.
