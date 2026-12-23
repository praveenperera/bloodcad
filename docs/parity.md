# Parity with brepjs

BloodCAD aims to do everything that [brepjs](https://github.com/andymai/brepjs) 20.32.3
documents for 3D printing: designing a printable part, checking that it fits and prints, and
handing it to a slicer. Everything else is listed too, but comes later. [parity.tsv](parity.tsv) has one row for every exported value, public method and
option object of that release, and says how far BloodCAD is.
[brepjs-api.tsv](brepjs-api.tsv) lists the same API with its types and import paths, read from
the type definitions of the installed npm package.

BloodCAD is written in Blood and models solids as closed meshes of flat triangles. brepjs keeps exact
curved surfaces and runs Open CASCADE. The two share no code, which makes brepjs an independent
reference. Only the checks in `verify/` use it.

`scripts/parity.sh` checks the ledger and compares BloodCAD with brepjs. `scripts/test.sh` runs
it with every other check.

## Counts

<!-- counts -->
### For 3D printing

| Area | done | partial | missing | exact-only | n/a | total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| foundation | 16 | 8 | 32 | 0 | 0 | 56 |
| curves-2d | 300 | 27 | 4 | 2 | 0 | 333 |
| solids | 129 | 20 | 38 | 0 | 0 | 187 |
| topology | 130 | 22 | 14 | 3 | 0 | 169 |
| io | 11 | 6 | 3 | 13 | 0 | 33 |
| text-projection | 14 | 1 | 1 | 0 | 0 | 16 |
| implicit | 67 | 0 | 0 | 0 | 0 | 67 |
| mechanisms | 24 | 0 | 0 | 0 | 0 | 24 |
| csg-history | 2 | 0 | 1 | 0 | 0 | 3 |
| All | 693 | 84 | 93 | 18 | 0 | 888 |

| Kind | done | partial | missing | exact-only | n/a | total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Exports | 343 | 38 | 63 | 12 | 0 | 456 |
| Methods | 261 | 19 | 6 | 1 | 0 | 287 |
| Option objects | 89 | 27 | 24 | 5 | 0 | 145 |
| All | 693 | 84 | 93 | 18 | 0 | 888 |

### Everything else

| Area | done | partial | missing | exact-only | n/a | total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| foundation | 0 | 0 | 3 | 0 | 115 | 118 |
| curves-2d | 1 | 0 | 23 | 0 | 0 | 24 |
| solids | 0 | 0 | 4 | 0 | 20 | 24 |
| topology | 0 | 0 | 31 | 0 | 5 | 36 |
| io | 0 | 0 | 24 | 2 | 8 | 34 |
| text-projection | 0 | 0 | 7 | 0 | 0 | 7 |
| implicit | 0 | 0 | 0 | 0 | 4 | 4 |
| mechanisms | 0 | 0 | 33 | 0 | 0 | 33 |
| csg-history | 0 | 0 | 120 | 0 | 0 | 120 |
| All | 1 | 0 | 245 | 2 | 152 | 400 |
<!-- end of counts -->

## The ledger

| Column | Contents |
| --- | --- |
| `area` | The part of the work. Rows of one area stay together |
| `target` | `printing` if someone needs it for a printed part, otherwise `later` |
| `brepjs` | The name in brepjs |
| `module` | The source module in brepjs |
| `status` | `done`, `partial`, `missing`, `exact-only` or `n/a` |
| `blood` | Public BloodCAD names, separated by `; ` |
| `tests` | Tests such as `cad.overlapping blocks`, or cases such as `case:solids/fuse`, separated by `; ` |
| `note` | What is missing or different |

- `done`: the documented behavior works, a test or case proves it, and any difference is in the note.
- `partial`: some of it works and has a test. The note names what is missing.
- `missing`: there is no equivalent. The note says what BloodCAD has instead, if anything.
- `exact-only`: it only makes sense with exact curved surfaces or STEP files, which a mesh does not
  have. The note says why. It is not done, and the counts show it in a column of its own.
- `n/a`: it has no meaning outside JavaScript or WebAssembly. The note says why.

A surface without a thickness cannot be printed, so what counts is the part that someone makes of it.
A function that only gives such a surface is `done` when BloodCAD makes the plate, the block or the
cap. An option that asks for an open surface is missing as long as BloodCAD cannot make a wall from it.

A function can be `done` while its options are not, because every option object has a row of its own.
A feature that is only within reach through another one, such as a mirror through a matrix, is
`missing` with a note.

The target does not change the status: something `later` is still `missing` until it exists. What
is `n/a` is always `later`, so the counts for printing hold only things that BloodCAD can have.

An option object is written with all its options, as in `HullOptions{tolerance}`, so a new option
in a later brepjs release changes the name and fails the check. Settings for one item of a list
have a row too, such as `StepExportPart{color name shape}`. An inherited method has one row,
under the class that declares it: `DrawingPen` gets its lines and arcs from `BaseSketcher2d`.
The check also stops at a type that a function accepts and `verify/inventory.ts` does not list as
settings or as plain data, so settings with an unusual name are not lost.

`scripts/parity.sh` fails when

- a value, method or option object of brepjs has no row or two rows, or a row has no counterpart in brepjs
- a `done` or `partial` row has no Blood name or no test, or names one that does not exist or is not public
- a `partial`, `missing`, `exact-only` or `n/a` row has no note, or an `n/a` row has the target `printing`
- a `missing`, `exact-only` or `n/a` row names Blood code or tests
- a `partial` option object has a note that names none of its options
- the counts above or `brepjs-api.tsv` are out of date

It cannot tell whether a named test really covers the row. Reviewers have to check that.

## The cases

A case is one small model that BloodCAD and brepjs both build. The Blood program in
`verify/cases/` saves its measurements, an STL file per part and other files under `out/cases/`.
Then `verify/cases.ts` builds the same cases in brepjs and compares them by name:

1. What BloodCAD measured on each part: volume, area, bounds, center, number of separate surfaces
   and Euler number, which counts tunnels. brepjs measures the first four on its exact shape, and
   counts surfaces and tunnels on a mesh of it
2. The same measurements, taken from the triangles in the STL file by `verify/mesh.ts`
3. Whether a slicer can use the file: closed, wound one way, facing out, and no flat triangles
4. The distance between the surfaces, from 400 points spread over the STL file to a mesh of the
   brepjs shape that is ten times finer, and from 400 points on that mesh back to the STL file.
   This finds a dent or a wrong feature that hardly changes the volume
5. Every value that the case adds, such as a gap
6. Every other file, with a check that the case gives. `meshOf` compares a mesh in any format,
   and `likeGrid` compares one from a grid, which has rounded edges, within the room that the case states

A case or a value on one side only is a failure. A case can also expect a refusal, and then it
fails when BloodCAD builds the model or when either library refuses it for another reason.

A mesh follows a curve in steps, so a curved part gets more room than a flat one. By default the gap
between facets and curve is 0.01 mm, the standard tolerance of BloodCAD:

| Part | Surface may be off by | Area may also differ by |
| --- | --- | --- |
| Flat faces and straight edges | Rounding of the file only, about 0.000002 mm for 10 mm parts | |
| Curved one way, such as a cylinder or a round hole | 0.01 mm | 0.2% |
| Curved both ways, such as a ball or a ring | 0.02 mm, as the gaps along both curves add up | 0.5% |

The curvature measured on each face decides the row, not the kind of surface that brepjs names: a
sheared box stays flat, although brepjs then keeps its sides as free-form surfaces.

The allowed distance holds for bounds, center and sampled points. The points get a tenth more,
because the mesh of brepjs has steps too. The volume may differ by that distance times the area, and
the area by that distance times the length of all edges. Surfaces and tunnels must be equal.

Values that a case adds have fixed tolerances:

| Value | Tolerance |
| --- | --- |
| Volume, area, length, distance | 0.000001 plus one millionth of the value, in mm, mm² or mm³ |
| Bounds and points | 0.00001 mm |
| Angles | 0.000001° |
| Counts, flags and texts | Equal |

### Add a case

1. Write a function in `verify/cases/AREA.blood` that returns what it `Found`, and add it to the
   list at the top of that file. More files for the same area are fine.

   ```blood
   r.case("cut-through-hole", try cut_through_hole())

   fn cut_through_hole() -> Found fails { Refused } {
       let hole = shifted(prism(need(try cad.Loop.ellipse(2.0, 1.0))?, 10.0)?, 0.0, 0.0, -5.0)
       one(need(try cad.cut(block(6.0, 6.0, 2.0)?, hole))?)?
   }
   ```

   `need` turns any error of BloodCAD into the refusal that the case reports. `one` saves a single
   solid as `part`. For more, chain `Found.new()` with `.part(name, solid)?`,
   `.value(name, .Distance(d))` and `.file(name, bytes)`.

2. Build the same thing under the same name in `verify/cases/AREA.ts`.

   ```ts
   "cut-through-hole": single(() => {
     const hole = sketchExtrude(sketch(drawEllipse(2, 1), "XY", -5), 10);
     return unwrap(cut(box(6, 6, 2, { centered: true }), hole));
   }),
   "box-without-width": refuses(/\.Degenerate$/, /^makeBox: /, () => box(0, 1, 1)),
   ```

   - `single` matches a Blood case that ends in `one`. `builds` takes several parts, values and files.
   - `refuses` means that both refuse it. The first pattern must match the error of BloodCAD, and
     the second the error of brepjs.
   - `refusesAlone` is for input that only brepjs accepts. It says why accepting it is wrong, or that
     this is a gap, which also belongs in the ledger. It fails once BloodCAD builds the model.
   - `chord` states the gap in mm for parts that BloodCAD builds with another tolerance.
   - `loose` widens a tolerance for the values of one case, with the reason.

3. Run `scripts/parity.sh`.

Use sizes that differ along each axis and shapes away from the origin, so that a swapped axis or
a dropped move shows up. When there is a formula, compare with it in a Blood test as well: that has
no tolerance for curves to hide in.

### Update the ledger

1. Change the rows of your feature: status, public Blood names, tests and note.
2. Run `scripts/parity.sh --write`, which updates the counts above.

Edit only the rows of your area. When two branches both changed the counts, take either version
and run the command again. `verify/faults.test.ts` breaks copies of a few seed cases to prove that
the checks catch it, so change its `SAMPLE` if you rename one of them.

## Outside the target

These are separate npm packages with their own versions, and the ledger does not cover them:
`brepjs-bim`, `brepjs-sheetmetal`, `brepjs-families`, `brepjs-cad` (command line),
`brepjs-viewer`, `brepjs-vscode`, `brepjs-mesh2solid` and `create-brepjs`. The packages that hold
WebAssembly kernels and engines are not targets either: `brepjs-opencascade`, `brepjs-manifold`,
`brepjs-voxel`, `brepjs-voxel-wasm`, `occt-wasm` and `brepkit-wasm`. The voxel, implicit and
lattice functions that `brepjs` itself exports are in the ledger. Their engine is not on npm, so
`verify/voxel.ts` downloads its two compiled files from the brepjs repository at the tag of the release
and checks their digests.

The methods of the kernel adapters, such as `KernelAdapter` and `OcctWasmAdapter`, have no rows,
because they are the internal contract between brepjs and its WebAssembly kernels.
`verify/inventory.ts` lists every owner that it skips, with the reason. Types have no rows of
their own, but they are in `brepjs-api.tsv`.
