# Grids: blends, lattices, hollows and repair

Some shapes have no exact step: a round seam between any two solids, a lattice, a shell of a part with many curves, a scan with
holes. These steps sample the part on a grid of cells and build a new surface from it.

```rust
use bloodcad::{
    Blend, Direction, Graded, Implicit, LatticeSurface, Point3, Ramp, Sampling, Solid, mm,
};

fn main() -> bloodcad::Result<()> {
    let plate = Solid::block(mm(30.0), mm(20.0), mm(4.0), Point3::ORIGIN)?;
    let post = Solid::cylinder(mm(5.0), mm(10.0), Point3::ORIGIN)?;

    // a round seam, as a ball of 2 mm would leave it. The rest stays exact
    let foot = plate.blend(&post, &Blend::of(mm(2.0)))?;
    assert!(foot.volume() > plate.join(&post)?.volume());

    // a block with a closed wall of 1.2 mm and gyroid walls inside, thicker toward the bottom
    let block = Solid::block(mm(20.0), mm(20.0), mm(20.0), Point3::ORIGIN)?;
    let wall = Ramp { from: mm(-10.0), to: mm(10.0), first: mm(1.4), last: mm(0.8) };
    let wall = Graded::along(Direction::Z, wall);
    let gyroid = Implicit::lattice(LatticeSurface::Gyroid, mm(8.0), wall)?;
    let light = block.infilled(&gyroid, mm(1.2), Sampling::cell(mm(0.4))?)?;
    assert!(light.volume() < block.volume() * 0.7);

    // the part says how far the grid may have put a point off
    assert!(light.grid_error() < mm(0.7) && block.grid_error() == mm(0.0));

    // walls need two cells, and the fault says how thick they would have to be
    let fault = block.latticed(&gyroid, Sampling::cell(mm(0.5))?).unwrap_err();
    assert_eq!(fault.code.as_str(), "too_thin");
    assert_eq!(fault.required, Some(mm(1.0).into()));
    Ok(())
}
```

## Steps

- `a.blend(&b, &Blend::of(radius))` joins two solids and fills the seam. `.beside(&top)` keeps a flat face free, and `.on_cells(size)`
  takes other cells than a tenth of the radius
- `infilled` puts a lattice inside a closed wall, and `latticed` keeps the lattice alone
- `voxel_offset` grows or shrinks, and `voxel_shell` hollows. The cavity is sealed, so cut an opening or a drain
- `voxel_join`, `voxel_cut` and `voxel_common` are for parts that the exact steps refuse. Try `join`, `cut` and `common` first
- `Solid::voxel_repair` takes loose triangles with holes, doubles or crossings, and `voxel_repaired` a part of a file. Try the exact
  [repair](repair.md) first. It closes every hole with a
  guess, and unlike `repaired` it does not tell how much volume that leaves open
- `Implicit` holds shapes given by distances: `sphere`, `block`, `capsule`, `sweep` and others. They join with `smooth_join`, repeat with
  `lattice` and `struts`, and become a solid with `to_solid`

## Cells

- A wall, bar or gap needs two cells. A thinner one is refused with its place and never lost without a word
- A sharp edge is rounded by up to 0.9 of a cell, so cut holes for screws and flat faces after the step on a grid and not before
- To choose a round face afterwards, its radius should be at least four cells. On fewer it falls apart into flat facets
- Half the cell takes 8 times the memory. A grid with too many samples is refused before it takes any, and the fault has a cell that fits
- A check within the error of the grid answers `not_clear` and never `holds`. Use smaller cells, or leave more room
