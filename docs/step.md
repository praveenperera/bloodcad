# STEP files

A CAD program such as Fusion, FreeCAD or SolidWorks opens a STEP file as solids, which it can measure, cut and join with
others. For printing you do not need one: give the slicer the 3MF or STL files.

```blood
std.sys.Fs.write_atomic("bracket.step", files.step(bracket)?.bytes())?
```

The package needs `files` in its `deps`, as [README.md](../README.md#build) shows for `cad`. A model of the `kit` writes one with
`export --step`.

## What is exact, and what is not

- **Curves are flat facets.** A round hole is a ring of narrow flat faces, as fine as the tolerance of the solid: within
  0.01 mm by default, or [finer](recipes.md#finer-curves). A CAD program cannot read a diameter from it, pick an axis, or
  change a radius. Tell the other person the diameters, or let them put their own hole over it.
- Flat faces are whole. The top of a plate with ten holes is one face with ten holes in it, however many triangles
  the solid has there.
- Corners and faces are within 0.0000001 mm of the solid. `StepFile.off` has the largest difference.
- Every separate body is a solid of its own, and hollows stay hollow.
- The file is in millimeters, in the format AP214 (`AUTOMOTIVE_DESIGN`), which almost all programs read.

## Names, colors and places

```blood
let bolt = files.StepPart { name: cad.PartName.new("bolt")?, shape: bolt.painted().with_color(steel), places: [left, right] }
let plate = files.StepPart { name: cad.PartName.new("plate")?, shape: plate.painted() }
let file = files.step_parts([plate, bolt], cad.PartName.new("mount")?)?
```

- A part with several places is in the file once, and a CAD program shows it as copies.
- Several parts, or a part that goes somewhere else, make an assembly with the name in the second argument.
- `cad.Painted` can have other colors on some faces. Colors in one plane split it into a face for each.
- `files.step_assembly(root)` writes a `cad.AssemblyNode` with its groups, names and places.

## Size

| Part | Triangles | File |
| --- | ---: | ---: |
| A wall plate with a cable hole and four screw holes | 1,696 | 0.4 MB |
| A gear with 30 teeth | 4,992 | 1.3 MB |
| A power tool grip with soft shapes | 17,252 | 11.1 MB |
| A planetary gearbox that prints in one piece | 105,700 | 29.5 MB |
| A grille with 1,133 openings | 222,368 | 20.4 MB |

A curved surface costs about 0.7 kB for each facet. A file that would have more than 45 MB lists the corners of each face
without its edges (`POLY_LOOP`), which takes less than half of the space. `StepFile.form` tells which form it has. Open CASCADE
reads both, and with it FreeCAD. How other programs take the shorter form is not tested. If one refuses it, use a coarser
`Tolerance` for large curved surfaces, or fewer cells for a texture.

Opening takes much longer than writing. Open CASCADE takes one to two minutes for 100,000 facets.

Some flat faces come in several pieces side by side, since Open CASCADE reads them slowly or wrongly otherwise: those with more than
1,000 corners, such as the top of a grille, and those that touch themselves at a corner, such as a plate where the corners of two
square holes meet.

## Errors

| Error | Meaning |
| --- | --- |
| `StepError.Empty` | There is no part, or no node of the assembly has a shape |
| `StepError.TooThin(place)` | An edge, a wall or a slit there is thinner than about 0.0000003 mm. A program would take both sides for one and make a broken solid of it. Make it thicker, or close it |

A hollow that is less than about 0.000004 mm wide is `TooThin` too. Every other solid gives a valid file, with one exception that
is not looked for: a wider hollow that narrows to a face of less than 0.000003 mm right at a wall. `scripts/test.sh` opens the files of hard shapes and of the
[ladder](ladder.md) with Open CASCADE and compares volume, area, size and number of bodies.

The [hard random shapes](kernel.md#booleans) of `stress` can check the same. This reads every file of one family, and any
problem makes it fail:

```sh
build/stress steps bores 1000 200 out/steps
verify/node_modules/.bin/node verify/step.ts --facts out/steps/bores
```

Each solid is there a second time as a hollow in a block. In `stress steps all 1000 200` none of 8,083 files was faulty: Open
CASCADE found all of them valid, with the volume, area, size, bodies and faces of the solid. 34 solids were refused as
`TooThin`, most of them from the family whose parts nearly meet in one corner.
