# Guide for agents

How to get from a description of a part to a checked file that OrcaSlicer opens.
You need this repository, Linux x86-64 and a shell. No other knowledge of BloodCAD
is assumed.

## Set up

```sh
git clone https://github.com/praveenperera/bloodcad
cd bloodcad
sudo scripts/setup-ubuntu.sh    # compiler, linker and npm, for Ubuntu 24.04 or 26.04
scripts/setup-blood.sh          # Blood 0.0.19
. scripts/env.sh                # puts Blood on the PATH
mkdir -p build
```

**Load `scripts/env.sh` in every new shell**, also when each of your commands runs in a shell of its own:
`. scripts/env.sh && blood check`. Without it, `blood` is not found.

Blood is a young language, and it is not Rust. Read three pages before you write any:
`blood guide language`, `blood guide effects`, and [the usual traps](blood.md).

To keep your parts in a folder of your own, see [In your own workspace](#in-your-own-workspace).

## The smallest full program

Start from a copy of the starter, which has the package file that you need:

```sh
cp -r models/starter models/bitstand
sed -i 's/starter/bitstand/g' models/bitstand/*.blood
rm models/bitstand/variants.json
```

Make such a copy for every program. In a package, only the `main` that `package.blood` names as its
entry can run a model. A second one fails with a message that does not say so, such as
`unsupported generics` or `cannot provide layer`.

Put this into `models/bitstand/main.blood`:

```blood
namespace bitstand

/// A block with a row of upright holes
@derive(Copy) struct Sizes { bits: u64, bit: f64, space: f64, height: f64, floor: f64 }

impl kit.Model for Sizes {
    fn id() -> str { "bitstand" }
    fn about() -> str { "a stand for drill bits" }

    fn sizes(mut d: kit.Dimensions) -> Sizes {
        Sizes {
            bits: d.count("bits", .{ default: 5, min: 1, max: 12, about: "number of holes" }),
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

- `fails` lists every kind of error that a step may have, and one that never comes does no harm: `cad.DrawingError` is
  for drawings that are combined, `cad.FeatureError` for `drill`, `fillet`, `shell`, `cut_all`, `join_all` and the rest of
  [features.md](features.md).
- A dimension may have dashes in its name, such as `"wall-thickness"`, and no underscores.
- `about` is what the person reads in the output, so write your own.

Build it, check it, and write the files with their pictures:

```sh
blood build bitstand.main --dev -o build/bitstand
build/bitstand check
build/bitstand export bits=8 --out out/bitstand
```

```
printer: no profile, so its bed, fits and allowances are defaults. Nobody has measured them on your printer
bitstand
  part stand: 109.6 x 18.95 x 25 mm, 44767.4 mm3, plate 1, thinnest wall 2 mm at (-48.0819, -2.1154, 1)
  8 checks passed
```

Give the person `out/bitstand/bitstand.3mf` for OrcaSlicer. A new size needs no new
build. Two `blood` commands in one workspace cancel each other, so run one at a time, or give each a cache of its own with
`--db FOLDER`. The first build takes about 11 seconds of processor time and later ones about 2, the first `blood test` about 15. On
a busy machine the first build has taken a minute, so give a command two minutes before you call it stuck.
When you change the program again and again and `check` takes more than a second or two, [build with
`--release`](models.md#dev-or-release). That compiles about a second longer, and `check` is three to nine times faster.

## Way of working

1. **Write down the sizes first.** Each number in the request becomes a dimension
   with a range. Choose what is missing, and tell the person what you chose. Decide
   where the origin is.
2. **Choose which side lies on the bed.** Layers part most easily from each other. Lay the
   part so that the load runs along the layers: a hook prints lying on its side, not
   standing. Weigh that against the supports it then needs. If the request does not
   decide it, tell the person which side you chose and why.
3. **Look up calls, do not guess them.** The first command lists every public call
   with one line about it, the second shows the fields and the meaning of a name.
   Both need a workspace without errors, so make the list before you write:

   ```sh
   blood map --docs 'cad.*' | grep -E '^cad/|^  pub' > build/cad.txt
   blood show cad.RoundOptions cad.Loop.polysides
   ```

4. **Build in small steps.** Get the main body through `check`, then add one feature
   at a time. It is then clear which one a refusal is about.
5. **Compare the numbers.** `check` prints the size, the volume and the thinnest wall of
   each part. Work out all three by hand, at least roughly. A volume that is off by the
   size of a hole means that the hole is missing. A circle of 90 mm may show as 89.9956 mm
   and sit 0.002 mm off center, since its flat pieces miss the outermost points. Flat sides or grooves around a part make
   the outer size smaller than the circle that you started from.

   A test at the end of `main.blood` keeps what matters. `made.solid("stand")?` is a whole part to measure, and
   `kit.faults` lists what is wrong with a set of sizes, for a size that has to be refused:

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
   blood test bitstand            # stops a test after 30 seconds. For a slow part, add --release --timeout 300
   ```

   [models.md](models.md#test) says how to test more sizes, and how to see the error behind `returned error unknown`.

   To compare an exported file with the request in numbers, copy `examples/facts`:
   [recipes.md](recipes.md#measure-a-part).
6. **Look at the pictures.** `export` writes the finished object, each plate and each
   part with a cut, here into `out/bitstand/pictures/`. Check each feature of the
   request: is it there, on the right side, the right way up, open where it should be?
   The usual cut goes through the middle and may run along a wall. Then draw one
   through the feature:

   ```sh
   blood build view.main --release -o build/view
   build/view out/bitstand/parts/stand.stl --cut z=10 -o out/stand.png
   ```

7. **Try the ends of the ranges.** Run `check` with the smallest and largest values
   that the person may want.
8. **Export**, and look at warnings. An overhang warning is a question: does that place
   print without supports, or can the part lie another way? See
   [the usual cases](recipes.md#is-this-overhang-fine). If a part needs supports, tell the
   person to switch them on in OrcaSlicer, since the exported project does not.
9. **Open the file in OrcaSlicer.** If you have Docker, this opens and slices it in
   the real program, without a window. The first run downloads about 500 MB:
   `verify/orca/check.sh out/bitstand/bitstand.3mf`.

These places cost the most tries:

- A tool that cuts has to stick out of the solid, and solids that you join have to
  overlap. Faces that only meet leave skins or separate bodies.
- Model each part where it goes in the finished object. The option `print` turns it for the
  printer. The files in `parts/` lie the way they print, those in `assembled/` where you
  modeled them.
- To draw a part from the side, use a plane. Sketch x and y follow the letters of its
  name, but `.Xz` grows toward -y. `.Front` is not the front of the part: `blood show cad.PlaneName`.

```blood
/// A door wedge from the side, 30 mm wide around y = 0
fn wedge() -> cad.Solid fails { cad.ShapeError } {
    let side = cad.Loop.polygon([cad.v2(0.0, 0.0), cad.v2(90.0, 0.0), cad.v2(90.0, 20.0), cad.v2(0.0, 2.0)])?
    side.drawing()?.on(cad.Plane.named(.Xz, -15.0)?).extrude(30.0)?
}
```

- `solid.bounds()` has the corners `low` and `high`, and `size()`. There is no `min` or `max`.
- A plain `?` hands on errors of every kind that stands after `fails`, in your function and in `build`. The compiler says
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

- Many holes, as in a grille, go into one drawing that is cut once. A loop of cuts gets slow:
  [recipes.md](recipes.md#many-holes-at-once).
- Letters, logos and parts from a file: `sizes` asks for the file with `d.file(path)`, and `build` gets
  its bytes. `models/nameplate/` is a whole model that puts any text on a plate, raised, engraved or in a second filament:
  [models.md](models.md#files-that-a-model-needs).

## Limits of the printer

For a 0.4 mm nozzle and a bed of 256 x 256 mm, 256 mm high. `kit` checks what is marked
with a star, the rest is up to you.

| | Rule |
| --- | --- |
| Walls | At least 0.8 mm, which is two lines. 1.2 mm or more if they carry a load |
| Floors and lids | At least 0.8 mm |
| Overhangs * | Up to 50° from upright prints without supports, and so do ledges up to 1 mm wide, bridges up to 20 mm, round holes on their side up to 8 mm, and rounded edges on the bed up to a radius of 5 mm, although `check` warns about them. For all others: [recipes.md](recipes.md#is-this-overhang-fine) |
| Edges in the air * | The lowest edge of a bar or link needs something below it, also when its sides are steep: [recipes.md](recipes.md#what-to-do-about-mid-air) |
| Gaps between parts * | `printer.gap(.Sliding)` and other fits give the size, and `clearance` checks it. When the person gives a number, use that and check it with `.Gap(0.2)`: [models.md](models.md#fits). For a part with several `bodies` that prints in one piece, `body-gap` checks the gaps between them by itself |
| Round holes | Come out a little small. `printer.hole(8.0)` gives the size to model for an upright hole of 8 mm |
| Letters | Strokes and gaps of at least 0.4 mm: [text.md](text.md#sizes) |
| Parts that move * | Loose parts sink until they touch, so leave room above and beside them for all the gaps below them together. `movement` checks a whole turn or slide, also with the parts sunk: [models.md](models.md#parts-that-move). `play` checks that a lid comes off, or that something stops a slider: [models.md](models.md#how-far-a-part-can-go) |
| Bed * | Each part has to fit. Several parts spread over plates by themselves: [models.md](models.md#parts). `split` cuts a larger one into pieces with pins or dovetails: [models.md](models.md#parts-larger-than-the-bed) |

The gaps, the hole allowance and the bed are defaults that nobody has measured on the
person's printer. Say so when a fit matters, and offer the calibration plate first. Its
values go into a file for `--printer`: [printers.md](printers.md).

## Which document to open

| Task | Open |
| --- | --- |
| Dimensions, also text and choices, several parts, fits, plates, variants, the report as JSON | [models.md](models.md) |
| Many holes in one cut, a honeycomb, slots, round parts, a bevel on one end, a countersunk screw hole, exact sizes, showing a number, comparing a curved surface with a formula, judging an overhang | [recipes.md](recipes.md) |
| A program that compares an exported part with the numbers of the request | `examples/facts/`, [recipes.md](recipes.md#measure-a-part) |
| Tests, and sizes that have to be refused | [models.md](models.md#test) |
| Errors of the Blood compiler, and what Blood has no word for | [blood.md](blood.md) |
| Hinges, chains and gears that print linked in one piece | [models.md](models.md#parts-that-print-linked-in-one-piece) |
| Fits, holes and the bed of the person's own printer | [printers.md](printers.md) |
| A part larger than the bed, in pieces | [models.md](models.md#parts-larger-than-the-bed), `models/channel/` |
| Anything that turns, folds or slides: hinges, cranks, drawers, ball mounts, knobs, lids that swing. Always describe how it moves, since parts that fit in the model can still jam | [models.md](models.md#parts-that-move), `models/crank/` |
| Outlines with arcs, holes, offsets, rounded corners, patterns | [drawings.md](drawings.md) |
| Rounded and beveled edges, hollow parts, holes for screws, threads, slanted sides, sweeps, lofts, patterns | [features.md](features.md) |
| Springs, bent handles, ducts and pipes with branches | [features.md](features.md#springs-handles-and-pipes-to-copy) to copy from, `models/duct/` |
| Smooth surfaces through points, outlines or a loop of curves: grips, mice, dishes, lampshades, caps, scans | [freeform.md](freeform.md), `models/handle/` |
| Lattices, infill inside a wall, smooth joins between solids, walls and offsets that `shell` and `offset` refuse | [fields.md](fields.md) |
| Sizes, wall thickness, gaps and distances in numbers, picking faces and edges, repair, a scan with too many triangles, colors | [inspect.md](inspect.md) |
| Letters and signs | [text.md](text.md), `models/nameplate/` |
| Two or more colors in one part | [models.md](models.md#several-filaments), `models/nameplate/` with `lettering=inlaid` |
| Hinges, snap fits, slides, latches, ball joints, lids with threads, and pockets for nuts, inserts and bearings | [joints.md](joints.md) |
| Examples of whole parts: plates, boxes, lids, vents, knobs, threads, snap fits, ribs, hinges, swept bars, lofts, rounded edges, channels | `models/ladder/`. Whole models with named sizes and checks: `models/starter/`, `models/nameplate/`, `models/channel/`, `models/crank/`, `models/handle/` |
| Gears, racks and worms, mates that place parts, and movements in a test | [mechanisms.md](mechanisms.md), `examples/bassinet/` |
| Logos and parts from SVG, DXF, STL, OBJ or 3MF files | [README](../README.md#print) |
| A model from a scan app or a 3D generator, as a GLB file | [inspect.md](inspect.md#models-from-scan-apps-and-3d-generators) |
| Pictures: other sides, cuts, zoom, marks | [pictures.md](pictures.md) |
| What is in the exported folder, also STL files of the parts in their finished places | [printing.md](printing.md) |
| A changed part in a project that is already set up in OrcaSlicer | [orcaslicer.md](orcaslicer.md) |
| How far to trust a result | [kernel.md](kernel.md) |
| Whether something works at all | [parity.md](parity.md) |

## What a refusal means

A refused step or a failed check writes no file. Do not work around it by dropping the check.

| Message | What to do |
| --- | --- |
| `a step gave no shape: cad.ShapeError.X. It works with bit at its default` | That dimension breaks the step. Limit its range, or make the shape follow it |
| `All dimensions have their defaults, so the model is wrong`, `It fails with all dimensions at their defaults too` | The step fails for every size, and the message cannot say which step. Take features out until it passes, or name the steps, as `soft_box` does above |
| `Degenerate` | A size is zero or negative, often a difference such as `width - 2.0 * wall` |
| `SelfCrossing`, `BadInset` | An outline crosses itself, or a radius or inset is larger than the shape allows |
| `TooFine` | One curve needs more than 10,000 points, or a solid more than 4,000,000 triangles. Give a coarser `Tolerance` |
| `CrossesAxis` | The profile of `revolve` reaches below x = 0, where x is the radius: [recipes.md](recipes.md#a-round-part) |
| `Mismatch`, `Folded` | The sections of a loft differ in their number of edges or holes, or are out of order. `Sheet.loft` joins drawings with different edges |
| `EdgeTooLarge` | The bevel of `extrude_beveled` does not fit the height, or is negative or too small to show |
| `TooManyPoints` | The drawing has more points than the message allows, often a grid with too many holes. Use fewer holes, or holes with fewer sides: [recipes.md](recipes.md#many-holes-at-once) |
| `FeatureError.Unclear` | Several edges or faces meet at the point that you gave. Take a point in the middle of the one you mean |
| `DrawingError.Unclear` | Edges of a drawing lie almost on each other. Move or resize one by 0.01 mm or more |
| `FeatureError.Backwards` | The axis of a hole leaves the part at `at`. Reverse it. From the top, a hole runs along `cad.Z_AXIS.reversed()` |
| `FeatureError.Buried` | The point `at` of a hole lies inside the part, or the axis runs along the surface there. Put `at` on the surface where the drill enters. For a pipe with branches: an open end lies inside the wall of another arm, so make its own arm longer |
| `FeatureError.TooLarge` | The rounding, chamfer or wall does not fit on the faces around it, or the part is thin there. Make it smaller. If the size of a wall or an offset is right, call `any_shell`, `any_hollow`, `any_shell_around` or `any_offset` instead, with the same arguments. `Walled.way` in the answer says how exact it is: [fields.md](fields.md#walls-that-the-exact-way-refuses). For a pipe with branches: start the arm in a wider one, make the arms longer or the round smaller. For a spring: make the wire lower or the coil wider |
| `FeatureError.TightBend` | A path bends tighter than its outline is wide. `along` says where, in mm from the start of the path. Bend it with the radius `least` or more, or make the outline narrower on the inside of the bend |
| `FeatureError.ShortPiece` | Two corners of a path are too close, or a stop of the outline, size or twist is too close to a corner. Make the piece between them longer than `least`, move the stop, or give `Wire.bent` a smaller radius |
| `FeatureError.MeetsItself` | What follows the path runs into itself at `along` and `other`. Move these places apart, or make the outline smaller |
| `FeatureError.NoRoom`, `FeatureError.UnevenWall` | The outline is too narrow for the wall there, the wall closes a neck of it, or it changes too fast. Make the wall thinner, the outline larger or the change longer, and round sharp corners of the path |
| `FeatureError.CoilsTouch` | The coils of a spring are too close. Make it longer, or take fewer turns or thinner wire, until the pitch is `least` or more |
| `FeatureError.BadEdge` | These edges cannot be worked on together. Do the inner edges first, use one radius per corner, and see [features.md](features.md#edges) |
| `FeatureError.Bulges` | A smooth loft or `sweep_between` swells, dips or runs past its sections by `by` mm at the place it names. Add a section there, allow it with `bulge`, or for a sweep take `.Straight` or `.Eased` |
| `FreeformError.X` | A smooth surface folds, crosses itself or bends too tightly for its wall. The message names the place, and see [freeform.md](freeform.md#what-is-refused) |
| `DetailError.X` | A text, grip or texture does not fit on its face. See [surface-detail.md](surface-detail.md#what-is-refused) |
| `ImplicitError.Apart` | `blend` needs two solids that overlap or touch. Let them reach into each other |
| `ImplicitError.TooThin` | From `any_shell` and the calls like it, the hollow, an open face or what is left of a shrunk part is too narrow for the cells of the grid. Pass smaller ones, as in `cad.any_hollow(part, 7.0, cad.Tolerance.standard(), .Some(0.5))`, or a thinner wall |
| `ImplicitError.BadSampling` | The size of a cell is below 0.01 mm, above half of the wall for `any_shell` and the calls like it, or above a quarter of the radius for `blend` |
| `ImplicitError.Feature(X)` | The exact way failed with `FeatureError.X`, and a grid does not help. See the row of X |
| `ImplicitError.TooManySamples` | The grid gets too large. Pass larger cells, or work on a smaller piece. `any_shell` and the calls like it have already tried cells of half the wall, so make the wall thicker, or cut the part in pieces |
| `JointError.TooSmall`, `JointError.TooLarge` | The message names the size of the joint, and the least or most that works |
| `JointError.TooMuchStrain` | The snap fit would break. Make its beam longer or thinner, or let it grip less |
| `JointFault.X` | The halves do not go together, move or hold, often because your own part is in the way. See [joints.md](joints.md#what-is-checked) |
| `SimplifyError.Unproven` | `with_fewer_triangles` could not show that the surface stays as close as you allow. Try another distance, or keep the solid as it is |
| `Nothing` | A cut removed everything, or two shapes do not meet. Check positions |
| `Shape(InsideOut)` from `shell`, `hollow`, `shell_around` or `offset` | The pieces of the wall do not fit together. Call `any_shell` or the call like it instead |
| `Tangled`, `Touching`, `TouchingSurfaces`, `FoldedTriangles` | Two surfaces nearly or just touch. Move or resize one by 0.01 mm or more, so that they clearly overlap or clearly stay apart. If it comes from `shell`, `hollow`, `shell_around` or `offset`, or from the file of what they made, call `any_shell` or the call like it instead |
| `DrawingError.Touching`, `DrawingError.Unclear` | Two outlines meet in one corner or nearly lie on each other at the place in the message. Move one by 0.01 mm or more, or take `cut_parts` instead of `cut` |
| `FAIL bodies` | Solids that should be one do not overlap. Let them reach into each other |
| `FAIL body-gap`, `WARN first-layer` | Two bodies of a part that prints in one piece may stick together. The message has both, the gap and the place. Move them apart there, or bevel their edges on the bed |
| `FAIL closed`, `FAIL crossing` | Surfaces touch along an edge, or a wall is thinner than the file can hold. The message gives the place |
| `FAIL contact` | The part stands on a point or an edge. Turn it with `print` |
| `FAIL overlap`, `FAIL clearance` | Two parts are in each other's way, or their gap has another size. Look at it with `--zoom` |
| `FAIL overlap ... body` | Two bodies of a part share material. Cut one out of the other, see [models.md](models.md#several-filaments) |
| `WARN body-width` | A stroke of one color is narrower than a line of a 0.4 mm nozzle, so the slicer may leave it out. Make the letters larger or bolder |
| `FAIL movement` | Two parts meet while they move. The message has the angle or travel, the place and the depth. Move them apart there, or check the axis that you gave |
| `FAIL rest ... to climb` | The parts rest on each other lower than you modeled them, and one hits something there. Make smaller gaps below it, lower what is in its way, or give it more room. The message says how far each part sinks |
| `FAIL rest ... falls off` | Nothing is under a loose part. Name what keeps it with `holds` or `joins`, or the design lets it fall out |
| `... are one because of a press fit or `joins`, and yet they move against each other` | Give both parts the same moves. If they are meant to slip, name them with `touches` |
| `nothing is proven from ...` | Two parts slide along each other almost without a gap. Leave one, or name them with `touches` if they are modeled in contact |
| `FAIL movement ... They may touch in ..., but share more than that` | `touches` allows contact, not a part in the way of another one. Move or shorten what is in the way |
| `FAIL play ... until it meets` | Another part is in the way. The message has the distance, the part and the place. Make room there, name parts that go along in `with`, or those that come off first in `without` |
| `FAIL play ... and then it is free` | Nothing keeps the part. Give it a stop, or ask for `.Free` if it is meant to come out |
| `FAIL bed` | Turn the part with `print`, make it smaller, or cut it with `split`. A bed of another size goes into the printer profile |
| `WARN hollows` | A sealed cavity, often a cut that does not reach the outside. The message gives its size and place |
| `the model needs this file, and it does not exist` | `folder` in `impl kit.Model` is a path from where you run the program. Run it from the folder of the repository |
| `propagate it with expr? (adding fails { cad.X } to the signature)` | Add `cad.X` after `fails`, also in `build` |
| `this call needs kit.Builder` | Name your layer beside `std.tasks.PoolTasks`: `provide { std.tasks.PoolTasks, Build }` |
| `returned error unknown (tag N)` in a test | A `?` in the test failed. [models.md](models.md#test) says how to see with what |
| `rejected type_mismatch: build` | `build` takes `chosen: kit.Chosen, printer: kit.Printer`, and after its `fails` stand only errors that `blood show kit.Builder` lists |

`blood show cad.ShapeError` explains the rest. To find a fault that has a place, mark
it: `build/view part.stl --point 10,0,5 --zoom 10,0,5,8 -o out/place.png`.

## Without `kit`

A plain program can use `cad` alone, as `examples/bracket/` and `examples/label/` do.
Check the file yourself then, since nothing else does:

```sh
blood build check.main --release -o build/check
blood build bracket.main --dev -o build/bracket
build/bracket                   # writes bracket.stl
build/check bracket.stl         # exit status 1 if the mesh is open or crosses itself
build/view bracket.stl --overhangs -o out/bracket.png
```

OrcaSlicer opens STL files as well.

## In your own workspace

Clone the repository into a folder of your workspace. Blood refuses a symbolic link there.

```sh
mkdir my-parts
cd my-parts
git clone https://github.com/praveenperera/bloodcad
cp -r bloodcad/models/starter mybox
sed -i 's/starter/mybox/g; s|"../../|"../bloodcad/|' mybox/*.blood
rm mybox/variants.json          # sizes of the starter. Write your own if you need variants
echo 'Workspace { members: ["mybox", "bloodcad/cad", "bloodcad/check", "bloodcad/print", "bloodcad/kit", "bloodcad/view", "bloodcad/examples/measure"] }' > workspace.blood
. bloodcad/scripts/env.sh
blood pkg lock                  # once
mkdir -p build
blood build mybox.main --dev -o build/mybox
build/mybox export --out out/mybox
```

Each further part is a package beside the first one. Name it in `workspace.blood` and lock again:

```sh
cp -r bloodcad/models/starter clip
sed -i 's/starter/clip/g; s|"../../|"../bloodcad/|' clip/*.blood
rm clip/variants.json
sed -i 's/"mybox"/"mybox", "clip"/' workspace.blood
blood pkg lock
blood build clip.main --dev -o build/clip
```

`view.main`, `check.main` and `measure.main` build from this folder too, with the same commands as above. `blood lint mybox`
shows only what concerns your own package. A copy of `bloodcad/examples/facts` for your measurements takes the same `sed` as
the starter, with `facts` in place of `starter`.

An error in one package stops the builds of all others in the workspace. So does a package without a source file, with
the message `matched no files`. So finish a part, or take it out of
`workspace.blood`, before you build the next one.

## Known limits

- Curves are flat facets within 0.01 mm, or [finer](recipes.md#finer-curves) if you ask. There are no STEP files.
- `fillet` and `chamfer` refuse corners between curved faces, and corners where edges of
  different sizes meet. [features.md](features.md) lists the limits of each feature.
  `blend` rounds the seam between any two solids, see [fields.md](fields.md#smooth-joins).
- `shell` and `offset` refuse some parts, such as pipes with branches. `any_shell` and
  `any_offset` build those on a grid and say how far off they are.
- The checks look at shapes. They know nothing about strength or whether a fit works after
  printing. `check` prints the thinnest wall, as `cad.Solid.thinnest` finds it, but does not judge it.
- Nothing made with BloodCAD has been printed yet.
