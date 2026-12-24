# Printable files

The `print` package writes named parts as 3MF files for OrcaSlicer and other
slicers. Any program that produces meshes can use it, either from Blood or via a folder
of files. It takes solids and points of `cad`, and depends on it.

## The files

A project with the id `box` and two plates gives:

| File | Contents |
| --- | --- |
| `box.3mf` | Every plate, for OrcaSlicer. Open this one first |
| `plate-1.3mf`, `plate-2.3mf` | One plate each, for any slicer and any bed |
| `assembly.3mf` | The finished object, to look at the fit |
| `parts/base.stl`, `parts/lid.stl` | Each part the way it prints, with its underside at z = 0 |
| `assembled/base.stl`, `assembled/lid.stl` | The same parts where they go in the finished object, to measure or to load into another program |
| `parts.json` | Which file is which part, and how it lies on its plate and in the finished object |

A `kit` model also writes `report.json` and `pictures/`, of which `overview.png` has everything in one, as [models.md](models.md) describes. Using `print` directly,
`Project.threemf_files` produces the 3MF files and `Project.parts_files` produces the rest.

A multi-body part gets one file per body, named `PART.BODY.stl`, such as `parts/sign.letters.stl`. For a file with the name of the body
alone, copy it. When a part appears more than once, each copy
gets its own files. Files in `assembled/` share the finished object's origin. `kit` rotates each part for `parts/`
and lowers it to z = 0, without centering it: x = 0 and y = 0 stay where they were.

Each part is a separate object named by its id, so you can orient it, add supports,
and set its wall count independently. Units are millimeters.

A part may ask for supports and a brim. `box.3mf` and the files of single plates carry that
as settings of the object, which OrcaSlicer takes in place of those of your process. Other slicers may
ignore them. `assembly.3mf` has none.

