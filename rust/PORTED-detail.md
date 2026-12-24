# Surface detail in Rust

What became of each file of the Blood engine (`cad/`) in this area. "Same" means that both engines gave the same bits on the
same shapes: `stress digest skins all 1000 3000` puts random drawings on 12,000 tubes, funnels, hollow balls and barrels. Each is
raised, engraved, cut through and projected both ways, and every corner, triangle, face number and refusal with its place is
compared. `stress digest grips` did it with 2,000 grips, `stress digest textures all 1 320` with 4,480 textures and
`stress digest inlays all 1 3200` with 3,200 inlays. `stress digest nozzles all 1 660` compared what a line leaves of 3,960 drawings
of six kinds. `stress digest textures`
also did it with 1,600 textures on free surfaces of four kinds. `stress digest wires all
1 1000` compared the lines of 4,000 drawings and paths on walls. The numbers of a nozzle for grips and textures are the same for 1,840 grips and 1,232 textures.

Two of the changes below came later and move bits. Rows in deep sides change 38 of the first 300 inlays, and arcs whose ends were moved
change 16 of the 4,000 lines, four drawings on four faces each. With both switched off, the 4,000 lines and 1,300 inlays are the
same as in Blood again.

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
| `detail_places` | `detail/places.rs`, `Skin::place` in `skin.rs` | same |
| `detail_grip` | `detail/grip.rs` | same |
| `detail_texture` | `detail/{heights,texture}.rs`, `detail/texture/{net,sheet,ground,ends,build}.rs` | same |
| `detail_inlay` | `detail/inlay.rs`, `detail/inlay/{column,floor}.rs`, `plane_fit.rs` | same |
| `detail_nozzle` | `detail/nozzle.rs`, `detail/nozzle/picture.rs`, `detail/texture/drawn.rs` | same |
| `detail_free` | `detail/texture/free.rs`, `detail/texture/free/{way,bent,net}.rs`, `detail/texture/ground.rs` | same |

Models use these through `bloodcad`: `Solid::{skin_at, raised, engraved, pierced, raised_along, engraved_along}`, `Skin`,
`Projection`, `Projected`, `Unrolled::skin`, `Path::on_skin` and `Loop::on_skin`, as [docs/detail.md](docs/detail.md) shows, and
`Solid::{gripped, whole_skin_at, raised_texture, engraved_texture}` with `Grip`, `HeightMap` and `Texture`, as
[docs/textures.md](docs/textures.md) shows. On free surfaces it is `FreeSurface::{skin_at,
whole_skin}`, `FreeSkin` and `Solid::{raised_free_texture, engraved_free_texture}`. `Solid::{inlaid, inlaid_along}` with `Inlay` and `InlayLip`, and `Nozzle` with its checks, are in
[docs/inlays.md](docs/inlays.md).

`stress skins` judges the parts by their files and by the exact surface of the host. It also looks at places on the sides of each detail, which
must lie within 0.03 mm of the way straight down from the drawing. Of 24,000 drawings from seeds 1 to 6000, 44 are refused, all as
they have areas that nearly touch or would meet on the way in. No part is wrong.
`stress skins fall 1 12000` lets 12,000 drawings fall onto balls up to 80 mm from the origin: 1 refused, 0 wrong. Before the changes below
it found 14 faults in the first 6,000.
`stress textures all 31 200` judges 2,800 textures on walls, vases, bowls, pods and rings, with 0 faults and the same counts in both
engines. 77 of them are refused, all on bowls and funnels. On free surfaces
`stress textures free-shade` judges the walls of shades, `free-sheet` sheets, `free-pipe` pipes that bend and `free-pulled` sheets from uneven control
points, against a net of 40,000 places: seeds 1 to 2000 of the last and 1 to 200 of the others gave 0 faults and 18 refused, all where the surface
bends more tightly than the relief is deep. `stress skins inlay 1 3000` judges 3,000 inlays, with 0 faults and 51 refused in both.

### Changed on purpose

- **A drawing that falls onto a ball always gives a part that a file can hold.** In Blood an edge of the wall could run right through the edge
  of a facet, which left triangles too thin for a file, in 5 of 690 random cuts. The straight walls now go up in a zigzag that no
  facet edge meets, so projected walls differ from Blood on purpose
