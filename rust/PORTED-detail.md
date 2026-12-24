# Surface detail in Rust

What became of each file of the Blood engine (`cad/`) in this area. "Same" means that both engines gave the same bits on the
same shapes: `stress digest skins all 1000 3000` puts random drawings on 12,000 tubes, funnels, hollow balls and barrels. Each is
raised, engraved, cut through and projected both ways, and every corner, triangle, face number and refusal with its place is
compared.

## Drawings on faces

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `detail` | `detail.rs`, `detail/{strips,cells,tool,error}.rs` | same |
| `detail_skin` | `skin.rs`, `skin/{base,span,unrolled,outline}.rs` | same |
| `detail_ball` | `skin/ball.rs`, `detail/cone.rs` | same |
| `detail_turned` | `skin/turned.rs`, `skin/turned/{gather,line}.rs`, `detail/stretch.rs` | same |
| `detail_net` | `detail/net.rs` | same for drawings, the nets of textures are not here yet |
| `detail_through` | `detail/through.rs` | same |
| `detail_project` | `detail/project.rs` | same |
| `detail_ground` | `detail/{stretch,whole}.rs` | the part that drawings need |
| `detail_places` | none yet | wires on a skin need wires in space |
| `detail_grip`, `detail_texture`, `detail_free`, `detail_inlay`, `detail_nozzle` | none yet | next |

Models use these through `bloodcad`: `Solid::{skin_at, raised, engraved, pierced, raised_along, engraved_along}`, `Skin`,
`Projection`, `Projected` and `Unrolled::skin`. [docs/detail.md](docs/detail.md) shows them.

`stress skins` judges the parts by their files and by the exact surface of the host. Of 8,000 drawings from seeds 1000 to 2999, 24 are
refused, and 2 of these should not be, see "areas that nearly touch". No part is wrong.

### Changed on purpose

- **A refusal says what fits**: the length around a part, the reach on a ball or the stretch where the surface leans. For a height or a
  depth `bloodcad` looks for the largest that works, in steps of 0.01 mm, and has made the detail with it before it says so
- **A cut that breaks through is called that.** Blood says that part of the drawing has no surface, as over an edge. When a smaller
  depth works, `bloodcad` says `through_wall`, or `blocked` when a raised drawing runs into an overhang. So models do not have to
  name the thickness of a wall, which the kernel can still take
- **The stretch of a projection is part of its direction**, `Projection`, and is refused below 1

### Known limits, the same in Blood

- **Areas that nearly touch**: two areas of one drawing that keep less than about 0.01 mm apart can be refused in a cut through a wall,
  where the drawing gets narrower on the way in

### Left out

- Triangles that nobody recorded a surface for, as in a file, are refused with `Unrecorded`. Blood finds their surfaces first. That is
  `shapes*`, which is not ported yet

### Tests of Blood that wait

- Letters: `letters in a steep hole come out whole`, `a name goes around a knob`, `a bent name keeps level around a cone`. They come
  with text
- Wires on a skin, which are most of `detail_places_tests` and parts of the tests for balls and turned faces
