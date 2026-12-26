# Files of other programs in Rust

What became of each file of the Blood engine in this area. "Same" means that both engines gave the same bits for the same
files. `stress save all 1 20000 FOLDER` writes 20,000 files in each of eight formats, one in four whole and the others cut,
changed or nested, and `stress digest files` prints what the engine found in them: every corner, triangle, curve, name,
color, slot and count, or the refusal with its place.

| Format | Files | Same | Refused for another reason or place | Only Blood reads | Only Rust reads | Different shape |
| --- | --- | --- | --- | --- | --- | --- |
| STL | 20,000 | 20,000 | 0 | 0 | 0 | 0 |
| STL as text | 20,000 | 20,000 | 0 | 0 | 0 | 0 |
| OBJ | 20,000 | 20,000 | 0 | 0 | 0 | 0 |
| DXF | 20,000 | 19,999 | 1 | 0 | 0 | 0 |
| SVG | 20,000 | 19,458 | 504 | 38 | 0 | 0 |
| GLB | 20,000 | 19,955 | 33 | 12 | 0 | 0 |
| 3MF | 20,000 | 19,477 | 448 | 8 | 67 | 0 |
| PNG as heights | 20,000 | 20,000 | 0 | 0 | 0 | 0 |

`stress files all 1 20000` judges the same files in Rust alone. Every whole file gives the volume or area that was known before
it was written, and no damaged one stops the reader. The files that only one engine reads are listed under "Changed on
purpose".

## Flat files, meshes, colors and heights

`crates/files` holds the formats, in plain numbers. The kernel holds what works on shapes and knows no format.

| Blood | Rust | State |
| --- | --- | --- |
| `cad/import` | `files/src/{error,text,mesh,unit}.rs`, `kernel/src/{solid/bodies,mesh,in_file}.rs` | same |
| `cad/import_outline` | `kernel/src/path/chain.rs`, `files/src/outline.rs` | same |
| `cad/dxf` | `files/src/dxf.rs`, `files/src/dxf/*` | same |
| `cad/stl` | `files/src/stl.rs`, `files/src/part_name.rs`, `kernel/src/file_mesh.rs`, `kernel/src/in_file/joined.rs` | changed, see below. The binary writer is `FileMesh::to_stl` |
| `cad/obj` | `files/src/obj.rs`, `kernel/src/flat_face.rs` | changed as `cad/stl` |
| `cad/color` | `kernel/src/paint.rs` | same |
| `cad/glb`, `cad/glb_scene` | `files/src/glb.rs`, `files/src/glb/*`, `files/src/colored.rs` | changed, see below |
| `files/svg`, `files/svg_path` | `files/src/svg.rs`, `files/src/svg/*` | same shapes, changed refusals |
| `files/xml_walk` | `files/src/xml.rs` | changed, see below |
| `files/threemf` | `files/src/threemf.rs`, `files/src/threemf/*` | changed, see below |
| `files/height_map` | `files/src/picture.rs` | same. It gives rows of numbers, and the type `HeightMap` comes with textures |
| `files/step`, `files/step_text`, `files/step_faces` | `files/src/step/write.rs`, `files/src/step/lines.rs`, `files/src/step/flat.rs`, `files/src/step/flat/*` | same bytes, see "Writing STEP files" |
| `files/step_read`, `step_book`, `step_draw`, `step_spline`, `step_tree` | `files/src/step/read.rs`, `files/src/step/read/*`, `kernel/src/trimmed/simplest.rs` | same shapes, see "Reading STEP files" |
| `step/listing` and its parts | `files/src/step/list.rs`, `files/src/step/list/*` | same text but for better rows, see "The listing" |
| `step/main` | none | the commands belong to `cli` |
| `steps/` | left out | It runs other programs with a limit on their time, and has nothing to do with STEP files |

Models use these through `feruscad`: `MeshFile`, `ScannedPart`, `DrawingFile`, `FileOutline`, `HeightPicture`, `Painted`,
`write_obj`, `write_stl_text`, `write_step`, `StepAssembly`, `WrittenStep`, `StepFile` and `StepBody`. [docs/files.md](docs/files.md) and
[docs/step.md](docs/step.md) show them.

### Writing STEP files

`stress digest steps all 1 1500` writes 66,261 files with unions, cuts, hollows, painted parts and assemblies. Both engines give the
same bytes for all but one, and refuse the same 605 solids at the same places. Of 11,490 more, from seed 5000 on, one differs too. In
both the order of the faces is another one: the body touches itself along an edge, and there Blood goes on over the wrong one of the
two faces across. The short form for very large parts gives the same bytes too, for 8,790 files.

That is `RoundFaces::Facets`, which writes every curved surface as flat facets, as Blood does.

- **An assembly is a `StepGroup`**, a tree of parts and groups. `AssemblyNode` of Blood is not ported yet. Where it comes, a node
  with a shape and children becomes a group with both, as `an_assembly_keeps_its_groups_and_leaves_out_empty_ones` shows
