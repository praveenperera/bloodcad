# Proofs about arithmetic with units

A size in inches, an angle in a sine and a plain number have to stay apart, or a part comes out wrong and nothing says so.
This page tells what is proven about that, what is only tested, and what is open. Nobody needs any of it to build, test or
use FerusCAD.

The parts lie where they are needed:

| Where | What |
| --- | --- |
| `crates/units/src/{dimension,bounded,quantity,kinds,unit}/proofs.rs` | proofs of Kani on the code itself. [The page about the code](../../code/README.md) lists them |
| `real/` | proofs of Kani about `lang/src/machine/real.rs`. The file itself is built there, since the crate of the language needs too much memory |
| `lean/` | proofs of Lean about dimensions of any size, about the limit of a power, and about the digits of a literal |
| `src/` | rules of units, written from `docs/language.md` alone, that are compared with the real checker, and tests of the interpreter |
| `crates/units/tests/{pairs,sizes}.rs` | tests of the types of Rust and of the sizes of units, which run with all others |

## 1. Proven

### On the production code, with Kani 0.68.0

| Claim | Function | Bounds and assumptions |
| --- | --- | --- |
| Sums, differences and comparisons take like dimensions and no others, and what they give is finite | `Quantity::plus`, `minus`, `compare` | finite numbers, all dimensions within the limit |
| A product or quotient has the dimension that it should, or is refused | `Quantity::times`, `over`, `Dimension::times`, `over`, `power`, `root` | all dimensions within the limit. The values are three pairs |
| A quantity becomes a type such as `Length` only when it is one | `Quantity::typed` | `Length`, `Angle` and `Pressure` |
| Smaller, larger, signs, sums and differences are those of the stored numbers | `units/src/kinds.rs` | `Length`. One macro writes all ten types |
| A step of a model gives a finite number or ends the run, and no other way makes a number | `Real::new`, `finite`, `abs`, `Neg` in `lang/src/machine/real.rs` | any number. That there is no other way is said by the types: the field is private |
| No number of a model is a zero with a sign, and every other number stays as it is | the same, and `Real::from` | any number |
| `a % b` is at least 0 and below the size of `b` | `lifted`, which `Real::remainder` applies to the `%` of Rust | any rest that is smaller than the size. That `%` gives such a one is taken for granted, as the solver cannot follow it |
| A whole number stays exact as a fraction | `Real::from` | whole numbers up to 2^53 |
| A whole number times a power of two becomes the nearest `f64`, and the even one of two that are as near | `rounded` in `units/src/unit.rs`, the last step of inches and feet from an `f64` | any whole number of 64 to 128 bits, any power from 2^-1201 to 2^1100 |

### On a model, with Lean 4.37.1

The model takes the formulas of `dimension.rs`, `text.rs` and `unit.rs` over whole numbers of any size. `lean/Audit.lean` fails when a theorem rests on
anything but the three axioms of Lean, and `sorry` is an error.

| Claim | Theorem |
| --- | --- |
| Products of dimensions form a commutative group, and a quotient takes back what a product did | `times_assoc`, `times_comm`, `times_none`, `times_inverse`, `over_undoes` |
| Powers and roots follow their laws, and a dimension has one root at most | `power_add`, `power_mul`, `times_power`, `root_iff`, `root_unique`, `root_times` |
| Brackets and the order of factors never change a type | `brackets_do_not_matter` |
| Products and quotients of values without an angle never have one. One angle, or a power of it, stays in the type beside such values, so `2mm * 90deg` is no `Length`. Only another angle takes it away, as in `30deg / 10deg` | `no_angle_from_none`, `angle_stays`, `angle_of_root` |
| With the limit of 12, the checker agrees with the plain powers where it takes an expression, and refuses just when a step leaves the limit | `checked_iff`, `taken_alike`, `cube_is` |
| Brackets can decide whether an expression is taken: `a * b / b` with `a: Length^12` is refused, `a * (b / b)` is not | `brackets_can_decide` |
| With `*` and `/` alone that takes five values or more, as up to four with named types are always taken. A power such as `volume.squared()` counts as its factors | `four_fit`, `five_need_not_fit` |
| **A literal has no step of error, for every unit with a finite decimal factor**: it is the nearest number to exactly what it says, rounded once. The digits that the code writes are those of the exact product. Zeros in front go, and a power of ten beyond 1000, either way, is cut to that | `literal_is_nearest`, `text_is_exact`, `value_product`, `product_digits`, `trim_counts`, `says_between` |
| The same size in two units is the same number, as `3in` and `76.2mm` | `same_size_same_number` |
| From an `f64`, one bit for the rest of a quotient decides every half as the exact fraction does | `rest_decides` |

