# Parity with brepjs

BloodCAD aims to support everything [brepjs](https://github.com/andymai/brepjs) 20.32.3
documents for 3D printing: designing a printable part, checking that it fits and prints, and
exporting it to a slicer. Everything else is tracked too, but comes later. [parity.tsv](parity.tsv) has one row for every exported value, public method, and
option object in that release, along with BloodCAD's status.
[brepjs-api.tsv](brepjs-api.tsv) lists the same API with its types and import paths, extracted from
the installed npm package's type definitions.

BloodCAD is written in Blood and models solids as closed meshes of flat triangles. brepjs keeps exact
curved surfaces and runs Open CASCADE. The two share no code, which makes brepjs an independent
reference. Only the checks in `verify/` use it.

`blood run tests.main -- parity` checks the ledger and compares BloodCAD with brepjs.
`blood run tests.main` does so with every other check.

## Counts

<!-- counts -->
### For 3D printing

| Area | done | partial | missing | exact-only | n/a | total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| foundation | 23 | 5 | 28 | 0 | 0 | 56 |
| curves-2d | 322 | 7 | 2 | 2 | 0 | 333 |
| solids | 136 | 21 | 30 | 0 | 0 | 187 |
| topology | 133 | 19 | 14 | 3 | 0 | 169 |
| io | 17 | 11 | 2 | 3 | 0 | 33 |
| text-projection | 14 | 2 | 0 | 0 | 0 | 16 |
| implicit | 67 | 0 | 0 | 0 | 0 | 67 |
| mechanisms | 24 | 0 | 0 | 0 | 0 | 24 |
| csg-history | 2 | 0 | 1 | 0 | 0 | 3 |
| All | 738 | 65 | 77 | 8 | 0 | 888 |

| Kind | done | partial | missing | exact-only | n/a | total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Exports | 363 | 34 | 52 | 7 | 0 | 456 |
| Methods | 274 | 7 | 5 | 1 | 0 | 287 |
| Option objects | 101 | 24 | 20 | 0 | 0 | 145 |
| All | 738 | 65 | 77 | 8 | 0 | 888 |

### Everything else

| Area | done | partial | missing | exact-only | n/a | total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| foundation | 0 | 0 | 3 | 0 | 115 | 118 |
| curves-2d | 1 | 0 | 23 | 0 | 0 | 24 |
| solids | 0 | 0 | 4 | 0 | 20 | 24 |
| topology | 5 | 5 | 21 | 0 | 5 | 36 |
| io | 0 | 0 | 24 | 2 | 8 | 34 |
| text-projection | 0 | 0 | 7 | 0 | 0 | 7 |
| implicit | 0 | 0 | 0 | 0 | 4 | 4 |
| mechanisms | 0 | 0 | 33 | 0 | 0 | 33 |
| csg-history | 0 | 0 | 120 | 0 | 0 | 120 |
| All | 6 | 5 | 235 | 2 | 152 | 400 |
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

- `done`: documented behavior works, a test or case proves it, and any difference is noted.
- `partial`: part of it works and has a test; the note lists what is missing.
- `missing`: no equivalent exists; the note mentions any BloodCAD alternative.
- `exact-only`: only makes sense with exact curved surfaces, which a mesh kernel does not
  have. The note explains why. It is not counted as done and gets its own column.
- `n/a`: has no meaning outside JavaScript or WebAssembly. The note explains why.

A function can be `done` while its options are not, because every option object has its own row.
A feature only reachable through another API, such as mirroring through a matrix, is marked
`missing` with a note.

The target does not affect status: a `later` item stays `missing` until implemented. Anything
marked `n/a` is always `later`, so the printing counts include only features BloodCAD can support.

Option objects are listed with all their fields, as in `HullOptions{tolerance}`, so any new option
in a later brepjs release changes the key and fails the check. Settings for items inside a list
also have rows, such as `StepExportPart{color name shape}`. Inherited methods appear once,
under the class that declares them: `DrawingPen` inherits its lines and arcs from `BaseSketcher2d`.
The check also rejects any parameter type that `verify/inventory.ts` has not classified as
options or plain data, so option types with unusual names cannot slip through.

`parity` fails when

- a value, method or option object of brepjs has no row or two rows, or a row has no counterpart in brepjs
- a `done` or `partial` row has no Blood name or no test, or names one that does not exist or is not public
- a `partial`, `missing`, `exact-only` or `n/a` row has no note, or an `n/a` row has the target `printing`
- a `missing`, `exact-only` or `n/a` row names Blood code or tests
- a `partial` option object has a note that names none of its options
- the counts above or `brepjs-api.tsv` are out of date

It cannot tell whether a named test really covers the row. Reviewers have to check that.

## The cases

A case is a small model built in both BloodCAD and brepjs. The Blood program in
`verify/cases/` writes its measurements, one STL file per part, and any extra files under `out/cases/`.
`verify/cases.ts` then builds the same cases in brepjs and compares them by name:

1. BloodCAD's measurements on each part: volume, surface area, bounds, center, shell count,
   and Euler number (which counts tunnels). brepjs computes the first four on its exact shape and
   counts shells and tunnels on a mesh of it
2. The same measurements recomputed from the STL triangles by `verify/mesh.ts`
3. Whether the STL is slicer-ready: closed, consistently wound, outward-facing, and free of degenerate triangles
4. Surface distance in both directions: 400 sampled points on the STL to a 10x finer brepjs mesh,
   and 400 points on that mesh back to the STL, catching dents or wrong features that barely affect volume
5. Every extra value recorded by the case, such as a gap
6. Every extra file, using a case-supplied checker (`meshOf` compares meshes in any format,
   and `likeGrid` compares voxel-grid meshes with rounded edges within the case's stated margin)

A case or value present on only one side fails. A case can also expect a refusal, failing
if BloodCAD succeeds or if either library refuses for a different reason.

Because a mesh approximates curves with flat facets, curved parts get wider tolerances than flat ones. By default,
chord error is 0.01 mm (BloodCAD's standard tolerance):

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

3. Run `blood run tests.main -- parity`.

Use sizes that differ along each axis and shapes away from the origin, so that a swapped axis or
a dropped move shows up. When there is a formula, compare with it in a Blood test as well: that has
no tolerance for curves to hide in.

### Update the ledger

1. Change the rows of your feature: status, public Blood names, tests and note.
2. Run `blood run tests.main -- parity --write`, which updates the counts above.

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
