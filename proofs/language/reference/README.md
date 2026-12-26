# A second evaluator for the language

This is a small evaluator for FerusCAD programs, written from [the documentation](../../../docs/language.md) and the list
that `feruscad calls` prints. It shares no code with the interpreter of the product. Both get the same programs, and where
they say different things, one of them is wrong or the documentation says too little.

It has its own lexer, parser, types and evaluation. It is slow and plain on purpose: it walks over the tree, a whole number
is an exact one, and a quantity is an `f64` that carries its powers of length, mass, time, temperature and angle along, so
a wrong type shows in a run too. It has no dependencies, and nothing of the product depends on it but a test.

## 1. What it covers

| Part | What is compared |
| --- | --- |
| Text | numbers, units, texts with values inside, comments, which signs end a line, order of the signs |
| `Int` | exact up to 2^53 on both sides, and the error beyond that. `/`, `%`, `div`, rounding |
| `Number` and quantities | every bit of the result, as `+ - * /` and `sqrt` have one right answer in IEEE 754, and the documentation says the units. Results of `sin`, `pow` and others are compared to 1e-9 of their size |
| Units | 35 units and two other spellings of `um`, with powers of a type up to 12. The reference converts `psi` and `ksi` from pounds, standard gravity and inches |
| `Bool`, `Text`, `Point2`, `Point3` | all signs and calls |
| `List`, `Option`, `Result`, tuples | all calls of the language, what an empty one holds, which conversions go without a word |
| Records and enums | fields, cases with values, defaults for an `Option`, `==` |
| `let`, blocks, shadowed names, `if`, `match` | values, order of evaluation, arms that are missing or never reached |
| `for`, `if` and `with` behind it | ranges and lists, what goes from round to round |
| Functions, `return`, `?`, `ensure`, `fault`, `match` on a fault | which failure ends the run, its code, reason and place |
| Calls | which value goes to which parameter, and the error where that is not clear |
| Inputs | ranges, defaults, and sizes of the caller |
| Rules between inputs | what may stand in them, the inputs that only they read, defaults and sizes of the caller that break them, and rules without an answer |
| `dbg` | each line, its place, and their order, which is that of the evaluation |
| Limits of steps, elements and letters | which one ends a run, and at which step |
| Checks | code and place of the first error, and all warnings |
| Design | names of the parts. Boxes, cylinders, cones and flat outlines pushed up, moved, joined and cut: their corners to 1e-6 mm, their volume between two bounds. Volume and mass limits: what the report says |

### Left out

- **All other geometry.** The types of those calls are checked, as they are in the list of `feruscad calls`. In a run they
  give something unknown. A program that prints it is compared with a hole in the line, and one that decides by it is
  compared up to there
- **Whether geometry fails**, such as a round that does not fit. The run goes on as if it did not, and an error of the
  product at that call is taken as it is
- **Words of an error**, its hint and its notes. Only its code and its place are compared
- **Errors after the first one.** Both report several, and what follows from the first one is a matter of taste
- **Types with a condition** and their constructors. The production language tests cover these
- **`feruscad fmt`**, `--json` and the other commands
- **Model tests.** The reference skips top-level test declarations when comparing an ordinary build. The production
  language and command tests cover validation, measurements and test outcomes
- **Limits of time and memory**, as they depend on the machine, and those of triangles
- **Motion geometry and joints.** The evaluator checks the part names and roles for slide and turn clearance, and rejects incompatible exact bounds. It leaves solid identity open when bounds cannot decide it

### What it cannot find

- **A bad rule.** The evaluator is a second reader of the same page. Where the page asks for the wrong thing and both do as
  it says, they agree, and nothing shows. Whether a rule is a good one takes another kind of question, such as "can a limit
  get lost without a word?"
- **A bug that is taken for a question of the page.** Where the page says too little, a difference is noted as an open case,
  and somebody has to decide it. A lone `_` in a `let`, a loop, a tuple or a case was one: the evaluator said
  `lost_requirement`, the product gave the limit up without a word, and the product was wrong. So `edges` prints the open
  cases in each run

## 2. Questions that the documentation leaves open

The first version of this evaluator met 51 of them. Most have a sentence in the documentation now, under "Rules in
detail" and "Failures", and the evaluator follows those. For the rest, what happens was found by asking the product from
outside, and the evaluator does the same. So where the product is wrong in one of these, the comparison cannot see it.

| Question | What the product does |
| --- | --- |
| What does a run count as a step, an element and a letter? | See section 3 |
| From where on is a number printed with an exponent? | From 1e15 |
| How does `dbg` show a long list? | Its first 12 values, and how many there are in all |
| Which calls take their values without names? | Parameters that `names.txt` does not list; for the 38 calls in `IN_ORDER`, those remaining unnamed parameters bind left to right. `names.txt` holds the 568 signature-qualified parameters (`<call line> :: <index> <param>`) that always need their name, and both lists are read from the product |
| What ID do `volume_at_most` and `volume_at_least` get in the report? | They get `volume-at-most:<part>` and `volume-at-least:<part>`. A duplicate ID fails |
| Where does `lost_requirement` stand? | At the call that made the requirement |
| Is `unanswered_check` told where the run ended by another error? | No. That error comes first, and the check stays the warning `unanswered_failure` |