What says that a literal has no step of error, and how far each part goes:

| Part | Proof |
| --- | --- |
| The digits times the size of the unit are exact | Lean, on the model. The code itself is tested: 20,000 random decimals of each unit against whole numbers of our own |
| The standard library reads digits as the nearest `f64`, with an exponent of up to 1000 | taken for granted, and covered by the same test |
| Every number from 10^1000 up is too large for `f64`, and every one below 10^-999 is 0 | taken for granted in `literal_is_nearest` |
| An exponent of more than 18 places is cut to 10^18 | by hand: no text is long enough to bring the number back into range. Tested with some |
| Inches and feet from an `f64` | Lean for the quotient, Kani on the code for the rounding, and 50,000 random counts of each for the whole |
| The other units from an `f64` | one product or quotient with an exact number, which the processor rounds once |
| Radians | not exact, see the gaps |

The proofs of Kani about `Dimension` say that each step of the code gives the exact powers or a refusal, for all inputs. That is
what the model takes for granted, so together they hold for the code. They do not say that the checker of the language asks
`Dimension` at every sign. The table in list 5 is evidence for that.

## 2. Counterexamples of the tools

- The reader of the standard library stops in an exponent that is past 65536. A 1 with 655,360 zeros and
  `e-655360` behind it is 1, and it gives infinity. A long literal came to it like that until the point got its place behind the first
  digit. Now no exponent past 1000 does
- Kani calls every sum that gives a number that is undefined a fault, also where the next step refuses it. So its proofs
  start from finite numbers

## 3. Actual faults

None is open. Five are mended, and their tests keep it so:

| Fault | Cure | Test |
| --- | --- | --- |
| Two values without names changed places when the type of the first parameter was wider: `tube(at, 3mm, 5mm)` with `inner: Option<Length>, outer: Length` made the 3 mm the outer one. A bare zero for `gap: Option<Length>, count: Int` went to `count` in the same way | a value without a name is taken only where exactly one parameter could take it | `two_lengths_do_not_change_places_without_a_word` |
| `DrillHead.Counterbore(3mm, 4mm)` took its radius and its depth without names, and the other way round made another hole | the same, also for the first value | `the_step_for_a_screw_asks_for_names`, `no_order_of_values_gives_another_call_without_a_word`, `no_call_takes_values_that_could_change_places_without_a_name` |
| A literal was rounded two or three times, so `3in` was not `76.2mm`, and a range that ended at `3in` refused `76.2mm` | it is rounded once | `a_literal_is_the_nearest_number_to_what_it_says`, `the_end_of_a_range_is_in_it_in_every_unit` |
| A zero with a sign printed as `0mm` and equaled it, but `atan2` gave -180 where 0 gives 180 degrees | no number of a model is a zero with a sign | `a_zero_has_no_sign` |
| `a % b` gave `b` for a tiny negative `a` | it gives 0 | `a_rest_is_smaller_than_its_divisor` |

## 4. Gaps

- **Sound zeros that are refused.** `(0, 0) + (5mm, 5mm)`, `Some(0).or(5mm)`, `[0].concat([5mm])`, `-0` as a length, and a
  loop that starts with `sum = 0` and adds lengths. Each is told, with a place
- **The first branch decides.** `if a { Some(1) } else { Some(0.5) }` is refused, and with its branches swapped it is taken
- **Lists made in a call.** The checker finds out what a `for` holds after it has found its place. So `call(1, for i in 0..3 { 1mm * i })` may ask for a
  name though only one parameter could take that list
- **Small numbers.** Below about 2.5e-324 of the stored unit, half of the smallest number, a size is 0 without a word, as in `1e-400mm`. Texts and `dbg` show six places,
  so 1e-7 mm shows as 0
- **Printing.** That every value with a unit reads back as itself is tested with random numbers, not proven. `dbg` and text show six
  places, so what they show may be rounded. The ranges and defaults of inputs show all digits. A type without a unit, such as
  `Length^4`, shows one that no literal has
