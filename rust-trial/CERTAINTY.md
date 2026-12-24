# Does Rust give more certainty?

Unfinished: the trial was stopped before the last timings and before any review.

Some, for small functions. The hard questions of a cut stay as open as before.

| Tool | What was proven or checked | For which sizes | What it took |
| --- | --- | --- | --- |
| Kani 0.68.0 | what comes before is an order | all inputs | 3 s |
| Kani | corners of fans get points of their own | 2 triangles | 45 s, 1.0 GB |
| Kani | seven runs on rounding, sides and larger fans | not finished | stopped before a result |
| Verus 0.2026.12.20 | how corners are numbered | any size | 0.95 s for 8 statements; 4 faults that I planted were all found. It proves a copy and not the code that runs |
| Miri | one cut of the port | not finished | stopped before a result |

In Blood today, `proofs` shows 7 statements in Lean 4.37.1 and ties them to the Blood code by examples; its 16 planted faults were all found.
That is the same kind of gap as with Verus: a copy is proven. Kani and Miri look at the code that runs, and Blood has no tool like them.

Nothing here proves the rounding of floating-point numbers, a whole cut, or a compiler. The 6,300 pairs with an exact judge found more real
faults in this trial than all the proof tools together.
