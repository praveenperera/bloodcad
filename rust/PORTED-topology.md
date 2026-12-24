# Choosing, measuring and features in Rust

What became of each file of the Blood engine (`cad/`) in this area. "Same" means that both engines gave the same bits on the
same shapes: `stress digest parts all 1000 400` compares every face, edge, corner, loop, name, search and error on 36,962
solids of nine families, whole, joined, cut and intersected.

## Choosing

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `chosen` | `chosen.rs` | same, but see "equal choices" |
| `select`, `select_topology`, `select_faces`, `select_edges`, `select_loops` | `topology.rs`, `topology/{faces,edges,loops,curvature,summary,found}.rs` | same |
| `select_find` | `topology/finder.rs`, `topology/finder/{faces,edges,corners,walks}.rs` | same |
| `select_error` | `inspect_error.rs` | same kinds, each with a place where there is one |
| `faces_names`, `select_names`, `select_names_error` | `faces/names.rs`, `faces/naming.rs` | same, but see "gone faces" |
| `surfaces` | `surface.rs`, `Solid::surfaces` | same |
| `select_sketch` | `Profile::corners` | left out, see below |
| `shapes*` | none yet | surfaces of files |

Models use these through `bloodcad`: `faces()`, `edges()` and `corners()` describe, `Solid::find_*`, `named*` and `topology`
answer. [docs/faces.md](docs/faces.md) shows them.

### Changed on purpose

- **Equal choices are equal.** A selection holds the leading side of each mesh edge. Blood holds the side that the search walked,
  so the same rim found by name and by description compares as two choices there
- **A gone face leaves its surface behind.** The row of a name remembers where the face was, so the fault can name the
  face that is nearest to it now. Blood only says that it is gone
- **A search without a result has a near miss** (`topology/near.rs`): the part that fits all but one condition, or misses a size by
  the least, with the size it has
- **Numbers of a finder are checked once, before the search.** A radius below zero is refused also where an earlier condition
  fits nothing, and a face of another solid behind `beside` is refused there too
- **Triangles without a recorded surface are refused** with `Unrecorded` and a place. Blood goes on to guess surfaces from
  the triangles of a file. That is `shapes*`, which is not ported yet

### Left out

- The finder for corners of a drawing. `Profile::corners` returns place, turn and whether it is in a hole, and Rust filters a list
  without a second language of conditions
- Reading a solid "as stored", without its recorded surfaces. It needs `shapes*`

### Tests of Blood that wait

Each needs an operation that this branch does not have: rounds and shells (`names stay through moves, rounds, cuts and shells`,
`picked faces and edges reach the operations`), offsets, drafts and stretches (`names through offsets, drafts, stretches and bodies`,
`faces that move onto one plane join their names there only`, `a part of a face that a moved wall may have taken is no
answer`), removing faces (`a part of a face that went with a removed boss is no answer`), fewer triangles (`names stay when a
solid gets fewer triangles`), tags (`a tag on a part of a face does not hide the others`, `a tag that grows over a whole face
selects it`) and files (`large faces stay whole through the rounding of a file`, `a file and a built part keep their own kind
of faces after a union`).

## Measuring

Weights, balance points, main boxes and outlines come out with the same bits: `stress digest sizes all 1 400` compares 18,000 lines.
Six of them differ, all in the reason for a refusal, see "a face that bulges".

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `measure` | `mass.rs` | same |
| `measure_moments` | `moments.rs` | same |
| `projection` | `skin/outline.rs` | same, but see "slices of a cone" |
| `detail_skin` | `skin.rs` | only faces that unroll. Balls, turned faces and raised or engraved surfaces belong to surface detail |
| `widest_ball`, `drawing_widths` | none here | written with the printing checks, `ball.rs` and `drawing/widths.rs` |
| `region` | `region.rs` | written with the drawings |
| `wall_reach`, `wall_error` | none yet | only shells use them, so they come with shells |

Models use these through `bloodcad`: `Solid::{balance, main_box, nearest_to, unrolled_at}` and `Balance::together`.
[docs/measuring.md](docs/measuring.md) shows them.

### Changed on purpose

- **Slices of a cone lie where they are.** Blood takes the side of a slice that runs to the tip for a slanted one, so the outline comes
  out a full turn beside the face. Its area is right, which hides it. A test here puts each point of an outline back onto the part
- **A face that bulges says so.** With a direction that points straight out of a ball, Blood names the direction. Another
  direction would not help, so Rust names the bulge

### Tests of Blood that wait

`a frame that follows the edge of a round face goes back onto it` and the raised part of `the outline of a flat face lies on
the face` need raised surfaces.
