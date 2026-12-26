# Proofs about the code

Two tools look at every input of a function, where a test looks at some. [Kani](https://github.com/model-checking/kani)
takes the production code itself, up to a size. [Verus](https://github.com/verus-lang/verus) takes any size, but here it
takes copies of the functions, which are called models below. Nobody needs either tool to build, test or use FerusCAD.

A proof about a model is no proof of the code. For each one there is an ordinary test that runs both on the same inputs.

## 1. Proven

### On the production code, with Kani 0.68.0

The proofs lie in files called `proofs.rs` beside the code. `f64` is taken bit by bit, so "any number" is every `f64`
there is.

| Claim | Function | Bounds and assumptions |
| --- | --- | --- |
| A size holds exactly when all three axes surely fit, and the axis that is named is the worst | `judge_sides` in `feruscad/src/verify.rs` | any numbers, and one that is NaN is not clear. 1e-9 mm over the limit still fits |
| A volume or mass, an error or a limit that is not a number is told as not clear | `judge` in `verify.rs` | no infinite volume or error |
| A volume or mass holds only when all that it may be is within the limit, and fails only when nothing is | `judge` in `verify.rs` | numbers with the 24 bits and the range of `f32`, from zero up. What it may be is taken as `f64` rounds it, see list 4 |
| The same without any rounding, and it is not clear only when neither is so | `judge` in `verify.rs` | whole numbers below 2^16 |
| Limits and densities of a requirement are finite and above zero, or are refused | `Positive::new`, `MaterialDensity::new` | any numbers. That each requirement goes through them is said by its types |
| A mass is a number and not below zero | `MaterialDensity::new` in `measure.rs`, the product of `Volume` and `Density` in `units/src/kinds.rs` | any density, any finite volume from zero up |
| A box has room exactly when it reaches over no side of the bed and not above it | `over_the_edge` in `checks/layout.rs` | finite numbers, bed dimensions above zero and nonnegative margins. A box below the bed is not asked about |
| Boxes with a gap between them share no point | `box_gap` in `checks.rs` | finite numbers |
| The checker calls a surface clean only when every question passed, and faulty whenever something was found | `Report::verdict` in `check/src/report.rs` | all answers, with one fault of each kind |
| A point is rounded to single precision once, or refused when it is too far away or not a number | `is_in_reach` in `print/mesh.rs`, `point_in_file` in `kernel/src/in_file.rs` | any numbers |
| Points become one in a file exactly when their rounded coordinates are equal | `bits` in `kernel/src/in_file/joined.rs` | any numbers but NaN |
| Rounding for a file changes nothing the second time, turns no two numbers around, and knows one zero | `round32` in `kernel/src/in_file.rs` | any numbers but NaN |
| The mirror image of a closed surface has its sides in pairs | `Solid::mirrored` in `kernel/src/solid.rs` | two triangles. The function looks at each side by itself, so by reading, more triangles add nothing new |
| Copies of triangles that were neighbors stay neighbors | `Copied::side` in `boolean/assembly.rs` | any triangle |
| A bridge makes one loop of two, and keeps all corners and edges | `Clipper::bridge` in `clip.rs` | 4 corners, and fewer than 1000 edges before it |
| Each side of each edge has a row of its own | `EdgeSide::row` in `clip.rs` | any edge |
| A row of boxes is parted into two shorter ones, so the search tree ends | `turn_of` in `tree.rs` | sorted rows of 2 to 6 |
| Corners have one order along x, and those of two solids never tie | `is_before` in `exact.rs` | finite numbers. Each corner has a push of its own |
| A sum of two numbers and what rounding took from it are exact together | `two_sum` in `exact.rs` | whole numbers of 24 bits, one of them 38 bits higher, so the sum has up to 62 |
| The first sign that is not zero counts, and a sign is that of its number | `Sign` in `exact.rs` | no NaN |
| Sides go around their triangle, and each triangle has its three | `Side::after`, `before`, `triangle`, `Triangle::sides` in `kernel/src/ids.rs` | triangles below (2^32 - 1) / 3, as each has three sides that are counted in 32 bits |
| Keys sort as numbers do, and bits of the curve go where they belong | `rank_of`, `every_third_bit` in `tree.rs` | any numbers but NaN, and places on the curve below 2^21, which is all that it has |
| A joined box holds both, and meets what either meets | `Bounds::join`, `touches`, `holds` in `bounds.rs` | any numbers but NaN, also boxes around nothing |
| Too many triangles are told, by the inner and the outer limit, and never forgotten | `Watch` in `budget.rs` | one limit inside of another, without a clock |
| Chunks of a GLB file lie in the file, whatever it says | `split` in `files/src/glb/chunks.rs` | up to 40 bytes. Whether the text is UTF-8 is left out |
| Rows of numbers end before their buffer does, and no row is read from outside of it | `BufferView::checked`, `Accessor::checked` in `glb/scene.rs`, `rows.rs` | any numbers in one view and one accessor of the only buffer, up to the 512 MiB that a file may have. Rows of one or three numbers. The reads themselves with 14 bytes |
| Corners of a binary STL file are those at their places, in mm, or are refused | `read_binary` in `files/src/stl.rs` | one triangle, in a unit of half a mm. The real units only change the factor |
| The checker reads a binary STL file as it stands, or refuses it | `binary` in `check/src/read/stl.rs` | a file of 134 bytes, which is one triangle |
| A table of a font lies in the file, and a search finds the last entry up to the wanted one | `Span`, `Data::search` in `kernel/src/font/data.rs` | parts of 14 bytes, read two at a time. Sorted lists of up to 5 entries with 4 bytes each, from the third byte on, with short and long keys |
| Products, quotients, powers and roots of dimensions are exact or refused | `units/src/dimension.rs` | powers up to 12 in what goes in, which is all that they may be, and any exponent |
| A whole number times a power of two becomes the nearest `f64`, and the even one of two that are as near | `rounded` in `units/src/unit.rs`, the last step from inches and feet | any number of 64 to 128 bits, any power that an `f64` meets there |
| `Positive` and `Clearance` hold only finite values above zero | `units/src/bounded.rs` | any numbers |
| Sums, differences and the order of quantities take like dimensions and no others, and a result is finite or refused | `plus`, `minus`, `compare` in `units/src/quantity.rs` | any finite numbers, any dimension within the limit |
| A product and a quotient carry the dimension that they have, or are refused | `times`, `over` in `quantity.rs` | any dimensions, with three pairs of values. Zero over zero is left out |
| A quantity becomes a type such as `Length` only when it is one | `Quantity::typed` | `Length`, `Angle` and `Pressure`, any finite number |
| The smaller and the larger one of two, signs, sums and differences are those of the stored numbers | `units/src/kinds.rs` | `Length`, as one macro writes all ten types. Sums and differences of finite numbers |
| Millimeters and degrees are stored as they are | `Length::mm`, `Angle::degrees` | any number but NaN |
| A step of a model gives a finite number or ends the run, no zero has a sign, a whole number stays exact as a fraction, and a rest is at least 0 and below its size | `lang/src/machine/real.rs` | any number, and whole ones up to 2^53. The file itself is built in [a small crate](../language/units/real), as the crate of the language needs too much memory |

### On models, with Verus 0.2026.12.20

Any number of boxes, sides, edges or parts that fits the numbers of the code, which have 32 bits.

| Claim | Model, and the functions that it is of | Assumptions |
| --- | --- | --- |
| A search finds every box that meets the probe, once, in the order of the row, and no other | `verus/tree.rs` of `BoxTree::new`, `split`, `turn_of` and `collect` in `kernel/src/tree.rs`, `Bounds::touches` and `join` | `collect` is `collect_unless` that skips nothing, and a search that skips has no model. Up to 2^31 - 1 boxes. Coordinates are whole numbers. The row comes sorted, with each box once |
| Sides are paired exactly when each edge joins two triangles in opposite directions. Each side leads back from its partner | `weave` in `verus/sides.rs` of `Weaving::of` in `kernel/src/solid.rs` | fewer than 2^32 - 1 sides. The function also refuses fewer than 4 triangles, points out of reach and a budget that is used up, and the model does not. A search through all sides stands for the hash map |
| Each fan of triangles gets a point of its own at its old place, and the walk around it ends | `part_fans` in `verus/sides.rs` of the function `part_fans` in `solid.rs`, not of `Draft::part_fans` | the same number of sides. Sides are paired. A point that is not marked as loose has one fan, which the callers have to know |
| Joins through any number of edges lead from each side to one other side, and back | `verus/joins.rs` of `settle_joins` in `kernel/src/clip.rs` | fewer than 2^31 - 1 joins. No seam is joined twice, and both sides of an edge are joined |
| No part is missing from a layout, each is on its plate once and in order, and an old list of files stays the start of the new one | `verus/lists.rs` of `Way::pack` in `plates/pack.rs`, `Plates::of` in `plates.rs`, `Order::followed_by` in `plates/order.rs` | Which plate a part takes comes from outside. The parts passed to `spread` are in file order. Repacking and slicer settings are outside the model. `center`, which only moves parts, is left out. Names are numbers |

No proof has an `assume`, an `admit` or a trusted function of its own. The assumptions of Kani are those in the tables, and
two functions are replaced for it: `alloc::fmt::format` gives an empty text, and `from_utf8` takes every text.

## 2. What the tools found that is no fault of the product

- Kani read a row of a GLB file from outside. The proof had taken rows of single numbers for places, and the reader keeps
  the two apart (`Scene::places`). The proof does so too now
- Kani told of `inf - inf` in `judge`. No solid has an infinite volume, so the proof leaves that out

## 3. Faults in the product

All of them are repaired since.

- `Dimension::power` panicked when a power came to exactly -128, as with `Dimension::AREA.power(-64)`. It is refused
  with `TooManyPowers` now
- `Requirement::fits_in` with a room of (NaN, 10, 10) mm held for a block of 60 x 40 x 25 mm, and a
  mass at a density of -1 g/cm³ was within every limit. Both are refused now when the requirement is made, and
  a size that is not a number is not clear, wherever it comes from

## 4. What stays open

- **Geometry.** Nothing here says that a Boolean, a round or a shell is right
- **Exact arithmetic.** For `two_product` the solver was too slow beyond three bits at each end of a number, which a test
  covers as well. For `Expansion`, which adds many parts, it ran out of memory with three parts of two bits. A test
  compares both with whole numbers of 128 bits
- **Small errors.** `judge` adds and subtracts in `f64`. An error below about 1e-16 of the value is lost, so 10,000 mm³
  that may be off by 1e-13 mm³ holds at a limit of 10,000 mm³
- **Long numbers.** `judge` is proven for numbers of 24 bits only, and without rounding for 16. With 32 the solver had no
  answer after five minutes, and none after 24 minutes for the inches of an STL file. That two points are no closer than
  their boxes was too much for it, also with whole numbers of 16 bits
- **Joins of the clipper.** Kani ran out of memory on the function itself, with 4 seams already, as its list has a length
  that the solver has to guess. A test runs it on every order of up to 8 seams, which leaves nothing out at that size.
  For more there is only the model
- **Budgets.** That every long loop asks for its budget, and in time, and that threads that work for each other keep to
  the right one
- **What comes before a verdict.** How sizes, volumes and boxes are measured
- **Shared material.** `judged` and `sharing_bodies` in `checks/file.rs` ask the checker whether bodies share material, in one file
  and between the files of one part. No proof says that its search finds every such place
- **Limits of the language.** Its steps, letters and elements are counted down with `checked_sub`. That is read, not proven
- **Readers.** Whole archives, XML, JSON, STEP and the text form of STL
- **Other searches of the tree.** `collect_few`, which gives up after some steps, `collect_unless` when it skips nodes,
  and `any_meeting` with `any_meeting_unless`, which look for pairs, have no model
- **`Draft::part_fans`** in `solid.rs`, which Booleans use, has no model here. `one_fan_each` in
  [`geometry/solids`](../geometry/solids/README.md) is about what it does to the numbers, and not about its walk

## 5. Ties and tests

These are evidence and no proofs. All but the last two run with `cargo test`.

| Test | Compares |
| --- | --- |
| `the_model_for_verus_makes_the_same_tree_and_finds_the_same_boxes` in `kernel/src/tree/tests.rs` | 600 trees of up to 47 boxes with whole coordinates: every node and 4,800 answers |
| `the_model_for_verus_pairs_the_same_sides_…` in `kernel/src/solid/tests.rs` | 4,000 surfaces, a third of them damaged or not |
| `the_model_for_verus_gives_the_same_points_…` in the same file | 3,000 sets of paired sides, with loose points |
| `each_side_gets_one_partner_…`, `long_chains_of_joins_…` in `kernel/src/clip/tests.rs` | every order of up to 8 seams, and 500 chains with up to 59 edges |
| three tests in `feruscad/src/plates/order/tests.rs` | 12,000 layouts, 30 designs, 5,000 pairs of orders |
| `kernel/tests/small.rs` under Miri | two small operations, without undefined behavior. The workspace denies `unsafe`, and has none |
| `stamps.txt` | the text of 15 functions with that from the last look at their models |

The ties do not cover boxes with fractions, points in one place that only rounding made one, or inputs of a size that no
test has. When one of the functions changes, a tie fails if its results differ, and `stamps` tells also when they do not.
A proof of Kani runs on the code as it is, so it needs neither.

## Running them

From the root of the repository:

```text
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- verus
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- kani
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- stamps
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- faults verus
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- faults tests
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- faults kani
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- faults lean
```

`kani` takes about 10 minutes and `faults kani` about 15, on two cores and with 3 GB of memory. The others take a minute
or two. A name behind them picks some. `kani` also tells when a condition of a proof can never be met, and when a proof
was left out.

`faults lean` is about the [proofs of units](../language/units/README.md). `faults` changes one place in a copy of the code or of a model, and the proof or test has to refuse it for the reason
that is written beside it in [the list](run/src/faults/list.rs). For some faults in Lean that reason is only that their file breaks. Most proofs have a
fault of their own, not all, and each file of Lean has three or more. All 95 are found. After a look at a changed function and its model, `stamps --write` records it.
