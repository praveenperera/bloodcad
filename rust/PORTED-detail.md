# Surface detail in Rust

What became of each file of the Blood engine (`cad/`) in this area. "Same" means that both engines gave the same bits on the
same shapes: `stress digest skins all 1000 3000` puts random drawings on 12,000 tubes, funnels, hollow balls and barrels. Each is
raised, engraved, cut through and projected both ways, and every corner, triangle, face number and refusal with its place is
compared. `stress digest grips` did it with 2,000 grips, and `stress digest textures all 1 320` with 4,480 textures.

## Drawings on faces

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `detail` | `detail.rs`, `detail/{strips,cells,tool,error}.rs` | same |
| `detail_skin` | `skin.rs`, `skin/{base,span,unrolled,outline}.rs` | same |
| `detail_ball` | `skin/ball.rs`, `detail/cone.rs` | same |
| `detail_turned` | `skin/turned.rs`, `skin/turned/{gather,line}.rs`, `detail/stretch.rs` | same |
| `detail_net` | `detail/net.rs`, `detail/texture/net.rs` | same |
| `detail_through` | `detail/through.rs` | same |
| `detail_project` | `detail/project.rs` | same |
| `detail_ground` | `detail/{stretch,whole}.rs`, `detail/texture/ground.rs` | same |
| `detail_places` | none yet | wires on a skin need wires in space |
| `detail_grip` | `detail/grip.rs` | same |
| `detail_texture` | `detail/{heights,texture}.rs`, `detail/texture/{net,sheet,ground,ends,build}.rs` | same |
| `detail_free`, `detail_inlay`, `detail_nozzle` | none yet | next |

Models use these through `bloodcad`: `Solid::{skin_at, raised, engraved, pierced, raised_along, engraved_along}`, `Skin`,
`Projection`, `Projected` and `Unrolled::skin`, as [docs/detail.md](docs/detail.md) shows, and
`Solid::{gripped, whole_skin_at, raised_texture, engraved_texture}` with `Grip`, `HeightMap` and `Texture`, as
[docs/textures.md](docs/textures.md) shows.

`stress skins` judges the parts by their files and by the exact surface of the host. Of 8,000 drawings from seeds 1000 to 2999, 24 are
refused, and 2 of these should not be, see "areas that nearly touch". No part is wrong.
`stress textures all 31 200` judges 2,800 textures on walls, vases, bowls, pods and rings, with 0 faults and the same counts in both
engines. 77 of them are refused, all on bowls and funnels.

### Changed on purpose

- **A refusal says what fits**: the length around a part, the reach on a ball or the stretch where the surface leans. For a height or a
  depth `bloodcad` looks for the largest that works, in steps of 0.01 mm, and has made the detail with it before it says so
- **A cut that breaks through is called that.** Blood says that part of the drawing has no surface, as over an edge. When a smaller
  depth works, `bloodcad` says `through_wall`, or `blocked` when a raised drawing runs into an overhang. Nobody has to name
  the thickness of a wall, as Blood asks for
- **Only a cut has open ends** in `bloodcad`. In Blood every texture takes them, and a raised one with them is refused
- **A wrong option of a texture is `BadTexture` and names the option**. Too many triangles are refused with the count and the limit
- **The stretch of a projection is part of its direction**, `Projection`, and is refused below 1

### Known limits, the same in Blood

- **Steep sides in round walls**: the side of a deep cut that crosses the wall at a slant is up to 0.14 mm off between its edges, at 4 mm
  deep. The edges themselves are right
- **A projected cut in a ball** gave a part with corners too close for a file in 2 of 511 random drawings
- **Areas that nearly touch**: two areas of one drawing that keep less than about 0.01 mm apart can be refused in a cut through a wall,
  where the drawing gets narrower on the way in

### Left out

- The thickness of the wall, which Blood takes for grips and textures. The faces that the cut meets tell the same
- `bloodcad` makes grips and textures at the standard tolerance. The kernel takes any
- Triangles that nobody recorded a surface for, as in a file, are refused with `Unrecorded`. Blood finds their surfaces first. That is
  `shapes*`, which is not ported yet

### Tests of Blood that wait

- What a nozzle loses of a grip or a texture. It comes with `detail_nozzle`
- Wires on a skin, which are most of `detail_places_tests` and parts of the tests for balls and turned faces