- **A verified design gives its parts as a `StepAssembly`**, with their places and colors. Blood has no such call. Copies of one shape are
  found by their points and triangles, and each keeps its name in the file
- **A group with nothing but one part that stays in its place is written as that part**, also at the top of an assembly. Blood does
  this for lists of parts only
- **Where a body touches itself along an edge**, the face across is the one that the solid knows. Blood takes the last of the two

### Exact round faces in a STEP file

New here: `RoundFaces::Exact`, which `StepAssembly` and `write_step` use, writes cylinders, cones, balls and rings as one exact face
each. Blood has only flat faces in its files, so a CAD program cannot read a diameter from them. `CurvedFaces` counts both kinds.

- **From facets back to edges.** The solid keeps the surface of each facet. The writer joins facets to faces, finds the exact curve
  between each two of them, and moves the corners onto it: a line, a circle, an ellipse or a hyperbola, or a cubic spline that is
  within 0.00000005 mm of both surfaces where two round ones cross
- **The kernel proves the result.** `TrimmedBody::to_solid` makes a solid of the exact body as a reader does, and it has to have the
  volume, the shells and the tunnels of the part. Flat faces also pass the proof of the flat form
- **A face that does not fit stays facets**, and the others stay exact: a wall along a drawn curve, a hole that touches another edge
  or comes within 0.0002 mm of one, or an arc that goes past the edge beside it, which its facets did not. The last one was found by
  reading random files with finer facets
- **Refusals stay the same**, since the flat form is made first
- A file above 45 MB gets the short form with facets

Of the exact files of 160 random parts, both engines read all, and list the same sizes but for the better rows below. Open CASCADE
finds all of them valid, with the same volumes to 0.0004 mm times the area.

`stress exact all 2001 400` reads the files of 1,600 parts again and holds them against the part:

| Parts | Exact round faces | As facets | Farthest from their surface | Wrong |
| --- | --- | --- | --- | --- |
| drilled | 3,142 | 474 in 45 parts | 0.000000000001 mm | 0 |
| milled | 2,303 | 13 in 4 parts, and 728 along drawn curves | the same | 0 |
| turned | 1,581 | 78 in 14 parts | the same | 0 |
| mixed | 2,327 | 219 in 28 parts, and 262 along drawn curves | the same | 0 |

One turned part is a film of slivers thinner than 0.00002 mm. Its file has only flat faces and Open CASCADE reads it with the right
volume, and our own reader refuses it with the place, as it takes such slivers away.

### Reading STEP files

`stress files step` writes random bodies as other programs do, with splines, turned and pulled curves, assemblies, units and notes, one
file in four whole and the others cut, changed or nested. The shape is known by formulas, so the judge does not depend on the reader.
**Of 40,000 files none was read wrong, stopped the reader or took more than its time**, and 15,891 damaged ones were refused.

`stress digest files step` compares both engines:

| Files | Same | Free surfaces with other triangles | Refused for another reason or line | Only Blood reads | Only Rust reads |
| --- | --- | --- | --- | --- | --- |
| 10,000 | 9,022 | 948 | 11 | 15 | 0 |

The other 4 differ in the last digit of a gap, in a name of thousands of letters, or in the box of a body that neither can read. The free surfaces follow the better rules of
[PORTED-fields.md](PORTED-fields.md), and all bodies between plain faces are the same bit for bit.

Changed on purpose:

- **A unit is there or it is not.** `StepModel::unit` is `None` when no body has one, and a body without a unit is a fault, never taken
  as millimeters. A length has to be a length in SI, and a prefix on an angle is refused. These are most of the files that only Blood reads
- **Every fault names the line** of the record, also the ones of a single body
- **Limits come before memory**: bytes, values, depth, faces and places, words of up to 128 letters, 100,000 different words, and a budget for records that name
  each other over and over (`Repeated`). Names are cut at 200 letters, and a list of unknown surfaces after 8 kinds
