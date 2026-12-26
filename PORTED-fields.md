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
| `simplify*` | `simplify.rs` | no step on a grid makes its triangles fewer. See PORTED-topology.md |

Models use these through `feruscad`: `Solid::blend`, `infilled`, `latticed`, `voxel_*`, `Implicit`, `Graded` and `Sampling`.
[docs/fields.md](docs/fields.md) shows them.

`stress fields` judges the parts by their files and by exact shapes that the kernel does not know. Of 4,957 parts from 300 seeds
of each family, no point of 518,640 lies farther off than the part itself says, and the worst takes 0.41 of that.

### Changed on purpose

- **A solid carries the error of its grid**, one number for each face: the diagonal of a cell for a field, twice that where
  distances were measured again or a blend filled a seam. It stays with the face through moves, cuts and joins, and exact faces keep zero.
  Checks in `feruscad` answer `not_clear` within it
- **A grid that is too fine says which cell fits**, and a wall that is too thin says how thick it is and where, when one number
  or place tells. Blood says only what is wrong. `Sampling::across` and `padded` refuse numbers of cells that no grid can have
  before a grid is asked for
- **A blend finds its places before it takes memory for them** and stops at the first one too many
- **The cells are always given.** Blood takes 48 across when a call leaves them out. `Sampling::STANDARD` is that number by its name
- **The skin over a hole goes by the triangles and not by how they are grouped.** A place counts as inside when the triangles surround it by
  more than one half, and far triangles count as one, in groups. In a mesh with holes that moves the number by up to 0.07, which put
  places near one half on the wrong side and the skin elsewhere: a scan with twelve holes lost 2 % of its volume, and sheets around a
  room gave two bodies for four. Every group now has a proven bound on its error. Where one half is within it, groups are opened until
  the side is sure, and beside a skin until the number is within 0.002. All other places keep the quick number. On 360 hard meshes no
  place is on another side than the sum of every triangle says (1,225 were). None of the 346 parts built from them has another number
  of bodies than that sum gives (23 had), and their volumes are within 0.04 % of it (one was more than six times as large). Where no place is
  near one half this takes no longer. An open scan of 182,000 triangles takes up to five times as long with small cells
- **The budget of a run holds in the threads of a grid**, which stop when time is up
- Names: `Implicit.box` is `Implicit::block`, and the ends of a sweep are `PathEnds::Open` or `Closed` and not `true`

### Left out

- `LatticeWall::Level`, the wall in units of the formula, exists in the kernel but not for models. Its thickness in mm depends on
  the place, and nothing refuses it when it gets thin
- brepjs calls its operations by other names. They stand in the comments of the kernel

## Free-form surfaces

`stress digest free all 1 300` and `stress digest stretched all 1 1500` compare whole results as `fields` does.

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `freeform`, `freeform_error` | `freeform.rs`, `freeform/{grid,net,error}.rs` | same |
| `freeform_controls`, `freeform_near` | `freeform/{controls,near}.rs` | same |
| `freeform_sheet`, `freeform_fold`, `freeform_solid` | `freeform/{sheet,mesh,web,fold,tight,wall}.rs` | same |
| `freeform_loft`, `freeform_loft_guide`, `freeform_loft_ring` | `freeform/loft.rs`, `freeform/loft/*.rs` | same |
| `loft_bulge` | `bulge.rs`, `flat_hull.rs` | same |
| `freeform_patch`, `freeform_plate`, `freeform_web` | `freeform/patch.rs`, `freeform/patch/*.rs`, `freeform/plate.rs` | same |
| `stretch` | `stretch.rs`, `stretch/{prism,slab}.rs` | same |
| `freeform_sweep` | `sweep/surface.rs` | same |

Of 7,136 solids and refusals of free surfaces 7,098 are the same. The others are refusals of surfaces that run into themselves in
several places. Since the core searches faster, it can come upon another one of these first. Of 6,000 stretches and refusals 5,981 are
the same. One refusal differs on purpose, and so do the corners of 18 parts, which stay in place (both below).

Of 3,000 skins of sweeps, with the 7,320 solids and refusals that come from them, 7,302 are the same, once the place of a bulge in Blood is
put on its path. Sixteen refusals name another one of several places, and two guided solids differ slightly in triangle hash with the same
triangle count and 0 judge faults (after scaling mark spacing with path length).

Models use these through `feruscad`: `Wire`, `FreeSurface`, `FreePatch`, `GuidedLoft`, `SurfaceSweep`, `Solid::stretched`
and `Solid::stretched_at`. [docs/surfaces.md](docs/surfaces.md) and [docs/stretch.md](docs/stretch.md) show them.

`stress free` judges walls, blocks and filled solids of eleven kinds of surfaces by points that the kernel does not see, on the
exact surface, on both sides of a wall, and against the matching solid sweep: 2,400 surfaces of the first eight kinds and 600 skins
of sweeps (200 each of one outline, of changing outlines and of guides; 551 solids and 23,875 places compared), 0 wrong and each
refusal explained. `stress stretched` compares each part place by place with the one
before: 3,000 parts with 118,891 places, 0 wrong. It takes a refusal as right only where a piece ends in the slab.

