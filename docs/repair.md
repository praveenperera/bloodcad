# Broken and dense meshes

A mesh of a scanner or a modeling program is often no solid: triangles are missing, turned around or doubled, or walls stand
inside. `solids()` refuses such a mesh with the place. `repaired` makes a sound solid of it and tells what it changed.

```rust
use feruscad::{FaultCode, Fewer, FileUnit, MeshFile, Point3, Repair, Solid, mm, write_stl_text};

fn main() -> feruscad::Result<()> {
    // a ball whose file lost a triangle
    let ball = Solid::sphere(mm(10.0), Point3::ORIGIN)?;
    let text = write_stl_text(&[ball.clone()], "ball")?;
    let lost = text.find("facet").unwrap()..text.find("endfacet").unwrap() + "endfacet".len();
    let text = [&text[..lost.start], &text[lost.end..]].concat();
    let file = MeshFile::stl(text.as_bytes(), FileUnit::Millimeter)?;
    let scan = &file.parts()[0];
    assert_eq!(scan.faults().open_edges, 3);
    assert_eq!(scan.solid().unwrap_err().code, FaultCode::OpenSurface);

    let fixed = scan.repaired(Repair::standard())?;
    println!("{}", fixed.report);
    assert_eq!(fixed.report.holes.len(), 1);
    assert!((fixed.solid.volume() - ball.volume()).abs() < ball.volume() * 1e-4);

    // no point of the surface moves by more than 0.05 mm
    let light = fixed.solid.with_fewer_triangles(Fewer::within(mm(0.05)))?;
    assert!(light.farthest <= mm(0.05));
    assert!(light.solid.triangle_count() < ball.triangle_count() / 2);
    Ok(())
}
```

## Repair

- `Repair::standard()` joins points 0.001 mm apart and closes holes up to 10 mm wide. It turns triangles around, drops doubled
  ones, flaps and walls inside, and joins bodies that overlap
- `.close_holes(width)` allows wider holes, and `.allow_doubt(share)` a larger guess of the volume. The fault says which value works
- `.cut_at(plane)` cuts a scan flat first, which is the best cure for a ragged bottom. What lies in front of the plane stays
- `.drop_pieces(volume)` leaves out dust
- Read `report.holes` and `report.dropped` before you go on. A boss that stood on a missing face leaves no trace, so nothing can
  tell that it was there. `volume_doubt` is an estimate and not a bound: with the standard limits it was too small in 4 of 1,161 test
  parts, by 0.46 % of the volume at most
- `report.inner` lists the closed surfaces in the material that were not kept as a clear hollow. One that faces `Outward` is filled as
  a body, and one whose triangles do not agree is `Unclear`. Either can be a hollow that was written badly, so its volume counts as
  doubt, and `repaired` refuses a large one and says where
- What `repaired` refuses can still work with `scan.voxel_repaired(Sampling::cell(size)?, ThinParts::Refuse)`, which builds the part
  anew from cells and rounds its edges. It closes holes of any width without a word, see [fields.md](fields.md)

## Fewer triangles

- `with_fewer_triangles(Fewer::within(distance))` is for scans and solids from a grid. No point of the surface moves farther, which
  is proven and not only measured
- Edges that turn by 30 degrees or more stay. `.keep_edges(angle)` changes that
- A thin wall or gap moves by at most a quarter of its thickness
- `grid_error()` of the new solid grows by the distance, so a check that needs it closer answers `not_clear`
- `simplified()` only takes what flat faces do not need, and moves nothing
