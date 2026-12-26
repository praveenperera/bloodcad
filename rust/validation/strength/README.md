# Judging answers about strength

This folder checks what FerusCAD says about the strength of a part. It is a program of its own and takes no code from
the solver, so a mistake in one does not hide in the other. It looks only at what a user sees: a part, a question, an
answer.

It needs Docker, for gmsh 4.12.1 and CalculiX 2.21. The first run builds their image and downloads about 300 MB.
Later runs need no network.

```sh
cd rust/validation/strength
cargo build --release
./target/release/strength-judge formulas          # is the reference itself right?
./target/release/strength-judge mistakes cases evidence \
    --only beam --only groove --only block-pulled --only hairpin-opened    # would the judge notice?
./target/release/strength-judge list cases published wall                  # what has to come out
./target/release/strength-judge broke published     # do the limits fit bars that broke?
./target/release/strength-judge judge cases evidence --answers FOLDER      # is a solver right?
./target/release/strength-judge broke published --answers FOLDER    # would it have said holds to a bar that broke?
```

## What an answer is held against

| Against | What it is | What it cannot tell |
|---|---|---|
| Formulas | 19 bodies from textbooks: bent and twisted bars, rings, plates, holes, notches, slits, glued faces | Only such simple bodies |
| Simulation | gmsh fills the part and CalculiX solves it, on finer and finer meshes until the answer stands still | Whether a print behaves like the model |
| Balance of forces | What a cut through the part has to carry for the loads on one side of it. It takes no mesh and no stiffness | Only cuts with no hold on one side |
| Rules of evidence | Which words are right when a value of the filament is missing, molded, of another product, colder or of a shorter test | Whether the value itself is true |
| Broken bars | Loads at which bars of others broke, in `published/` | Parts, and notches across layers: nobody published them |

A case in `cases/` is a part, its holds and loads, and a limit. `NAME.expected` has what the simulation found, with how
much each number still changed on the last finer mesh. It carries a digest of the part and the text, so an answer to an
older case is found and not used.

## How it judges

At an inner edge, strain has no limit in theory, and what breaks a print there is the strain a little way off. So the
truth is a band from the strain 1 mm away from sharp lines to that 0.25 mm away. A case gets one of four labels:

| Label | When | A solver is wrong if it says |
|---|---|---|
| must hold | even the high end is below the careful end of the limit | fails |
| either | the ways to count disagree | - |
| must not hold | even the low end is above the careful end, or the stress that counts at an edge is | holds |
| must break | even the low end is above what bars bear on average | holds |

Fails is also wrong wherever the high end lies below what bars bear on average. One wrong holds is enough to refuse a
solver.

A solver counts lines of walls that come apart side by side with the limit of the layers. So a case must hold only if
it does by that count too.

Each case is asked in several versions, since the same part with one filament shows only one side of a limit:

| Name | What is changed |
|---|---|
| `NAME` | Nothing |
| `NAME@K` | Both limits divided by `K`. The hard ones lie just inside of the limit, just beyond it, and on each side of what bars bear on average |
| `NAME@even` | As strong across the layers as along them. Then the weakest place is the one with the largest pull, and its number is `most` |

Three things are counted apart, since each can be right while another is wrong:

- The numbers: whether the range of the solver meets the band, and how far off it is at worst on the unsafe side
- The balance of forces: whether the high end of the solver lies below what the part has to carry. A solver that evens
  out strain can agree with every band and still fail this under a narrow groove
- The word

### Edges and roundings

A `holds` has to cover the stress at the edges of a part. It counts like this:

| Place | Pulled along the layers | Pulled across them |
|---|---|---|
| Sharp inner edge | the stress 0.25 mm beside it | ten times that stress |
| Rounding of any radius | the stress at its surface, but no more than a sharp edge in its place | the same |

Along the layers broken bars support this. The strain 1 mm away alone is too mild a measure: four published bars, 5 mm
wide under a round notch of 0.5 mm, broke at 0.76 to 0.78 of a load that it would allow beside a sharp notch in the same
place. By the stress at 0.25 mm none of 252 did.

