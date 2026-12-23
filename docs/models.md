# Models

A model is a small Blood program with named dimensions and named parts. The package `kit` gives every
model the same commands. One of them builds the parts, checks them and writes the files for a slicer.

## Start

Copy the starter, a box with a lid, and give it a name of your own. Use one lowercase word, such as `mybox`, and say in
`id` and `about` what you make:

```sh
. scripts/env.sh                                  # puts Blood on the PATH, in this shell only
cp -r models/starter models/mybox
sed -i 's/starter/mybox/g' models/mybox/*.blood
mkdir -p build
blood build mybox.main --dev -o build/mybox
build/mybox export --out out/mybox
```

```
printer: no profile, so its bed, fits and allowances are defaults. Nobody has measured them on your printer
mybox
  part base: 60 x 40 x 25 mm, 13632.0 mm3, plate 1, thinnest wall 2 mm at (27, -18, 1)
  part lid: 60 x 40 x 6 mm, 12717.4 mm3, plate 1, thinnest wall 2 mm at (-30, -20, 1)
  ok   clearance base, lid: 0.2 mm (must be 0.18 to 0.22), sliding
  19 checks passed
wrote out/mybox/mybox.3mf
...
```

Open `out/mybox/mybox.3mf` in OrcaSlicer. [printing.md](printing.md) describes every file.

Look at the pictures first. `pictures/assembled.png` shows the finished object, `pictures/plate-1.png` a plate on its bed,
and `pictures/parts/base.png` one part the way it prints, with a cut through it. Overhangs that the check counts are
orange. When a picture shows a problem, `export` prints a line that starts with `look at`. That is no failed check: a
pressed pair, for one, shows as a collision. [pictures.md](pictures.md) says how to read the pictures.

The first build takes about 11 seconds of processor time, and later ones about 2. On a busy
machine you may wait a minute. To change a size, no rebuild is needed:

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
| `--printer PROFILE.json` | Takes fits, allowances and the bed of your printer, as [printers.md](printers.md) describes |
| `--json` | Prints a report for programs in place of text |

### Dev or release

Make the first build with `--dev`. When you go on to change the program and run `check` again and again, build with
`--release`. Both options write the same files, but a release build runs three to nine times faster:

| | Dev | Release |
| --- | --- | --- |
| First build, processor time | 20 s | 76 s |
| Build after a change, processor time | 1 to 2 s | 2 to 4 s |
| Build after a change, time you wait | 0.5 to 3 s | 1 to 4 s |
| `check` of a lattice of 64 bars, processor time | 34 s | 9 s |
| `check` of a gearbox of five gears | 19 s | 4 s |
| `check` of a grille with 1,129 holes | 14 s | 4 s |
| `check` of a crank with its movement | 18 s | 2 s |

So after a change to the lattice, the new verdict takes about 10 seconds in place of 37. These times are from a busy machine,
where the first build was that of a program with 31 models.

`--dev` stays the better choice for the first build, for a program that runs only once, and as long as `check` takes no
more than a second or two. It is also the one for `dbg`, which prints nothing in a release build. A dimension on the
command line, such as `check width=80`, needs no build at all. `export` prints nothing until it ends.

The exit status is 0 when all is well, 1 when a check failed or a file could not be written, and 2 when a
value or the command line is wrong. Errors and the list of written files go to stderr, the rest to stdout.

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