OrcaSlicer opens `box.3mf` as a new project without altering your chosen
printer, filament, or process settings. Slice it there and save under your own
file name. Parts using filament slots above 1 add extra filaments, as
[Several filaments](#several-filaments) explains.

OrcaSlicer spaces plates by its configured bed width, so `box.3mf` matches
printers with the project's bed size. For any other bed size, use the
single-plate files.

This was checked with OrcaSlicer 2.5.4.

## From Blood

```blood
namespace my_parts

/// A block that stands on z = 0, around the middle of the plate
fn block(width: f64, depth: f64, height: f64) -> print.Mesh fails { print.Error } {
    let (x, y) = (width / 2.0, depth / 2.0)
    let points: Vec<cad.V3> = []
    for z in [0.0f64, height] {
        for (px, py) in [(-x, -y), (x, -y), (x, y), (-x, y)] { points.push(cad.v3(px, py, z)) }
    }
    // counterclockwise seen from outside
    let triangles: [[u32; 3]; 12] = [
        [0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4],
        [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7],
    ]
    print.Mesh.new(points, triangles)?
}

fn write(folder: str, width: f64) needs { std.sys.Fs } fails { print.Error } {
    let base = print.Part.new(print.PartId.new("base")?, block(width, 40.0, 10.0)?, print.STILL, print.STILL)?
    let lid = print.Part.new(
        print.PartId.new("lid")?, block(width, 40.0, 4.0)?,
        print.Pose.turned_z(90.0)?, print.Pose.moved(0.0, 0.0, 10.0)?,
    )?
    let plates: Vec<print.Plate> = [print.Plate.new("base", [base])?, print.Plate.new("lid", [lid])?]
    let project = print.Project.new("box", print.Bed.new(256.0, 256.0)?, plates)?
    let _ = print.save(folder, project.threemf_files()?)?
}
```

`print/example/` is the same program with a command line. In a workspace of your
own, depend on `cad` and `print` by path and run `blood pkg lock` once, since `print` uses
Blood's `zip` package.

A solid of `cad` needs no list of triangles: `print.Mesh.of(solid)?` gives its mesh.

- A `Mesh` is closed, faces outward and has no flat triangles, or it is refused.
  It does not look for surfaces that cross each other. The mesh lies the way it
  prints, with its underside at z = 0.
- `Part.new` takes two places. The first puts the part on its plate, where
  x = y = 0 is the middle of the bed. It may turn around z and move sideways. The
  second puts the part in the finished object. A `Pose` only turns and moves.
- `Project.new` refuses an id that is used twice and a part that hangs over the
  bed. It does not look for parts that overlap on a plate.
- `Part.new` may take a `Material` after the places, and `Part.of_bodies` makes a
  part of several bodies. See below.
- A mesh of several solids that print linked, such as a hinge, needs their number:
  `Part.new(id, mesh, there, home, .None, 2)`. A `Body` takes `.Some(2)` after its material. The
  number goes into `parts.json`, and [`check`](#check-a-folder) compares it with the mesh.
- `part.with_helpers(print.Helpers.new(supports, brim)?)` asks the slicer for supports and a brim
  around the part. What you leave out is not in the files:

  ```blood
  let helpers = print.Helpers.new(.Some(.FromBed), .Some(.Width(4.0)))?
  let tower = print.Part.new(print.PartId.new("tower")?, mesh, print.STILL, print.STILL)?.with_helpers(helpers)
  ```
- A `print.Error` has a `kind` to match on, the part or file as its `subject`,
  and a `reason`.

## Several filaments

A `Material` is a filament slot, with a name and a color if you like. Slot 1 is the
first filament in OrcaSlicer. A part may consist of several bodies, each with its own
slot, such as a sign with letters in another color:

```blood
let plate = print.Mesh.of(cad.box(40.0, 20.0, 2.0)?)?
// the letters stand on the plate
let letters = print.Mesh.of(cad.box(10.0, 5.0, 1.0, .Corner(cad.v3(5.0, 5.0, 2.0)))?)?
let white = print.Material.new(1, .Some("White PLA"), .Some(cad.Color.hex("#F0F0F0")?))?
let red = print.Material.new(2, .Some("Red PLA"), .Some(cad.Color.hex("#C01020")?))?
let bodies: Vec<print.Body> = [
    print.Body.new(print.PartId.new("plate")?, plate, .Some(white)),
    print.Body.new(print.PartId.new("letters")?, letters, .Some(red)),
]
let sign = print.Part.of_bodies(print.PartId.new("sign")?, bodies, print.STILL, print.STILL)?
```

- Bodies stay together as one object. Each mesh is positioned in the
  part's frame, with the lowest body resting at z = 0.
- Bodies may touch, but must not overlap. For an inlay, subtract its shape from the
  base body. Any overlap thicker than 0.0009 mm fails with `Overlap`
  and its volume, as do bodies whose contact leaves overlap indeterminate.
  Thickness is the diameter of the widest ball fitting inside the overlap; in a long, thin region
  with thousands of concave edges, the search terminates early and may miss it.
- Comparing nested or interlocking bodies takes time: 200 round inlays in
  one plate take about ten seconds. Bodies estimated to take over a minute are refused
  with `TooLarge`.
- Slots run from 1 to 32. A slot must keep the same name and color across the whole project,
  or `Project.new` refuses it with `BadMaterial`.
- A body without an explicit material prints with its object's filament (slot 1 by default).

Individual faces of a body can use different filaments from the rest. Color a solid as
[inspect.md](inspect.md) shows, and pass `Body.painted` a filament for every color it uses:

```blood
let sign = solid.painted().with_color(cad.Color.hex("#F0F0F0")?).with_face_color(top, cad.Color.hex("#C01020")?)?
let body = print.Body.painted(print.PartId.new("sign")?, sign, [white, red])?
```

- A color without a filament in the list is refused with `BadMaterial`. So is a face
  without any color, unless the solid has one as a whole.
- `box.3mf` has the colors of faces as if you had painted them in OrcaSlicer, and in the
  way of the 3MF standard. `plate-1.3mf` and `assembly.3mf` have only the second one,
  so that they stay plain 3MF, and OrcaSlicer shows no colors on their faces.
- OrcaSlicer decides how deep a painted face goes. Make letters a body of their own if
  their depth matters.

OrcaSlicer reads the slots of parts and bodies from all of the files, and adds filaments
until the highest slot exists. It keeps the filaments and colors that you have, and
does not take those of the file. **After you open `box.3mf`, look at the list
of filaments, and choose the filament and the color of every added one.** They all start
as the same filament in the same color.

Names and colors are in the files the way the 3MF standard describes, as base
materials. A material without a color is not listed there. A project without materials
gives the same files as before there were any.

## From another program

Write a folder with `parts.json` and one binary STL file per part:

```json
{
  "format": "printable-parts",
  "version": 1,
  "unit": "mm",
  "model": "box",
  "bed_mm": { "width": 256, "depth": 256 },
  "parts": [
    {
      "id": "lid",
      "mesh": "parts/lid.stl",
      "sha256": "<64 lowercase hex digits of the STL file>",
      "print_transform": [0, 1, 0, -1, 0, 0, 0, 0, 1, 0, 0, 0],
      "assembly_transform": [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 10]
    }
  ],
  "plates": [{ "number": 1, "name": "lid", "parts": ["lid"] }]
}
```

Then pack it:

```sh
. scripts/env.sh
blood build pack.main --dev -o build/pack
build/pack my-parts/parts.json out/box
```

- `model` names the file with all plates, and may be left out. Without it the
  file is `project.3mf`.
- `id` and `model` have up to 64 lowercase letters, digits and single dashes, and
  start with a letter.
- `mesh` is a path inside the folder. A wrong `sha256` is refused, since it means
  that a run was cut short, so write `parts.json` last.
- A transform is the 12 numbers of a 3MF transform: where the x, y and z
  directions go, and then the move.
- `plates` alone says where a part is. Plates count from 1, and each part is on
  exactly one.
- `material` is optional: `{ "slot": 2, "name": "Red PLA", "color": "#C01020" }`,
  where `name` and `color` may be left out.
- `faces` is optional, for triangles with another filament than the rest of the mesh:
  `[{ "material": { "slot": 3, "color": "#1E90FF" }, "first": 120, "count": 40 }]`. These
  are 40 triangles from number 120 on, counted from 0 as the STL file lists them. The
  entries go up and do not overlap. With `faces`, every material needs a `color`.
- `supports` is optional: `"everywhere"`, `"from-bed"` or `"off"`. So is `brim`: `"auto"`, `"off"`, or `"width"`
  together with `brim_mm`, such as `"brim": "width", "brim_mm": 4`. Any other word is refused. They belong to the whole part, also to
  one with `bodies`.
- `pieces` is how many separate solids the mesh should have. A hinge that prints linked in one
  go has `"pieces": 2`. Take the number from the design and not from the mesh, since
  `check` compares the two to find a part that fell apart. Leaving it out means 1.
- A part of several bodies has `bodies` in place of `mesh`, `sha256`, `pieces`, `material` and
  `faces`. Each body has an `id`, `mesh`, `sha256`, and maybe a `material`, `faces` and
  `pieces`. Without `pieces`, a body here may have any number, such as the letters of a word:

  ```json
  "bodies": [
    { "id": "plate", "mesh": "parts/sign.plate.stl", "sha256": "...", "material": { "slot": 1 } },
    { "id": "letters", "mesh": "parts/sign.letters.stl", "sha256": "...", "material": { "slot": 2 } }
  ]
  ```
- `assembled_mesh` is in the files that `Project.parts_files` writes, beside each `mesh`. It names the same mesh in the
  finished object. Nothing reads it back, since `assembly_transform` says the same.
- Other fields are skipped. Sizes and volumes are measured from the mesh. The ones that
  `check` compares are listed under [Check a folder](#check-a-folder).

One project may have 36 plates, 1,000 parts and 5,000,000 triangles, with
2,000,000 in one mesh, and a part may have 1,000 bodies. `parts.json` may have 4,000,000
bytes. `Project.parts_files` writes such a folder from Blood, or fails if it would be
larger. `print.read_project` reads one.

### Check a folder

`check` verifies a parts folder using standalone code that shares nothing with `cad` or
`print`:

```sh
blood build check.main --release -o build/check
build/check parts my-parts      # exit status 1 if anything is wrong
```

It prints one line per fault, checking for:

- any part or body with open edges, self-intersections, folds, or an inverted or nested shell
  (a sealed internal cavity is neither)
- a mesh whose separate-piece count does not match `pieces`, such as
  `hinge has 2 separate pieces, and parts.json lists 1`
- bodies of one part overlapping by more than 0.001 mm (a thinner sheet or sharp edge
  may intrude into another body; `print` catches everything this finds because its threshold is
  tighter at 0.0009 mm)
- parts overlapping by more than 0.0004 mm on a plate or in the assembly, or
  touching on a plate
- any part not resting at z = 0, extending off the bed, assigned to no plate, or assigned to two
- a file that does not match its `sha256` or optional `triangles`, `volume_mm3`,
  `low_mm`, and `high_mm` fields (the first two are numbers, and the bounds are
  objects like `{ "x": 0, "y": 0, "z": 0 }`; for multi-body parts, these are the
  totals and combined bounds across all bodies)

It does not inspect `material`, `faces`, `supports` or `brim`.

## Revisions

Re-running the program updates its files. File names, part
ids, and part order stay the same as long as you preserve them.

To pull a new version into a saved OrcaSlicer project, use "Reload
from disk". Per-part settings survive, while painted supports and seams are
lost. Supports and a brim that the program has asked for since then do not arrive, so set them in the project by hand. With OrcaSlicer's "keep painting" option enabled, some paint survives
(between 2% and 83% of supports in our tests), though it can end up offset from the
feature it belonged to. [orcaslicer.md](orcaslicer.md) lists the steps and what
to check afterward.

OrcaSlicer identifies a part by its file name and list index, not
by its id. Reordering parts silently swaps shapes under existing
settings. Add new parts at the end of the last plate, and
keep each mesh's origin at the same spot on the part.

`save` never overwrites files it did not write. It records hashes of its outputs
in `.print-files.json`. If any file has been modified since, or was written by
another program, `save` refuses and leaves the folder untouched. If
writing fails mid-way, it restores the previous files. Files dropped in a new version
remain in the folder, and `save` lists them. With `.Remove` as its last argument, it deletes those that nobody
changed since, once the new ones are written.

While it writes, `save` keeps a lock on the folder. A second export into the same folder fails at once with `Busy`, says that
another one is still writing, and changes nothing. The lock goes away with the program that holds it, also when that is
stopped, so there is nothing to clean up. Some network drives know no locks, so do not export into one from two
computers at the same time.

To update several folders at once, none of them inside another, call `save_all` with their names and a function that gives the files of each. It locks all of
them, and a refusal in one keeps all of them as they are.
