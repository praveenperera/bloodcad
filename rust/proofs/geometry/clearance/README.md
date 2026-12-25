# Clear parts and free movements

Can FerusCAD say that parts are clear of each other, or that a movement is free, when they are not? This folder has
proofs about the parts of the search that decide this, and a list of the cases in which the answer is wrong.

[Verus](https://github.com/verus-lang/verus) proves the claims below about models, which are copies of the functions with
the geometry behind them taken as given. A proof about a model is no proof of the code. Ordinary tests run the code and
the models, or the code and a search without any shortcut, on the same inputs. Nobody needs the tool to build, test or use
FerusCAD.

## 1. Proven

With Verus 0.2026.12.20, for models. All numbers are exact there, and lengths and counts have no limit but those of the
types.

| Claim | Model | Function |
| --- | --- | --- |
| In a stretch of a movement, no place of a part moves faster than the first sum of `bend`, and its velocity changes by no more than the second one. For any number of turns and slides one after the other, around any axes, near or far | [bend.rs](verus/bend.rs), `no_place_bends_more` | `Frame::bend` in `kernel/src/motion/leg.rs` |
| When the search for the first contact tells of none, each pair of triangles was farther apart than the clearance at every moment of the way. When it tells of one, this holds up to an instant before it, and two triangles are as close as it says there. When it is only to look at the way before another contact, the last instant before that is left out | [decide.rs](verus/decide.rs), `decide` | `Search::hunt` and its loop `Search::decide` in `kernel/src/motion/search.rs`, for the goal `FirstContact` |
| When the search for the smallest gap tells of none, each pair was farther apart than the limit at every moment, but for 1e-9 mm of room. Without a limit, that is the gap to beat less the accuracy. When it tells of one, two triangles are that far apart at some moment, and no gap is smaller by the accuracy or more, unless the parts touch. No pair that comes closer than `NO_TOUCH` is ever left out | [nearest.rs](verus/nearest.rs), `nearest` | the same, for its goal `SmallestGap` |
| An effort that is used up is told as such, and never as a free way | both | the same |
| The least distance of two solids is that of all pairs of triangles, whatever branches were left out, unless one was near enough to stop | [pruned.rs](verus/pruned.rs), `least_gap` | `least_gap2` in `kernel/src/gap.rs` |
| A short list of neighbors has all boxes that meet the probe, or says that it was cut. What `skips` names is all that may be missing | `collect_few` there | `collect_few` and `collect_unless` in `kernel/src/tree.rs` |
| A search for two boxes that meet asks about each such pair, but for those that `skips` names, before it says that there is none | `any_meeting_unless` there | `any_meeting` and `any_meeting_unless` in `kernel/src/tree.rs` |
| A budget that is used up is an error in each of these, and never an answer | the same | the same |

What the proofs take as given, as conditions that stand in the models and not as `assume`:

- `bend.rs`: the rules for the velocity on a body that turns or slides while it is carried, and that a place which is never
  faster than `v` gets no farther than `v` times the time. From the bound on the change it follows that a place leaves its
  straight line by at most `turn * half² / 2`, which is Taylor's theorem and is not proven here either
- `decide.rs` and `nearest.rs`: each answer about two nodes or two triangles is right (`look_into`, `unclear`, `apart`, `Turning`)
- `pruned.rs`: a box holds what is below its node, and the distance of two boxes is no more than that of what they hold.
  The first one is proven for a model of the tree elsewhere

## 2. What the tool found that is no fault of the product

- `Search::hunt` puts a pair that touches in the middle of a stretch back only while the stretch is longer than an instant.
  So the contact that it tells may be up to one instant late, 1e-7 of the way, and the claim says so

## 3. Faults in the product

Each has a test that expects the right answer and is ignored until the fault is gone.

- **A search that gives up calls an overlap thin.** `has_room` stops after 30,000 cells and answers as if no ball fitted. So
  when two bodies share a wide shell that is thinner than the rounding, a tooth that goes 1 mm deep beside it is not told
  (`a_deep_overlap_is_found_beside_a_wide_and_thin_one_that_is_round`)
- **Two parts that stand too close hide two that overlap.** `check_plate` leaves out a pair when another one lacks more room
  than the boxes of the pair lack, also when these boxes are in each other. Nobody can choose the place of a part, so this
  only matters if the layout itself goes wrong
  (`parts_that_overlap_are_told_beside_others_that_only_stand_too_close`)
- **Pressed parts can be deeper in each other than told, up to about twice.** `widest_ball` looks at twelve places on each
  triangle, and at a sharp edge it finds no ball. When the depth falls evenly from the corner of a large face, only half of
  it is told. A block that leans by 3 and 2 degrees goes 0.19 mm deep at its corner, is told as 0.1 mm, and passes a check
  that allows 0.12 mm. A search in 1143 random pairs found none that was more than twice
  as deep as told, but such a search can miss the deepest place
  (`a_block_that_leans_is_told_as_deep_as_its_corner`, `a_tapered_peg_is_told_as_deep_as_its_wide_end`,
  `a_pressed_part_that_leans_is_not_deeper_than_it_may_be`)

The corners between pressed walls are left out on purpose, as no limit for the walls could allow for them. A ball there is
17 percent wider than the skin where two walls meet at a right angle, and 27 percent where a floor meets them too
(`corners_between_pressed_walls_are_left_out`).

Five more are cured, and their tests in `kernel/tests/motion/cured.rs` keep them so: a rack that ran into something after its
first tooth, a pin through the tip of a drilled dent, joined parts that turn against each other by whole thousands of turns,
a contact that was missed as its height was added up in another order, and a clearance of 0.0001 to 0.0002 mm that counted as
kept when the parts came nearer.

## 4. What stays open

- The models have exact numbers. That no rounding makes a pair of triangles look farther apart than it is, rests on the
  room that the code leaves (`CLEAR`, `MEET`, `TOUCH`) and on tests with random parts, and not on a proof
- `decide.rs` and `nearest.rs` take the answers about two triangles as right. These are `look_into`,
  `unclear` and `keeps_off`
- Skins (`with_touching`, `with_joined`) and the ways down of loose parts (`at_rest`) have no model here
- `slide_to` has a search of its own, which nothing here is about
- Where a movement is given as a path, it is compared with the path at 4,000 even steps and at three places of each piece. A
  bump between these places stays unseen
- When the kernel cannot tell what two pressed parts share, their overlap counts as 0 mm deep. None is known,
  and 20,000 random pairs that are pressed into each other had none

## 5. What ties the models to the code

| Test | What it compares |
| --- | --- |
| `no_place_leaves_its_line_by_more_than_the_bend` in `kernel/src/motion/tests/bounds.rs` | `Frame::bend` with where 20,000 random movements bring places of a part |
| `the_model_for_verus_has_the_same_bend` there | the sums of `bend.rs` with those of the code |
| `the_search_and_its_proven_copies_give_the_same_answers_after_the_same_looks` in `kernel/src/motion/tests/looks.rs` | `Search::hunt` with the text of `decide.rs` and `nearest.rs`, which is compiled there as ordinary code and asks the same two parts. Both have to give the same answer, to the last bit, after the same number of looks, and none with one look less. 160 random pairs with five goals each |
| `sampled_positions_never_come_closer_than_the_check_says` in `kernel/tests/motion/checks.rs` | the contact or gap that is told for random movements with 100 places of each |
| `the_least_gap_of_two_bodies_is_that_of_all_pairs_of_triangles` in `kernel/src/gap.rs` | `least_gap2` with all pairs |
| `a_short_list_is_whole_or_told_as_cut_and_only_what_is_skipped_is_left_out` in `kernel/src/tree/tests.rs` | the four searches in a tree with a look at every box |

`stamps.txt` has a number for the text of each function that a model copies. When a function changes, `stamps` fails until
somebody has compared the two again and written the new numbers.

The copies of the search ask the code itself about nodes and triangles, so that test cannot see a mistake in those answers.
Section 4 names them. It does see one in the loops: seven were planted in a copy of `Search::hunt` and all were found.

## 6. Running them

In `rust/proofs/geometry/clearance/run`:

```sh
cargo run --release -- prove          # 83 claims in four models as Verus counts them, a few seconds
cargo run --release -- faults         # plants 25 mistakes in the models, and each has to be found
cargo run --release -- stamps         # tells which functions have changed since
cargo run --release -- stamps --write # after a look at them
```

`verus` has to be in the path. The tests run with those of the crates.