`edges` also prints the cases where the evaluator reads the page in another way than the product does, and nobody has
decided yet who is right (currently two `dbg(0)` cases where the bare `0` inherits a unit from a list or binary neighbor).

## 3. How it compares

`production` is a small program around the interpreter of the product. It gets a program, the sizes of its caller and the
limits through a pipe, and gives back all that is compared. So a crash of it is a difference like any other. The first
thing that differs is told: refused or accepted, the code and place of the error, the lines of `dbg`, how the run ends,
the warnings, what the run used up, then the design. The product runs with its usual build time budget.

**Bounds of the comparison**

- Results of `+ - * /`, `sqrt` and all rounding are the same in every bit, including exact integers and quantities printed alongside trig calls in the same program. Only values produced by `sin`, `cos`, `tan`, their inverses, `pow`, `exp`, `ln`, `hypot` or `rad` carry the 1e-9 tolerance. The product has a library of its own for them and the evaluator uses that of the system, so a fault in one shows, unless it is smaller than that
- Corners are the same to 1e-6 mm, and a volume lies between two bounds that come from its curves
- Where a program has several mistakes, each side may name another one first. That counts as `order` only when each side also reports the other's first mistake (including two distinct errors tied at the same span in opposite order, or an unreadable-text error on both sides); a single-error same-span code mismatch never counts as `order`, and standalone span-nesting or neighbor relaxations apply only when a program has an unreadable-text error

**Steps, elements and letters.** These rules are not in the documentation. They were guessed from the outside until 1,950
runs with a smaller limit ended at the same place:

- A step is a call of a function of the model or of the geometry, a round of a loop, a value that becomes one of another
  type, such as a direction that becomes an axis, and each 64 elements or letters, also begun ones, that a call, `==` or
  `match` goes through. Calls such as `abs`, `len` and `or` cost none
- Elements are all values that the run puts into lists. A list that becomes one of another type is made anew. A failure costs one,
  as the run keeps a list of them
- Letters are the bytes in UTF-8 of all texts that the run puts together, of `dbg` lines and of inputs. A text without
  `{}` costs nothing

**Programs**

| Kind | What it is |
| --- | --- |
| `models` | every program in the files and folders that it gets: models, examples in Markdown, and texts in tests written in Rust |
| `edges` | programs written by hand at the ends of what is allowed |
| `calls` | every call of the language and of the geometry, with all values named, without names, with their names in another order, with each one left out, and behind a dot |
| `search` | generated programs that are right, with values of all types, functions, loops and failures. Every third one has its items in another order |
| `search .. mistakes` | the same with one planted mistake of eleven kinds: a wrong type or unit, no unit, a wrong name, a value outside of its range, a missing case, an ignored failure, a wrong argument, a wrong sign, a broken line, no name |
| `numbers` | how a decimal is read, in the text and from the caller, and the program at both ends of its ranges |
| `limits` | how much a run uses up, and where it ends with less |
| `designs` | generated designs with limits for volume and mass, close to what the shapes have |

A seed always gives the same program. `reduce` makes a program with a difference smaller, as long as the difference
stays the same kind.

## 4. What it found

Each of these was a fault of the interpreter, with a program of a few lines that showed it.

| What happened | What is right |
| --- | --- |
| `3in == 76.2mm` was false, as a decimal with a unit was rounded two or three times. About one generated program in 250 showed it | It is rounded once |
| `-0mm` turned the result of `atan2` around, and `a % b` could give `b` for a tiny `a` below zero | One zero, and a rest that is less than `b` |
| Values without names went to the wrong parameters, where an earlier one takes more types | They are refused, or go where only they fit |
| A program with several mistakes had other errors in each run | Always the same ones |
| A failure in a list that is only counted, or behind `_ =>`, was gone without a word | `must_be_used` |
| `Some => ..` and `.Slot(size, ..)` dropped a failure in what they leave out | The same |
| `_` could be read as a value, and gave one that the program had hidden | `unknown_name` |
| `for (own, _) in all` gave up a requirement for good | `lost_requirement` |
| `part(set, name: "gear")`, `body(file, name: "x")` and `axis(bore)` were refused, as the first value alone chose which of several calls it is | They are right |
| `distance(a, b, gap: 2mm)` and `beside(a, b)` took swapped values without a word, though the words do not say their order | Names are needed |
| `dbg(0)` into a quantity printed `0` instead of `0mm3`, while `dbg(if 1 < 2 { 0 } else { 0 })` printed `0mm3`; and `dbg(if 1 < 2 { 3 } else { 4 })` into an `Option<Int>` printed `Some(3)` while `dbg(3)` printed `3` | A bare `0` takes its unit inside `dbg`; an `Option` wraps outside of `dbg` (two neighbor-inference cases in a list or binary expression remain open in `edges`) |
| `moved(by: v1, v0)` and `turned(angle: v1, v0)` on a `Loop` were refused as `cannot_infer`, because exact first-parameter matching checked only position 0 | The first value by parameter order breaks the tie |
| A shadowing unread `let` inside a `for` source or `with` starting value was refused as `lost_change` | Those run once before the loop, not in each round |

