# Proofs about the language

Does an accepted model do what its text says, and does nothing get lost on the way to the files: no failure, no limit and no
requirement? The arithmetic of units and the comparison with a second evaluator are not asked here.

[Lean](https://lean-lang.org) 4.37.1 proves statements about small models of the checker, the running machine and the way to the files. A
proof about a model is no proof of the code, so for each model there are programs that run on both, and a stamp of every function
that it is of. Nobody needs Lean to build, test or use FerusCAD, or to run the tests of this folder.

## 1. Proven

### On the production code

Nothing by a tool. What the types of Rust say by themselves, without a test:

| Claim | Why |
| --- | --- |
| Only `Stop::Fail` can become a value of the model. `Stop::Halt` has no conversion into one | `Stop` is no kind of value in `lang/src/kinds.rs`, and `call_with` in `lang/src/check/call.rs` is the only place that makes a value of a `Stop` |
| Files are written only for a `Verified`, and only `Design::verify` makes one | its fields are private to `feruscad/src/verify.rs`, and `export`, `export_anew` and `files` are its methods |
| A step of kind `K` gives a `K`, and a wrong value cannot be written down | `Code<K>` and the banks in `lang/src/kinds.rs` |
| A value that is looked for where none is ends the run | `Place::read` in `lang/src/place.rs` compares the kind and knows of empty places. No cast, no index and no `unsafe` |

What is left to the checker is to tell types apart that have the same kind: all quantities are one kind, all records another, all
enums, options and results a third. The proofs about the core are about that.

### On models, with Lean

| Claim | Model, and the functions that it is of | Assumptions |
| --- | --- | --- |
| An accepted program gives a value of the type that it says, ends with a failure of its own, or meets a limit. It never looks for a value where none is | `sound`, `linked` and `never_stuck` of `Semantics/Sound.lean` over `Semantics/Core.lean`: `infer` stands for the checker, `eval` for `Code`, `call_with`, `Rounds::each`, `hand_on` and `collect` | the core: whole numbers, `Bool`, `List`, `Option`, `Result`, blocks, `if`, `match` on both of its cases, three kinds of loops, `?`, `Ok`, `dbg`, `.first()`, `.len()`, and calls of earlier functions with two parameters. Any size, any number of steps |
| A limit that is met is what comes of the whole run, whatever the model does with failures | `limit_ends` in `Semantics/Sound.lean` | the same core, with the limit for steps and the largest whole number |
| In code without calls that gives a value, every failure that was made is inside of that value, or `dbg` said it, or a `match` took it by naming `Err`. This needs a stricter rule than the one of the checker: every way through the code reads a value that can hold a failure, and a list with failures is not asked for one of its places | `nothing_lost` in `Semantics/Lost.lean`, with the stricter rule as `careful` | the core without calls. A function that ends with one failure drops the others that it has. `cases/limits.fcad` exercises the cases outside `careful`, which `Marked.lean` reports at the end |
| Each requirement and each fit of a design has an answer about its own part, one for each and in their order | `each_need_is_answered`, `as_many_answers_as_needs`, `each_fit_is_answered`, `as_many_answers_as_fits` in `Semantics/Asked.lean`, of `Design::new`, `Design::report` and `fits::check` | what the checks answer comes from outside. The model groups fit answers before gathering, with layout and sided-fit answers among the other checks. Fits have answers when the checks finish (`others = some _`). No part is split |
| Files are written only if every requirement and every fit holds or the caller named its answer, if the checks came to their end, and if every exception is the name of an answer | `written_means_answered`, of `Report::open`, `Design::verify`, `Session::build` and `main_build` | the same. A budget that ends is found by the run around the checks |
| When files are written, then for each requirement and fit that survived failed calls and is about parts whose names the design has, one of the same call holds or is excepted, or the model gave it up. It is the very same one if the part still has the solid that it was made with | `made_means_answered` and `forget_keeps_before` in `Semantics/Settled.lean`, of `Asks::lost` and `Asks::keep_first` | the same call is one of the same function about parts of the same names. So a limit for an earlier shape may have had another number, and one about a part that the design has under no name may stay behind. A failing call drops what it made (`keep_first`) and keeps every entry from before it began |
| Only a name such as `_limit` gives a requirement up, and a bare `_` does not. None gets lost unless the text has such a name for it | `left_means_named`, `made_means_answered_or_named` in `Semantics/Settled.lean` | the same. The file has the counterexample of the older rule, two lids of which one breaks its limit |
| No place for a value is given out twice, each takes values, and reads as what was written there last | `each_once`, `fresh`, `own_value` in `Semantics/Places.lean`, of `Places::next`, `Places::empty`, `Place::read` and `Place::write` | none |
| All that several bodies or places say about one question can go into one answer, which holds only if all of them do. That gives each answer a name of its own, and files are written in just the same cases | `gathered_unique`, `gathered_judges_the_same` in `Semantics/Asked.lean` | models the IDs and verdicts that go through `Answers::gather`. The order and text of the gathered answers are outside the model |
| Every failure that a run makes ends the run, or a `match` or a name with `_` took it, or the end of the run tells of it, or a call that had it inside ended by another failure and forgot it. Also when a limit ends the run, and `dbg` alone never answers one | `none_without_a_word`, `no_seen_without_answer`, `unanswered_without_answer` and `say_keeps_lines` in `Semantics/Marked.lean`, of `machine/raised.rs` and the end of a run | a small language without types, with failures as values |
| No value that a program can still get to holds a failure that was forgotten, so none is hidden by that | `reached_is_good` in `Semantics/Marked.lean` | the same. The file has a program for each part of the rule that shows what goes wrong without it |
| In a report where no two answers share a name, each exception is about exactly one answer, one more exception opens one more answer at most, and files need as many exceptions as there are answers that do not hold | `one_exception_one_answer`, `opens_one`, `written_means_each_is_named` in `Semantics/Asked.lean`, of `Report::open` and the command | `Answers::gather` gives the report unique names |

### How this goes together with the other proofs

1. `Settled.lean`: a requirement about a part of the design reaches `design(..)`, or the run ends, or the model gave it up by a name
   beginning with `_` (not a bare `_`)
2. `Asked.lean`: each one that reaches it has an answer, and files are written only if all answers hold or are excepted
3. [proofs/code](../../code/README.md): an answer about a volume, a mass or a size holds only if all that the measured value may be is
   within the limit, and is not clear when a number is missing (`judge`, `judge_sides`)
4. [proofs/code](../../code/README.md): no part is missing from the layout that is written (`verus/lists.rs`)

Between 2 and 3 lies the geometry that measures. Between 4 and the bytes of the files lie the writers. Neither is proven here.

An exception opens a question about a part and not a single finding. `--except body-width:lid` also covers a wall of that body that gets too
thin later. That is meant so, and the report still shows it as failed.

## 2. What the tools found that is no fault of the product

- The first rule for marks on failures lost one: a function whose list got a `?` gave the failure back as a value, and its mark still
  said that `?` had handled it. That was a fault of the rule, and `Marked.lean` has the program

## 3. Faults in the product

These are open. Each has a small replay, which is an ignored test in [tests/cases.rs](tests/cases.rs) until it is repaired.
Those that are repaired have their replays as tests: requirements that nothing hands on (`cases/lost-requirements.fcad`), requirements on
earlier shapes of a part (`cases/earlier-shapes.fcad`), bare `_` passing over requirements or failures (`cases/given-up.fcad`), failed
tries leaving behind requirements or checks (`cases/failed-tries.fcad`), quadratic search over many requirements (`cases/many-limits.fcad`),
failures that are only counted (`cases/lost-failures.fcad`), failures that no step of the run looks at (`cases/unmarked.fcad`), errors in
another order on each run (`cases/one-order.fcad`), a variable that takes the place of another argument and `clamp` with its ends the other
way round (`cases/arguments.fcad`), copies of large designs in a list that took 1.9 GB with a limit of 300 MB (`cases/memory.fcad`), and
input range ends that rounded onto the neighbor when read back (`cases/range-ends.fcad`).

| What happens | Replay |
| --- | --- |
| A time that ends during the checks makes them panic, in `print/mesh.rs` and `checks/layout.rs`. No files are written, and the caller sees a panic instead of the limit | `cases/ended.fcad`, and `cases/ends.fcad` for small models of every kind |
| Two limits of one kind for one part are both taken, and share the name of their answer. So do answers about several bodies of a part. One `--except` opens all of them | `cases/shared-names.fcad` |
| `check` accepts a piece of a split part that has the name of another part, and `export` refuses it | `cases/piece-names.fcad` |

## 4. What stays open

- **The core is small.** Quantities, texts, tuples, records, enums, closures and inputs are not in it, and neither are methods with
  kinds of their own. That types with the same kind are told apart is proven for lists, options and results only
- **`nothing_lost` has no calls**, and its rule is stricter than the one of the checker
- **Panics of the machine.** `lang/src/host.rs` has places that would panic on a value of another shape, where a list, tuple or record
  is taken apart. The core has no such places. Random programs meet them, and no proof does
- **Arguments of the SDK.** Two arguments of one type that are swapped in a binding are nothing that types can see. The bindings
  were read, and there is no test for each
- **The cost of one step.** A step pays before it works, however long it takes. A file for an input is read before the budget starts
- **A check behind a value.** `ensure(..)?` in a function that gives a value makes a failure of a step. If nobody asks for what the function
  gave, that is a warning, and a design comes out. `ensure(..)` whose own result nobody asks for is an error
- **Counting.** `limits.len()` is refused also where the list goes on to `design`, as the checker does not follow a list
- **Export has no budget.** The command writes files after the run, without a limit for time
- **Which limit comes first** depends on the machine when it is time or memory
- **Checking has no time limit**, only limits for the size of texts, types and calls
- **Geometry**, and the writers of files

## 5. Ties and tests

These are evidence and no proofs. `cargo test` runs all of them but the last two.

| Test | Compares |
| --- | --- |
| `programs_do_what_the_core_says` | 260 random programs that Lean wrote, with the value, the failure or the limit that the core gives. `agree` writes new ones for another seed |
| `a_failure_that_nobody_reads_is_refused`, `what_can_get_lost_is_what_the_proof_leaves_out` | the rule of the checker for unread failures with small programs on both sides of it |
| `the_end_tells_what_the_model_of_the_marks_says` | 363 random programs that Lean wrote about failures in lists, calls, loops and `Fault` values, with the places that the end of a run has to tell. `agree --marks` writes new ones |
| `a_model_that_loses_nothing_is_accepted` | ordinary models that hand everything on in some long way, which no rule may refuse |
| `requirements_reach_the_report_and_the_files` | 60 random designs: each requirement and fit has its answer, and files are there only if all hold or are named |
| `values_at_the_ends_of_a_range_are_in_it` | 60 random inputs across all types at, inside and outside of both ends, in several units |
| `the_usual_look_keeps_meaning_and_comments` | the models of this repository, laid out at random: the same words, comments and result, and a second time changes nothing |
| `each_run_says_the_same_with_any_number_of_threads` | the models of this repository five times, with 1 to 8 threads |
| `stamps.txt` | the text of the 55 functions that have a model, with that from the last look at it |
| `crates/lang/tests/language/broken.rs` | broken and random texts, which must never make the checker panic |
| `stops FILES --count N` | the same model with its time ending at N places, in the build and in the checks |
| `faults` | 19 mistakes put into a copy of the proofs and 18 into a copy of the code. Each has to be found for the reason beside it in [the list](src/faults/list.rs) |

## Running them

From `rust/proofs/language/semantics`:

```text
cargo test
cargo build --bins
cargo run -- designs --count 60
cargo run -- prove
cargo run -- agree --from 1 --count 400
cargo run -- faults proofs
cargo run -- faults build
cargo run -- faults code
```

`prove`, `agree` and `faults proofs` need Lean, and the others need nothing. `designs` runs the sibling `feruscad` binary, so build all
bins first (`cargo build --bins`, which `cargo test` also does). After a look at a changed function and its model, `stamps --write`
records it.
