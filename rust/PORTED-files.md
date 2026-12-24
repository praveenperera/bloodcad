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
| `cad/stl` | `files/src/stl.rs`, `files/src/part_name.rs`, `kernel/src/file_mesh.rs` | same. The binary writer is `FileMesh::to_stl` |
| `cad/obj` | `files/src/obj.rs`, `kernel/src/flat_face.rs` | same |
| `cad/color` | `kernel/src/paint.rs` | same |
| `cad/glb`, `cad/glb_scene` | `files/src/glb.rs`, `files/src/glb/*`, `files/src/colored.rs` | changed, see below |
| `files/svg`, `files/svg_path` | `files/src/svg.rs`, `files/src/svg/*` | same shapes, changed refusals |
| `files/xml_walk` | `files/src/xml.rs` | changed, see below |
| `files/threemf` | `files/src/threemf.rs`, `files/src/threemf/*` | changed, see below |
| `files/height_map` | `files/src/picture.rs` | same. It gives rows of numbers, and the type `HeightMap` comes with textures |
| `files/step`, `files/step_text`, `files/step_faces` | `files/src/step/write.rs`, `files/src/step/lines.rs`, `files/src/step/flat.rs`, `files/src/step/flat/*` | same bytes, see "STEP files" |
| `files/step_read`, `step_book`, `step_draw`, `step_spline`, `step_tree` | none yet | next |

Models use these through `bloodcad`: `MeshFile`, `ScannedPart`, `DrawingFile`, `FileOutline`, `HeightPicture`, `Painted`,
`write_obj`, `write_stl_text`, `write_step`, `StepAssembly` and `WrittenStep`. [docs/files.md](docs/files.md) and
[docs/step.md](docs/step.md) show them.

### STEP files

`stress digest steps all 1 700` writes 30,870 files with unions, cuts, hollows, painted parts and assemblies. Both engines give the
same bytes for all of them, and refuse the same 292 solids at the same places. Of 11,490 more, from seed 5000 on, one differs in the
order of its faces: the body touches itself along an edge, and there Blood goes on over the wrong one of the two faces across. The short form for very large parts gives the same
bytes too, for 8,790 files.

- **An assembly is a `StepGroup`**, a tree of parts and groups. `AssemblyNode` of Blood is not ported yet. Where it comes, a node
  with a shape and children becomes a group with both, as `an_assembly_keeps_its_groups_and_leaves_out_empty_ones` shows
- **A group with nothing but one part that stays in its place is written as that part**, also at the top of an assembly. Blood does
  this for lists of parts only
- **Where a body touches itself along an edge**, the face across is the one that the solid knows. Blood takes the last of the two

### Changed on purpose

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

### Tests of Blood that wait

- `a color on half a face changes nothing but the color` compares a simplified solid too, which the kernel cannot make yet