It also found nearly 60 cases that the documentation did not decide. Most of them have a sentence there now.

## 5. Whether it would find a fault

A comparison that never tells of anything says nothing. So `plant` puts 28 faults into a copy of the interpreter, each with a
switch, and `faults` looks for them with every kind of program.

| No. | Fault | edges | calls | generated | one mistake | numbers | limits | designs | models |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `a + b` evaluates `b` first | - | - | 8 | 42 | - | 66 | - | - |
| 2 | the arguments of a call run from the last to the first | 544 | - | 37 | - | - | - | - | - |
| 3 | `&&` and `\|\|` always run both sides | 302 | - | 25 | - | - | 98 | - | - |
| 4 | `or` always runs its other value | 321 | - | 9 | 119 | - | 15 | - | - |
| 5 | `a..b` includes `b` | 220 | - | 1 | 64 | - | 1 | - | 39 |
| 6 | `a..=b` leaves out `b` | 221 | - | 9 | 75 | - | 10 | - | - |
| 7 | one place behind the end of a list gives the last value | 213 | - | 23 | 668 | - | - | - | - |
| 8 | a size at the high end of its range is refused | - | - | - | 246 | 3 | - | - | 14 |
| 9 | `%` is negative below zero | 84 | - | - | - | - | - | - | - |
| 10 | `div` goes toward zero | 81 | - | 158 | - | - | - | - | - |
| 11 | `round` goes to the even number from the middle | 185 | - | 17 | 202 | - | - | - | - |
| 12 | a sum is off in its last bit | 108 | - | 42 | 112 | - | 29 | - | - |
| 13 | `<=` between numbers is `<` | - | - | 44 | 64 | 1 | 140 | - | - |
| 14 | a foot has 304.9 mm | 130 | - | 4 | 64 | 52 | 10 | - | - |
| 15 | a decimal with a unit is rounded twice | 40 | - | - | 597 | 1 | - | - | - |
| 16 | the rounds of a loop cost no steps | - | - | - | - | - | 4 | - | - |
| 17 | a list pays for its first 8 elements only | - | - | - | - | - | 10 | - | - |
| 18 | the letters of `dbg` cost nothing | - | - | - | - | - | 3 | - | - |
| 19 | 64 letters or elements that are looked through are rounded down | - | - | - | - | - | 4 | - | - |
| 20 | a lost requirement is not told | 1124 | - | - | - | - | - | - | - |
| 21 | any requirement in the design stands for all others | 1124 | - | - | - | - | - | - | - |
| 22 | failures that are only counted are allowed | 858 | - | - | - | - | - | - | - |
| 23 | a `_` over a failure is allowed | 856 | - | - | - | - | - | - | - |
| 24 | a failure that a function ends in as a value keeps its older answer | 1241 | - | - | - | - | - | - | - |
| 25 | a missing case is not told in a `match` with more than two arms | 358 | - | - | - | - | - | - | - |
| 26 | a value without a name goes to the first place that is left, whatever else it could mean | 541 | 262 | - | - | - | - | - | - |
| 27 | an unread name that begins with `m` is not told | - | - | 5 | 64 | - | 14 | - | - |
| 28 | `dbg` does not cut a long list | 957 | - | - | - | - | - | - | - |

## 6. How to run it

The evaluator needs nothing but Rust. The program around the interpreter is built once:

```sh
cd proofs/language/reference
cargo build --release
cargo build --release --manifest-path production/Cargo.toml
PRODUCT=production/target/release/feruscad-language-production

cargo run --release -- edges $PRODUCT
cargo run --release -- search $PRODUCT 1 2000 9
cargo run --release -- search $PRODUCT 1 2000 9 mistakes
cargo run --release -- models $PRODUCT ../../../models ../../../docs
```

`cargo run --release` without anything lists all commands. The tests of `feruscad-lang` run a slice of every kind (`edges`, `calls`, `search`, `mistakes`, `numbers`, `limits`, `designs`, and `models`) in `tests/language/agreement.rs`.

For the planted faults, give `plant` a copy of the repository, build `production` in that copy, and give it to `faults`:

```sh
mkdir /tmp/planted
git -C ../../.. archive HEAD | tar -x -C /tmp/planted
cargo run --release -- plant /tmp/planted
COPY=/tmp/planted/proofs/language/reference/production
cargo build --release --manifest-path $COPY/Cargo.toml
cargo run --release -- faults $COPY/target/release/feruscad-language-production 1 28
```
