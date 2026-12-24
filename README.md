# BloodCAD

**Parametric CAD for 3D printing, designed for AI agents.**

Describe a part to an agent, then refine its dimensions in a
[Blood](https://github.com/anomalyco/blood) program. BloodCAD builds the solid
with its own geometry kernel, written in Blood using only the standard
library. Export an STL for OrcaSlicer, where you can adjust orientation, walls,
infill and supports before printing.

BloodCAD is early. Names still change, and nothing made with it has been printed
yet. It works on triangle meshes: curves become flat facets, within 0.01 mm
unless you ask for something else. There are no exact curved solids, and a STEP
file has the same flat facets. The roadmap focuses on the [brepjs](https://github.com/andymai/brepjs)
features needed to design, check and export printable parts.

**Agents start with [docs/agents.md](docs/agents.md)**, a short page that leads to the one page that is enough for most
parts, and to a command that looks up the rest.

This wall bracket has a rounded inside corner, two countersunk screw holes and
a chamfer. It is in `examples/bracket/`:

```blood
fn bracket(width: f64, screw: f64) -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    let side = cad.Path.start(cad.v2(0.0, 0.0))?
    side.line_to(cad.v2(40.0, 0.0))?
    side.line_to(cad.v2(40.0, 5.0))?
    side.line_to(cad.v2(11.0, 5.0))?
    side.tangent_arc_to(cad.v2(5.0, 11.0))?
    side.line_to(cad.v2(5.0, 50.0))?
    side.line_to(cad.v2(0.0, 50.0))?
    let body = cad.extrude(cad.Profile.new(cad.Path.close(move side)?)?, width)?
    for height in [22.0f64, 40.0] {
        let hole = cad.cylinder(screw / 2.0, 7.0, .{ at: cad.v3(-1.0, height, width / 2.0), axis: cad.X_AXIS })?
        // the head widens up to the surface and a hair past it, so the cut leaves no skin
        let head = cad.cone(screw / 2.0, screw, screw / 2.0, .{
            at: cad.v3(5.01 - screw / 2.0, height, width / 2.0), axis: cad.X_AXIS,
        })?
        body = cad.cut(cad.cut(body, hole)?, head)?
    }
    // the upper edge at the front, which passes this point
    cad.chamfer(body, body.edges_at([cad.v3(40.0, 5.0, width / 2.0)])?, .Even(1.0))?
}
```

```blood
let part = bracket(30.0, 4.5)?
std.sys.Fs.write_atomic("bracket.stl", part.to_stl()?)?
```

A `cad.Solid` is always closed. Any step that cannot produce one fails with a
specific error, such as `TooLarge` when a chamfer does not fit or `Tangled` when
a surface passes through itself. That check is not a proof, so still check the
exported file as shown below.

## Make a printable model

The `kit` package ties everything together. A model declares its dimensions with ranges and names its parts,
giving you one command that builds, checks, and exports. To start one in a folder of your own, from a box with a lid:

```sh
curl -fsSL https://raw.githubusercontent.com/praveenperera/bloodcad/master/scripts/bloodcad.sh | sh -s -- new mybox
./bloodcad.sh ready mybox         # tests, checks, pictures, and a test in OrcaSlicer
```

The first command also installs the compiler. Open `out/mybox/mybox.3mf` in OrcaSlicer to see the box. Once you change
`mybox/main.blood` into a part of your own, its files go to `mybox/print/` instead.
[docs/start.md](docs/start.md) goes on from there, for people and agents alike.

No file is written unless every part is closed, rests on the bed, has no overlaps with other parts, and meets
the clearance the model asks for. See [docs/models.md](docs/models.md).

How tightly parts fit depends on the printer. Models ask for a fit type, such as sliding, and your printer
profile turns that into millimeters. [docs/printers.md](docs/printers.md) explains how to measure yours with one small print.

## Look

The `view` command renders six views of a part in one PNG, with rulers, a
cross-section, and markers on overhangs and collisions, so an agent can see what
it made. See [docs/pictures.md](docs/pictures.md).

```sh
blood build view.main --release -o build/view
build/view bracket.stl -o bracket.png
```

## Print

The `print` package writes named parts as 3MF files: one project containing every
plate for OrcaSlicer, and one file per plate for any slicer. It takes parts from
Blood code or from a folder written by another program, and never overwrites a
file you changed. A part can have bodies in multiple filaments, such as letters
in another color. See [docs/printing.md](docs/printing.md).

Reading files returns meshes and outlines that you can turn into solids:

```blood
let parts = cad.read_stl(std.sys.Fs.read("clip.stl")?)?.to_solids()?
let logo = files.read_svg(std.sys.Fs.read("logo.svg")?)?.profiles()?
let plate = cad.extrude(logo[0], 2.0)?
```

`cad` reads STL, OBJ, DXF and GLB, and `files` reads 3MF and SVG. GLB is what 3D generators and
scan apps write. See [docs/inspect.md](docs/inspect.md#models-from-scan-apps-and-3d-generators).

To build around a motor or bearing you bought, read the STEP file of its maker. This lists its sizes, holes and shafts, and where
they are:

```sh
build/step motor.step
```

Bodies with spline faces cannot be read yet, and are named. See [docs/step.md](docs/step.md).

Writing a STEP file for a CAD program:

```blood
std.sys.Fs.write_atomic("bracket.step", files.step(part)?.bytes())?
```

Every body is one valid solid with flat faces. **Curves are flat facets in the file**: a round hole is a ring of narrow
faces, not a cylinder that a CAD program could change to another diameter. `files.step_parts` adds names, colors and
places. See [docs/step.md](docs/step.md).

## Build

You need Blood 0.0.19 and the LLD linker. The scripts pull LLD from Rust if
there is no `ld.lld` on your `PATH`. Set `BLOOD_HOME` if Blood is not in
`~/.local/opt/blood-0.0.19`. Tested on Linux x86-64 only.

```sh
. scripts/env.sh                  # finds Blood and LLD, and fetches packages once
mkdir -p build
blood build bracket.main --release -o build/bracket
blood build check.main --release -o build/check
build/bracket                     # writes bracket.stl
build/check bracket.stl           # looks for holes, crossing triangles and folds
```

Build one program at a time, since builds in the same workspace cancel each
other.

To use the library in your own package, put this repository in a folder inside
your workspace, as in `Workspace { members: ["bracket", "bloodcad/cad"] }`, and
depend on `cad` by path. `examples/bracket/package.blood` shows the dependency.
To read 3MF, SVG, PNG or STEP files or write STEP files, add `bloodcad/files` the same way and run
`blood pkg lock` once.

| Folder | Contents |
| --- | --- |
| `cad/` | The library |
| `files/` | Reads 3MF, SVG, and PNG files, and reads and writes STEP files. Needs three extra Blood packages: `xml`, `zip`, and `image` |
| `check/` | Checks and compares STL files, and measures parts against the lines of a request, with its own code |
| `step/` | Lists the sizes, holes and shafts in a STEP file |
| `print/` | Writes named parts as 3MF files, including multi-filament parts |
| `kit/` | Wraps a model's dimensions, parts, and checks behind one command |
| `guide/` | Looks up the part of the guides, or the call, that somebody asks for. `scripts/guide.sh` starts it |
| `models/starter/` | A box with a lid, to copy for a new model |
| `models/sensorbox/` | The box of [docs/quick.md](docs/quick.md), with posts, vents, a notch and letters |
| `models/nameplate/` | A plate with your text, raised, engraved or in a second color, from a font file |
| `models/duct/` | A duct from a round hose to a flat mouth around a bend, with an even wall |
| `models/calibration/` | A plate for measuring a printer's fits and allowances |
| `models/loadtest/` | Two bars and a bracket to break with a bucket of water, for [docs/break-test.md](docs/break-test.md) |
| `models/ladder/` | All 47 parts of `docs/ladder.md`, from a wall plate to a worm gearbox |
| `models/channel/` | A 615 mm curved cable channel, split into pieces that fit the bed |
| `models/crank/` | A crank that pushes a slider, with a check that it does not jam |
| `models/cardbox/` | A flat box that prints in one piece with its lid, and snaps shut |
| `models/batterybox/` | A box for 8 AA cells. Its lid prints beside it and goes onto a hinge, and a latch keeps it shut |
| `models/handle/` | A grip for a file or a scraper, a smooth surface through four ovals |
| `models/vase/` | A vase with a picture all the way around in a wall of even thickness, which a light inside shows |
| `stress/` | Stress-tests Booleans and drawings on random hard shapes, plus gears and joints across many sizes |
| `view/` | Draws pictures of parts |
| `examples/bracket/` | The part above |
| `examples/bassinet/` | A doll bassinet on two leg frames that plug into its floor, a full model through `kit` |
| `examples/label/` | A raised and an engraved sign that a 0.4 mm nozzle can draw |
| `examples/measure/` | Size, volume, thinnest wall and narrowest gap of an STL file |
| `examples/knob/` | A knob with a diamond grip and a name around it |
| `fonts/inter/` | A small font for the examples and the tests, under its own license |
| `docs/agents.md` | Where agents start. [docs/topics.md](docs/topics.md) lists all other pages by task, and `scripts/guide.sh` prints the part of them that answers a question |
| `docs/models.md` | How to make a model |
| `docs/facts.md` | How to compare a file with the numbers of a request, one line for each |
| `docs/blood.md` | Common pitfalls when writing Blood for the first time |
| `docs/printers.md` | Fits, allowances and how to measure a printer |
| `docs/break-test.md` | How to find out what your prints break at, with a bucket and a kitchen scale |
| `docs/printing.md` | The printable files |
| `docs/design.md` | How the library is built, for contributors |
| `docs/drawings.md` | Curves, drawings and what to make of them, with an example |
| `docs/mechanisms.md` | Assemblies, mates, gears and motion, with an example |
| `docs/joints.md` | Hinges, snap fits, latches and pockets for bought parts, and how they print |
| `docs/text.md` | Labels: sizes, exact heights, stroke widths, fonts and what is refused |
| `docs/freeform.md` | Smooth surfaces through points, across loops and through outlines with guides, as plates, walls and blocks |
| `docs/surface-detail.md` | Text and drawings on curved faces, grips and textures |
| `docs/kernel.md` | How far to trust the kernel: evidence, limits and speed |
| `docs/inspect.md` | How to select, measure, check, repair and color a part |
| `docs/orcaslicer.md` | What stays when you change a part you already set up in OrcaSlicer |
| `docs/fields.md` | Shapes from distances, lattices and infill: use, accuracy and limits |
| `docs/parity.md` | What works compared with brepjs, and how to add a check |
| `docs/pictures.md` | How to draw a part and read the picture |
| `docs/ladder.md` | 47 real parts, from a wall plate to a worm gearbox, to test what BloodCAD can make |
| `docs/open-test.md` | How to score any CAD tool or agent on these parts, without BloodCAD |
| `docs/everyday.md` | 16 parts asked for in plain words, to test what an agent makes of them with any CAD tool |
| `docs/strength-check.md` | How answers about strength are judged, by gmsh and CalculiX and by bars that others broke |
| `verify/` | Builds the bassinet and small models in brepjs too, and compares them |

## What it does

- Drawings from lines, arcs, ellipses, Bezier and smooth curves, with Booleans,
  offsets, rounded corners, holes and SVG text
- Sketches with rules such as lengths and angles
- Drawings on any plane or flat face, and wires in space such as a helix
- Extrude with twist and taper, revolve, loft, and sweep along a path or helix
- Smooth surfaces through points, near a scan or pulled by control points (NURBS),
  as plates and walls of even thickness, blocks and filled solids
- Smooth patches across a loop of curves, through points and along guides
- Boxes, cylinders, cones, spheres, rings and ellipsoids
- Raised and engraved text from TTF and OTF fonts, with kerning, several lines
  and alignment
- Text and other drawings wrapped around cylinders and cones, with true lengths
  and depth, or projected onto balls and free shapes
- Straight, diagonal and diamond grips for knobs and handles
- Checks whether a nozzle can draw letters, reliefs and grips
- Union, cut and intersection, including faces that lie on each other
- Move, turn, mirror, scale and stretch
- Faces keep their number and exact surface through all of the above
- Round and chamfer edges, rims and corners, hollow out, offset, thicken, draft
- Walls and offsets of parts that the exact way refuses, on a grid, with the error in mm
- Holes, pockets, bosses, patterns, hulls, roofs, and threads with clearance. See
  [docs/features.md](docs/features.md)
- Bars between points, joined into frames and trusses
- Faces, edges and corners, found by direction, place, size, kind and neighbors
- Named features that find the same face again at every size of a model
- Shapes from distances with soft blends, gyroid and bar lattices, infill inside
  a wall, and offsets, hollowing and mesh repair on a grid
- Volume, area, bounds, inertia, and the gap, contact or overlap between parts
- Checks before a print: bed, first layer, overhangs, thin walls, narrow gaps and
  separate bodies
- Repair of imported meshes, with a report of every change
- Colors and tags on faces, kept through moves and Booleans
- Assemblies of named parts, mates that place them, and a check that they keep
  their clearance
- Spur, helical, herringbone, ring, rack, bevel and worm gears with backlash, and
  planetary sets that also print in one piece, and step drives
- Checks that moving parts stay clear of each other in every position, not just
  some of them
- Pin hinges, also for the lid of a deep box, hinges that print in place, also between flat bars, snap fits, dovetails,
  latches, also for lids that open often, ball joints, lids, bayonets, tongues along bent walls, and pockets for
  inserts, nuts and bearings
- STL export (checked the way a slicer reads it before writing) and OBJ export
- STEP export with names, colors and places. Faces are flat, so curves are facets
- Reading the STEP files of makers with their exact holes and shafts, except for spline faces, and
  a list of the sizes in them
- Reading STL, OBJ, 3MF and GLB files as solids, with units, names, colors, filaments
  and places
- Reading outlines from DXF and SVG files to extrude or cut, keeping curves as curves.
  Damaged files are refused with the failing line number

## Checks

After `. scripts/env.sh`, `blood run tests.main` runs every check in a few minutes, and
`blood run tests.main -- kernel`, `stress`, `library`, `programs` or `ladder` only that part. It needs Node.js and npm for the
comparison with brepjs, which is only a test tool. On a fresh Ubuntu 24.04 or 26.04 machine, run `sudo scripts/setup-ubuntu.sh` followed by `scripts/setup-blood.sh`
to install what the checks need.

Small models are built in BloodCAD and in brepjs, and their meshes are
compared. Sketches with rules, overhangs and bed contact are only checked by
tests in Blood. [docs/parity.md](docs/parity.md) lists the whole API of
brepjs and how much of it works here.

In 48,000 pairs of shapes chosen to break Booleans, every result was right. In
133 of them the STL writer refused a wall or gap too thin for the file, nearly
all from a shape and its own slightly shifted copy. Across 40,000 multi-step
parts with pockets and posts flush against earlier cuts, volume, area and the
number of surfaces were right too.
[docs/kernel.md](docs/kernel.md) has the details and the other limits.

The bassinet is also built in brepjs, which has exact curves:

| | BloodCAD | brepjs |
| --- | ---: | ---: |
| Basket volume, mm³ | 279,092.0 | 279,099.8 |
| Frame volume, mm³ | 56,460.9 | 56,464.6 |
| Assembly, mm | 272.4 × 192 × 150 | 272.4 × 192 × 150 |

## License

[Apache-2.0](LICENSE)