- **Rounding does not refuse a projected drawing.** Blood compares volumes as thin as a foot of 0.01 mm to a millionth, and refused 1 in 200
  drawings on a ball that were right. What rounding moves is now allowed, less than a cube of 0.1 mm
- **Deep sides in round walls follow the drawing all the way down.** A side that crosses the wall at a slant is twisted, and Blood lays two
  triangles over it, which are up to 0.14 mm off between its edges at 4 mm deep. Such sides now have as many rows as they need to stay
  within the chord, all of one area the same number. So `stress digest skins` and `inlays` differ from Blood here. They were the
  same in every case at the merge of inlays, before this change
- **A refusal says what fits**: the length around a part, the reach on a ball or the stretch where the surface leans. For a height or a
  depth `bloodcad` looks for the largest that works, in steps of 0.01 mm, and has made the detail with it before it says so
- **A cut that breaks through is called that.** Blood says that part of the drawing has no surface, as over an edge. When a smaller
  depth works, `bloodcad` says `through_wall`, or `blocked` when a raised drawing runs into an overhang. Nobody has to name
  the thickness of a wall, as Blood asks for
- **Areas a hair apart are called areas that meet**, with the place between them. Two areas 0.00045 mm apart, as at seed 553 of `skins bulge`,
  end in a fold that no Boolean can undo, and Blood says that the surface of the part folds back onto itself, without a place
- **What a nozzle cannot print is a fault with a size**: `Nozzle::check_drawing`, `check_relief`, `check_grip` and `check_texture`. Blood gives only
  the answers and numbers, which a model has to ask for
- **A wrong lip is refused before any geometry**, with both sizes
- **An inlay can have a gap** for a piece that is printed on its own, `InlayFit::Gap`. Blood has none. A gap that would swallow a stroke of the
  drawing is refused
- **Only a cut has open ends** in `bloodcad`. In Blood every texture takes them, and a raised one with them is refused
- **A wrong option of a texture is `BadTexture` and names the option**. Too many triangles are refused with the count and the limit
- **The stretch of a projection is part of its direction**, `Projection`, and is refused below 1

- **A line follows an arc whose end was moved.** A Boolean of drawings moves the end of an arc onto its neighbor by up to 0.00006 mm. Blood
  finds no curve over that step and calls the outline too fine. The way is now spread over the arc
- **An engraved texture never shortens the part at an open end.** Where the wall is thinner than the relief, the cut could come out over the
  rim into the hollow. That leaves no hole, so Blood takes it, and the funnel of seed 81070 lost 0.19 mm of its height. It is now
  refused with the place
- **A refusal on a free surface has a place** where Blood has none: a height at which no face lies, a map that cannot close and cells that would be
  too fine
- **The judge looks closer where a texture is refused.** A bend can be narrower than the net of places, and Blood's judge then calls a right
  refusal a fault, as at seeds 982 and 1359 of `free-pulled`

### Known limits, the same in Blood

- **A projected drawing may miss a speck of its area**: 1 of 12,000 random drawings on balls is refused with `off_face`, as 0.000006 mm² of it
  found no surface. A drawing moved by any amount works
- **Areas that nearly touch**: two areas of one drawing that keep less than about 0.01 mm apart can be refused in a cut through a wall,
  where the drawing gets narrower on the way in

### Left out

- The thickness of the wall, which Blood takes for grips, textures and inlays. The faces that the cut meets tell the same
- `bloodcad` makes grips and textures at the standard tolerance. The kernel takes any
- Triangles that nobody recorded a surface for, as in a file, are refused with `Unrecorded`. Blood finds their surfaces first. That is
  `shapes*`, which is not ported yet

### Tests of Blood that wait

- A texture on a loft with shaped ends, which waits for `loft_shaped`
- A rod that follows a wire on a face, which waits for `sweep`

The pipes of `stress textures free-pipe` are a tube around a bend by a formula, as sweeps of free surfaces are not here yet. Both engines get the
same ones for the comparison.

One test of inlays uses another shape than in Blood, as smooth lofts of profiles are not here yet: the free handle has 40 flat bands instead of 8 smooth ones.
