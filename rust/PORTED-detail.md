# Surface detail in Rust

What became of each file of the Blood engine (`cad/`) in this area. "Same" means that both engines gave the same bits on the
same shapes: `stress digest skins all 1000 3000` puts random drawings on 12,000 tubes, funnels, hollow balls and barrels. Each is
raised, engraved, cut through and projected both ways, and every corner, triangle, face number and refusal with its place is
compared. `stress digest grips` did it with 2,000 grips, `stress digest textures all 1 320` with 4,480 textures and
`stress digest inlays all 1 3200` with 3,200 inlays. `stress digest nozzles all 1 660` compared what a line leaves of 3,960 drawings
of six kinds. `stress digest textures`
also did it with 1,600 textures on free surfaces of four kinds. `stress digest wires all
1 1000` compared the lines of 4,000 drawings and paths on walls. The numbers of a nozzle for grips and textures are the same for 1,840 grips and 1,232 textures.

Changes on purpose came later and move bits, against Blood with the same seeds:

| `stress digest` | Lines | Different | Why |
| --- | --- | --- | --- |
| `wires all 1 1000` | 4,000 | 16 | arcs whose ends were moved, four drawings on four faces each |
| `textures all 1 20` | 360 | 20 | the depth that the line leaves, in no shape |
| `grips all 1 200` | 800 | 95 | slanted grooves that keep their depth, and open ends that cut through a wall |
| `inlays all 1 300` | 300 | 38 | rows in deep sides |
| `nozzles all 1 40` | 240 | 0 | |
| `skins all 1 40` | 160 | 147 | rows in deep sides, and the zigzag in the walls of projected drawings |

With the old rule put back, the lines, the textures, the grips and 1,300 inlays are the same as in Blood again.

## Drawings on faces

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `detail` | `detail.rs`, `detail/{strips,cells,tool,error}.rs` | same |
| `detail_skin` | `skin.rs`, `skin/{base,span,unrolled,outline}.rs` | same |
| `detail_ball` | `skin/ball.rs`, `detail/cone.rs` | same |
| `detail_turned` | `skin/turned.rs`, `skin/turned/{gather,line}.rs`, `detail/stretch.rs` | same |
| `detail_net` | `detail/net.rs`, `detail/texture/net.rs` | same |
| `detail_through` | `detail/through.rs` | same where Blood makes the hole |
| `detail_project` | `detail/{project,landing}.rs` | where a drawing lands changed, the walls below |
| `detail_ground` | `detail/{stretch,whole}.rs`, `detail/texture/ground.rs` | same |
| `detail_places` | `detail/places.rs`, `Skin::place` in `skin.rs` | same |
| `detail_grip` | `detail/grip.rs`, `detail/grip/exits.rs` | same, but for slanted grooves where rounding hid that nothing fades, and for what an open end may meet |
| `detail_texture` | `detail/{heights,texture}.rs`, `detail/texture/{net,sheet,ground,ends,build}.rs` | same |
| `detail_inlay` | `detail/inlay.rs`, `detail/inlay/{column,floor}.rs`, `plane_fit.rs` | same |
| `detail_nozzle` | `detail/nozzle.rs`, `detail/nozzle/picture.rs`, `detail/texture/drawn.rs` | same, but for the depth of a texture |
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
Three families judge what drawings, grips and holes may not do, seeds 1 to 2000 of each with 0 faults. `skins landing` drops drawings past
shelves, holes and stairs that wind over themselves, whose heights the judge knows by formula: 1,506 refused. `skins open-grip` cuts
grips over the ends of rods, tubes and cups with bevels, shoulders, holes and seats, and of bent walls: 498 refused. `skins small`
pierces the walls of `skins all` at 0.05 to 0.25 of their size: 9 refused, whose drawings have points too close to cut between them.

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
- **A drawing lands on the first surface below its plane.** Blood looks up and down from the plane and takes the topmost surface, so a drawing
  between a roof and a floor went onto the roof. It also took an area that lands twice, on a stair that winds over its own start, where
  the second layer made up for a hole, and one that crosses the step where a stair ends beside its start, where a groove came out
  through the riser. One place, `detail/landing.rs`, now says for raised, engraved and inlaid drawings where each area
  lands. A plane inside of the material is `StartsInside`, and an area that lands on several pieces is `OffFace`. With the plane above
  the part, and one surface below it, the bits are the same as in Blood
- **An inlay is cut only where its area lands.** The floor under a shelf went on below other areas, and Blood cut a second inlay there: 48 mm³ for
  two squares that take 32
- **Slanted grooves keep their depth in the middle of a band.** Blood decides by comparing two shares of the depth whether the
  grooves run out between two rows. Where these differ only in the last bit, as with runs of 0.7 mm in a band of 20 mm, it takes the
  few rows of a run, and the long triangles between them cut in up to 0.14 mm deeper than the grooves. The ends now say it themselves
- **An open end of a grip lets no groove out through a wall.** Blood does not look where grooves with an open end come out. Grooves of
  0.8 mm in a wall of 0.5 mm cut a tube into 31 pieces. The grooves may now leave the part only where it ends, through a lid, a
  bevel, a shoulder or a slanted end
- **The depth of a texture counts after the line has rounded it.** Blood takes it from the map, so a ridge that no nozzle prints let a texture
  pass that is too flat. Two tests of Blood ask for the old depth, and here for what the line leaves: waves of 0.54 mm that
  are 1.5 mm long keep 0.27 mm, less than two layers
- **A thin wall around a small radius can be pierced.** The first look for the end of a wall goes 2 mm deep, where the sides of a hole around
  a radius below that meet. Blood refuses it as too deep, also with a wall of 0.1 mm. The search now stops short of that place.
  Behind the wall the tool goes on for up to 1 mm, and where its sides or two areas meet on that way, it now ends right behind the wall
- **A size that a fault recommends works.** For an inlay without a depth Blood has no advice, and `bloodcad` named depths below zero
- **A wire lies within the reach all the way**, and not only at the points that make it, and is longer than 0.00002 mm. Only `Loop::on` can
  still pass the reach, on a plane near its end, as it cannot fail. What is made from it is refused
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
