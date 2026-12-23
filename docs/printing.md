# Printable files

The package `print` turns named parts into 3MF files for OrcaSlicer and other
slicers. Any program that makes meshes can use it, from Blood or through a folder
of files. It uses `cad` only to see whether bodies of one part overlap.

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

A model made with `kit` also gets `report.json` and `pictures/`, as [models.md](models.md) describes. From `print` alone, the
3MF files come from `Project.threemf_files`, and the rest from `Project.parts_files`.

A part of several bodies has a file for each, such as `parts/sign.letters.stl`. When a part appears more than once, each copy
has files of its own. The files in `assembled/` share one origin, that of the finished object. `kit` turns a part for `parts/`
and lowers it onto z = 0, but does not center it: x = 0 and y = 0 stay where they were.

Each part is an object of its own, named by its id, so you can turn it, support
it and give it its own walls. Units are millimeters.

OrcaSlicer opens `box.3mf` as a new project, and the file asks it to change no
printer, filament or process setting. Slice it there and save it under a name of
your own. Parts with a filament slot above 1 add filaments, as
[Several filaments](#several-filaments) says.

OrcaSlicer spaces plates by the width of its own bed. `box.3mf` therefore fits
printers whose bed has the size given in the project. For any other bed, use the
files with one plate.

This was checked with OrcaSlicer 2.5.4.

## From Blood

```blood
namespace my_parts

/// A block that stands on z = 0, around the middle of the plate
fn block(width: f64, depth: f64, height: f64) -> print.Mesh fails { print.Error } {
    let (x, y) = (width / 2.0, depth / 2.0)
    let points: Vec<print.Point> = []
    for z in [0.0f64, height] {
        for (px, py) in [(-x, -y), (x, -y), (x, y), (-x, y)] { points.push(print.Point { x: px, y: py, z }) }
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
own, depend on `print` by path and run `blood pkg lock` once, since `print` uses
Blood's `zip` package.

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
- A `print.Error` has a `kind` to match on, the part or file as its `subject`,
  and a `reason`.

## Several filaments

A `Material` is a filament slot, with a name and a color if you like. Slot 1 is the
first filament in OrcaSlicer. A part may consist of several bodies, each with its own
slot, such as a sign with letters in another color:

```blood
let white = print.Material.new(1, .Some("White PLA"), .Some(cad.Color.hex("#F0F0F0")?))?
let red = print.Material.new(2, .Some("Red PLA"), .Some(cad.Color.hex("#C01020")?))?
let bodies: Vec<print.Body> = [
    print.Body.new(print.PartId.new("plate")?, plate, .Some(white)),
    print.Body.new(print.PartId.new("letters")?, letters, .Some(red)),
]
let sign = print.Part.of_bodies(print.PartId.new("sign")?, bodies, print.STILL, print.STILL)?
```

- The bodies stay together as one object. Each mesh lies where it belongs in the
  part, and the lowest one stands at z = 0.
- Bodies may touch, and must not overlap. For an inlay, cut its shape out of the
  other body. A shared space thicker than 0.0009 mm is refused with the kind
  `Overlap` and its volume. So are bodies that touch in a way that leaves this open.
  Thickness is the widest ball that fits into the shared space. In a long, thin space
  with thousands of edges that bend inward, the search ends early and may miss it.
- Comparing bodies that lie inside or around each other takes time: 200 round inlays in
  one plate take about ten seconds. Bodies that would take over a minute or so are refused
  with `TooLarge`.
- Slots go from 1 to 32. A slot has the same name and color everywhere in a project,
  or `Project.new` refuses it with `BadMaterial`.
- A body without a material prints with the filament of its object, which is the first
  one if nobody changes it.

Faces of one body can have other filaments than the rest. Color a solid as
[inspect.md](inspect.md) shows, and give `Body.painted` a filament for each of its colors:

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

`check` reads such a folder with code of its own, which shares nothing with `cad` or
`print`:

```sh
blood build check.main --release -o build/check
build/check parts my-parts      # exit status 1 if anything is wrong
```

It prints a line for each fault. It looks for:

- a part or body with holes, crossings, folds, or a piece that is inside out or within
  another one. A sealed hollow is neither
- a mesh with another number of separate pieces than its `pieces`, such as
  `hinge has 2 separate pieces, and parts.json lists 1`
- bodies of one part that share a space thicker than 0.001 mm. A sheet or sharp edge that
  is thinner may go into another body. `print` refuses all that this finds, as it asks for
  slightly less, 0.0009 mm
- parts that share a space thicker than 0.0004 mm on a plate or in the finished object, or
  that touch on a plate
- a part that does not lie at z = 0, runs off the bed or is on no plate or on two
- a file that does not fit its `sha256`, or the optional `triangles`, `volume_mm3`,
  `low_mm` and `high_mm` of its part or body. The first two are numbers, and the others
  corners such as `{ "x": 0, "y": 0, "z": 0 }`. For a part with bodies, these are the
  sums and the corners of all its bodies

It does not look at `material` and `faces`.

## Revisions

Run the program again after a change and it replaces its files. File names, part
ids and the order of parts stay the same as long as you keep them.

To bring a new version into a project that you saved in OrcaSlicer, use "Reload
from disk". The settings of each part stay, but painted supports and seams are
lost. With OrcaSlicer's "keep painting" preference on, some of the paint stays,
between 2% and 83% of the supports in our tests, but it can sit beside the
feature it was meant for. [orcaslicer.md](orcaslicer.md) has the steps and what
to check afterwards.

OrcaSlicer remembers a part by the name of its file and its place in the list, not
by its id. If you change the order of the parts, one part's shape silently ends up
under another part's settings. Add a new part to the end of the last plate, and
keep the origin of a mesh in the same place on the part.

`save` never replaces work that is not its own. It keeps the hashes of what it
wrote in `.print-files.json`. If one of the files has changed since, or if
something else wrote it, `save` refuses and leaves the whole folder as it was. If
writing fails halfway, it puts the old files back. Files that a new version no
longer has stay in the folder, and `save` lists them. To fill several folders, ask
`check_save` about each one first.