- **Types of Rust.** `Length::mm(f64::NAN)` is a `Length`. Only `Positive`, `Clearance` and the interpreter refuse it. The compiler
  tells no two lengths apart: many functions of the SDK take several of them in a row, such as `block(width, depth, height)`, and
  some take plain numbers, such as `scaled(times)` and `mm(count)`
- **Products of any two numbers** are too much for the solver. The code multiplies in one place, which is read and not proven
- **Radians** have no exact size. The count, two steps and pi itself are rounded, so a value is up to 4 steps of `f64` off by hand, and
  2 at most among 80,000 decimals. Below 1e-300 it can be more: 29 steps for `86928e-318rad`
- **Makers of Rust** get an `f64`, and `Length::inches(0.1)` gets no exact tenth. So it can be the neighbor of `0.1in`
- **Whole numbers.** That each place which makes one asks `whole` in `machine.rs` is read and tested, not proven

## 5. Ties and tests

| Test | Compares |
| --- | --- |
| `the_checker_takes_the_pairs_of_the_rules_and_no_others` | 64 places of the language, such as `+`, `<`, `min`, `atan2`, branches, lists, options, calls, records and loops, with all pairs of 20 types and a bare zero. That is 17,964 cases. The 2,994 that the rules take are also written with the type that they give, and with a wrong one |
| `no_call_takes_values_that_could_change_places_without_a_name` | every call of the SDK with values that fit each other's places. More than 80 ask for a name, and the rest are on a list with a reason |
| `no_order_of_values_gives_another_call_without_a_word` | 3,000 made-up calls of functions, records and cases, with 22 types and 42 values, in every order. No two orders that the checker takes give a parameter another value, and it takes just those that the rule in `src/orders.rs` takes. The checker of before the cure swaps values in 14 of them |
| `a_bare_zero_…`, `no_step_gives_…`, `the_ends_of_a_clamp_…`, `whole_numbers_…`, `brackets_decide_…` | the real interpreter with values that somebody wrote down |
| `the_compiler_takes_right_pairs_and_no_others` in `crates/units/tests/pairs.rs` | every sign between all 121 pairs of types of Rust, as the compiler sees it. It takes no wrong one, and lacks none whose result has a type |
| `every_unit_has_the_size_…`, `a_literal_is_the_nearest_…` in `crates/units/tests/sizes.rs` | all 35 units with their definitions, and 20,000 literals of each with a finite decimal factor. The psi and ksi tests check 80,000 whole and fractional values each |
| `a_count_is_scaled_…`, `the_ends_of_the_numbers_…` there | 50,000 inches and feet from an `f64` between 2^-7 and 2^9 and back, ties, the largest and the smallest numbers, and texts with 700,000 places and more |
| `printing_gives_a_literal_that_reads_back` in `crates/units/tests/quantities.rs` | random numbers of the whole range of `f64` in all units, bit for bit |

The rules are of our own, so a mistake that both they and the checker make stays hidden. `a_wrong_rule_does_not_agree_with_the_checker`
shows that a difference is seen.

Later changes of the code are noticed in three ways. Proofs of Kani run on the code as it is. A new unit makes
`sizes.rs` fail until somebody adds it, and a new type with a name `pairs.rs` and the rules. A new place of the language that joins two values is **not** noticed, so
it has to be added to `src/places.rs` by hand.

## 6. Assumptions

- The `%` of Rust gives an exact rest that is smaller than its second number, as `fmod` of C does
- The standard library reads digits with an exponent of up to 1000 as the nearest `f64`, and writes the fewest digits that read back as the same one
- The processor rounds one product, quotient or sum to the nearest `f64`
- Kani, Lean and the compiler are right themselves

## Running them

From the root of the repository:

```text
cargo test --manifest-path proofs/language/units/Cargo.toml
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- kani
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- faults kani
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- faults lean
(cd proofs/language/units/lean && lake build)
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- faults tests
```

The first one builds the crate of the language, which takes some minutes and about 7 GB.
`cargo run --manifest-path proofs/language/units/Cargo.toml -- pairs` prints how many pairs each place takes, and `ask FILE` what the
language says to some lines. `orders 25000 8 100` makes 25,000 calls in each of
8 threads, which takes about a minute with `--release`.