Rename `Sizes`, `Build` and `block` as you like. `sizes` declares the dimensions. The layer has `build`, which makes the
parts, and `main` and each test name the layer beside `std.tasks.PoolTasks`. Both functions keep their names and what they
take and give. Only the list after `fails` in `build` is yours, as [the next section](#steps-that-fail) says.

Solids come from the package `cad`, in millimeters and degrees:

| Call | Gives | Fails with |
| --- | --- | --- |
| `cad.box(x, y, z)?` | A box with its lowest corner at the origin. `.Center(cad.v3(x, y, z))` or `.Corner(...)` as a fourth input puts it elsewhere | `cad.ShapeError` |
| `cad.cylinder(radius, height)?` | Stands on the origin and rises along z | `cad.ShapeError` |
| `cad.cone(bottom_radius, top_radius, height)?` | The same, for a cone | `cad.ShapeError` |
| `cad.drill(solid, .{ at: cad.v3(x, y, z), axis: cad.Z_AXIS.reversed(), radius, mouth: .Countersink { radius, degrees: 90.0 } })?` | A screw hole from the top, with a cone for the head. Without `mouth` a plain hole, and with `depth: .Some(d)` one that ends | `cad.FeatureError` |
| `cad.sphere(radius)?`, `cad.torus(ring_radius, tube_radius)?` | Around the origin | `cad.ShapeError` |
| `cad.Loop.circle(radius)?`, `cad.Loop.rounded_rectangle(x, y, radius)?` and others | An outline around the origin. [drawings.md](drawings.md) has more | `cad.ShapeError` |
| `cad.extrude(cad.Profile.new(loop)?, height)?` | Raises an outline | `cad.ShapeError` |
| `loop.drawing()?.extrude(height)?` | The same with a drawing, which can have holes: `drawing.cut(other)?`, `drawing.join(other)?` | `cad.ShapeError`, and `cad.DrawingError` for `cut` and `join` |
| `cad.union(a, b)?`, `cad.cut(a, b)?`, `cad.intersect(a, b)?` | Joins, takes `b` out of `a`, or keeps what both share | `cad.ShapeError` |
| `cad.join_all(solids)?`, `cad.cut_all(solid, tools)?` | The same with a list of solids at once, which is much faster than one after the other | `cad.FeatureError` |
| `cad.chamfer(solid, edges, .Even(size))?`, `cad.fillet(solid, edges, radius)?` | Breaks or rounds edges, where `solid.edges_at([at])?` picks the edge that passes the point `at`. [features.md](features.md) has more of this kind | `cad.FeatureError` |
| `solid.moved(cad.Affine.shift(cad.v3(x, y, z)))?` | Moves, turns or mirrors | `cad.ShapeError` |
| `solid.bounds()` | The box around it, with the corners `low` and `high`, and `size()` | |

A cylinder and a cone take a last input `.{ at: cad.v3(x, y, z), axis: cad.X_AXIS, centered: true }`, where you may leave
out any of the three. `at` is the middle of the lower face, or of the whole shape with `centered`. The type of these
inputs is `cad.RoundOptions`. A sphere and a torus take `.{ at: ... }` for their center.

| For moving and angles | Gives |
| --- | --- |
| `cad.Affine.shift(cad.v3(x, y, z))` | A move |
| `cad.Affine.turn_x(degrees)`, `turn_y`, `turn_z` | A turn around an axis through the origin, counterclockwise when you look from the tip of the axis. So `turn_x(20.0)` leans the top of an upright part toward -y |
| `first.then(next)` | Both, one after the other |
| `map.vector(v)`, `map.point(p)` | A direction, or a point, after the turn or move |
| `cad.sin_cos_degrees(degrees)` | The pair `(sine, cosine)` |

Many holes go into one drawing that is cut once, which is faster still: [recipes.md](recipes.md#many-holes-at-once).

[mechanisms.md](mechanisms.md) describes gears, and mates that place one part against another, and
[features.md](features.md) describes shells, rounds, threads, springs, pipes, sweeps and patterns. Everything else is in
this list. Make it before you write a model, since it needs a workspace without errors:

```sh
blood map --docs 'cad.*' > build/cad.txt
```

`blood show cad.RoundOptions` shows the fields of a type and what they mean.

Blood is not Rust in all places. Every `let` may change, there is no `let mut` and no `as`, and a count becomes a
number with `to_f64()`. A list that grows needs its type, as here. `let tools = [first]` has a fixed length, and `push`
on it fails with `no method .push`. This drills as many holes as a dimension says:

```blood
let tools: Vec<cad.Solid> = []
for i in 0..s.holes {
    let x = (i.to_f64() + 0.5) * s.width / s.holes.to_f64() - s.width / 2.0
    tools.push(cad.cylinder(2.0, 6.0, .{ at: cad.v3(x, 0.0, -1.0) })?)
}
let plate = cad.cut_all(block(s.width, 20.0, 4.0, 0.0)?, tools)?
```

Two rules for shapes:

- Let solids overlap a little before you join them, and let a tool stick out of the solid that it cuts. Faces that only
  meet leave separate bodies or thin skins.
- Curves are flat facets on the inside of the true curve, within 0.01 mm. Two round surfaces of the same size can
  leave tiny ledges between their facets. `cad.drill` makes a hole and its countersink as one tool.

## Steps that fail

A `?` hands the error of a step on, and `kit` then refuses the run. List the kinds of errors that `build` meets after
its `fails`. The starter has the three usual ones, and one that no step needs does no harm. Every error of `cad` that a
shape can have may stand there, also `cad.SketchError`, `cad.GearError`, `cad.FontError`, `cad.DetailError` or
`cad.ImportError`. If one is missing, the compiler names it.

The user sees the name of the error. `kit` also puts each changed dimension back to its default to find the one that
breaks the shape, and says so:

```
error: mybox: a step gave no shape: cad.FeatureError.TooLarge. It works with radius at its default, 3 mm
```

When a message of your own would help more, catch that error, name the step with `kit.no_shape`, and let all others
go on with `_ => ?`. This layer of `models/nameplate/main.blood` does it:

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

For lattices, infill and other work on several threads, write `layer Build: kit.Builder needs { std.tasks.Tasks }`.

## Files that a model needs

A font, an outline or another part comes from a file that `sizes` asks for. This is how the nameplate does it:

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

`kit` reads every file once, before it builds anything. A file that is missing or cannot be read stops the run with
status 2. `list` shows where they have to be, and the report has the SHA-256 of each, so it changes with the file even when the
shape does not. `build` itself has no access to files.

## Dimensions

| In `sizes` | Gives | A user may write |
| --- | --- | --- |
| `d.length(name, .{ default, min, max, about })` | `f64` in mm | `60`, `60.5mm` |
| `d.angle(name, .{ default, min, max, about })` | `f64` in degrees | `45`, `45deg` |
| `d.count(name, .{ default, min, max, about })` | `u64` | `4` |
| `d.number(name, .{ default, min, max, about, unit })` | `f64`, for anything that is no length and no angle | `2.5`, `2.5turns` with `unit: "turns"` |
| `d.switch(name, .{ default, about })` | `bool` | `on`, `off`, `true`, `false` |
| `d.fit(name, .{ default, about })` | `kit.Fit` | `press`, `snug`, `sliding`, `loose` |
| `d.text(name, .{ default, max_len, about })` | `str`, one line | `Workshop`, `"two words"` |
| `d.choice(name, .{ default, among, about })` | a value of your own enum | a name from the list |

The name of a dimension has lowercase letters, digits and single dashes, and starts with a letter, such as `lip-height`.
Underscores are refused.

A number has up to six decimals. Its `unit` is a word that goes with it in the list, the report and every message. Leave it out for a ratio.

A text has no blanks around it and at least one character, or none with `may_be_empty: true`. Characters that nobody can
see are refused. When the font of the model lacks a character, the refusal names it.

For a choice, make an enum without fields and list its values in `among`. The user writes their names in small letters,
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

`sizes` runs twice, first to learn the ranges and then to hand out the checked values. So it only reads, and a
range must not depend on another value. For such a limit, refuse in `build` and name the dimension to change:

```blood
let walls = s.wall * 2.0
if walls >= s.width {
    fail kit.bad_combination("wall", "both walls take ${std.text.fmt_f64_fixed(walls, 1)} mm, and the box is only ${s.width} mm wide")
}
```

## Parts

Model each part where it goes in the finished object. `design.part(id, solid, options)` adds it and returns a name
for `clearance`. An id has lowercase letters, digits and single dashes, such as `stop-left`. For a part that is there
twice, call `part` twice with the same solid, two ids, and a `place` for each. The options and their defaults are:

| Option | Default | Meaning |
| --- | --- | --- |
| `plate` | where there is room | `.Some(2)` keeps the part on plate 2. Do not leave out a number |
| `print` | no turn | Turns the part the way it prints. It then drops onto the bed by itself |
| `place` | no move | Moves the part to its place in the finished object, for a part that is modeled somewhere else, or used twice |
| `spot` | where there is room | `.Some(cad.v2(x, y))` puts the origin of the part there, from the middle of the bed. It is on plate 1 without a `plate` |
| `bodies` | `1` | How many separate bodies the part has. A sign with letters on it has 1, also when they are `kit.Body` values |
| `body_gap` | `.Sliding` | The least gap between those bodies, as a fit or as `.Gap(0.3)`. See [below](#parts-that-print-linked-in-one-piece) |
| `least_contact` | `10.0` | The least area on the bed in mm² |
| `most_overhang` | none | The largest overhang in mm². With this, more of it fails. Without, more than 1 mm² warns |
| `bed` | none | The name of a flat face that lies on the bed, such as `.Some(cad.feature("lid").end())`, in place of `print`. [inspect.md](inspect.md#names) says how a face gets a name. Refused when a part of the solid reaches below it |
| `most_mid_air` | none | How many places may start in the air. With this, more of them fail. Without, any one warns |
| `relief` | `.No` | `.ByPrinter` makes the first layer narrower, by as much as the printer needs. `.By(0.2)` gives the number |
| `filament` | slot 1 | What it prints with, see [Several filaments](#several-filaments) |

`print` and `place` take a `cad.Affine` that turns and moves. Both start from the part as you modeled it, and neither
changes the other. A mirrored part is a new solid: `solid.moved(cad.Affine.mirror(plane))`.

Parts spread over as few plates as the program finds, with 5 mm between them. They keep the order of the model, and
turn by 90 degrees or trade places only when that saves a plate. So the last part of a model is the last one in the files
too, unless an earlier plate takes it and that saves one. It is a good layout, not always the best one, and it
sees every part as a rectangle.
`kit.Design.new(printer)` takes the printer that `build` gets, with its bed. A bed of another size goes into the
[printer profile](printers.md).

## Several filaments

A filament is a slot in OrcaSlicer, with a name and a color for people:

```blood
let white = kit.filament(1, "PLA white", cad.Color.hex("#F0F0F0")?)?
let red = kit.filament(2, "PLA red", cad.Color.hex("#C01020")?)?
let _ = design.part("stand", stand, .{ filament: .Some(white.clone()) })?
```

For two filaments in one part, make each a body. Bodies touch and share no material, so cut the inlay out of the rest:

```blood
let bodies = [kit.Body.new("plate", cad.cut(plate, letters)?, .Some(white.clone())), kit.Body.new("letters", letters, .Some(red.clone()))]
let _ = design.part_of_bodies("sign", bodies)?
```

To print faces in another color, paint them. The body needs a filament for each color that it shows:

```blood
let top = tile.faces_at([cad.v3(0.0, 0.0, 3.0)])?
let painted = tile.painted().with_color(cad.Color.hex("#F0F0F0")?).with_face_color(top, cad.Color.hex("#C01020")?)?
let _ = design.part_of_bodies("tile", [kit.Body.painted("tile", painted, [white, red])])?
```

- The color of the whole solid needs a filament too, also when every face has another one. The inside prints with it
- The slicer decides how deep a painted color goes. Make letters a body when their depth matters
- OrcaSlicer shows painted faces only from the file with all plates, `sign.3mf` here. `plate-1.3mf` and `assembly.3mf`
  lose them there. Bodies keep their filaments in all files
- A painted body refuses a filament that neither a face nor the whole solid shows
- A slot stands for one filament in all of a design. Another name or color for it is refused, with both parts
- A part or body without a filament prints with slot 1. `filament` in the options of `part_of_bodies` goes to the
  bodies that have none, and is refused when all have one
- The checks look at the part as a whole. In addition, `closed` and `crossing` look at each body, `overlap` finds
  material that two bodies share, and `body-width` finds strokes and marks that are too narrow for their color
- The pictures show the colors. A part or body without a filament has that of slot 1, if another one says what it is. OrcaSlicer needs the filaments set up in the same slots, as
  [printing.md](printing.md#several-filaments) says

## Fits

`design.clearance(first, second, fit, options)` asks for a gap, measured as the shortest distance between the two parts
in the finished object. `fit` is `.Press`, `.Snug`, `.Sliding` or `.Loose`, and the printer has the number for it. A gap
that must not depend on the printer is `.Gap(0.5)`, in millimeters.

The check does not make the gap. Ask the printer for the same number when you model the parts:

| Call | Gives |
| --- | --- |
| `printer.gap(.Sliding)` | The gap on one side, so a peg is twice this narrower than its hole |
| `printer.hole(8.0)` | The diameter to model for an upright round hole of 8 mm, since holes print too small |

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

Parts that rest on each other have a gap of zero. Then give `pull`, a move that takes the second part off its seat but
leaves it in the gap, such as 2 mm up for a lip that is 4 mm deep. In a slot that leans, pull along the slot:
`cad.Affine.turn_x(20.0).vector(cad.v3(0.0, 0.0, 2.0))`.

**Press fits** may overlap. With `.Press`, or a gap below zero such as `.Gap(-0.05)`, two parts may share material as
deep as the gap says and no deeper, plus `within`. Every other pair of parts still must not overlap. The depth is
measured straight across the shared material from twelve places on each of its triangles. That is exact where flat walls
face each other and close for round ones. In a corner where two pressed walls meet, the parts overlap a little deeper
than the number says. It says nothing about the force that you need, or whether the part cracks.

The bodies of a part that [prints in one piece](#parts-that-print-linked-in-one-piece) have a check of their own. A press fit is
always between whole parts.

`relief: .ByPrinter` in the options of a part makes its first layer narrower, since it spreads on the bed. The step goes
around the outline and around every hole. The fits are measured after that, and a place that is too narrow for it is
refused. Leave it out if your slicer does the same. The pictures leave the step out, since it is too small to see.

## Parts that print linked in one piece

Hinges, chains and gearboxes can come off the bed ready to move. Group their bodies into one part, and say how many there are:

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

`check` then tells how close any two bodies come, and where. The text shows the closest two:

```
  ok   body-gap spinner body 1 around (0.005, 0, 5), spinner body 2 around (0.005, 0, 5): 0.4206 mm (must be at least 0.28) at (-5.392, 6.1097, 0.1487), where these bodies come closest
```

- `Solid.group` refuses bodies that touch or overlap
- `body-gap` fails below the `body_gap` of the part, less 0.02 mm for the facets of curves. Without one, it wants the gap of a
  `.Sliding` fit
- `first-layer` warns when the spread of the first layer leaves less than 0.03 mm between two bodies. It gives the place, and
  only warns, since many slicers narrow the first layer on their own. `relief: .ByPrinter` or a bevel on the bed opens the gap
- For bodies that move against each other, a [movement](#parts-that-move) with `.{ gap: 0.3 }` checks the gap all the way
- Leave 0.3 to 0.5 mm. Lying faces need more than upright ones, since the first line above a gap hangs down into it
- Every body has to start on the bed, or on a support that you can still reach
- `export` writes them as one file, `parts/spinner.stl`, and they keep their places in the slicer. `parts.json` lists
  `"pieces": 2` for it, so `check parts` refuses a file that has [another number](printing.md#check-a-folder)

To ask for the exact gap of two bodies, name each with a point well inside of it, where the part goes in the finished object:

```blood
let hinge = design.part("hinge", cad.union(left, right)?, .{ bodies: 2 })?
design.clearance(hinge.body_at(cad.v3(-20.0, 0.0, 2.0)), hinge.body_at(cad.v3(20.0, 0.0, 2.0)), .Gap(0.3))?
```

[joints.md](joints.md) has hinges, slides and ball joints that come like this.

## Parts that move

Parts can fit in the model and still jam in the hand, since gravity closes the gaps that you leave between them. Say how
the parts move, and `check` and `export` look for that:

```blood
let turning = design.movement("turning", .Degrees(0.0, 360.0))?
// the base lies on a table. All others lie loose on it and on each other
turning.holds(base)?
turning.moves(disc, [.Turn { around: cad.Axis {}, ratio: 1.0 }])?
turning.follows(rod, { degrees => c.rod_at(degrees) })?
turning.follows(slider, { degrees => cad.Affine.shift(cad.v3(c.reach(degrees) - c.reach(0.0), 0.0, 0.0)) })?
design.moves(turning)?
```

Call `movement` after all parts are there. `.Degrees(from, to)` or `.Millimeters(from, to)` is what drives the movement,
and it is 0 where the parts are modeled. Each `check` then tells two things:

```
  ok   movement disc, rod: 0.1899 mm at 302.8 degrees, around (9.4592, -15.4, 16.8). No parts come closer to each other in `turning`
  FAIL rest rod, base: 0.4 mm (must be at most 0.05) to climb at 15.0 degrees of `turning`, as modeled, where base is in its way around (27.6777, 8.5864, 11.4). Gravity closes the gaps of the model: disc sinks 0.4 mm onto base, rod sinks 0.8 mm onto disc, slider sinks 0.4 mm onto base
```

- `movement` moves the parts as modeled. No two of them may meet, at any position on the way.
- `rest` first lets every loose part sink straight down until it rests on another one, also through a chain of parts. In
  the example, the disc and the rod each have 0.4 mm below them, so the rod ends 0.8 mm lower. From there, nothing may
  lift a part by more than `climb`, 0.05 mm without another number.

| Call | What it says |
| --- | --- |
| `moves(part, [...])` | The part turns or slides evenly, by `ratio` degrees or mm for each one of the drive |
| `follows(part, { value => ... })` | Any other way. The function gives the `cad.Affine` that takes the part from where it is modeled to where it is at that value |
| `holds(part)` | Something keeps the part in place, such as the table under a base, or screws. At least one part needs it |
| `joins([a, b])` | Glue or screws make these parts one, so they have to move the same way. A `.Press` fit or a gap below 0 from `clearance` does that by itself |
| `touches(a, b)` | These two are modeled without a gap between them, or slip in a press fit. They may reach 0.05 mm into each other, or as far as a press fit does. `check` looks at that after every 0.4 mm that they move, or less often on a way of more than 288 mm, and says how often |
| `stands("standing", cad.Y_AXIS)` | A way up in which the object is used, with the direction that points up. Give one for each. Without any, it stands as modeled |
| `skips_rest("reason")` | Leaves out `rest`, and warns with the reason |

Parts that you do not name stay where they are, and sink like the others. `design.movement(id, drive, options)` takes
`.{ gap: 0.2 }` for a gap that all moving parts have to keep, and `.{ climb: 0.1 }`.

A part that prints in one piece but has several bodies, such as a hinge, moves by its bodies. Name each one with a point
inside of it, where the part goes in the finished object:

```blood
folding.holds(hinge.body_at(cad.v3(-20.0, 0.0, 2.0)))?
folding.moves(hinge.body_at(cad.v3(20.0, 0.0, 2.0)), [.Turn { around: axis, ratio: 1.0 }])?
```

`export` also draws the object at the ends of each movement, or in the middle of a full turn, as
`pictures/moves/turning-end.png`. `models/crank` is a whole program: a crank that pushes a slider.

What `rest` does not know:

- Parts only go straight down. They do not tilt, shift to a side or roll into a gap. A planetary gearbox on its edge has
  such parts: each planet lies on the sun above the axis and on the ring below it, and rolls from one to the other. `rest`
  then says that the planets climb, and fails, although the gears turn. Use `skips_rest` there, and try the real thing.
- A rod whose two pins sink by different amounts tilts in real life, and may jam. Here it lies level on the higher one.
- It knows no friction and no weight. A drive may well push a part up a smooth slope, and `rest` still fails if the part
  rises by more than `climb`. If the object is meant to do that, give a larger `climb`.
- Only gravity closes gaps, in the ways up that you name. A clamp or a spring pushes parts along its own direction. To see
  what that closes, add a `stands` with the direction against the push.
- It finds the lowest place of a part at 73 positions of the drive. A dip that is passed between two of them is not seen.
  Something that lifts a part is found anywhere, but between them only from twice `climb` on. Parts named with `touches`
  are looked at after every 0.2 mm that they move against each other, and what lifts one for less than that stays hidden.
- Round parts have facets, which can lift a part by about 0.01 mm, and more where it rests on a steep side, such as a ball
  that hangs in a narrow ring. A finer `Tolerance` helps.

### How far a part can go

`design.play` slides or turns a part until another one stops it. Use it to say that a lid comes off, that a slider stays in its
rail, or that a knob has a stop:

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

- `.Along(direction)` slides, and the reach is in mm. `.Around(axis)` turns counterclockwise as seen from the tip of the
  axis, and the reach is in degrees. `cad.Z_AXIS.reversed()` goes the other way
- `with: [knob.clone()]` names parts that go along, and `without` parts that were taken out before. All others are in the way.
  A part that prints in one piece with others goes by its bodies, with `hinge.body_at(...)` as in a movement
- The other parts stay where they are, and nothing sinks first. A part goes one way in a straight line or a circle: one that
  has to be tilted or turned on its way out is not found to come free
- A press fit from `clearance` holds: neither part goes anywhere without the other one in `with`
- A part may touch others and slide along them, also those that it reaches on the way. One of them stops it when the two get
  0.02 mm deep into each other anywhere. From the first contact on, the two are compared after every 0.2 mm, so a bump that is
  thinner than that may be missed. Before it, nothing is missed
- Parts do not bend, so a snap fit stops where its hook meets the edge

## Parts larger than the bed

`design.split(id, solid, seams)` cuts a part by planes and adds the pieces as parts, with joints that line them up:

```blood
let whole = cad.box(600.0, 60.0, 40.0)?
let pieces = printer.pieces_for(600.0)
let seams = kit.even_seams(whole, cad.X_AXIS, pieces, .Pins(.{ diameter: 8.0, depth: 12.0 }))?
let beam = design.split("beam", whole, seams)?
```

This gives `beam-1`, `beam-2` and `beam-3`, and the pins `beam-pin-1` and so on. The pins of a cut come right after its
second piece, so one more cut at the end adds its parts at the end too. The pieces have other sizes then, and if they no
longer share a plate, `export` asks for another folder. `beam.pieces` and `beam.pins` have the names for more clearances. `models/channel` is a whole program: a curved channel of 615 mm with screw holes near its cuts.

- `even_seams` cuts into pieces of the same length. For another place or angle, make a seam yourself:
  `kit.Seam { at: cad.Plane.facing(cad.v3(x, y, z), direction)?, joint: .Flat }`, where the direction is `cad.X_AXIS` or
  `cad.Direction.new(cad.v3(1.0, 0.5, 0.0))?`. Seams may cross.
- `printer.pieces_for(length)` says how many pieces fit on the bed along its shorter side, with 5 mm to spare at both ends.
  Dovetails and `fixed` pins stick out of a piece, so give it the joint too: `printer.pieces_for(length, joint)`.
- Pieces are numbered along the normal of the first seam, then of the second one.
- Seams are flat and need a thick part. A thin bent wall, such as a fender, gets a tongue with
  [`cad.split_lap`](joints.md#a-tongue-along-a-bent-wall).
- Put the pieces together from the last seam to the first.
- The fourth input is `.{ part, prints }`. `part` has the options of every piece, and `prints` turns each piece its own way
  to print, in the order of the pieces.

| Joint | What it does |
| --- | --- |
| `.Flat` | Only flat faces, to glue |
| `.Pins(.{ diameter, depth, count, wall, fit, hole, fixed })` | Round pins across the cut, `count` in each place where two pieces touch and `depth` into each piece. They are parts of their own and print upright. With `fixed: true`, they belong to the piece behind the plane instead |
| `.Dovetails(.{ slide, width, depth, count, wall, fit })` | Tails that hold the pieces together. The piece in front of the plane moves along `slide` to go in. The slots are closed at that end, so the piece stops in its place |

In front of the plane is where its normal points. The program finds the places of the joints. Both kinds keep `wall` of
material around them, 1.5 mm for pins and 2 mm for dovetails without a number. Where the part is too thin for that, the
cut is refused, with the seam, the place and the room that is there. Then move the seam, or use smaller joints. Beside a
dovetail, a hole thinner than half of `wall` can be missed.

A tail comes in from the nearest free space along `slide`, such as the window of a frame, so there has to be one at least
as long as the tail. Dovetails need a gap, so they do not go with `.Press`.

The gap comes from `fit`, `.Snug` without a choice, and every joint gets its `clearance` check. With `hole: true`, the
pin holes also get the hole allowance. That is for holes that print upright. A hole on its side gets a small roof that the
`overhang` check counts. Up to about 8 mm wide, most printers close it without supports. Then set `most_overhang` in
`part` to what you accept. The end of a dovetail leans by 45 degrees, so it needs no supports when `slide` points straight
down or up.

## Checks

All checks run before the first file is written, also for all variants. If one fails, nothing is written. They look
at the parts as the files hold them, where every point is rounded by about 0.00001 mm. Only `fill`, `slide` and the gaps
of dovetails look at the pieces before that.

| Check | Measures | Limit | Otherwise |
| --- | --- | --- | --- |
| `closed` | Open edges and flat triangles, as in the file | 0 | fails |
| `crossing` | Triangles that pass through each other or lie folded together, and walls without thickness | 0 | fails |
| `bodies` | Separate bodies in a part | `bodies` | fails |
| `body-gap` | The smallest gap between two bodies of one part, in mm. Each pair that is too close has its own line | `body_gap` of the part, `.Sliding` | fails |
| `first-layer` | What the spread of the first layer leaves of the gap between such bodies, in mm | at least 0.03 | **only warns** |
| `bed` | How far the part sticks out of the printer's space, in mm | 0 | fails |
| `contact` | Area on the bed in mm² | at least `least_contact` | fails |
| `body-width` | The narrowest stroke of a body in a part of several, in mm, in cuts between its flat faces and along them. A pointed end does not count. The part as a whole can be thick enough there | 0.4 | **only warns** |
| `overlap` | Material that two parts share in the finished object, in mm³. Also that of two bodies of one part. For pressed parts, how deep they overlap, in mm | 0, or what the model says | fails |
| `clearance` | A gap that you asked for, in mm. An overlap counts below zero | the gap ± `within` | fails |
| `fill` | Material of a split part that none of its pieces and pins has, in mm³ | the gaps of its joints | fails |
| `slide` | Material in the way of a dovetail while it slides in, in mm³ | 0 | fails |
| `movement` | The smallest gap between parts of a [movement](#parts-that-move), in mm, to within 0.05. For parts that meet, how deep they go into each other | `gap`, or no contact | fails |
| `rest` | How far a part has to climb in a movement after all have sunk onto each other, in mm | `climb`, 0.05 | fails |
| `play` | How far a part [can go](#how-far-a-part-can-go) one way before another one stops it, in mm or degrees | the reach that you ask for | fails |
| `plate-gap` | Gap between the closest parts on a plate, in mm | at least 1 | **only warns**, but fails if they touch |
| `hollows` | Sealed hollows in a part. The text gives the volume, size and place of the largest ones | 0 | **only warns** |
| `overhang` | Area above the bed that faces down within 40 degrees of level, in mm². The text counts the places and describes the largest | 1 | **only warns**, but fails above `most_overhang` |
| `mid-air` | Points and edges that start in the air between steep sides, also with a flat of up to 1 mm². They are no overhang, and a slicer may not mark them. The text gives the length, place and air below of the longest ones. Room below 0.2 mm is no air, or below the first layer of the printer when that is thinner | 0 | **only warns**, but fails above `most_mid_air` |

`overlap` looks at every pair of parts, without being asked. Contact is fine, and so is an overlap less than 0.001 mm
deep. Parts that touch on several sides, such as a peg that fills its hole, fail without a number, since contact
cannot be told from a thin overlap there. Leave a gap, or ask for a press fit.

A failed check names the parts, the measured value and the limit, and says where on the part it is. Places on a single part
count from the origin of the part as it lies on the bed, before it moves to its spot:

```
  FAIL overlap base, lid: 19.2 mm3 (must be at most 0) of shared material in the finished object, inside 60 x 40 x 0.05 mm around (0, 0, 24.975)
```

The text shows only clearances, gaps between bodies, movements, plays and checks that did not pass. `--json` shows all.

When `overhang`, `mid-air`, `contact` or `bed` did not pass for a part, `check` also looks for a better way to print it, and says what to
type in the options of `design.part`:

```
  tip  table: with `print: cad.Affine.turn_x(180.0)` it needs no support, instead of support for 67680 mm3
```

A tip is advice. It changes no outcome and no count. It comes when the other way fits the bed, stands and has enough
contact while the present one does not, or when it needs at most half of the support and that saves at least 10% of the
part's volume, or when nothing starts in the air any more. For a part with `relief` it counts the contact that is left after it. It looks at shapes only, so keep the part as it is when its layers have to lie that way for strength.
[inspect.md](inspect.md#which-way-up-to-print) says how the ways are compared.

## Variants

One file can hold several sets of values. `dimensions` count for all variants, and each variant adds its own. Both
are optional. Values are numbers, `true`, `false`, or text with a unit:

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
  "printer": { "name": null, "values": [{ "name": "fits_mm.sliding", "value": 0.2, "from": "default" }] },
  "files": [],
  "variants": [
    {
      "name": null,
      "result": "passed",
      "dimensions": [{ "name": "width", "value": 60.0, "unit": "mm", "is_default": true }],
      "filaments": [],
      "parts": [{ "id": "base", "plate": 1, "slots": [1], "bodies": [{ "id": "base", "slots": [1], "volume_mm3": 13632.0 }], "size_mm": [60.0, 40.0, 25.0], "volume_mm3": 13632.0, "triangles": 28, "first_layer_relief_mm": null, "thinnest_wall": { "size_mm": 2.0, "at": [27.0, -18.0, 1.0] }, "sharp_edge_at": null, "better_print": null }],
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

- `result` is `passed`, `failed` when a check failed, or `refused`. A refused run has no `variants`, but `problems` with
  a `kind`, a `subject` such as the dimension, and a `reason`.
- `outcome` is `passed`, `warning` or `failed`. `measured` is null when there is no number.
- `thinnest_wall` has its size and its place, with the part the way it prints around the origin. It is null for a part
  without two faces that are about parallel, such as a pyramid. For a part with `relief`, it leaves out the first layer,
  which is thinner by twice `first_layer_relief_mm`.
- `sharp_edge_at` is a place where two faces meet, as on a wedge, or null. Such faces are no wall for each other.
- `filaments` has the `slot`, `name` and `color` of each filament that the model chose. `slots` says which a part and
  each of its `bodies` print with, also 1 for those without a filament.
- `better_print` is the tip for a part, with `print` to type and a `text`, or null when there is none.
- `name` of a variant is null when the values come from no variant.
- `files` has the `path`, `sha256` and size in `bytes` of each file that the model needs.
- `printer` lists every value of the printer, `from` a `profile` or a `default` that nobody has measured. `fit` is null
  for a clearance in millimeters.

## Revisions

- Keep part ids, plates and the order of the calls to `part` when you change a model. OrcaSlicer finds a part by the
  name of its file and its place in the list, so another order would give a part the settings of another one. `export`
  refuses it for a folder with an earlier version. `part-order.json` remembers every part that the folder ever had,
  since a project that you saved long ago still has the settings of a part that is gone.
- Add new parts last. They go on the last plate, or on a new one behind it. The same goes for a part that a switch turns
  on. Give it a `plate` behind all others if the files must stay in order without it, also when it could fill a gap on
  an earlier plate.
- An export into the same folder keeps every part where it was while it has room there, also when another layout would
  need fewer plates. A part that has grown too much finds another place on its plate, and if there is none, the plates are
  laid out again with the same parts on each. When a plate cannot hold its parts any more, the export is refused. Then
  write to another folder.
- Give a part a `spot` if it must stay in its place whatever happens to the others.
- `export` deletes nothing. The files of a part that is gone stay in `parts/` and `assembled/`, and `export` lists them
  as left over from an earlier run. Do not print them. The projects and `parts.json` no longer have the part.
- Keep the origin of a part in the same place on it, since that is where a reload puts it.
- `export` never replaces a file that something else changed, such as a project saved by OrcaSlicer. Save yours under
  another name.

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
blood test mybox --timeout 300
```

| Call | Gives |
| --- | --- |
| `kit.faults<Sizes>(values)` | Everything that is wrong, as texts: refused values, a step that gave no shape, failed checks. Empty when nothing is. For a long message, `[0].contains("range")` tests a piece of it |
| `kit.make<Sizes>(values)?` | The model, to measure it |
| `made.parts()` | A list of the parts with `id`, `plate`, `size` (with `.x`, `.y` and `.z`, the way it prints), `volume`, `triangles` and the thinnest `wall` |
| `made.solid("lid")?` | A part where it goes in the finished object, to [measure](inspect.md#measuring) its walls, or its distance to another one |
| `made.checks()` | Every check. To refuse warnings too, add `assert !made.checks().to_vec().any({ c => c.outcome != .Passed })` |

Both take a second input for another printer, from `kit.Printer.parse(text)?`. A model with files gets them as a third one, from
`kit.files_of<Sizes>()?` with `std.sys.Host` in the `provide`, or from `kit.File.new(path, bytes)`.

- **Time limit.** Each test may run for 30 seconds, which a large model or a busy machine can exceed. `--timeout 300`
  raises it. `--release` makes the tests run faster but compile longer, 78 s in place of 16 s for one model. So it only
  pays for tests that run long, such as [motion](mechanisms.md#motion).
- **A name that `cad` has too**, such as `chain`, fails with `ambiguous`. Give the path: `blood test models/chain`.
- **A helper that calls `kit.make`** needs `kit.Error, kit.Problems` after `fails`.
- **`returned error unknown (tag 2)`** means that a `?` in the test failed. Blood does not say with which error. For a model,
  `dbg(kit.faults<Sizes>(values))` prints it. For a function of your own, write
  `let part = strap(2.0) catch { e => fail dbg(e) }`, and the test prints the line and `ShapeError.Degenerate`.
- **`is public and tested, but no production code reaches it`** from `blood lint` is about a helper that only a test
  uses. Write `priv fn` for it.
- **A number in a text**, as in `"$width mm"`, may come out as `3` or as `3.0`. Write
  `${std.text.fmt_f64_fixed(width, 1)}` where a test compares the text.
- **Round parts** are a little smaller than the exact formula, since their facets lie inside the curve. Compare them within
  0.5 percent: `(volume / (std.f64.PI * r * r * h) - 1.0).abs() < 0.005`. Twisted walls can come out a little larger instead.

## In a workspace of your own

Models can live outside this repository, with the repository as a folder beside them.
[agents.md](agents.md#in-your-own-workspace) has the commands.

## Limits

- The checks look at shapes. They know nothing about strength, or whether a gap fits after printing. For that, measure
  your printer with [the calibration plate](printers.md).
- `check` prints the thinnest wall of each part, but does not judge it, since a thin wall may be what you want.
  [recipes.md](recipes.md#measure-a-part) says what counts as a wall. In a test, `made.parts()` has it as `wall`, and
  `Solid.thinnest_wall` measures any other solid.
- A user cannot choose another file for a model, such as another font. The model names it.
- A split part is cut by planes only. Its joints hold no load that you can count on, so glue them if they carry something.
- The layout turns parts by 90 degrees only. A piece that fits just across the corners of the bed does not count as fitting.
- The layout puts no part inside the outline of another one. Use `spot` to nest parts closer.
- A check that fails leaves no pictures, since nothing is written then.
