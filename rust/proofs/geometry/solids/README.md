# Whether a Boolean gives the solid that was asked for

This folder is about joining, cutting and intersecting solids: how triangles are cut into pieces, how the pieces are put together, and what
cleaning may change afterwards. Which pieces are kept, and the signs that decide it, are in [`rust/proofs/lean`](../../lean/README.md).

**No proof here runs on the Rust code itself.** Lean proves things about formulas that were written down from the code, and a test compares the
code with them. Such a tie is evidence and no proof.

The ties look at all triangles of two solids, while `union`, `cut` and `intersect` leave out those that are far from the other one. Whether both
ways end at the same solid is only tested, by `stress chains` and `tests/chains.rs`.

## The command

It needs [elan](https://github.com/leanprover/elan), which gets Lean 4.37.1. Mathlib is not used. In `lean/`:

```sh
cargo run -- lean           # checks all proofs and what they rest on
cargo run -- changed        # tells which functions are no longer those that were compared with their proofs
cargo run -- ties           # runs the tests that compare the code with the proofs
cargo run -- faults [WORD]  # puts mistakes into a copy, one after the other. A proof or a tie has to find each
cargo run -- record         # notes the functions as they are, after a look at the theorems that `changed` names
```

The proofs contain no `sorry`, and rest on nothing but `propext`, `Classical.choice` and `Quot.sound`, which belong to Lean.

## What is proven

All of this is about lists and whole numbers. None of it says where a point lies after rounding.

### Cutting a triangle into pieces

`Clip.lean`, about `crates/kernel/src/clip.rs`. The tie is `boolean/pieces.rs`.

| Claim | Theorem | Function |
| --- | --- | --- |
| The pieces go around every place as often as the outline does, whichever corner goes next | `pieces_go_around` | `clip_loop`, `emit` |
| Joining a hole to the outline changes nothing about that | `bridge_goes_around` | `bridge` |
| When no piece lies the wrong way round, each place is covered just as often as the outline says, so once inside of a simple one | `covered_once` | `emit` |
| An outline of `n` corners makes `n - 2` pieces | `piece_count` | `clip_loop` |

**Not proven**: that no piece lies the wrong way round. Rounding decides that, and some do, by less than a hundred-millionth of a millimeter
in the tie.

### Putting the pieces together

`Cutting.lean`, about `crates/kernel/src/boolean/seams.rs`. The ties are `boolean/pieces.rs` and `boolean/seams/balance.rs`.

| Claim | Theorem | Function |
| --- | --- | --- |
| On each edge of a solid there are as many starts as ends | `along_balances` | `Cutting::run` |
| So there are on each line where two triangles meet | `line_balances` | `Cutting::traces`, `Edges::trace` |
| Where starts and ends balance, the split in the middle parts them | `split_is_clean` | `pair_stops` |
| Each crossing and each corner that stays starts one side of a face and ends one | `crossing_has_two`, `corner_has_two` | `Rings::fill` |

This holds for any answers of the questions about signs, on two conditions:

- The same question gets the same answer. That is proven in `rust/proofs/lean`, under the conditions that stand there
- A pair of an edge and a triangle that is left out has no crossing. `passes_beside`, the search of the tree and the box in `winding` leave
  pairs out to save time. **Nothing proves that they are right to.** The tie finds the balance in all of its pairs with these shortcuts in place

### Cleaning

`Edits.lean`, about `crates/kernel/src/boolean/clean.rs` and the files below it. The tie is `boolean/clean/merge/ties.rs`.

| Claim | Theorem | Function |
| --- | --- | --- |
| A closed surface stays closed when an edge is swapped | `swap_closed` | `swap_edge` |
| When a point goes somewhere else | `moved_closed` | `close_edge` |
| When an edge without length goes away with its two triangles | `edge_closed` | `close_edge` |
| When doubled edges come apart, or two triangles back to back go away | `untangle_closed`, `back_to_back_closed` | `untangle` |

What comes before cleaning has one more claim: when a Boolean has put the pieces together, `Draft::part_fans` gives each fan of triangles a point
of its own (`one_fan_each`). After every edit of the tie each point has one fan too, which is tested and not proven.

`edge_closed` leaves out two triangles that share more than the one edge. The tie does those too, and finds the surface closed after each.

**Not proven**: `flatten.rs`, which fills flat faces again and joins their sides anew, its helpers `borders.rs`, `old_faces.rs`, `outline.rs` and
`rings.rs`, and `crumbs.rs`. No theorem, tie or planted mistake is about them. If one of them opened a surface, only the tests of whole Booleans could tell.

**Not proven either**: how far cleaning moves the surface. There is no bound over all steps, see [below](#what-is-known-to-go-wrong).

## What is tested

The kernel tests check that a flat patch keeps a crossing shared by two sides. A moved border must end on the current rim
and stay inside it for either winding direction. It cannot cross another border, skip a corner along a straight side or
duplicate a rim edge of zero length. When a patch is filled again with borders, folds higher than the current speck need
repair. This includes triangles perpendicular to the patch on either face. If a thinner fold remains,
the total triangle area must decrease. The closed island test in `tests/flush_names.rs` checks the name and area on each
side of the border after the step disappears.

`stress hostile FAMILY|all FIRST COUNT` in `crates/stress` makes solids that are hard to combine, and judges the result with whole numbers of
any length instead of the kernel. The families have faces that are flush to within a few billionths of a millimeter, slivers, many planes through
one line or point, tangent cylinders, thin walls, large solids beside tiny ones, and chains of 100 steps. `tests/hostile.rs` does some of each
with all other tests.

## What is known to go wrong

Each has a test that replays it. Those marked open are ignored tests, and fail when they are run.

| What | Size | Test |
| --- | --- | --- |
| A non-crossing result can still touch itself along a crease, which `FileMesh::new` refuses with `TouchingSurfaces` | Valid solid; refused when written to a file | `a_result_does_not_cross_itself_along_edges` |
| Where several corners of a flat face lie within a speck of each other, the border between two face names can get lost | Geometry is right; 2 of 2,000 random piles of 3 to 6 boxes, where a triangle reaches some millimeters over the border | `boxes_piled_at_random_keep_their_names` |
| A stuck corner at an acute crease can let the second solid win a flush face. Open | Geometry is right; 0.158 mm² of a flush face takes the cutter's name | `the_first_solid_keeps_its_name_on_a_flush_face_beside_a_crease` |
| Sheets under about two specks may count as nothing, and it can depend on the order | Up to 0.00004 mm thick | `sheets_under_two_specks_can_count_as_nothing_in_one_order` |

Runs of edges shorter than a speck no longer walk a corner away in the tested replays (`a_corner_stays_beside_a_run_of_short_edges` and `Hostile::Fine` pass; edge merges and sliver swaps cap each surviving triangle's recorded drift at two specks across speck merges and in-plane slides, though triangles that collapse completely away drop their drift and `flatten` and `unfold` sit outside that cap).

Steps that each reach less than a speck farther than the last are ignored one by one, and the error adds up. After 100 such steps up to
0.0008 mm were measured. `steps_below_a_speck_add_up_to_a_few_thousandths_at_most` does the worst of them again.

A speck is 0.00002 mm whatever the size of the part. A file in meters that was taken for millimeters, cut, and only then made 1,000 times larger
has specks of 0.02 mm: a detail smaller than that can get lost. Round sides with points closer than that stay within 0.001 mm in `tests/units.rs`,
as the edges between their flat pieces are drawn again when a face is filled anew. Read with its unit, the same part is cut without any of that.

Measured once, and by no test here: cuts moved the surface of text, SVG drawings, repaired scans and hulls by at most 0.000023 mm, and by 0.00013 mm
in a drawing with an arc of a thousandth of its unit.
