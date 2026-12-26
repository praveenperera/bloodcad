# STEP files

Makers of motors, sensors and bearings offer a STEP file of each. A model reads it, finds the sizes in it and draws a part around
them. CAD programs such as Fusion, FreeCAD and SolidWorks open a STEP file as solids that they can measure, cut and join with
others, and a model can write one for them.

## A part around something you bought

Do not open the file, since it has thousands of lines of numbers. `listing` says what is in it:

```rust
use feruscad::{Point3, Solid, StepFile, features, mm};

fn main() -> feruscad::Result<()> {
    let bytes = std::fs::read("tests/samples/motor.step").expect("the file is there");
    let file = StepFile::read(&bytes)?;
    println!("{}", file.listing("motor.step"));

    // a cap over the front of the motor, open below: the body is 42.3 mm wide and ends at 40 mm,
    // with a ring of 22 mm on it and screw holes that are 31 mm apart
    let (room, wall) = (0.3, 3.0);
    let inside = 42.3 + 2.0 * room;
    let outside = inside + 2.0 * wall;
    let block = |side: f64, height: f64, middle: f64| {
        Solid::block(mm(side), mm(side), mm(height), (mm(0.0), mm(0.0), mm(middle)))
    };
    let cap = block(outside, 20.0, 40.0 + wall - 10.0)?.cut(&block(inside, 17.0, 40.0 - 8.5)?)?;
    let ring = Solid::cylinder(mm(11.0 + room), mm(5.0), (mm(0.0), mm(0.0), mm(39.0)))?;
    let screw = |x: f64, y: f64| Solid::cylinder(mm(1.7), mm(5.0), (mm(x), mm(y), mm(39.0)));
    let far = 31.0 / 2.0;
    let screws = [screw(far, far)?, screw(-far, far)?, screw(far, -far)?, screw(-far, -far)?];
    let cap = cap.cut(&ring)?.cut_all(&screws)?;

    // the sizes come from the solid too, which keeps the exact ones, and it shows whether both fit
    let motor = file.body("motor")?.solid()?;
    let holes = motor.find_features(&features().holes().with_radius(mm(1.25)))?;
    assert_eq!(holes.len(), 4);
    assert!((holes[0].at() - Point3::from((mm(0.0), mm(0.0), mm(40.0)))).z.in_mm().abs() < 1e-9);
    let lifted = cap.moved((mm(0.0), mm(0.0), mm(0.5)))?;
    assert!(lifted.common(&motor).is_err_and(|e| e.code.as_str() == "nothing_left"));
    Ok(())
}
```

For the made-up motor of the tests it prints:

```text
motor.step: 2 bodies. Lengths in mm, places as (x, y, z)
whole: 48.3 x 42.3 x 60, from (-21.15, -21.15, 0) to (27.15, 21.15, 60)
body 1 "motor": 42.3 x 42.3 x 60, from (-21.15, -21.15, 0) to (21.15, 21.15, 60), about 71300 mm3
  shaft 5 wide and 18 long, then 22 wide and 2 long, along z, from (0, 0, 60) to (0, 0, 40), with a flat 2 from its middle toward +x from (0, 0, 45) to (0, 0, 60)
  4 holes, each 2.5 wide and 4.5 deep, open toward +z, 31 x 31 apart around (0, 0, 40): (-15.5, -15.5, 40), (-15.5, 15.5, 40), (15.5, -15.5, 40), (15.5, 15.5, 40)
```

and then flat faces and the plug. The largest things come first, the answer stays under 4,000 letters, and what did not fit is counted
in the last line. `listing_of("motor.step", "plug")` tells more about one body, by its name or number.

- **Model with those numbers**, in the places of the file, so that both parts can be compared
- **Add room.** The file has the size that the maker aims for. A printed pocket needs about 0.3 mm on every side to drop over it. A
  threaded hole is in most files as wide as its core, such as 2.5 mm for M3, and an M3 screw goes through a hole of 3.4 mm
- **Measure what you buy**, since makers change parts
- **A line that starts with `NOT READ` names a body that is missing** from all sizes, with the reason and the box around its edges.
  Leave room for that box

`body(..)` gives the `solid()` where it was drawn and `placed()` with one for each place in the assembly. `solids()` has every body at
every place, and fails when one of them cannot be read.

## What can be read

- AP203, AP214 and AP242 in any unit. All lengths come out in millimeters. A body whose unit is not in the file is a fault
- Assemblies, with every copy at its place. A name that is there twice gets a number
- Flat, cylindrical, conical, spherical, ring-shaped and spline faces, and those that a circle, an ellipse or a spline leaves behind
  when it is turned or pulled
- Many programs write plain faces as splines. Such a face is told as the plane, cylinder, cone, ball or ring that it is, if it
  follows it within 0.0002 mm
- `free-form faces without a radius to name` are all others, such as the soft shell of a housing. Leave room for the box around them
- Not yet: faces at a distance from another one, turned or pulled lines, hyperbolas and parabolas, curves that are cut off and run
  backward, and rare kinds. A body with one of these says so, and the others still come out
- Sizes, axes and radii are exact. The solid has flat facets within 0.01 mm of its surfaces, or 0.014 mm in the middle of a facet on a
  ball or a ring. A thin facet right beside an edge may be 0.02 mm off. So the listing gives volumes and areas to three digits

In a listing, `through` means that the axis of a hole leaves the part. A hole that ends on a slope is measured on its axis, and `up to
10 deep` means that an end is uneven. A `flat` on a shaft reaches from one round side to the other, and a `groove or step` is
narrower, such as one for a key. Copies that lie another way round have a line that starts with `turned`.

## Write one

