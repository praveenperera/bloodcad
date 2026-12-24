# Would Rust serve BloodCAD better? What the trial found

Unfinished: the trial was stopped before the last timings and before any review. Numbers marked not measured are open.

Keep BloodCAD in Blood. With the same method and the same arithmetic, Rust takes about 15 to 25 % less processor time for many cuts at
once and for the bending solver. It gains nothing measurable for repaired cuts one by one or for a whole box. The larger gains came from
better methods, and Blood can use them as well.

## What was compared

I ported three paths to Rust step by step: the cuts, one printable box from start to finish, and the bending solver. Numbers stay checked
on both sides, both use one core, and both build for the same processors. The timings are paired on the same core of a shared, busy machine.
A ratio under 1 means Rust took less. The brackets show the lowest and highest round, and they are wide.

- Cuts: 6,300 pairs of bodies, 900 chains with 7,200 cuts and 16,564 verdicts of the proof are the same to the last bit
- Box: the STL is the same to the last bit
- Solver: 184 beams, rings and plates agree to 12 digits. Both miss the same 2, and `strength` knows which

## Speed with the same method

| Work | Blood | Rust | Rust / Blood |
| --- | --- | --- | --- |
| 200 cuts at once into 1,000,000 triangles, ball | 6.38 s | 4.70 s | 0.74 |
| The same, lattice | 14.9 s | 11.2 s | 0.75 |
| 200 cuts one by one, ball, before the repair of slivers | 251 s | 196 s | 0.78 (0.65 to 0.81) |
| The same, lattice | 36.1 s | 35.7 s | 0.99 (0.76 to 1.04) |
| One by one, ball, with a rule against slivers in both | 20.1 s | 23.0 s | 1.17 (0.97 to 1.50) |
| The same, lattice | 33.8 s | 33.9 s | 1.02 (0.86 to 1.61) |
| Box from sketch to STL and 3MF, 20 times | 3.22 s | 3.57 s | 1.13; the steps before the files 0.80 to 0.91 |
| Bending solver, 7 shapes | 28.6 s | 24.1 s | 0.84 (0.74 to 0.95) |

All are processor times, medians of 8 rounds, 10 for the cuts at once and the box. The box is slower in Rust only because the packing of the 3MF comes from a slower crate;
another crate brings it to 0.94 of Blood (0.83 to 1.14), all tuning together to 0.86 (0.76 to 1.12). Rust took about 30 % more memory for the cuts at once and 11 % more for the solver.

## Where the larger gains came from

| Change | Gain | Is it Rust? |
| --- | --- | --- |
| A rule against turning thin triangles back and forth | ball one by one from 251 s to 20 s, not timed side by side; lattice unchanged | No. BloodCAD found the same fault by itself on the same day and repaired it at the source. That version takes 28 s for the ball and checks more |
| Search tree split where its curve turns | 200 cuts at once: 0.84 ball, 0.69 lattice in Blood; 0.80 and 0.68 in Rust | No. The patch is ready for both, same results to the last bit |
| Instead of that rule: doubt kept for each place and not for the whole part | ball from 251 s to 29 to 39 s, so less than the rule; lattice unchanged | No, a method open to both |
| Better order of elimination in the solver | 0.59 of the port together with the library faer, against 0.81 for faer alone; side by side the order brings 0.85 (0.60 to 0.99) | The order is a method. faer is a Rust library |
| Four cores, cuts at once, wall time | Rust 0.71 ball in 4 rounds, 0.74 ball and 0.48 lattice in 8; Blood 0.65 ball in 4 rounds, lattice not measured | No, Blood wins as much on the ball |
| `--opt 3 --lto thin` for Blood | cuts 0.91 ball, 0.90 lattice; box 0.97 of the default Blood build; solver about 0.96, reckoned from two runs | No, a flag of Blood |

How sure the flags are: cuts 8 rounds (load 43 to 77 for the ball, 25 to 54 for the lattice), box 8 rounds at load 76 to 150 and so the
weakest, solver 6 rounds at load 18 to 36. The outputs were the same bytes for both 200-cut parts, the box as STL and its three 3MF files, the
7 timed solver shapes, all pairs and all chains. I did not run the whole of `tests.main` with these flags, nor the other solver shapes.

## Builds and edits

Rust builds only the ported part here, Blood the whole library, so the two columns are not the same amount of code.

| Development build after | Blood | Rust | Release build after | Blood | Rust |
| --- | --- | --- | --- | --- | --- |
| nothing kept | 3.29 s | 2.09 s | nothing kept | 8.15 s | 4.99 s |
| an edit in a function | 0.67 s | 0.56 s | an edit in a function | 1.19 s | 4.58 s |
| a new function | 1.59 s | 0.58 s | a new function | 2.33 s | 5.63 s |
| a changed signature | 1.50 s | 0.68 s | a changed signature | 4.18 s | 6.15 s |
| a changed constant | 1.60 s | 0.17 s | a changed constant | 1.81 s | 0.59 s |
| an edit in a test, with its run | 6.00 s | 0.14 s | | 6.0 s | 0.16 s |

What a user meets is a small edit of a model on the finished library, timed until the STL is there. Medians of 7 rounds, with a new number in every edit:

| Edit of the box | Blood, development | Rust, development | Blood, release | Rust, release |
| --- | --- | --- | --- | --- |
| a changed dimension | 1.52 s | 0.71 s | 1.09 s | 0.47 s |
| one more hole | 0.96 s | 0.76 s | 0.59 s | 0.47 s |
| a changed limit | 1.05 s | 0.73 s | 0.95 s | 0.46 s |

Tests after an edit are the weakest point of Blood. Release builds after an edit in the kernel are the weakest point of Rust.

## Work of agents

Three small changes, one fresh agent for each language and change. All six were right. Rust took 29, 33 and 51 s, Blood 66, 82 and 68 s.
Agents wrote 2,444 to 3,893 tokens in Rust and 3,100 to 4,650 in Blood. The Blood builds refused their code 4 to 5 times, the Rust builds never.
This is an anecdote. The port took 365,000 tokens of output with the Blood code there to read, so writing it anew would cost more.

## The choice

| Way | For it | Against it |
| --- | --- | --- |
| Keep Blood and take the methods | keeps 127,000 lines that work, their tests and one language for users and library. Costs least | keeps slow tests, more refused builds and 15 to 25 % more processor time |
| Move the cuts or the solver | the solver has a narrow border, numbers in and numbers out. Best gain in the trial: about half the time of Blood, reckoned from two runs | two compilers for everybody who installs it, a second set of tests, a border to keep. A part of it is the order, which Blood could use. I did not try it there |
| Rewrite | quicker tests, more libraries, better proof tools | users write their parts in Blood. All 127,000 lines and tests have to be won again for a gain that nobody would notice on a small part |

I recommend the first way. These are the best reasons against it:

- Tests take 6 to 19 s after an edit in Blood and 0.14 s in the small Rust port. Agents pay that all day
- Agents needed about twice the time in Blood in my three tasks
- faer, Kani, Verus and Miri are there today and Blood has nothing like them
- If parts with a million triangles become the daily case, a second look at the solver and the cuts would be worth it

