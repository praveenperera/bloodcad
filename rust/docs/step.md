# STEP files for CAD programs

Fusion, FreeCAD and SolidWorks open a STEP file as solids that they can measure, cut and join with others. For printing you do
not need one: give the slicer the exported design.

```rust
use bloodcad::{Color, Move, Solid, StepAssembly, mm, write_step};

fn main() -> bloodcad::Result<()> {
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
    assert!(mount.text().starts_with("ISO-10303-21;"));
    // std::fs::write("mount.step", mount.text()) saves it
    Ok(())
}
```

## What is exact, and what is not

- **Curves are flat facets.** A round hole is a ring of narrow flat faces, within 0.01 mm of the circle. A CAD program cannot read a
  diameter from it, pick an axis, or change a radius. Tell the other person the diameters, or let them put their own hole over it
- Flat faces are whole. The top of a plate with ten holes is one face with ten holes in it. Colors in one plane split it into a face
  for each
- Corners and faces are within 0.0000001 mm of the solid. `off()` has the largest difference
- Every separate body is a solid of its own, and hollows stay hollow
- The file is in millimeters, in the format AP214, which almost all programs read

`with_group` puts an assembly into another one at a place. A place only turns and moves. A mirrored part is another part, so
mirror the solid itself.

## Large files

A curved surface costs about 0.7 kB for each facet. A file that would have more than 45 MB lists the corners of each face without
its edges, which takes less than half of the space, and `is_short()` says so. Open CASCADE reads both, and with it FreeCAD. How
other programs take the shorter form is not tested. If one refuses it, use fewer cells for a texture.

## Faults

- `file` when there is no part
- `bad_mesh` with the place where an edge, a wall or a slit is thinner than about 0.0000003 mm. A program would take both sides for
  one and make a broken solid of it
- `bad_place` for a place that stretches or mirrors
