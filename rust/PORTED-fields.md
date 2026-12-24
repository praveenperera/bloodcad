# Fields, lattices and free-form surfaces in Rust

What became of each file of the Blood engine (`cad/`) in this area. "Same" means that both engines gave the same bits on the
same shapes: `stress digest fields all 1000 200` compares every corner, triangle and face number of 4,200 parts of eight
families, refusals among them.

## Fields, lattices and blends

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `voxel` | `field.rs`, `field/grid.rs` | same |
| `implicit_error` | `field/error.rs` | same kinds, some with a place or a limit |
| `voxel_distance` | `field/facets.rs`, `field/hits.rs`, `threads.rs` | same |
| `voxel_solid` | `field/contour.rs`, `field/pattern.rs` | same |
| `voxel_lost`, `voxel_left` | `field/lost.rs`, `field/left.rs` | same |
| `voxel_mesh` | `field/mesh.rs`, `mesh/alike.rs` | same |
| `voxel_shapes` | `field/shapes.rs` | same |
| `voxel_blend`, `voxel_seam` | `field/blend.rs`, `field/blend/{seam,nearest,contour,lid}.rs` | same |
| `implicit`, `implicit_graded`, `implicit_sweep` | `implicit.rs`, `implicit/{node,graded,sweep}.rs` | same |
| `lattice` | `implicit/lattice.rs` | same |
| `simplify*` | none | not needed here: no step on a grid makes its triangles fewer |

Models use these through `bloodcad`: `Solid::blend`, `infilled`, `latticed`, `voxel_*`, `Implicit`, `Graded` and `Sampling`.
[docs/fields.md](docs/fields.md) shows them.

`stress fields` judges the parts by their files and by exact shapes that the kernel does not know. Of 4,957 parts from 300 seeds
of each family, no point of 518,640 lies farther off than the part itself says, and the worst takes 0.41 of that.

### Changed on purpose

- **A solid carries the error of its grid**, one number for each face: the diagonal of a cell for a field, twice that where
  distances were measured again or a blend filled a seam. It stays with the face through moves, cuts and joins, and exact faces keep zero.
  Checks in `bloodcad` answer `not_clear` within it
- **A grid that is too fine says which cell fits**, and a wall that is too thin says how thick it is and where, when one number
  or place tells. Blood says only what is wrong. `Sampling::across` and `padded` refuse numbers of cells that no grid can have
  before a grid is asked for
- **A blend finds its places before it takes memory for them** and stops at the first one too many
- **The cells are always given.** Blood takes 48 across when a call leaves them out. `Sampling::STANDARD` is that number by its name
- **The budget of a run holds in the threads of a grid**, which stop when time is up
- Names: `Implicit.box` is `Implicit::block`, and the ends of a sweep are `PathEnds::Open` or `Closed` and not `true`

### Left out

- `LatticeWall::Level`, the wall in units of the formula, exists in the kernel but not for models. Its thickness in mm depends on
  the place, and nothing refuses it when it gets thin
- brepjs calls its operations by other names. They stand in the comments of the kernel

### Tests of Blood that wait

- `a post with a blend prints without a problem` needs the checks of printing. The files of 289 blends pass `bloodcad-check`