- **Signs beyond ASCII that old programs write as `\S\` are read** as ISO 8859-1, where Blood leaves them out. One of another part of that
  norm is shown as `�`. Where the letter or the digits behind `\S\` or `\X\` are missing, the name ends there, and Blood goes on into the next
  field
- **A cone with a radius of more than 1 km, and an angle whose unit is no number, are refused.** Blood takes the first for a body with a
  broken outline
- **A direction whose length is beyond all numbers is refused.** Blood divides by it and gets no direction, which it takes for one that the
  file leaves out, so a part can stand turned the wrong way
- **Bodies written as nothing but their surface have their color**, and so have faces and shells behind an `ORIENTED_CLOSED_SHELL`. Blood gives
  them none. The color of a surface counts before that of the model it is in, and both before those of the faces
- **Whether a body was read is a `Result`** with its shape, so `off` cannot be asked of a body that has none

### The listing

The listing of the same random files is the same text in both engines, but for these changes:

- **Holes, shafts and flats come from the engine's own finder**, which models use too, and not from a second one. Two flush faces count
  as one, a groove all around parts a shaft, a slot that is open at an edge is a slot and not half of a hole, and a hole with a chamfer
  says so
- **How far around a hole goes is measured on its circle**, not counted in facets: 219 of 360 degrees where Blood says 225
- A damaged record is told in words with its line, and not as the name of an error in the code
- A body is asked for with `find_body`, which gives a number that is right, or says which bodies there are

### Changed on purpose in the other formats

- **A fault has a place wherever there is one**: the line, the triangle, or the list and number of a GLB entry, and the file
  inside of a 3MF archive. Blood leaves it out for faults of a shape and for missing files. A tag without its end is named by the line
  that it starts in, and Blood names the line where the next one comes
- **The result says who set the scale**: the file, the caller, or nobody. Blood takes a drawing without a unit as millimeters
  and does not say so
- **XML is held to its rules**: one outermost element with no words beside it, no unknown reference and no control character in any
  attribute, also in one that nobody reads, and nothing but the declarations of XML behind `<!`. At most 256 attributes on one
  element, since finding doubled ones takes time that grows with the square. Names that the top of a file declares may
  stand where nobody reads them, as Illustrator writes them. These are the 38 SVG files and the 8 3MF files that only Blood reads
- **GLB files with a doubled key in one entry are refused**, as nobody can tell which one counts. Blood takes one of them. These are
  the 12 files that only Blood reads
- **An archive is judged by its directory and the checksums of its files.** Blood also refuses one whose entries repeat
  something else than the directory says. All 67 files that only Rust reads are of this kind, and their contents are whole
- **More of a 3MF file is refused**: doubled color lists, a color without a value, which Blood takes as black, points, triangles and
  components outside of an object, and names in the archive that differ only in capitals
- **More limits**: 100,000 files in an archive, 100,000 references to objects in a model file, and 512 MB unpacked over all
  files together instead of for each

- **Hidden shapes of an SVG are counted**, and so are clips and masks, whose shapes stay whole. Blood says nothing about them
- **A scale beyond any use says so.** Blood calls it a transform that flattens the shape
- **Text STL and OBJ leave out a triangle that rounding takes away**, as the printed files of a part always did. Its neighbors meet
  where it was, so the surface stays closed. Blood refuses the solid. A solid that rounding takes away or presses flat, one that comes
  to touch itself and one with a flat triangle are still refused. All files of a part are now rounded and joined at one place, `join_in_file`
- **Heights of 16 bits count in full**, in 65,536 steps. Blood takes the upper 8
- **A picture of a single row or column is refused as too small** before anything is unpacked. A long one was called too large
- **Transforms of a 3MF file are checked as one** with those around them. Blood checks each by itself, so many small steps can flatten a part
  or make it larger than anything
- **A corner of a 3MF file that is out of reach is refused** also where its triangle covers nothing. Blood leaves the triangle out first and
  does not look at its corners
- **A color in a 3MF file that is in no list among the resources gives no color.** Blood adds it to the list before
- **The unit of an SVG path is larger than zero.** Blood turns the drawing around when it is not
- **More limits**: 4,000,000 entities in a DXF file, and 100,000 objects, color lists and names in a 3MF file, also when they say nothing.
  An ellipse in a DXF file whose ends are too far apart for a number is refused, and Blood makes it whole

The table above was counted before these last ones. Since then, 5,000 SVG files differ in the same ways, and in 12 because of hidden
shapes and large scales. `stress files png` holds the finer heights against the ones that were written

### Crates

An own parser had to be as strict and would be code to look after. Each of these is kept up by many users, and the limits stand
around it:

| Crate | For | Why, and how the limits hold |
| --- | --- | --- |
| `quick-xml` | SVG, 3MF | It reads from borrowed text piece by piece, so depth and counts are checked before anything is kept. It lets some broken XML pass, which `files/src/xml.rs` refuses |
| `serde_json` | GLB | Entries are kept as raw text until something asks for them, so a large list costs no memory, and deep nesting is refused |
| `zip`, with deflate only | 3MF | The engine writes with it already. The directory is counted before the crate reads it, and each file is unpacked through a reader that stops at the limit |
| `png` | heights | It has its own limit on memory, and the size of the picture is checked before a pixel is read |

DXF, OBJ and STL are lines and records of numbers, for which the crates do less than is needed here: they drop what they do not
know without a word and give no lines. So these three readers are ours, as in Blood.

So is the one for STEP. `step-io` 0.4 covers much of the format, but it calls itself experimental, brings 250,000 lines and repairs what
it reads, where a part to measure needs a refusal. `ruststep` 0.4 has no limit on depth or size, and its last version is from 2024. Our
reader of records has 320 lines and gives a line for every fault. A second look is worth it when `step-io` settles