Across the layers nobody has published a broken bar with a notch. A peak falls at most with the root of the distance, so
ten times is the stress 0.0025 mm beside the edge. Even a bond with nearly no toughness evens out such a peak: at 28 MPa
it takes 0.004 kJ/m², and the least that anybody could measure is more than ten times that. The
weakest bonds had no number, so even this is not proven for every print. The ten speaks only against a `holds`. Nobody may
say because of it that a part fails.

A case with a rounding names a twin in the line `sharp NAME`: the same part and holds, with an edge where the rounding was.
The judge takes the lower stress of both, at the load of the case. So a rounder corner is never worse than a sharper one.
Across the layers the edge of the twin counts ten times, so there the surface of a usual rounding decides. A rounded part without
a twin, such as the brackets, counts with its surface alone, which is never milder.

These rules were made after an answer was found wrong. `groove-round-tight` was a wrong `holds` while the surface of its
rounding alone counted, with 72.8 MPa of 54.6. 0.25 mm beside the edge of its twin it is 55 MPa, too close to call.

## Would it notice?

`mistakes` runs a rough solver, once as it should be and once with each of thirteen mistakes in it. Without a mistake it
has to pass, and each mistake has to be found.

| Mistake | Found in |
|---|---|
| Layers in the wrong direction | 2 of 4 |
| Stiffness 1.5 times too high | 4 of 4 |
| A slot or groove that is filled | 2 of 2 |
| Millimeters read as meters | 4 of 4 |
| Newtons read as kilograms | 4 of 4 |
| A load that pushes from the other side | 4 of 4 |
| A load 15 mm beside its place | 3 of 3 |
| A hold that holds only on average | 3 of 4 |
| Strain evened out over a ball of 2 mm | 4 of 4 |
| Strain evened out over a ball of 0.8 mm | 3 of 4 |
| Sure of the stress right beside an edge, so it says fails too early | 4 of 4 |
| Numbers of another filament | 2 of 71 |
| A missing number taken as good | 31 of 71 |

The one that says fails too early is asked just below what bars bear on average, where nobody may say that a part fails.
Not every case can show every mistake. Layers in the wrong direction change nothing in an arm that takes little across
them, and most questions about filaments have only one filament in them.

## Files

| Place | What |
|---|---|
| `cases/` | Parts with holds, loads and a limit. `.geo` is the text for gmsh that made a part, where there is one |
| `evidence/` | Questions about what is known of a filament, with the words that are right and the rule |
| `published/` | Bars that others printed and broke, with what they say about the rules in its `README.md` |
| `wall/` | Brackets that lean on a wall and hang on screws |
| `bench/` | Pieces for somebody to print and break, and in its `README.md` how, in which order and what it would show |
| `src/rough.rs` | The solver with the mistakes. It judges nobody |
| `asker/` | Asks FerusCAD, and writes its answers for the judge |

## Asking FerusCAD

`asker/` uses only what every user of the crates can call:

```sh
cargo build --release --manifest-path asker/Cargo.toml
./asker/target/release/strength-asker cases evidence --out answers     # each case in its versions, and each question
./asker/target/release/strength-asker cases --below-average --out answers    # where nobody may say that a part fails
./asker/target/release/strength-asker --out answers --limits 20000     # the limits that follow from random profiles
./target/release/strength-judge judge cases evidence --answers answers
```

`--limits` compares FerusCAD with `src/filament.rs`, a second writing of the rules of evidence that shares no code with
it. Most parts need less than 4 GB and up to half a minute. Six of them need more.

## Being judged

A program that wants to be judged writes one `NAME.answer` for each case:

```
holds
measure stress
way 0.5 from 0.4 to 0.6
along 0.005 from 0.0047 to 0.0056
filament Maker | Line | - | red
safety 2
gap nobody tested the layers
```

The first word is `holds`, `fails`, `not-clear`, `not-supported` or `broken`. `way` is how far the place of the first load
moves, in mm, and `farthest` how far the place moves that moves most. One of them is enough. `along` and `across` are the
largest pull along the layers and across them. `measure` says what these two are: `strain`, `stress` over the stiffness,
or `fitted`, the stress of planes laid through the stress around each place.
