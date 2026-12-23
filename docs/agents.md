# Guide for agents

**For a normal part, [start a folder](#start) and then read [quick.md](quick.md) instead of the rest of this page.** It has a
whole model, the traps and the calls. This page has the commands, the way of working, the limits of the printer and the
meaning of each error.

How to get from a description of a part to a checked file that OrcaSlicer opens.
You need Linux x86-64 and a shell. No other knowledge of BloodCAD is assumed.

## Start

Make a folder for your designs, outside of this repository, and start the first one:

```sh
mkdir my-parts
cd my-parts
curl -fsSL https://raw.githubusercontent.com/praveenperera/bloodcad/master/scripts/bloodcad.sh | sh -s -- new bitstand
```

This fetches BloodCAD at a fixed commit, installs the compiler, and writes `bitstand/` with a box with a lid as a first
design, already built and checked. It also builds the programs that check, draw and measure parts, so from then on only your
own design is left to build. All this takes about a minute. If clang or the linker is missing and `sudo` asks for a
password, it stops and names the command that a person has to run once.

From then on the folder has a `bloodcad.sh` of its own. Run it from there:

| Command | What it does |
| --- | --- |
| `./bloodcad.sh new NAME` | Starts another design beside the first. A name is one word of lowercase letters and digits. One that cannot work, such as `match` or `std`, is refused at once |
| `./bloodcad.sh check NAME` | Builds it, checks all parts and prints their sizes. For while you work |
| `./bloodcad.sh test NAME` | Runs its tests |
| `./bloodcad.sh ready NAME` | **Everything before a print**: lint, tests, all checks, the files with their pictures, and OrcaSlicer |
| `./bloodcad.sh view`, `./bloodcad.sh measure` | Draws a part, or prints its size and faces |
| `./bloodcad.sh blood ...` | The compiler, to look something up |
| `./bloodcad.sh update` | Moves BloodCAD to its newest commit. Nothing changes until you ask for it |

You need no other command, and never copy or rename a file. All of them load the compiler themselves, pick the build that is
faster for the job, and wait for each other, so two at the same time are fine. Commit everything except what the
`.gitignore` names. `new NAME --skill` also adds a [skill file](../skills/bloodcad/SKILL.md), which tells agents that open
the folder later about these commands.

Blood is a young language, and it is not Rust. Read three pages before you write any:
`./bloodcad.sh blood guide language`, `./bloodcad.sh blood guide effects`, and [the usual traps](blood.md).

## The smallest full program

Give every program a design of its own with `new`. In a package, only the `main` named as the entry in
`package.blood` can run a model. A second one fails with a message that does not explain why, such as
`unsupported generics` or `cannot provide layer`.

Replace `bitstand/main.blood` with this:

```blood
namespace bitstand

/// A block with a row of upright holes
@derive(Copy) struct Sizes { bits: u64, bit: f64, space: f64, height: f64, floor: f64 }

impl kit.Model for Sizes {
    fn id() -> str { "bitstand" }
    fn about() -> str { "a stand for drill bits" }

    fn sizes(mut d: kit.Dimensions) -> Sizes {
        Sizes {
            bits: d.count("bits", .{ default: 8, min: 1, max: 12, about: "number of holes" }),
            bit: d.length("bit", .{ default: 6.35, min: 2.0, max: 13.0, about: "across a drill bit" }),
            space: d.length("space", .{ default: 6.0, min: 1.2, max: 20.0, about: "material around each hole" }),
            height: d.length("height", .{ default: 25.0, min: 10.0, max: 100.0, about: "outside" }),
            floor: d.length("floor", .{ default: 2.0, min: 0.8, max: 5.0, about: "material below the holes" }),
        }
    }
}

layer Build: kit.Builder {
    fn build(chosen: kit.Chosen, printer: kit.Printer) -> kit.Design
        fails { kit.Error, cad.ShapeError, cad.DrawingError, cad.FeatureError } {
        let s = chosen.read<Sizes>()?
        // room for the bit to slide, and a little more because holes print too small
        let across = printer.hole(s.bit + 2.0 * printer.gap(.Sliding))
        let pitch = across + s.space
        let (width, depth) = (s.bits.to_f64() * pitch + s.space, across + 2.0 * s.space)
        let corner = (depth / 2.0 - 0.1).min(3.0)
        let outline = cad.Loop.rounded_rectangle(width, depth, corner)?
        let body = cad.extrude(cad.Profile.new(outline)?, s.height)?
        for i in 0..s.bits {
            let x = (i.to_f64() + 0.5) * pitch + s.space / 2.0 - width / 2.0
            // sticks out at the top by 1 mm, so that the cut leaves no skin
            let hole = cad.cylinder(across / 2.0, s.height - s.floor + 1.0, .{ at: cad.v3(x, 0.0, s.floor) })?
            body = cad.cut(body, hole)?
        }
        let design = kit.Design.new(printer)
        let _ = design.part("stand", body)?
        design
    }
}

pub fn main() -> u8 needs { std.sys.Env, std.sys.Stdio, std.sys.Fs } fails { std.sys.IoError } {
    provide { std.tasks.PoolTasks, Build } { kit.run<Sizes>(std.os.args())? }
}
```

- `fails` lists every error type a step can return, and listing an unused one is harmless: `cad.DrawingError` is
  for combined drawings, and `cad.FeatureError` is for `drill`, `fillet`, `shell`, `cut_all`, `join_all`, and the rest of
  [features.md](features.md).
- Dimension names can use dashes (such as `"wall-thickness"`), not underscores.
- `about` is what the person reads in the output, so write your own.

Build and check it:

```sh
./bloodcad.sh check bitstand
```

```
printer: no profile, so its bed, fits and allowances are defaults. Nobody has measured them on your printer
bitstand
  part stand: 109.6 x 18.95 x 25 mm, 44767.4 mm3, plate 1, thinnest wall 2 mm at (-48.0819, -2.1154, 1)
  10 checks passed
```

Other sizes need no change to the program: `./bloodcad.sh check bitstand bits=5`. When the numbers are right, make the files:

```sh
./bloodcad.sh ready bitstand
```

```
ok   checks and files
ok   lint
ok   tests
ok   parts
ok   OrcaSlicer
READY: open bitstand/print/bitstand.3mf in OrcaSlicer
```

Give the person `bitstand/print/bitstand.3mf` for OrcaSlicer. Only when `READY` stands at the end did everything pass, and
nothing in `bitstand/print/` changes before that. Above it are the grams, layers and time of each plate, as in
`74.5 g of PLA in 207 layers, 9 h 35 min at made-up slow speeds`. The person's printer is faster, so give them the grams
and say that OrcaSlicer shows the time.

`ready` takes about a minute the first time and less than half of that after a change. On a busy machine it has taken
three, so give it five before treating it as stuck. With other sizes, as in `ready bitstand bits=5`, it is a trial and
writes to `out/bitstand/` instead. For a design that comes in several sizes, `ready bitstand --file bitstand/sizes.json` writes a folder in
`bitstand/print/` for each: [models.md](models.md#variants).

## Way of working

1. **Write down the sizes first.** Each number in the request becomes a dimension
   with a range. Choose what is missing, and tell the person what you chose. Decide
   where the origin is.
2. **Choose which side lies on the bed.** Parts split most easily between layers. Orient the
   part so the load runs along the layers: a hook prints lying on its side, not
   standing. Weigh that against the supports that orientation needs. If the request does not
   decide it, tell the person which side you chose and why.
3. **Look up calls, do not guess them.** The first command lists every public call
   with a one-line summary; the second shows the fields and meaning of a name.
   Both need designs without errors, so generate the list before you write:

   ```sh
   ./bloodcad.sh blood map --docs 'cad.*' | grep -E '^bloodcad/cad/|^  pub' > build/cad.txt
   ./bloodcad.sh blood show cad.RoundOptions cad.Loop.polysides
   ```

4. **Build in small steps.** Get the main body through `check`, then add one feature
   at a time so any refusal points directly to the feature that caused it.
5. **Compare the numbers.** `check` prints the size, volume, and thinnest wall of
   each part. Work out all three by hand, at least roughly. A volume that is off by the
   size of a hole means the hole is missing. A 90 mm circle may report as 89.9956 mm
   and sit 0.002 mm off center because its flat facets miss the outermost points. Flat sides or grooves around a part make
   the outer size smaller than the starting circle.

   A test at the end of `main.blood` locks in what matters. `made.solid("stand")?` returns a whole part to measure, and
   `kit.faults` lists what is wrong with a set of sizes when testing values that should be refused:

   ```blood
   test "no wall is thinner than the space around a hole" {
       provide { std.tasks.PoolTasks, Build } {
           let stand = kit.make<Sizes>(["space=1.2"])?.parts()[0].clone()
           assert stand.wall is .Some(wall) && (wall.size - 1.2).abs() < 0.02
           assert dbg(kit.faults<Sizes>(["bits=13"])).len() == 1
       }
   }
   ```

   ```sh
   ./bloodcad.sh test bitstand
   ```

   When a test fails, this runs it once more in a dev build, the only one in which `dbg` prints. `check` makes such a build
   by itself when the design has a `dbg(...)`.

   [models.md](models.md#test) says how to test more sizes, and how to see the error behind `returned error unknown`.

   To compare the finished files with the request in numbers, write each fact of the request as one line of text.
   `build/check facts bitstand/print facts.txt` measures them all at once, without a program of your own: [facts.md](facts.md).
6. **Look at the pictures.** `ready` writes images of the finished object, each plate, and each
   part with a cross-section, here into `bitstand/print/pictures/`. Check each requested feature:
   is it there, on the right side, the right way up, and open where it should be?
   The default cut goes through the middle and may run along a wall; if so, render one
   through the feature:

   ```sh
   ./bloodcad.sh view bitstand/print/parts/stand.stl --cut z=10 -o out/stand.png
   ```

7. **Try the ends of the ranges.** `./bloodcad.sh check bitstand --ends` checks every dimension at its smallest and its largest
   value, one at a time, in a single command. Do not run `check` for each of them, and do not write a test for it.
   For each `FAIL`, repair the model, make the range smaller, or refuse the size with `kit.bad_combination`.
   Sizes that are extreme together need a [file with variants](models.md#the-ends-of-the-ranges).
   The facts of a request belong to the sizes of the request, so `--ends` does not measure them:
   [facts.md](facts.md#facts-and-other-sizes).
8. **Answer the warnings** that `ready` prints. An overhang warning is a question: does that place
   print without supports, or can the part lie another way? See
   [the usual cases](recipes.md#is-this-overhang-fine). If a part needs supports, give it
   `supports: .Some(.Everywhere)`, and if it is tall on a small foot, `brim: .Some(.Width(5.0))`. The 3MF file then turns
   them on for that part, so the person has nothing to set:
   [models.md](models.md#supports-and-a-brim). A project that they saved in OrcaSlicer before keeps its own settings, also after a
   reload. Tell them to switch supports or the brim on there, or to open the new file as a new project.
9. **Read what OrcaSlicer says.** `ready` opens and slices the file in the real one, in Docker and without a window. Its first
   run on a computer downloads about 500 MB, so do not skip it because of that. Without Docker, `--no-slicer` leaves
   this step out, and the files stay in `out/bitstand/`: tell the person that nobody has sliced them.
   Three lines of it need care:

   - `FAIL … is left out by filament 1`: the slicer prints nothing where the part has material. The cause is
     nearly always a wall, rib or stroke that is too thin, or a sheet of a single layer. Supports do not help. Make it thicker.
   - `note … has a sliver narrower than a line, which is not printed, in a single layer`: the tip of a sloped or round face that
     ends between two layers. The layers above and below have it, so nobody will see it.
   - `note … needs supports (…), or has to lie another way`: every layer gets printed, but a part of it in the air.
     Turn the part with `print`, give the place a slope of 45 degrees, or ask for supports with
     `supports: .Some(.Everywhere)`. With supports in the file the note is gone, and another one says how
     much plastic they take. No note does not mean that no support is needed, so go by `overhang` and
     `mid-air` from step 8 too.

These issues cost the most tries:

- A cutting tool must stick out past the solid, and solids you join must
  overlap. Faces that only touch leave skins or separate bodies.
- Model each part where it goes in the finished object. The `print` option turns it for the
  printer. The files in `parts/` are oriented for printing, while those in `assembled/` stay where you
  modeled them.
- To draw a part from the side, use a plane. Sketch x and y follow the letters of its
  name, but `.Xz` grows toward -y. `.Front` is not the front of the part: `./bloodcad.sh blood show cad.PlaneName`.

```blood
/// A door wedge from the side, 30 mm wide around y = 0
fn wedge() -> cad.Solid fails { cad.ShapeError } {
    let side = cad.Loop.polygon([cad.v2(0.0, 0.0), cad.v2(90.0, 0.0), cad.v2(90.0, 20.0), cad.v2(0.0, 2.0)])?
    side.drawing()?.on(cad.Plane.named(.Xz, -15.0)?).extrude(30.0)?
}
```

- `solid.bounds()` has the corners `low` and `high`, and `size()`. There is no `min` or `max`.
- A plain `?` propagates any error type listed after `fails`, in both your function and `build`. The compiler tells you
  which one is missing:

```blood
/// A hanger with a keyhole for the head of a screw
fn hanger() -> cad.Solid fails { cad.ShapeError, cad.DrawingError } {
    let plate = cad.Loop.rounded_rectangle(30.0, 50.0, 4.0)?.drawing()?
    let head = cad.Loop.circle(4.5)?.drawing()?
    let slot = cad.Loop.rectangle(4.5, 12.0)?.drawing()?
    let keyhole = head.join(slot.moved(cad.Affine2.shift(0.0, 6.0))?)?
    plate.cut(keyhole)?.extrude(3.0)?
}

/// An open box with rounded upright edges and walls of 1.6 mm
fn soft_box() -> cad.Solid fails { kit.Error, cad.ShapeError, cad.FeatureError } {
    let block = cad.box(60.0, 40.0, 30.0)?
    // a point in the middle of each edge picks the whole edge
    let upright = [cad.v3(0.0, 0.0, 15.0), cad.v3(60.0, 0.0, 15.0), cad.v3(0.0, 40.0, 15.0), cad.v3(60.0, 40.0, 15.0)]
    let soft = cad.fillet(block, block.edges_at(upright)?, 8.0)?
    cad.shell(soft, soft.faces_at([cad.v3(30.0, 20.0, 30.0)])?, 1.6) catch {
        // names the step in the message. All other errors go on as they are
        cad.FeatureError.TooLarge => fail kit.no_shape("walls", "they leave no room inside")
        _ => ?
    }
}
```

- Put many holes (such as a grille) into one drawing and cut it once. A loop of cuts gets slow:
  [recipes.md](recipes.md#many-holes-at-once).
- For letters, logos, and parts from a file, `sizes` requests the file with `d.file(path)` and `build` receives
  its bytes. `models/nameplate/` is a complete model that puts any text on a plate, raised, engraved, or in a second filament:
  [models.md](models.md#files-that-a-model-needs).

## Limits of the printer

For a 0.4 mm nozzle and a 256 x 256 mm bed, 256 mm high. `kit` checks the rows marked
with a star; the rest are up to you.

| | Rule |
| --- | --- |
| Walls * | At least 0.8 mm, which is about two lines. 1.2 mm or more if they carry a load. Below 0.5 mm, OrcaSlicer may leave out a wall or rib, and `body-width` warns. If you want a wall of a single line, say so with `least_width`: [models.md](models.md#parts) |
| Floors and lids | At least 0.8 mm |
| Overhangs * | Angles up to 50° from vertical print without supports, as do ledges up to 1 mm wide, bridges up to 20 mm, horizontal round holes up to 8 mm, and rounded edges on the bed up to a 5 mm radius, although `check` warns about them. For all others: [recipes.md](recipes.md#is-this-overhang-fine) |
| Edges in the air * | The lowest edge of a bar or link needs something below it, even when its sides are steep: [recipes.md](recipes.md#what-to-do-about-mid-air) |
| Tall parts * | A part up to 25 mm high needs a foot about 5 mm wide, 10 mm up to 50 mm high, 15 mm up to 130. A thin rim counts for less than its size. Lay it down with `print`, or give it a `brim` |
| Parts that reach out * | From 25 mm of height on, the weight has to be over the foot, or `foot` warns with the reason and what helps: turn the part with `print`, give it `supports` or the brim that the warning names, or a foot that reaches further on that side |
| Gaps between parts * | `printer.gap(.Sliding)` and other fits give the size, and `clearance` checks it. When the person gives a number, use that and check it with `.Gap(0.2)`: [models.md](models.md#fits). For a part with several `bodies` that prints in one piece, `body-gap` checks the gaps between them automatically. For a part that lies on another one, use `design.rests_on(lid, box)`. To know the gap on each side, add `sides: .Around(cad.Z_AXIS)` to the clearance |
| Round holes | Print slightly undersized. `printer.hole(8.0)` gives the size to model for an 8 mm vertical hole |
| Letters * | Strokes and gaps of at least 0.5 mm: [text.md](text.md#sizes) |
| Parts that move * | Loose parts settle until they touch, so leave room above and beside them for the combined gaps below them. `movement` checks a full turn or slide, including with the parts settled: [models.md](models.md#parts-that-move). `play` checks that a lid comes off, or that a stop catches a slider: [models.md](models.md#how-far-a-part-can-go) |
| Bed * | Each part must fit. Multiple parts are distributed across plates automatically: [models.md](models.md#parts). `split` cuts an oversized part into pieces with pins or dovetails: [models.md](models.md#parts-larger-than-the-bed) |

The gaps, hole allowance, and bed size are unmeasured defaults for the person's
printer. Say so when a fit matters, and offer the calibration plate first: `./bloodcad.sh calibrate`. Its
measurements, and a bed of another size, go into a `printer.json` in your folder, which all commands then use:
[printers.md](printers.md).

## Which document to open

| Task | Open |
| --- | --- |
| Dimensions (including text and choices), multiple parts, fits, plates, variants, and JSON reports | [models.md](models.md) |
| Many holes in one cut, a honeycomb, slots, round parts, a bevel on one end, a countersunk screw hole, exact sizes, showing a number, measuring a bend, a thread or a groove, comparing a curved surface with a formula, judging an overhang | [recipes.md](recipes.md) |
| Comparing exported parts against the numbers of the request, without a program | [facts.md](facts.md) |
| Tests, and sizes that have to be refused | [models.md](models.md#test) |
| Blood compiler errors, and features Blood does not have | [blood.md](blood.md) |
| Hinges, chains and gears that print linked in one piece | [models.md](models.md#parts-that-print-linked-in-one-piece) |
| Fits, holes and the bed of the person's own printer | [printers.md](printers.md) |
| A part larger than the bed, in pieces | [models.md](models.md#parts-larger-than-the-bed), `models/channel/` |
| Anything that turns, folds or slides: hinges, cranks, drawers, ball mounts, knobs, lids that swing. Always describe how it moves, since parts that fit in the model can still jam | [models.md](models.md#parts-that-move), `models/crank/` |
| Outlines with arcs, holes, offsets, rounded corners, patterns | [drawings.md](drawings.md) |
| Rounded and beveled edges, hollow parts, holes for screws, threads, slanted sides, sweeps, lofts, patterns, round bars between points, frames and trusses | [features.md](features.md) |
| Springs, bent handles, ducts and pipes with branches | [features.md](features.md#springs-handles-and-pipes-to-copy) to copy from, `models/duct/` |
| Smooth surfaces through points, outlines or a loop of curves: grips, mice, dishes, lampshades, caps, scans | [freeform.md](freeform.md), `models/handle/` |
| Lattices, infill inside a wall, smooth joins between solids, walls and offsets that `shell` and `offset` refuse | [fields.md](fields.md) |
| Sizes, wall thickness, gaps and distances in numbers, picking faces and edges, repair, a scan with too many triangles, colors | [inspect.md](inspect.md) |
| Letters and signs | [text.md](text.md), `models/nameplate/` |
| A grip, a texture or a picture on a face, also all around a vase | [surface-detail.md](surface-detail.md), `models/vase/` |
| Two or more colors in one part | [models.md](models.md#several-filaments), `models/nameplate/` with `lettering=inlaid` |
| Hinges, also between the flat bars of a clamp, snap fits, slides, latches, ball joints, lids with threads, and pockets for nuts, inserts and bearings | [joints.md](joints.md) |
| Examples of whole parts: plates, boxes, lids, vents, knobs, threads, snap fits, ribs, hinges, swept bars, lofts, rounded edges, channels | `models/ladder/`. Whole models with named sizes and checks: `models/starter/`, `models/nameplate/`, `models/channel/`, `models/crank/`, `models/handle/`, `models/vase/` |
| Gears, racks and worms, mates that place parts, and movements in a test | [mechanisms.md](mechanisms.md) |
| Parts that lean, that nest on a plate closer than a layout finds, or that are used twice | `examples/bassinet/` |
| Logos and parts from SVG, DXF, STL, OBJ or 3MF files | [README](../README.md#print) |
| A model from a scan app or a 3D generator, as a GLB file | [inspect.md](inspect.md#models-from-scan-apps-and-3d-generators) |
| Pictures: other sides, cuts, zoom, marks | [pictures.md](pictures.md) |
| Contents of the exported folder, including STLs of parts in their assembled positions | [printing.md](printing.md) |
| Updating a part in an existing OrcaSlicer project | [orcaslicer.md](orcaslicer.md) |
| How far to trust a result | [kernel.md](kernel.md) |
| Whether something works at all | [parity.md](parity.md) |

## What a refusal means

A refused step or a failed check writes no file. Do not work around it by dropping the check.

| Message | What to do |
| --- | --- |
| `a step gave no shape: cad.ShapeError.X. It works with bit at its default` | That dimension takes part in it. Limit its range, or make the shape follow it. It is a hint: the wrong number may also be another one of the same step, such as a tolerance or a radius that you wrote in the code. If it is not clear which step it is, put `kit.step("name", try cad.fillet(...))?` around the likely ones: [models.md](models.md#steps-that-fail) |
| `All dimensions have their defaults, so the model is wrong`, `It fails with all dimensions at their defaults too` | The step fails for every size, and the message cannot pinpoint which step. Name the steps with `kit.step`, or remove features until it passes |
| `Degenerate` | A size is zero or negative, often a difference such as `width - 2.0 * wall` |
| `SelfCrossing`, `BadInset` | An outline crosses itself, or a radius or inset is larger than the shape allows |
| `TooFine` | One curve needs more than 10,000 points, or a solid more than 4,000,000 triangles. Give a coarser `Tolerance` |
| `CrossesAxis` | The profile of `revolve` reaches below x = 0, where x is the radius: [recipes.md](recipes.md#a-round-part) |
| `Mismatch`, `Folded` | The loft sections differ in their number of edges or holes, or are out of order. Use `Sheet.loft` to join drawings with different edges |
| `EdgeTooLarge` | The bevel of `extrude_beveled` does not fit the height, or is negative or too small to show |
| `TooManyPoints` | The drawing has more points than the message allows, often a grid with too many holes. Use fewer holes, or holes with fewer sides: [recipes.md](recipes.md#many-holes-at-once) |
| `FeatureError.Unclear` | Several edges or faces meet at that point. Pick a point in the middle of the one you mean |
| `DrawingError.Unclear` | Edges of a drawing lie almost on each other. Move or resize one by 0.01 mm or more |
| `FeatureError.Backwards` | The axis of a hole leaves the part at `at`. Reverse it. From the top, a hole runs along `cad.Z_AXIS.reversed()` |
| `FeatureError.Buried` | The hole's `at` point lies inside the part, or the axis runs along the surface there. Put `at` on the surface where the drill enters. For a branched pipe, an open end lies inside another arm's wall; make that arm longer. For `extrude_to`, part of the drawing starts inside the material, or where the surface comes down to it |
| `FeatureError.Missed` | The part does not reach the plane, face or tool. For `extrude_to`, part of the drawing passes beside the solid |
| `FeatureError.Hidden` | Something from the side covers part of the path of `extrude_to`. Start above it, or stop there with a height |
| `FeatureError.TooLarge` | The rounding, chamfer, or wall does not fit on the surrounding faces, or the part is too thin there. Make it smaller. With a `tolerance` that you gave, try the default first: a coarse one can be the only cause. If a rounding clearly has room, its facets may just miss: try another tolerance as the last argument, such as `cad.Tolerance.new(0.003, 4.0)?`. Put `kit.step` around the call to see which one fails. For a rounding on an inner edge between two solids that you joined, `blend` with those two solids may work instead of `union` and `fillet`: [fields.md](fields.md#smooth-joins). It does not help on outer edges. If the size of a wall or an offset is right, call `any_shell`, `any_hollow`, `any_shell_around`, or `any_offset` instead, with the same arguments. `Walled.way` in the answer says how exact it is: [fields.md](fields.md#walls-that-the-exact-way-refuses). For a branched pipe, start the arm in a wider one, make the arms longer, or use a smaller round. For a spring, make the wire lower or the coil wider |
| `FeatureError.TightBend` | A path bends tighter than its outline is wide. `along` says where, in mm from the start of the path. Bend it with the radius `least` or more, or make the outline narrower on the inside of the bend |
| `FeatureError.ShortPiece` | Two corners of a path are too close, or an outline, size, or twist stop is too close to a corner. Make the segment between them longer than `least`, move the stop, or give `Wire.bent` a smaller radius |
| `FeatureError.MeetsItself` | What follows the path runs into itself at `along` and `other`. Move these places apart, or make the outline smaller |
| `FeatureError.NoRoom`, `FeatureError.UnevenWall` | The outline is too narrow for the wall there, the wall closes a neck of it, or it changes too fast. Make the wall thinner, the outline larger or the change longer, and round sharp corners of the path |
| `FeatureError.CoilsTouch` | The spring coils are too close. Make the spring longer, or use fewer turns or thinner wire, until the pitch is `least` or more |
| `FeatureError.BadEdge` | These edges cannot be worked on together. Do the inner edges first, use one radius per corner, and see [features.md](features.md#edges) |
| `FeatureError.Bulges` | A smooth loft or `sweep_between` swells, dips, or runs past its sections by `by` mm at the place it names. Add a section there, allow it with `bulge`, or for a sweep use `.Straight` or `.Eased` |
| `FreeformError.X` | A smooth surface folds, crosses itself or bends too tightly for its wall. The message names the place, and see [freeform.md](freeform.md#what-is-refused) |
| `DetailError.X` | A text, grip or texture does not fit on its face. See [surface-detail.md](surface-detail.md#what-is-refused) |
| `FrameError.X` | The message names the bar or the point by its number in the list, from 0. `PassesPoint` wants a bar in two pieces, `Apart` and `CutOff` a frame that hangs together or `apart: true`. See [features.md](features.md#frames-and-trusses) |
| `ImplicitError.Apart` | `blend` needs two solids that overlap or touch. Let them reach into each other |
| `ImplicitError.TooThin` | From `any_shell` and the calls like it, the hollow, an open face or what is left of a shrunk part is too narrow for the cells of the grid. Pass smaller ones, as in `cad.any_hollow(part, 7.0, cad.Tolerance.standard(), .Some(0.5))`, or a thinner wall |
| `ImplicitError.BadSampling` | The size of a cell is below 0.01 mm, above half of the wall for `any_shell` and the calls like it, or above a quarter of the radius for `blend` |
| `ImplicitError.Feature(X)` | The exact way failed with `FeatureError.X`, and a grid does not help. See the row of X. `Feature(NotFlat)` comes from `blend`: one of the faces that should stay free is curved. Name flat ones only |
| `ImplicitError.TooManySamples` | The grid gets too large. Pass larger cells, or work on a smaller piece. For `blend`, only cells near the seam count, but the box around it has a limit too. `any_shell` and the calls like it have already tried cells of half the wall, so make the wall thicker, or cut the part in pieces |
| `JointError.TooSmall`, `JointError.TooLarge` | The message names the size of the joint, and the least or most that works |
| `LapError.X` | A tongue along a wall does not fit there. The message names the place, and see [joints.md](joints.md#a-tongue-along-a-bent-wall) |
| `JointError.TooMuchStrain` | The snap fit would break. Make its beam longer or thinner, or let it grip less |
| `JointFault.X` | The halves do not go together, move or hold, often because your own part is in the way. See [joints.md](joints.md#what-is-checked) |
| `SimplifyError.Unproven` | `with_fewer_triangles` could not prove that the surface stays within your allowed distance. Try another distance, or keep the solid as is |
| `Nothing` | A cut removed everything, or two shapes do not meet. Check positions |
| `Shape(InsideOut)` from `shell`, `hollow`, `shell_around`, or `offset` | The pieces of the wall do not fit together. Call `any_shell` or its counterpart instead |
| `Tangled`, `Touching`, `TouchingSurfaces`, `FoldedTriangles` | Two surfaces nearly or just touch. Move or resize one by 0.01 mm or more so they clearly overlap or clearly stay apart. If it comes from `shell`, `hollow`, `shell_around`, or `offset`, or from writing their result to a file, call `any_shell` or its counterpart instead |
| `DrawingError.Touching`, `DrawingError.Unclear` | Two outlines meet in one corner or nearly lie on each other at the place in the message. Move one by 0.01 mm or more, or use `cut_parts` instead of `cut` |
| `FAIL bodies` | Solids that should be one do not overlap. Let them reach into each other |
| `FAIL body-gap`, `WARN first-layer` | Two bodies of a part that prints in one piece may stick together. The message gives both bodies, the gap, and the place. Move them apart there, or bevel their edges on the bed |
| `FAIL closed`, `FAIL crossing` | Surfaces touch along an edge, or a wall is thinner than the file can hold. The message gives the place |
| `FAIL contact` | The part stands on a point or an edge. Turn it with `print` |
| `FAIL overlap`, `FAIL clearance` | Two parts interfere, or their gap does not match the required size. The message gives the place. Inspect it with `--zoom` |
| `FAIL overlap ... body` | Two bodies of a part share material. Cut one out of the other, see [models.md](models.md#several-filaments) |
| `WARN body-width` | A wall, rib or stroke is hardly wider than a line of a 0.4 mm nozzle, so the slicer may leave it out without a message. Make it thicker, or the letters larger or bolder. For a thin wall that you want, set `least_width` to its width |
| `FAIL movement` | Two parts meet while they move. The message has the angle or travel, the place and the depth. Move them apart there, or check the axis that you gave |
| `FAIL rest ... to climb` | The parts settle lower than modeled, and one hits an obstacle there. Reduce the gaps below it, lower what is in its way, or give it more room. The message reports how far each part sinks |
| `FAIL rest ... falls off` | Nothing is under a loose part. Name what keeps it with `holds` or `joins`, or the design lets it fall out |
| `... are one because of a press fit or `joins`, and yet they move against each other` | Give both parts the same moves. If they are meant to slip, name them with `touches` |
| `nothing is proven from ...` | Two parts slide along each other with almost no gap. Leave a gap, or name them with `touches` if they are modeled in contact |
| `FAIL movement ... They may touch in ..., but share more than that` | `touches` allows contact, not interference. Move or shorten what is in the way |
| `FAIL play ... until it meets` | Another part is in the way. The message has the distance, the part and the place. Make room there, name parts that go along in `with`, or those that come off first in `without` |
| `FAIL play ... and then it is free` | Nothing retains the part. Add a stop, or ask for `.Free` if it is meant to come out |
| `FAIL bed` | Turn the part with `print`, make it smaller, or cut it with `split`. A bed of another size goes into the printer profile |
| `WARN hollows` | A sealed cavity, often a cut that does not reach the outside. The message gives its size and place |
| `the model needs this file, and it does not exist` | `folder` in `impl kit.Model` is relative to where the program runs, which is the folder of your designs. So it is `"bitstand"` there |
| `propagate it with expr? (adding fails { cad.X } to the signature)` | Add `cad.X` after `fails` in both your function and `build` |
| `this call needs kit.Builder` | Name your layer beside `std.tasks.PoolTasks`: `provide { std.tasks.PoolTasks, Build }` |
| `source was superseded by a newer owner` | Two Blood commands used one cache at the same time, and the older one gave up. Nothing is wrong with your program: run it again. The commands of `bloodcad.sh` wait for each other instead. When you call `blood` yourself, run one at a time, or give each a cache of its own with `--db FOLDER` |
| `its files have or had ..., and this version lists ...` | You renamed, removed or moved a part. An OrcaSlicer project that loads these files again would mix them up. If no project uses them yet, add `--fresh`. Otherwise keep the names and the order, and put new parts last |
| `... changed while this ran` | Somebody saved the design, `printer.json` or the file of sizes during `ready`, so the tests and the files may come from different versions. Run it again |
| `The plate has nothing to slice` from OrcaSlicer's own command line | An STL file around the origin with `--arrange 0`: [orcaslicer.md](orcaslicer.md#from-the-command-line) |
| `returned error unknown (tag N)` in a test | A `?` in the test failed. [models.md](models.md#test) says how to see with what |
| `rejected type_mismatch: build` | `build` must take `chosen: kit.Chosen, printer: kit.Printer`, and its `fails` clause can only include errors listed by `blood show kit.Builder` |

`./bloodcad.sh blood show cad.ShapeError` explains the rest. To find a fault that has a place, mark
it: `./bloodcad.sh view part.stl --point 10,0,5 --zoom 10,0,5,8 -o out/place.png`.

## Without `kit`

A standalone program can use `cad` alone, as `examples/bracket/` and `examples/label/` do.
Run `check` yourself in that case, since nothing else checks the output. In a clone of this repository, such as the folder
`bloodcad` of your designs:

```sh
cd bloodcad
. scripts/env.sh                # finds the compiler, in this shell only
mkdir -p build
blood build check.main --release -o build/check
blood build bracket.main --dev -o build/bracket
build/bracket                   # writes bracket.stl
build/check bracket.stl         # exit status 1 if the mesh is open or crosses itself
cd ..
./bloodcad.sh view bloodcad/bracket.stl --overhangs -o out/bracket.png
```

OrcaSlicer opens STL files as well.

## A new version of an old part

To see what is different from an STL file that you already have:

```sh
build/check over bloodcad/bracket.stl old-bracket.stl   # add 0.1 for exit status 1 above 0.1 mm
```

It turns and moves the first part until most of the two surfaces coincide, so the files need not share an origin or a way up.
Then it tells how much of them is the same, and the largest distance both ways with its place in the second file. What the new part
has on top shows from first to second, and what it has lost from second to first. Only quarter turns are tried. Without `over`, `check`
moves nothing, and needs the limit.

## By hand

What `new` writes is an ordinary Blood workspace, so you can also use the compiler in it, or add packages of your own:

| | |
| --- | --- |
| `bitstand/` | Your design: `main.blood`, `package.blood`, and after `ready` the files in `print/` |
| `bloodcad.pin` | The commit of BloodCAD that your designs are made for. Commit it: a fresh clone of your folder fetches the same one again |
| `bloodcad/` | BloodCAD at that commit. Git ignores it, and `update` refuses to move it over changes of yours |
| `workspace.blood`, `package.lock` | Your designs and the packages of BloodCAD, side by side |
| `out/`, `build/` | Trials and programs. Delete them whenever you like, unless you saved an OrcaSlicer project in `out/` |

An error in one design stops the builds of all others in the folder, and a package with no source files fails with
`matched no files`. Finish a design, or take it out of `workspace.blood`, before you go on with the next one. After you
delete a design, take its name out of that line too and run `./bloodcad.sh blood pkg lock`.

## Set up

Only for work in a clone of this repository, such as a change to BloodCAD itself, which starts with [design.md](design.md):

```sh
sudo bloodcad/scripts/setup-ubuntu.sh   # compiler, linker and npm, for Ubuntu 24.04 or 26.04
bloodcad/scripts/setup-blood.sh         # Blood 0.0.19
. bloodcad/scripts/env.sh               # puts Blood on the PATH, in this shell only
```

Without `env.sh`, `blood` is not found, so load it again in every new shell.

## Known limits

- Curves are flat facets within 0.01 mm, or [finer](recipes.md#finer-curves) if you ask. A STEP file has the same flat facets, see [step.md](step.md).
- `fillet` and `chamfer` refuse corners where edges of different sizes meet.
  [features.md](features.md) lists the limits of each feature. `blend` rounds the seam between any two solids, see [fields.md](fields.md#smooth-joins).
- `shell` and `offset` refuse some parts, such as pipes from a circle to a long oval. `any_shell` and
  `any_offset` build those on a grid and say how far off they are.
- The checks only inspect geometry. They know nothing about strength, the force of a spring or whether a fit works after
  printing. `check` prints the thinnest wall found by `cad.Solid.thinnest`. It judges only walls and
  strokes that are too thin seen from above, not thin floors or lids.
- Nothing made with BloodCAD has been printed yet.