For printing you do not need a STEP file: give the slicer the exported design.

```rust
use feruscad::{Color, Move, Solid, StepAssembly, mm, write_step};

fn main() -> feruscad::Result<()> {
    let plate = Solid::block(mm(40.0), mm(20.0), mm(4.0), (mm(0.0), mm(0.0), mm(2.0)))?;
    let bolt = Solid::cylinder(mm(3.0), mm(12.0), (mm(0.0), mm(0.0), mm(4.0)))?;

    // one part
    let file = write_step("plate", &plate)?;
    assert_eq!((file.body_count(), file.face_count()), (1, 6));

    // several, with colors and copies. The bolt is in the file once, at two places
    let steel = Color::rgb(160, 165, 170);
    let places = [-12.0, 12.0].map(|x| Move::shift((mm(x), mm(0.0), mm(0.0))));
    let mount = StepAssembly::new("mount")?
        .with("plate", &plate)?
        .with_copies("bolt", bolt.painted().with_color(steel), places)?
        .write()?;
    assert_eq!(mount.body_count(), 2);
    // the bolt is a cylinder with a radius in the file, not a ring of flat faces
    assert_eq!((mount.exact_curve_count(), mount.faceted_curve_count()), (1, 0));
    assert!(mount.text().starts_with("ISO-10303-21;"));
    // std::fs::write("mount.step", mount.text()) saves it
    Ok(())
}
```

A whole design goes to a CAD program as `verified.step_assembly()?.write()?`, with every part where it belongs, its name and the colors
of its filaments. Parts with the same shape and color are in the file once, as copies with a name each. Read back with `StepFile`,
such copies are one body with several places, under the name of the first. Only a verified design has this call, so the checks come first.

### What is exact, and what is not

- **Cylinders, cones, balls and rings are exact**, with the radius of the model. A CAD program reads the diameter of a hole, finds its
  axis and can change it. Their edges are lines, circles, ellipses and hyperbolas, and a spline within 0.0000001 mm of both faces
  where two round ones cross
- **Smooth B-spline surfaces are exported as open `B_SPLINE_SURFACE_WITH_KNOTS`** (or rational NURBS for circular spring wire coils)
  on compression springs, helical threads, worm screws, spur/internal/helical gear flanks, and smooth lofts (`LoftCourse::Smooth`).
  A smooth loft curves along its length and keeps the straight sides and corners of drawn polygons
- The kernel's `loft` joins drawn edges in order. For each twisted wall between straight edges, it writes a degree-one
  B-spline in both directions, with a knot at every section. Flat walls stay planes. The SDK's `Solid::loft` and the
  language's `loft` do the same for ruled lofts without tips when the outlines match edge by edge. A direct call to
  the kernel's `loft_shaped` with `LoftCourse::Ruled` keeps the twisted walls as facets
- For a smooth loft, the fit includes the space between adjacent points on each matched outline. For round spring wire, it
  includes the space between rings. A short last stretch can share more rings with the preceding stretch to keep the fit cubic.
  For screws and helical gears, the error includes the fit to the flank, the turn around the axis and the rise along it.
  A worm can use more intervals from root to tip than the print mesh to follow the involute more closely. Fitting a spline to a gear tooth keeps
  the original facet error bound for tolerance checks. If the bound exceeds the chord tolerance, the affected
  surface uses facets
- **Other curved faces are flat facets**, within 0.01 mm of the curve: a wall along a general free-form surface without an exact patch,
  and a curved face whose edge touches another one or nearly does, as a hole that just meets a side. `faceted_curve_count()` says how
  many there are. Tell the other person their sizes
- A solid from an STL file or another mesh has no curved faces, so all of it is flat
- Flat faces are whole. The top of a plate with ten holes is one face with ten holes in it. Colors in one plane split it into a face
  for each
- A corner of the solid between two facets moves onto the exact surface, mostly by less than 0.01 mm. In the file, corners, edges
  and faces fit within 0.0000001 mm. `off()` has the largest difference
- Every separate body is a solid of its own, and hollows stay hollow
- The file is in millimeters, in the format AP214, which almost all programs read

`with_group` puts an assembly into another one at a place. A place only turns and moves. A mirrored part is another part, so
mirror the solid itself.

### Large files

A curved surface that is not exact costs about 0.7 kB for each facet. Shapes with exact or smooth curved surfaces always keep full
`ADVANCED_BREP_SHAPE_REPRESENTATION` and never lose their exact surfaces because another part is large. If a file would exceed 45 MB,
only flat-only shapes compact to corner lists (`FACETED_BREP`), largest face count first, and `is_short()` / `is_mixed()` report that.
Open CASCADE reads both, and with it FreeCAD. How other programs take the shorter form is not tested. If one refuses it, use fewer
cells for a texture.

## Faults

When reading:

- `bad_file` and `file_too_large` with the line, when the file itself is damaged. Damage in one body alone does not stop the others
- `empty_file` when there is no body in it
- `not_found` when no body has the name, with the names that there are, and `several` when more than one fits
- `unread_content` for a body with a kind of face or edge that is not read yet, or with only surfaces or lines that enclose nothing
- `undecided` when surfaces lie inside each other and nothing says which of them is a hollow
- `bad_file` with `measured` and `required` when an edge lies beside its face
- `open_surface`, `tangled` and others with a place when the faces do not make a solid
- `bad_place` when the assembly stretches or mirrors a body

When writing:

- `file` when there is no part
- `bad_mesh` with the place where an edge, a wall or a slit is thinner than about 0.0000003 mm. A program would take both sides for
  one and make a broken solid of it
- `bad_place` for a place that stretches or mirrors
