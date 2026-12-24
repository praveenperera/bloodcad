# STEP files

- [A part around something you bought](#a-part-around-something-you-bought): its maker's STEP file has every size
- [What can be read](#what-can-be-read), and [reading in a program](#reading-in-a-program)
- [Writing a STEP file](#writing-a-step-file) for a CAD program

## A part around something you bought

Makers of motors, sensors and bearings offer a STEP file of each. Do not open it, since it has thousands of lines of
numbers. This command says what is in it:

```sh
./bloodcad.sh step motor.step
```

In a clone of this repository, build it once with `blood build step.main --release -o build/step`, and call `build/step`.
For `verify/samples/motor.step`, a made-up motor, it prints:

```
motor.step: 2 bodies. Lengths in mm, places as (x, y, z)
whole: 48.3 x 42.3 x 60, from (-21.15, -21.15, 0) to (27.15, 21.15, 60)
body 1 "motor": 42.3 x 42.3 x 60, from (-21.15, -21.15, 0) to (21.15, 21.15, 60), about 71300 mm3
  shaft 5 wide and 18 long, then 22 wide and 2 long, along z, from (0, 0, 60) to (0, 0, 40), with a flat 2 from its middle toward +x from (0, 0, 45) to (0, 0, 60)
  4 holes, each 2.5 wide and 4.5 deep, open toward +z, 31 x 31 apart around (0, 0, 40): (-15.5, -15.5, 40), (-15.5, 15.5, 40), (15.5, -15.5, 40), (15.5, 15.5, 40)
  flat face toward -z, about 1760 mm2, from (-21.15, -21.15, 0) to (21.15, 21.15, 0)
```

and three more flat faces and the plug. The largest bodies and things come first, and the answer stays under 4,000 letters. What
did not fit is counted in the last line. To get all about one body, name it or give its number: `./bloodcad.sh step motor.step plug`.

1. **Model with those numbers**, in the places of the file, so that both parts can be compared later
2. **Add room.** The file has the size that the maker aims for. A printed pocket needs the room of a [fit](printers.md) on every
   side, such as 0.3 mm to drop over it, and an M3 screw goes through a hole of 3.4 mm. A threaded hole is in most files as wide as its core, such as 2.5 for M3
3. **Compare both parts.** Read the sizes of what you buy again on the part itself, since makers change parts

A cap over the front of that motor, open below:

```blood
fn cap() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    // from the file: the body, where it ends, the ring on it, and how far its screw holes are apart
    let (side, front, ring, apart) = (42.3f64, 40.0f64, 22.0f64, 31.0f64)
    let (room, wall) = (0.3f64, 3.0f64)
    let inside = side + 2.0 * room
    let block = cad.box(inside + 2.0 * wall, inside + 2.0 * wall, 20.0, .Center(cad.v3(0.0, 0.0, front + wall - 10.0)))?
    let s = cad.cut(block, cad.box(inside, inside, 17.0, .Center(cad.v3(0.0, 0.0, front - 8.5)))?)?
    s = cad.drill(s, .{ at: cad.v3(0.0, 0.0, front), radius: ring / 2.0 + room })?
    for x in [-apart / 2.0, apart / 2.0] {
        for y in [-apart / 2.0, apart / 2.0] { s = cad.drill(s, .{ at: cad.v3(x, y, front), radius: 1.7 })? }
    }
    s
}
```

`--stl` writes what was read as an STL file, at its place. Then `measure` tells how far both parts are apart:

```sh
./bloodcad.sh step motor.step motor --stl out/motor.stl
./bloodcad.sh measure out/cap.stl out/motor.stl     # distance: 0 mm, they touch at ...
```

Here they touch, as the cap rests on the motor. `they share ... mm3 of material` means that the cap does not fit. For the
gap on the other sides, lift one of them a little first, as [inspect.md](inspect.md) shows for a lid.

**A line that starts with `NOT READ` names a body that is missing** from all sizes and from the STL file, with the reason and
the box around its edges. Ask for its drawing, or leave room for that box. Edges can end before a round side does, so the body can be a bit wider.

## What can be read

- AP203, AP214 and AP242 in any unit. All answers are in millimeters
- Assemblies, with every copy at its place. A name that is there twice gets a number
- Flat, cylindrical, conical, spherical, ring-shaped and spline faces, and those that a circle, an ellipse or a spline leaves behind when it is
  turned or pulled, between almost any curves. That is enough for most parts, also for molded housings and circuit boards
- Many programs write plain faces as splines, or as turned circles. Such a face is told as the plane, cylinder, cone, ball or ring that it is
  if it follows it within 0.0002 mm, so four decimals in the file are enough
- `free-form faces without a radius to name` are all others, such as the soft shell of a housing. The line has their area and the box around them.
  Leave room for that box, or `measure` your part against the STL file
- Not yet: faces at a distance from another one, turned or pulled lines, hyperbolas and parabolas, curves that are cut off and run
  backward, and rare kinds. A body with one of these is `NOT READ`, and the others still come out
- Sizes, axes and radii are exact, since each plain face keeps its surface. The solid itself has flat facets within 0.01 mm of it, or
  0.014 mm in the middle of a facet on a ball and right beside an edge. Volumes and areas are of these facets, so they are given to three digits
- A hole that is split into two halves is one hole. A rounded corner is no hole, and a slot has its full length. An `open slot` runs out of the
  side of the part
- A `round notch` is half of a hole that is `open to one side`, such as a screw hole at the edge of a plate. Its places are on the axis of the
  screw, and the last words say which side is open. Several of them on one circle can be open `away from the middle`
- A `round side of a pocket` has walls all around, and the pocket has a line of its own. Of a body with many pockets only the first kinds are told,
  and the number of the others. Its name in the command shows all of them
- `through` means that the axis of a hole leaves the part. Otherwise the line says which way it opens and how much room is behind
  its round side, such as at a bottom like a ball, or that a narrower opening goes on
- A hole that ends on a slope is measured on its axis. `up to 10 deep` means that an end is uneven, as where a hole goes across a round
  shaft, and that this is the longest way
- A `flat` on a shaft reaches from one round side to the other. A `groove or step` is narrower, such as the groove for a key
- Copies that lie another way round have a line that starts with `turned`, with their own box. The holes and faces are told for the first copy only
- A turned oval around its own middle can mean a dome or a hollow. Its seam tells which, or the rest of the body. When both would close, the
  body is `NOT READ`, so a dome never comes out as a hollow. The same holds when one of them needs too many triangles to finish, and
  there a coarser tolerance can help
- A corner that lies more than 0.05 mm beside its face is an error of the file, and the body is `NOT READ`
- So are splines whose weights differ more than a million times, and bodies with more than a million controls
  in cubic splines, or fewer of a higher degree. Real parts are far from both

Of 124 files from makers and libraries of parts, 115 are read whole, 7 in part and 2 not at all. The 1,211 bodies that were read agree with Open CASCADE in
volume, area and size. One of them lies on itself in the file, and there BloodCAD leaves out what is there twice.
Most of the 44 bodies that are missing do not close or have only surfaces in the file.
Edges miss their faces by up to 0.04 mm in one file, 0.008 mm in another, and 0.00007 mm in the rest. `verify/step-read.ts` checks the same with files that brepjs writes.

## Reading in a program

```blood
let model = files.read_step(std.sys.Fs.read("motor.step")?)?
let motor = model.body("motor")?.placed()?
let every = model.solids()?
```

What the listing calls a hole, a slot or a shaft is a [feature](inspect.md#features-of-a-part), and a program finds it by the numbers in its line.
A feature takes half of the width as its radius. For the motor above:

```blood
// "shaft 5 wide and 18 long, then 22 wide and 2 long, along z, from (0, 0, 60) to (0, 0, 40), with a flat 2 from its middle ..."
let t = model.body("motor")?.solid()?.topology()?
let shaft = t.nearest_feature(cad.feature_finder().boss().with_radius(2.5), cad.v3(0.0, 0.0, 60.0))?
let widths = if shaft.row() is .Some(r) { [2.0 * step.from for step in r.steps] } else { [] }
let flat = t.flats_on(shaft)?[0].off
```

| In the listing | `feature_finder()` | From there |
| --- | --- | --- |
| `hole`, `round groove` | `.hole()`, with the radius of its narrowest width that is no cone | `row()` has all widths, both ends, and the radius of the `core` in a groove |
| `slot`, `open slot`, `pocket` | `.slot()`, `.pocket()` | `kind()` |
| `shaft`, `disc` | `.boss()` | `row()`, and `Topology.flats_on` for its flats |
| `round notch`, or a `hole` or `shaft` that is `round for` less than 200 `of 360 degrees` | none, only `.with_radius(r)` | `row()`, where `open` is the way out of a notch |
| `round side of a pocket` | `.pocket()`, or `.with_radius(r)` for a side that runs smoothly into flat ones | `row()`, for a pocket that of its first round side |
| A `hole`, `shaft` or `disc` that is one cone | none, only `.at(place, slack)` with the place of its wide end | `kind()` is a `Cone`, and `row()` |

- `StepModel.bodies` has the `name`, the `places` and the `shape` of each body, and `span`, the box around its edges
- `StepRead.solid()` is the body where it was drawn, and `placed()` has one for each place in the assembly. `painted()` has its color
- `solids()` fails when any body could not be read. To go on without it, look at each `StepRead.shape`
- `read_step(bytes, tolerance)` takes another [tolerance](recipes.md#finer-curves)
- The solid finds a hole by its exact radius, as [inspect.md](inspect.md) shows for the parts that you model

| Error | Meaning |
| --- | --- |
| `ImportError.OtherFile` | It is no STEP file |
| `ImportError.BadSyntax`, `Missing`, `Truncated`, `BadNumber`, `BadUnit` | The file is damaged in this line. The error in one body alone does not stop the others |
| `ImportError.Empty` | There is no body in it |
| `ImportError.Cycle`, `TooDeep`, `TooMany` | The assembly contains itself, or has too many parts |
| `StepMissing.Unread` | This body could not be read, with the `StepFault` below |
| `StepMissing.NoBody` | No body has this name. The error has the names that there are |
| `StepFault.Surface`, `Curve` | A kind of face or edge that is not read yet, and how many |
| `StepFault.Loose` | The file has only surfaces or lines there, which enclose nothing |
| `StepFault.Nested` | The file has only surfaces, one inside another, and does not say which of them is a hollow |
| `StepFault.Apart` | An edge lies this far beside its face, so the file is wrong |
| `StepFault.Broken(Shape(TooFine))` | The body needs too many triangles to come that close to its faces. A coarser tolerance can help |
| `StepFault.Broken(Tangled(place))` | The body passes through itself near that place. A finer tolerance can help |
| `StepFault.Broken` | The faces do not close |
| `StepFault.BadPlace`, `Damaged` | The assembly stretches or mirrors the body, or a record of it is damaged |

## Writing a STEP file

A CAD program such as Fusion, FreeCAD or SolidWorks opens a STEP file as solids, which it can measure, cut and join with
others. For printing you do not need one: give the slicer the 3MF or STL files.

```blood
std.sys.Fs.write_atomic("bracket.step", files.step(bracket)?.bytes())?
```

The package needs `files` in its `deps`, as [README.md](../README.md#build) shows for `cad`. A model of the `kit` writes one with
`export --step`.

### What is exact, and what is not

- **Curves are flat facets.** A round hole is a ring of narrow flat faces, as fine as the tolerance of the solid: within
  0.01 mm by default, or [finer](recipes.md#finer-curves). A CAD program cannot read a diameter from it, pick an axis, or
  change a radius. Tell the other person the diameters, or let them put their own hole over it.
- Flat faces are whole. The top of a plate with ten holes is one face with ten holes in it, however many triangles
  the solid has there.
- Corners and faces are within 0.0000001 mm of the solid. `StepFile.off` has the largest difference.
- Every separate body is a solid of its own, and hollows stay hollow.
- The file is in millimeters, in the format AP214 (`AUTOMOTIVE_DESIGN`), which almost all programs read.

### Names, colors and places

```blood
let bolt = files.StepPart { name: cad.PartName.new("bolt")?, shape: bolt.painted().with_color(steel), places: [left, right] }
let plate = files.StepPart { name: cad.PartName.new("plate")?, shape: plate.painted() }
let file = files.step_parts([plate, bolt], cad.PartName.new("mount")?)?
```

- A part with several places is in the file once, and a CAD program shows it as copies.
- Several parts, or a part that goes somewhere else, make an assembly with the name in the second argument.
- `cad.Painted` can have other colors on some faces. Colors in one plane split it into a face for each.
- `files.step_assembly(root)` writes a `cad.AssemblyNode` with its groups, names and places.

### Size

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

### Errors when writing

| Error | Meaning |
| --- | --- |
| `StepError.Empty` | There is no part, or no node of the assembly has a shape |
| `StepError.TooThin(place)` | An edge, a wall or a slit there is thinner than about 0.0000003 mm. A program would take both sides for one and make a broken solid of it. Make it thicker, or close it |

A hollow that is less than about 0.000004 mm wide is `TooThin` too. Every other solid gives a valid file, with one exception that
is not looked for: a wider hollow that narrows to a face of less than 0.000003 mm right at a wall. `blood run tests.main` opens the files of hard shapes and of the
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
