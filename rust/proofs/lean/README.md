# Proofs in Lean

**No proof in Lean runs on the Rust code itself.** Lean proves things about formulas that were written down from the code. Most of them use exact
numbers, and that says nothing about `f64` until something connects the two. Two things do so here:

- For the signs that decide where solids cross, a **rounding model**: each step of the calculation is rounded as a processor does it, and the
  proof is about the rounded steps
- For everything else, a **tie**: a test of the Rust code on examples that Lean worked out, and on random numbers. A tie is evidence that the
  formulas are those of the code. It is no proof

Two small proofs run on the Rust code itself, with [Kani](https://github.com/model-checking/kani) 0.68.0. They say that every corner has the
numbers that the rounding model starts from.

All of this is optional. No build and no test of BloodCAD needs Lean. The ties are ordinary tests of the crates.

## The command

It needs [elan](https://github.com/leanprover/elan), which gets Lean 4.37.1. Mathlib is not used. In this folder:

```sh
cargo run -- lean           # checks all proofs, what they rest on, and the examples
cargo run -- changed        # tells which functions are no longer those that were compared with their proofs
cargo run -- ties           # runs the tests that compare the code with the proofs
cargo run -- faults [WORD]  # puts mistakes into a copy, one after the other. A proof or a tie has to find each. Five need Kani
```

`lean` takes a minute or two the first time, with two threads and less than 4 GB. `faults` builds a crate for each mistake in the code and takes
much longer, so `WORD` picks those with it in their name or file. The two proofs of Kani run with
`cargo kani -p bloodcad-kernel -Z stubbing --harness exact::proofs::settled` in `rust/`, and with all others of [their tool](../code/README.md).

There are 399 written theorems. Lean makes more of its own for each formula, such as one for every case of it. With those it counts 2,825.
`lean` tells both numbers and looks at all of them.

The proofs contain no `sorry` and no `native_decide`. They rest on `propext`, `Classical.choice` and `Quot.sound`, which belong to Lean, and
`lean` fails when any theorem rests on something else.

**When the code changes**, the ties run with all other tests and fail if a formula goes another way. `proven.txt` also has a digest of every
function that a proof is about. `changed` compares them and names the theorems to look at again. After that, `cargo run -- record` notes the
functions as they are.

## What is proven

"Exact" means over fractions of any size, without rounding.

### Signs that rounding cannot change

These are about rounded steps, as in `crates/kernel/src/exact.rs`. The model: a result is the nearest `f64`, and between two that are equally
near it may be any one of them. It covers results up to 2¹⁰²³, and those so small that they lose bits. Signed zeros, infinities and
NaN are not in it. It takes for granted that the compiler and the processor follow IEEE 754.

| Claim | Function | Holds for |
| --- | --- | --- |
| The rounded sum and its rest are together just the sum | `two_sum` | Numbers up to 2¹⁰⁰⁰ |
| The rounded product and its rest are together just the product | `two_product` | Numbers up to 2³⁰⁰ whose last bits do not multiply to less than 2⁻¹⁰⁷⁴ |
| A corner is settled once, when it is made: what is below 2⁻³⁰⁵ turns into zero, and the rest stays as it is. To settle it again changes nothing | `Nudged::new`, `settled` | Every `f64` up to 2²⁰. `Nudged::new` lets no other in |
| Sums, differences and products of `Expansion` lose nothing, and the last part has the sign of the whole | `Expansion` | Settled corners |
| A quick answer is never wrong. `9e-16` and `4e-16` are enough, and `8.9e-16` and `3.4e-16` would be | `side_of_plane`, `side_of_line`, `volume_near` | Settled corners |
| When `clear_side` names a side, the exact answer is the same side | `clear_side` | Settled corners |
| Corners have one strict order along x. A corner of the solid that moves is never level with one of the other | `is_before` | Settled corners |
| Two corners that settle onto each other, with the same push, are one corner in every answer. No answer tells them apart | All of the above | Settled corners |
| `volume_term` has all terms of the volume of the moved corners, none is missing, and they come in the right order | `volume_term`, `exact_side_of_line`, `is_before` | Exact |
| **All answers fit one and the same moved solid.** For any list of questions there are two steps, the second far tinier, so that every answer is the plain truth about the settled corners after them | All of the above | Corners with any `f64` up to 2²⁰, however small: `Program.lean`, `all_answers_fit` |

So ties cannot contradict each other. An answer of zero means that the corners lie in one plane after both steps too.

What stands on what:

- **Proven** over the rounding model: all lines of this table
- **Proven** on the real functions, by Kani for every `f64`: `settled` gives zero below 2⁻³⁰⁵, with the sign that the number had, and else the
  number itself. `Nudged::moving` and `still` take every corner that a solid can have, and settle all of its numbers
- **Tested**: at least 200 examples each of sums, products, sides and lines, where every rounded number and every term agrees **bit for bit** with Lean,
  also with the least and the largest numbers that a corner can have, and with corners that settle onto each other. 60,000 random questions
  with many ties, against whole numbers. 40,000 at 2⁻³⁰⁵, against the same corners enlarged. 200,000 with numbers of all sizes, where the quick and
  the exact answers have to be for the same corners. 20,000 points a few roundings away from a line, where `clear_side` may name no other side than
  the exact answer. 100 pairs of boxes with many corners that settle onto each other, where no two answers
  contradict each other, and the results have the right volumes
- **Assumed**: that `f64` rounds as the model says, that nothing fuses or reorders the steps, so that the program runs
  the steps that are written down. No corner is above 2²⁰, as the program ends otherwise. `REACH`, 1,000,000 mm, keeps coordinates below that, also
  after a Boolean has moved them by 4 hairs of 0.00002 mm

This does not cover `meet_plane` and `rounded`, which make places and no signs.

### Which pieces a Boolean keeps

Exact, in `Pieces.lean`. Functions in `crates/kernel/src/boolean.rs` and `boolean/cross.rs`.

| Claim | Function | Tie |
| --- | --- | --- |
| A place counts as often as union, cut and overlap say, from how often both solids surround it, along every way through their surfaces | `Counting` | Finished solids of 32 pairs, with and without flush faces, measured at random places |
| The triangle above a point counts just when a line up from the point goes through it | `over`, `above` | 288 pairs of cubes, compared with five signs of volumes for each edge and triangle |
| An edge counts the same from both of its triangles, so what an edge crosses is the difference between its two ends | `ends`, `crossed` | The same |

It does not cover how pieces are cut out, joined and cleaned.

### That a movement is free

Exact, in `Movement.lean`. Functions in `crates/check/src/facts/steps.rs` and `facts/meet.rs`.

| Claim | Function | Tie |
| --- | --- | --- |
| When no ball of `UNSEEN` (`0.01 / 0.9` mm) fits at two looks `STRIDE` (`4/225` mm) apart, none of `PROMISED` (0.02 mm) fits at any time between them | `STRIDE`, `UNSEEN`, `PROMISED` | 600 random dentless pairs with a ball of 0.0102 mm (`BITE` is 0.01 mm), and 1,500 at 0.0134 mm |
| Were every ball of 0.01 mm seen that fits into both parts, none of 0.02 mm would fit even with a stride of 0.02 mm | `STRIDE`, `BITE` | The same |
| A smallest gap is kept to within half of `STRIDE` (0.0089 mm, less than 0.01 mm) | `STRIDE` | None of its own |
| A gap is there for all of the time that is told, when its speed changes by no more than `bend` | `used_up`, `time_of`, `beyond`, `clear_of`, `Drift` | 200,000 random gaps, 20,000 boxes and 1,500 bodies, each moved at random |

**Not proven**: that `bend` bounds how much a way curves. 20,000 random movements stay below it.

### What one look finds, and the largest ball behind planes

Exact, in `Look.lean`, `Start.lean` and `Pocket.lean`, plus two sums over the rounding model in `Float/Steps.lean`. Functions in
`crates/check/src/shared.rs`, `pocket.rs`, `double.rs` and `tree.rs`. A look tries eleven stops along each line in which two faces cross,
seven spots below faces, and searches from shared places for the largest ball behind the surrounding planes.

| Claim | Function | Tie |
| --- | --- | --- |
| Every adjacent pair of the eleven stops is at most `APART` (0.1) of the line apart, so at one stop beside a ball touching both faces across from the line between its ends (`0 ≤ share ≤ 1`), there is room for nine tenths of it (`UNSEEN` gives `BITE`) | `STOPS`, `APART`, `Line::of`, `Line::stops` | 2,000 random pairs of triangles |
| Below a face that both parts have, one of the seven spots has room for 0.35 of the ball | `SPOTS` | All places of a grid on the face |
| **No size of a ball is enough for stops alone when a third face comes in.** One right beside the line hides every stop, however deep the parts are in each other | `Line::stops` | Replayed and repaired via `Search::widest_near` |
| Two dentless bodies sharing an interior place either have one inside the other, or share a place on two non-parallel faces (`Start.lean`) | `Search::beside` | 600 random dentless pairs at `BITE` |
| Shifting planes to local coordinates around `p` preserves every half-space; for a face a ray leaves a dentless body through, `p` lies behind its plane and `middle` lies beyond it; a face reaching into a ball cuts it off; the plane through the nearest point of a triangle separates `p` from the whole triangle | `Search::widest_near`, `Search::is_closed`, `Tree::leaving` | 1,000 random exits through `Tree::leaving`, 2,000 random triangles for `nearest` |
| When no ball of radius `r` fits behind planes that enclose the shared body, none fits in the body | `largest_ball`, `Search::widest_near` | The same |
| `touching` computes the unique ball touching four non-coplanar planes, and `Shares::taken` decomposes any vector (and zero) into four weights summing to one | `touching`, `Shares::of`, `Shares::taken` | 250 `touching` and 500 `taken` exact examples in Lean, compared against both `f64` and `Double` |
| The four planes of `ends(far)` enclose every ball inside the shared bounding box (proved for rationals bracketing `1/√3` from below: `3 * part² ≤ 1`, `1 ≤ 3 * part`), and their corners lie at most `3 * far` from the origin (proved for rationals bracketing `1/√3` from above: `1 ≤ 3 * part²`; no single rational satisfies both sides at once) | `ends`, `Search::widest_near` | 2,000 random boxes and balls |
| For any nonnegative weights with positive sum (as after clamping negative weights to zero), the weighted sum plus `restLen * 3 * far` bounds the radius of every nonnegative ball behind the four planes and `ends(far)` (for `1 ≤ 3 * part²`); the unclamped weighted sum equals `r` when all four dual weights are nonnegative (so clamping changes nothing and the residual is zero) | `most_behind`, `Ball::is_sure` | 2,000 random 4-plane sets plus a corner-of-`ends` residual test |
| For the first plane leaving (the other three are symmetric by reordering), one exact dual pivot always has a positive-share candidate (`pivot_exists`, ignoring the code's `taken[k] > little` cutoff which can return `None`), preserves nonnegative dual weights summing to one with zero normal sum, keeps the four normals non-coplanar, and reduces the radius by `step * by` | `leaving`, `held` | 2,000 random dual-feasible pivots |
| Over the IEEE-754 rounding model: `Double::of` (when `|low| ≤ |high|`) and `Double::sum` lose nothing for floats up to 2¹⁰⁰⁰ | `Double::of`, `Double::sum` | 200 examples each, agreeing **bit for bit** with Lean |

**Not proven**: rounding of `f64` and `Double` multiplication, division, and linear algebra inside `pocket.rs` and `shared.rs`; termination of
Bland's rule in `held` (bounded by step caps that return `Shared::Untold`); completeness beside dents or `is_closed` across dents.

### The least distance

Exact, in `Edges.lean`, `Spot.lean`, `Triangles.lean` and `Judge.lean`.

| Claim | Function | Tie |
| --- | --- | --- |
| No two places of two triangles are closer than the answer, and two places are just that far apart | `triangle_gap2` | More than 500 examples of each kind, as they are, turned, and turned and enlarged |
| The same for a point and a triangle, and for two segments, also when they are points | `point_triangle_gap2`, `segment_gap2` | The same |
| For the crate that checks files: no two places are closer than the answer, unless a side of one triangle goes through the other. It needs sides that are longer than nothing | `Triangle::closest`, `Triangle::nearest`, `edges_apart` | The same, and there that two places are just that far apart |
| No place of a flat piece is farther from a surface than its corners are from one triangle of that, nor than its middle is with the way to its farthest corner | `Mesh::farthest_from` | Four pairs of sheets with waves, looked at in many places |

**Not proven** for the checking crate: that `crossing_with` finds each side that goes through a triangle, and the way of `nearest` for triangles
without area.

For sides that are nearly parallel, both take a shorter way. It makes the answer too large by no more than 10⁻⁷ of a side in the kernel, and
10⁻⁶ in the check. Trees of boxes that leave out far triangles are not covered, and of the cuts in `farthest_from` only those into two halves.

### Facets, files and clearances

Exact, in `Facets.lean`.

| Claim | Function | Tie |
| --- | --- | --- |
| A facet of a turned profile lies inside of the round surface, and no deeper than the tolerance. Where the profile itself is made of straight pieces, as for a ball or a ring, it is off by **twice** the tolerance at most | `cylinder`, `cone`, `sphere`, `torus` | 300 sizes and tolerances of each |
| A file moves a corner by 0.0000133 mm at most, within 256 mm of the origin, and a place of a triangle no farther than its corners | `point_in_file` | 200,000 random corners |
| A clearance is still there in the files, but for the depth of the facets of both parts and 0.0000266 mm | All of these | None of its own |

**Not proven**: that `Tolerance::facets`, which takes a cosine, picks enough steps, and that the triangles of these four shapes are facets of a
turned profile. The tie measures both on the finished shapes.

### Maps, meshes and voxels

| Claim | Holds for | Function | Tie |
| --- | --- | --- | --- |
| A turn or a mirror keeps all lengths and angles. A turn never mirrors, and a mirror always does | Any numbers with cos² + sin² = 1 and a direction of length 1 | `Affine::turn`, `mirror` | More than 200 examples |
| A map multiplies the volume by its determinant, and two maps after each other multiply theirs | Any numbers | `Affine::then`, `Solid::moved` | Examples and 200 random maps |
| A closed mesh stays closed under a mirror, and is never inside out | Whole numbers | `Solid::mirrored` | Exactly the same sides |
| The volume of a closed mesh is the same from wherever it is measured | Any numbers in which 2x = 0 only for x = 0 | `volume_inside` | The same maps, from two places |
| In all 256 cells of a grid the surface closes, and two cells side by side fit together | All cases, tried by Lean | `cell_loops`, `loop_ways` | All 256, exactly |

That a whole grid gives a closed surface follows from the last line, but Lean does not check that step.

## Mistakes in the code

These were found here. Open bugs keep an ignored replay test until repaired.

- **A debug build can stop at a hull of very many points far out.** With 91,110 points, nearly all in one spot 1,000,000 mm from the origin and one
  0.02 mm away, the middle of all points is off by its rounding. A push is then 1.00014 long, and `MOST_PUSH` allows 1.000000002. A release build
  does not look at that, and its answers are proven for such a push too. Test: `a_hull_takes_many_points_at_the_end_of_the_reach`

**Repaired**:

- `side_of_plane` could give the wrong side, and `Solid::hull_of_points` could fail, when a coordinate was not zero and below about
  10⁻¹⁰⁸ mm. Such numbers count as zero now. Test: `a_hull_goes_around_points_with_tiny_coordinates`
- **Parts deep in each other could count as touching.** A gem with a sharp edge 2 mm deep in a plate whose top lay up to 0.005 mm above the edge
  hid every stop. Repaired by the unified shared-ball search in `crates/check/src/shared.rs`. Test: `a_gem_that_is_deep_in_a_plate_is_no_touch`
- **A look could miss a ball of 0.01 mm**, up to 0.0128 mm wide, so `free` promised 0.02 mm while standing for 0.0234 mm. Repaired by
  `shared.rs`, eleven stops (`APART = 0.1`), and `STRIDE = 2 * (PROMISED - UNSEEN)`. Test: `a_look_finds_every_ball_that_it_asks_for`

## What is not proven

- That the formulas in Lean are those of the code. The ties and the digests are what there is
- What rounding does to distances, facets, maps, volumes, movements, `pocket.rs`, and `Double` multiplication/division. The ties allow for it
  with small limits that are measured
- Hulls, cutting faces, joining pieces and cleaning up, and the places where edges cross
- That a look finds a ball beside dents, or termination of Bland's rule in `pocket.rs` (step caps return `Shared::Untold` instead of a false clear)
- The short ways for parts that touch or turn within each other, in `touches`, `parted` and `Rings`
- That a printer makes what is in the file
- The arm of a snap latch, which has proofs for the older BloodCAD, has no function in Rust yet

## Mistakes that were planted

`faults` has a list of wrong versions of the code and of the formulas. None of them was ever in the code. Each must be found by the tie or proof
that is there for it, and for the right reason: what is said has to have the words that the list has for it.

A proof that breaks does not show that its statement is wrong. For most of these mistakes it is, and Lean or a tie tells an example. For the
others it only shows that the proof depends on that part of the formula.
