# From the verified solid to the printed file

Is what `verify` said about a solid still true of the file that gets printed? This folder looks for cases where it is not, keeps each as a
replay, and proves what was left.

It is a workspace of its own, so no other build needs it. In this folder:

```sh
cargo test                                          # what holds
cargo test --test walls -- --ignored                # mistakes that are still open, each of which fails
cargo run --bin faults                              # mistakes put into a copy, each of which a test or the proof has to find
cargo test --release --test numbers -- --ignored    # all 1.2 billion numbers that a file can hold, in minutes
STLS=list.txt cargo test --release --test survey -- --nocapture    # the checks for thin walls on files of your own, one path in each line
```

The proof in Lean needs [elan](https://github.com/leanprover/elan), which gets Lean 4.37.1. In `lean`: `LEAN_NUM_THREADS=2 lake build`. The one with Kani
needs [Kani](https://model-checking.github.io/kani/). In `rounding`: `cargo kani`.

## What is checked on what

A check speaks of the geometry that it looked at. What comes after it can change that. "Step" is the distance between two numbers of 32 bits
at a place: 0.000015 mm at 256 mm, and 0.0078 mm at 100,000 mm, the farthest that a file may hold.

| Property | Checked on | What comes after | Can that break it |
| --- | --- | --- | --- |
| Closed, not flat | The bytes of each STL file | Text in 3MF, a pose | No. The text reads back as the same number, see list 1. A pose turns and moves all points alike |
| No crossing, no fold | The bytes of each STL file | The same | No |
| The same in `assembled/` | Closed and folds, on the points there | Nothing | Crossings are not looked for there. None was found in 800 parts, see below. Nothing prints from these files |
| Bodies share nothing | The rounded bodies, up to 0.0009 mm | A pose | No |
| Volume, mass, size | The solid before it is rounded, "as modeled" | Rounding to 32 bits | A size by one step, a volume by about its area times half a step. Nobody says so |
| Gaps, fits, separate bodies, the bed | The rounded points in 64 bits | A pose with 12 decimals | By less than a millionth of a mm |
| Thinnest wall, `least_width` | The solid before it is rounded, in cuts at chosen heights | Rounding | By up to 0.0000266 mm within 256 mm of the origin and 0.01354 mm anywhere, see list 1. But the cuts miss walls, see below |
| Thinnest wall, `wall min` | The file | Nothing | No. But it misses walls, see below |
| What a repair changed | The result, by the kernel and by `verify` | Nothing | No |

## 1. Proven

| Claim | Function | How, and its bounds |
| --- | --- | --- |
| A question that nobody could answer never passes. "Closed" and "no crossing" hold only when all of their three questions passed, and "no shared material" only when its one did | `closed`, `crossed` and `sharing` in `crates/bloodcad/src/checks/file.rs` | On the production code, by all 468 combinations of answers there are for the first two, and all 5 for the third with up to 3 pieces. Of how many faults were found it takes two numbers. The test `what_the_judge_does_not_know_never_passes` lies beside the code |
| The text of a coordinate in a 3MF file reads back as the same number of 32 bits. A reader that takes it as 64 bits and rounds that gets one number of all wrong, 7.038531e-26 mm, by 1e-32 mm | `push_mesh` in `crates/bloodcad/src/print/threemf.rs` | All 1.2 billion numbers from zero to 100,000 mm, tried one by one in `tests/numbers.rs`. The test writes them the same way as `push_mesh` and does not call it. `tests/read_back.rs` reads whole files |
| Rounding to 32 bits hides no thin wall and makes none. Between two triangles, a wall or gap changes by at most 0.0000266 mm in a part within 256 mm of the origin, by 0.000212 mm within 2 m, and by 0.01354 mm anywhere | `point_in_file` in `crates/kernel/src/in_file.rs` | In two steps. **On the production code**, for every number there is: Kani 0.68.0 proves in `rounding` that a number moves by at most half a step, which is 2⁻¹⁷, 2⁻¹⁴ and 2⁻⁸ mm for the three sizes. **On a model**, over exact fractions: Lean proves in `lean/Files.lean` what that does between two triangles (`thickness_in_file`, `wall_anywhere`), with `moved_with_corners` of `proofs/lean`. By hand is that the Kani limits are those that Lean starts from. The export and the checks of gaps get all of their points from `point_in_file` through `join_in_file`, and the tests `a_file_holds_the_points_that_the_proof_is_about` and `what_is_measured_has_the_points_of_the_file` hold both to it on whole files. No `sorry`, and nothing but `propext`, `Classical.choice` and `Quot.sound` |

## 2. Counterexamples of tools

None. The run over all numbers of a 3MF file found the one that list 1 names, which does no harm.

## 3. Mistakes in the code

Each has a replay in `tests/walls.rs`, which is ignored with its reason while the mistake is open. The last column tells of the version in Blood that
this one was ported from, where each was run too. Those runs are not in this folder.

| Mistake | Replay | In the Blood version |
| --- | --- | --- |
| **The SDK passes thin walls off its cuts.** `check_widths` cuts halfway between flat faces and, where faces lean, 0.2 mm beside them. Two level bores 0.2 mm apart hold when they are not near such a cut, and so does a wall with a groove for a snap | `two_level_bores_side_by_side_are_too_close_at_any_height`, `a_groove_for_a_snap_makes_a_wall_too_thin` | The same |
| **The SDK drops levels without a word.** It looks at the 256 largest, and what lies beside the others holds | `a_neck_beside_a_stair_with_many_steps_is_too_thin` | The same |
| **The SDK takes a wall on a thin foot for a pointed tip.** `checks/width/tip.rs` lets a stroke end in a jump to wide material as if it ended in air. A wall beside a dovetail slot stands on 0.25 mm without a warning | `a_wall_beside_a_dovetail_stands_on_a_thin_foot` | The same |
| **`wall min` passes grooves and corners.** It looks straight in from faces, and leaves out a far side that leans by more than 45 degrees. A groove that leaves 0.3 mm of a plate passes for 1 mm, and so does one that leaves 0.05 mm | `a_groove_that_nearly_cuts_a_plate_leaves_a_thin_wall`, `pockets_corner_to_corner_leave_a_thin_wall` | The same |
| **A relieved part passes thin inlaid or flush bodies.** `check_width` subtracts twice the relief from the first-layer limit of every body, even one the relief did not cut, and without a relief step the lowest span covers the full height of an inlaid body. A 0.45 mm × 4 mm inlay passes for 0.7 mm, and a 0.1 mm × 10 mm inlay passes for 0.8 mm with 0.5 mm relief | `an_inlaid_body_in_a_relieved_part_still_keeps_its_wall_limit` | Not there (checked before relief) |
| **A relieved wall fails falsely on a first layer thicker than 0.2 mm beside a shallow bevel.** Whenever a leaning face stays inside the first layer and `first_layer.height_mm > 0.2`, the midpoint cut drops `is_first` and demands the full `least_width` on the narrowed layer. A 0.9 mm wall fails for 0.8 mm on a 0.3 mm first layer | `a_wall_in_a_relieved_first_layer_above_0_2_mm_holds_beside_a_bevel` | Not there (checked before relief) |

How often this happens on finished parts: `tests/survey.rs` compares both checks with `src/narrow.rs`, which finds every place where the way
through material is shorter than any beside it. It shares no code with either. Of 502 finished files it measured 479, among them 194 of models
that somebody made to use. Of the others, 22 hold several bodies and one is cut short on purpose.

- At its usual limit of 0.5 mm the SDK misses one wall, 0.24 mm thick, which stands on its thin end
- With the limit set 0.1 mm above the thinnest place that a level cut shows, the SDK passes 19 files:
  - Seven are walls that it misses beside its cuts: a basket (in two files), three lids with grooves for a snap, and both halves of a track
  - One is the wall on a thin foot
  - Four are ridges and pointed ends that the check leaves out on purpose
  - Seven have no thin wall there. They are feather edges, or rims where rounded points turn a face a little, and the comparison takes that
    for a narrow place
- `wall min` misses three places for certain, all in parts made to test the kernel. Three more are undecided

## 4. What is still open

- `verify` can pass a part whose export then refuses, as `assembled/` is rounded once more. It took gaps of 0.0001 mm in a part 2 m from the
  origin, or 0.00003 mm near it. The refusal says why, and no file is written
- A repair fills a small cavity whose triangles face outward, since nothing tells it from a body. `RepairReport::inner` lists it, and one that
  is larger than the allowed doubt is refused

## 5. Tests and ties

| Test | What it compares |
| --- | --- |
| `tests/numbers.rs` | Each number with what its text in a 3MF file reads back as, in 32 and in 64 bits |
| `rounding_is_as_the_proof_about_walls_says` in `tests/numbers.rs` | 600,000 random corners, rounded by `point_in_file`, the same as the proof with Kani says, for those who have no Kani |
| `a_file_holds_the_points_that_the_proof_is_about` in `tests/numbers.rs` | The bytes of STL files with the model rounded by `point_in_file`, up to 90,000 mm |
| `what_is_measured_has_the_points_of_the_file` in `crates/bloodcad/src/checks/tests/file.rs` | The points that gaps, fits and overlaps are measured on with the bytes of the STL file |
| `src/bin/faults.rs` | Ten mistakes that were never in the code: three in the verdicts about a file, one in the text of 3MF files, three in the rounding of points, one in what gaps are measured on, and two in the proof in Lean. A test in it, which every `cargo test` runs, tells when the code has moved on and a mistake has no place there any more |
| `tests/read_back.rs` | The triangles of a 3MF file with those of the STL files, and both with the model, up to 99,000 mm |
| `tests/placed.rs` | 800 parts with slots down to 0.00003 mm in `assembled/`, up to 20 m from the origin |
| `tests/survey.rs`, `tests/profile.rs` | Both checks for thin walls with `src/narrow.rs` on files of your own, and what a narrow place looks like above, below and beside it |
