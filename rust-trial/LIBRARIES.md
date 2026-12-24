# What the Rust libraries bring

Unfinished: the trial was stopped before the last timings and before any review.

None of them is a reason to change the language. Blood calls Manifold directly with about 125 lines, and the other good ideas are methods that fit into Blood.

A is BloodCAD with the repaired cuts, B the port with the same method, C the libraries. B lacks these rules of A: the grades of a flaw with up to 9 nudges, the
seal of a clean body, the check that a file can hold the walls, and the check in both directions.

## A, B and C

| | A: BloodCAD | B: port | C: Manifold as it comes | C: Manifold with our size | C: with our cleaning and proof |
| --- | --- | --- | --- | --- | --- |
| Pairs with a flaw, of 6,300 | 0 | 0 with the rule | 1,134 | 97 | 0 |
| Results refused | 0 | 0 | not measured | 60 | 61 |
| Chains cut step by step, faulty steps of 7,200 | 0 | not measured | 621 | 57 | not run |
| 900 chains, all tools at once: faulty, refused | 0, 0 | not run | 156, 6 | 10, 6 | 0, 7 |
| 200 cuts at once, ball, one core | not measured | not measured | not measured | not measured | not measured |
| 200 cuts at once, lattice, one core | not measured | not measured | not measured | not measured | not measured |
| 200 cuts one by one, ball | not measured | not measured | not measured | not measured | not run |
| Several cores, wall time | not measured | not measured | not measured | not measured | not measured |
| Peak memory | not measured | not measured | not measured | not measured | not measured |
| Build without caches | 8.15 s | 4.99 s | 49.3 s | same | same |
| Build after an edit | 1.2 to 4.2 s | 4.6 to 6.2 s | 0.43 to 0.60 s, own code only | same | same |
| Size of the program | 1.59 MB | not measured | 8.85 MB with the Rust port in it, 3.81 MB from Blood | same | same |

The judge favours BloodCAD, because it uses our tolerances. For a print most of the flaws do not matter:

- OrcaSlicer finds 1,764 of the 1,767 faulty STL files closed, and all 98 with our size. All 3MF files are closed
- In a sample of at most 8 per family, 18 of 29 slice, and 33 of 37 with our size. 14 of the 15 others are leftovers thinner than 0.00002 mm where BloodCAD
  says that nothing is left. 7 of the 15 get a message that speaks of a repair

The promises differ. Manifold computes in floating point and promises a closed body within its tolerance, but no freedom from self-crossing. BloodCAD decides
sides exactly and proves the result. Manifold carries the numbers of faces through a cut, so names, colors and the exact radius of a hole can be found
again. It gives the same bytes on every number of cores.

## Advice

| Library | Advice | Why | What it could retire | License, systems |
| --- | --- | --- | --- | --- |
| Manifold (C++) | Leave it now. Try it as an optional quick way if parts with a million triangles become common | In one look 2.5 s against 5.8 and 18 s for 200 cuts at once, not timed side by side. It needs our cleaning, our proof and our own way as a fallback for what is refused | alone 2,029 lines; with our cleaning only a part, and nothing as long as the fallback stays | Apache-2.0. C++, needs cmake and a download from GitHub |
| Manifold (Rust port) | Leave it | 1,593 faulty pairs against 1,134 of the C++ version | | Apache-2.0, pure Rust |
| faer | Take the idea | the library alone brings 0.81 of the port, with a better order 0.59. The order fits into Blood | the elimination of the solver | MIT, pure Rust, 38 s for the first build |
| Rayon | Take the idea | on one core it costs nothing measurable (1.03 ball, 0.99 lattice). On four cores 0.74 and 0.48 of the wall time. The same split in Blood brings 0.65 on the ball, 4 rounds | | MIT or Apache-2.0, pure Rust |
| `robust`, `geometry-predicates` | Leave them | the slow exact way ran 0 times in the 200 cuts, so there is nothing to win | not finished | stopped before a result |
| `bvh`, `rstar`, `parry3d` | Take the idea | they search 1.3 to 3 times as fast and build slower, so little is left. It led to the split of the tree: 0.84 and 0.69 in Blood | | MIT, MIT or Apache-2.0, Apache-2.0, pure Rust |
| Truck | Leave it | of 17 drilled or rounded blocks 9 were right, 3 had leaks, 5 were refused or crashed. It has no rounding of edges. Its STEP reader does not know a curve that its own writer uses. BloodCAD made all 17 right in 0.2 s | nothing | Apache-2.0, pure Rust, 25 s for the first build |

## Is the choice of a library a choice of the language?

No for Manifold: it has a C interface, and Blood called it with no Rust between. For a pure Rust library such as faer a thin C border in Rust would be
needed, and with it a second compiler on the machine of everybody who builds BloodCAD.