### Changed on purpose

- **A stretch tells a leaning wall apart from a face that is not flat**, with a place on the wall. Blood says `NotFlat` for both
- **A stretch that takes too much says how much can go away**, and that much works. Where nothing can, it says that the part does not
  run straight there
- **A stretch that takes the whole straight piece at the back end says how much of it can go away.** Blood says `Missed` there, as its
  plane ends up on the end of the part
- **A plane in the open air between two bodies is refused for both ways.** Blood refuses to make such a part longer, but moves its
  bodies closer for a distance below zero
- **Knots that tear a ring open or leave a control point without any pull are refused.** Blood takes them at the ends, and fills a torn
  ring as if it were whole
- **A stretched part from a grid keeps the error of its faces**
- **A stretch that leaves a thin wall moves no corner.** Both ends of the slab meet in the middle of that wall, and the points of this seam
  now go before specks are merged. In Blood a corner closer than 0.02 µm to one of them goes there, which takes up to 0.02 mm³ from a
  bar of 160 mm, or refuses the very distance that a refusal named
- **A sweep that swells past its outlines says where on its path.** Blood names the place on a straight upright surface that it bends
  afterwards, which the caller never sees
- **Two equal round stops in a smooth sweep are not refused as too fine.** Rounding when turning one circle onto the other left a
  tiny gap that divided the bend of the other stops into millions of twist steps; Blood has this fault too
- **Skin sweeps keep both path ends, check every curve joint, and measure seam mismatch across the whole outline.** Blood merges stops
  within `1e-7` of the path length (which can drop `1.0`, clip a tiny end curve on a long wire, or skip a corner) and checks closed-seam
  mismatch only at the first pole
- **A wall along a skin sweep checks for creases at inner path joints.** Blood sets `may_crease` only from the outline, so a curvature jump paired with growth, twist, a changing outline, or a turning frame at a curve joint on a smooth outline can silently thin a wall instead of returning `Creased`
- More refusals carry a place, such as a guide that misses an outline

## Trimmed bodies

These hold what a STEP file holds: exact surfaces, cut out along edges. A reader of such files makes them, and models do not.

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `trimmed` | `trimmed.rs`, `trimmed/{surface,rings,work,fill,flat,facets,detail,error}.rs` | same |
| `trimmed_curve` | `trimmed/{curve,edge_spline,knots}.rs` | same |
| `trimmed_roll`, `trimmed_sheet` | `trimmed/{roll,unroll,sheet,way}.rs` | same but for three better rules |
| `trimmed_spline`, `trimmed_swept` | `trimmed/{surface,swept,knots,simplest}.rs` | same |
| `trimmed_sew` | `trimmed/sew.rs` | same |

Before the three rules below, all 1,500 bodies of five families were the same in both engines. With them the bodies from flat and round
walls still are, and a wave or an egg can have about one more triangle in a hundred.

`stress trimmed` judges random bodies by the shapes that they were made from: 2,000 bodies, 0 wrong and 1 refused. That one is a
ball in halves whose rim does not say which half is meant.

### Changed on purpose

- **A free facet is compared with its surface in the middle too**, and not only along its sides. Blood misses a bump that lies
  inside of one facet beside a straight edge, and is off by twice the tolerance there
- **A corner that is off the tip of a cone by the digits of a file is the tip.** Blood gives the face a sliver
- **The search for a place on a surface goes on where its steps ran out**, and does not take the last one for an answer. In Blood an edge
  can lie 0.00006 mm beside its surface
- **A turned surface that starts beside a knot by a rounding starts at the knot.** Its pole was there twice otherwise, and a search beside
  the pole could stop at it. Blood has this fault too
- More refusals carry a place

## Frames and trusses

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `frame` | `frame.rs`, `frame/{plan,error}.rs` | same |
| `tree` | `tree.rs` | same, came with the core |

`stress digest frames all 1 850` gives the same 1,700 solids and refusals in both engines. `stress frames` judges places around all bars
by the distance to their middle lines and balls: 3,000 frames, 0 wrong.

Models use these through `feruscad`: `Bar`, `Solid::frame` and `FrameOptions`. [docs/frames.md](docs/frames.md) shows them.

### Changed on purpose

- Every refusal has a place where one shows it
- A radius of the balls that is not above zero is no size (`BadBall`). Blood says that such balls are too small
- Balls that are too small are refused at the point that needs the largest one. Blood names the first point, and the size that it
  tells can be too small for the next one
- Whether a frame may fall apart is `FrameBodies::One` or `Several`, and not `true`
- In `feruscad` a bar goes from place to place. Nobody numbers points, so no number can be wrong and no point can be left over
