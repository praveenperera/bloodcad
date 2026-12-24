# Certificates

A trial. The engine says that two finished parts are apart, or only touch. A certificate is a list of reasons for that, and a small checker,
which knows nothing of the engine, goes through them and says yes or no. **Its yes is proven**, on the code that runs: if it says yes, the claim
holds for the real numbers that the corners stand for.

No part of BloodCAD needs this. It is a package of its own, and no result of the engine passes through it.

## The answer in short

- **It works for solids at rest, and it is cheap.** Whether two finished parts are apart can be shown in a way that a proven checker of 550 lines
  verifies, faster than the engine finds the answer
- **It found no mistake in the engine.** In 17,130 random pairs, every contact that the engine told was shown to be right, and every gap but for parts that
  are closed in, where the claim is stricter on purpose. That is good news about the engine, and a reason not to put certificates into the product
- **What it is good for is judging.** The checker shares no code with the engine and cannot be wrong about a yes, so tests of anything that
  makes gaps can use it
- **Motion is the one place to go on with.** Wrong answers were really found there. For Booleans and walls it is too much work for what it
  gives, see [below](#is-it-worth-it-elsewhere)

## The claim

Two parts are two lists of triangles. Their corners are `f64` in mm, and each stands for just the real number that it is, nothing is rounded.

- **The body of a part** is its triangles and every place from which no way leads up over the part without touching a triangle. A hollow without
  an opening counts as body. So a part that lies wholly inside another one is no part with a gap, however far away the surfaces are. Whichever solid
  has these triangles as its skin lies in this body, and that is proven too
- **`Apart(gap)`**: each place of the one body is at least `gap` away from each place of the other
- **`Touch(width)`**: no ball that is `width` wide lies in both bodies. The certificate has a move that is no longer than `width` and that takes the
  bodies apart

The words of the claim are the first 100 lines of `src/checker/meaning.rs`. Somebody who wants to trust a yes has to read these.

It does **not** say

- that these are the right parts, in the right places, or that the question was the right one
- that a part is closed, turned the right way out, or free of crossings. It needs none of that
- how far the facets are from the round shape that was meant, or what a printer makes of it
- anything at all when the answer is no. No means that this certificate does not show it
- anything about parts that move

## The certificate

It is made afterwards from the two finished meshes. The engine is not changed, and nothing from inside of it is needed.

1. **Ways out.** For each surface, that its corners hang together, and that one of them is higher than all of the other part. Where a
   part has none, as for a pin in a deep hole, the certificate adds a way of a few straight pieces from the surface up. These count as triangles of
   the part from then on, so the next step shows that the other part does not touch the way either
2. **A walk through all pairs.** Both parts as one row of triangles each, and what to do with a pair of pieces of them: halve one, or part them
   by a direction in which the one ends at least `gap` before the other begins. Halves are the checker's own, so nothing can be left out
3. For parts that touch, the move

The checker counts in whole numbers of 2⁻⁴⁰ mm. Every corner is rounded down to one, and a direction has to show the gap with room for that.

## What is proven

With Verus, on the code in `src/checker.rs` and `src/checker/read.rs` that also runs. The whole of it is proven in 7 seconds: 23 functions with what they
promise, 75 lemmas, 1,700 lines of geometry and arithmetic for 550 lines of checker. Verus counts 252 parts, all without an error

| Claim | Function | Bounds |
| --- | --- | --- |
| **A yes is right**: the claim holds for the bodies, over the real numbers | `check` | None. Any bytes, any parts, any claim |
| It never panics, reads beyond a list or runs over a number | `check` and all that it calls | The same |
| It always ends, after 4096 looks at each triangle at most | `walk` | The same |
| The bits of an `f64` are read as the number that they stand for, also the smallest ones, and infinity and NaN are refused | `steps_of` | All 2⁶⁴ |
| Every solid with this skin lies in the body that the claim is about | About the words of the claim | Any solid that has no place above its skin |

These are proofs about the code itself, not about a model of it. When the checker changes, `cargo run -- proofs` proves the new one or
fails. Nothing is assumed inside: no `assume`, no `admit`, no function that is taken for granted. `proofs` looks for these words first.

`mistakes` puts 30 mistakes into copies of the checker, one at a time: a triangle left out, a corner not looked at, a gap rounded the wrong way, a list
that is believed. The proof fails for each, and with the words that the list has for it. None of these was ever in the code

### What has to be trusted

- **The words of the claim**, see above
- **Verus 0.2026.12.20, Z3 and what Verus says about `Vec`, slices and whole numbers of the standard library**
- **The compiler and the processor.** Verus proves the source, not the program
- **That the meshes are those of the parts.** `mesh_of` copies the numbers of the corners and only joins equal ones. This is tested, not
  proven. When files are judged, so is the reader of STL files

The maker of certificates, 800 lines with trees, a search for ways and `f64`, does not have to be trusted. A mistake there costs a yes.

### Not proven, on purpose

**That there is a certificate whenever parts are apart.** There is not:

- A gap that is asked for to the last bit is refused. About 0.000001 mm less is shown
- A loose body in a hollow that is closed all around counts as inside, see the claim
- Parts that touch on opposite sides, such as a pressed pin, are free after no single move. `Relation::of` calls these `Stuck` for the same reason
- A corner beyond 2²⁰ mm, about 1 km, is refused. The engine ends at 1,000,000 mm
- A way out has to keep the whole gap too, so an opening has to be twice as wide as the gap that is asked for
- The maker looks for a way out in a grid, and may miss a narrow or winding one

## Attacks

**No false claim got a yes, in 772,533 tries.** 186 claims about random pairs of parts were made false on purpose: a gap that is larger than the way between two
places of the parts, or no shared ball where there is one. For each of them the maker writes the best certificate it can. All in it is right but for the
places where nothing right is to be had, and there it lies. That certificate is tried, and then with

- one bit changed, bytes changed, cut off or added
- a triangle left out, twice, or one that is not there
- each direction turned around, of no length, longer than it says, at the limits of its numbers
- steps left out, twice or swapped, or all of them gone, and empty lists
- corners of ways out at and beyond the limits, a move that is too far
- the right certificate for nearly the same parts, for the parts swapped, and for a smaller gap
- a part with NaN, infinity or 2²⁰ + 1 in one corner, with no triangles or no corners

Every reason that the checker has for a no came up. The tests add claims that are wrong although the certificate is honest: gaps of three broken searches,
which leave out pairs, look at the corners of one part only, or forget edges that cross, and four that the engine or its judge really got wrong
before. One of these stands today: `bloodcad-check` says that a gem 2 mm deep in a plate only touches it, when the plate ends just above the
rim of the gem. No certificate shows that.

## The engine against the certificates

`hunt` lets the engine answer for random pairs and then asks for a certificate. `Solid::gap_to` tells the gap. For pairs without one, a design with both
parts is judged, which is how `Relation::of` is reached. Seeds from 100,000 on:

| Family | Pairs | Gap told, and shown | Told to touch only, and shown | Told to share material, nothing shown | Not shown |
| --- | --- | --- | --- | --- | --- |
| Two bodies side by side, turned | 3,000 | 2,126 | 0 | 874 | 0 |
| Pin in a hole | 4,000 | 3,998 | 0 | 2 | 0 |
| Ball in a cage | 400 | 397 | 0 | 1 | 2 with an opening too narrow for the gap |
| Links of a chain | 400 | 400 | 0 | 0 | 0 |
| Flush blocks, up to 0.001 mm and down to 10⁻¹² mm off | 4,000 | 1,023 | 2,975 | 2 | 0 |
| A gem deep in a plate | 2,000 | 0 | 0 | 2,000 | 0 |
| Several bodies between each other | 400 | 214 | 0 | 186 | 0 |
| Up to 900 m from the origin | 1,000 | 662 | 0 | 338 | 0 |
| Bodies as flat as 0.01 mm, 0.000001 to 0.1 mm apart or in each other | 700 | 371 | 167 | 157 | 5, where the engine cannot tell either |
| Ordinary bodies, 0.00001 to 0.005 mm apart or in each other | 700 | 357 | 271 | 72 | 0 |
| Small bodies in the wall of a box and beside it | 100 | 36 | 0 | 59 | 5 in a closed hollow |
| Swallowed | 30 | 0 | 0 | 30 | 0 |
| Ball in a closed hollow | 400 | 0 | 0 | 0 | 400, as the claim says |

So 9,584 gaps and 3,413 contacts that the engine told were shown to be right, 407 gaps of parts that are closed in were not shown, and **no answer of the engine was found
to be wrong**. A gap counts as shown when
at least the millionth part and 10⁻⁸ mm less is. For no pair could a gap be shown that is larger than told by a ten-thousandth, or one where the engine tells none.

This is evidence and no proof for the engine: it holds for these pairs. For the result of a single pair it is a proof.

### When the engine changes

Nothing here is proven about the engine, so nothing goes out of date either. `cargo test --release` asks it again about a few pairs of each family and `hunt` about
as many as wanted. An answer that a certificate does not confirm is printed with the number of its pair

## Time and size

One core of a Ryzen 9 9950X with other work beside it, best of three. The checker includes reading the certificate and the corners.

| Pair | Triangles | `gap_to` | Checker | Maker | Certificate | Bytes a triangle |
| --- | --- | --- | --- | --- | --- | --- |
| Pin in a hole, 0.2 mm all around | 748 | 1.7 ms | 0.6 ms | 5 ms | 70 kB | 93 |
| Ball in a socket, 0.3 mm around the lower half | 1,406 | 4.9 ms | 1.3 ms | 9 ms | 99 kB | 71 |
| | 13,488 | 49 ms | 14 ms | 74 ms | 0.57 MB | 42 |
| | 94,902 | 712 ms | 149 ms | 718 ms | 4.2 MB | 45 |
| Balls side by side, 1.4 mm | 1,624 | 0.2 ms | 0.1 ms | 0.5 ms | 14 kB | 9 |
| | 15,664 | 1.6 ms | 0.8 ms | 5 ms | 0.13 MB | 8 |
| | 112,336 | 17 ms | 5 ms | 35 ms | 0.91 MB | 8 |

So the checker takes a fifth to a half of the time of the operation. A certificate is as large as the STL file of the parts, 50 bytes a triangle, where they are close to each other
everywhere, up to twice that for small parts, and a sixth of it where they are not. Nothing was done for speed or size.

## Is it worth it elsewhere?

The first column is done, the others are estimates. Three things decide it. How often is the engine wrong there? Does a certificate have to show that something is **outside**, which one way out shows, or
**inside**, which needs a theorem about closed surfaces that is not proven here? And does the claim survive the rounding of corners?

| | Clearance at rest | Motion | Booleans | Walls |
| --- | --- | --- | --- | --- |
| **Worth it** | **Done. As a judge for tests, not in the product** | **Yes, next** | **No, for now** | **No for "thick enough". Yes for "too thin", which needs hardly anything** |
| Wrong answers known in the engine | None, here or in the hunt above | Nine in one review | A few, at the edge of rounding, in the [proofs in Lean](../../lean/README.md) | The definition is the problem, not the search |
| What it would hold | What is described here | The range cut into spans. For each, a certificate at rest for one moment, with a gap larger than how far the parts get until the end of the span | For each triangle, from which one of which part it comes, a place behind it with why that is in or out, and how the edges close | Balls as wide as the wall, side by side below the whole skin |
| How large | 8 to 95 bytes a triangle | That times the spans. A few MB for a hinge, a few dozen for gears, unless far spans use boxes only | 50 to 100 bytes a triangle | 40,000 balls for 100 cm² of skin seen every 0.5 mm, a few MB |
| What could be proven | The whole claim | The whole claim for what is asked, once an arc is shown to be longer than its chord, and sine and cosine are enclosed by fractions | That the result is the union up to a thin layer around the skins, since corners are rounded. Never that it is the exact one | That a ball is in the body, after the theorem about closed surfaces |
| What it needs first | Nothing | A checker of poses, the bound on how far a part gets, and joints between spans | The theorem that a line crosses a closed surface as often into it as out of it, for any mesh, and that patches cover a skin exactly | The same theorem, and a definition of a wall that survives sharp edges |
| Work, compared with this trial | 1 | About 1 | 4 or more, with a good chance to get stuck | 2, and more for the definition |
| It would **not** protect from | The wrong question, see below | A movement that is not the one of the mechanism, a tooth that nobody asked about, a joint tried in one plane only. A part that needs support or climbs asks for another claim | A model that is not what was meant. Slivers, too many triangles, and lost names of faces | Weak walls that are thick enough, and layers of a printer |

**Motion.** Of the nine wrong answers, a certificate would have refused those that never compared two parts, those that missed bars that
cross, and gaps that were a tenth too small. It would not have refused those about parts that lie on something and fall or climb. Two
mistakes that were found later, a gear with only one tooth looked at and a ball joint tried in one plane, are right answers to the wrong
question, and no certificate helps with these. In order: first the pose, with turns given by fractions so that no sine is needed. Then the
bound for one span. Then spans that follow each other, which is a list like the row of triangles here.

**Booleans.** Three cheap tests give most of it without any proof, and the tests of the engine have them: the result is closed, its corners lie
on the skins of the parts, and the volumes of union and overlap add up to those of the parts.

**Walls.** "This is thinner than 0.8 mm" is shown by two places on triangles that face away from each other, and the straight way between them that meets no
other triangle. That is nearly a certificate already.
"Nothing is thinner" is false for each part with a sharp edge, so whoever wants it has to say first what counts as a wall.

**The wrong question** is what no certificate finds: other units, a part in another place than in the finished object, the skins before the
last edit, or a gap that is too small for the printer. The answer that a person reads is also not what was proven, only the claim is.

## The commands

They need nothing but Rust, except for the last two, which need [Verus](https://github.com/verus-lang/verus).

```sh
cargo run --release -- judge A.stl B.stl --apart 0.2    # or --touch 0.001. Fails when it is not shown
cargo run --release -- hunt [--from N --count N] [WORD]  # asks the engine about random pairs and compares
cargo run --release -- attack                            # false claims with certificates made for them
cargo run --release -- measure
cargo test --release
cargo run --release -- proofs                            # 10 seconds
cargo run --release -- mistakes [WORD]                   # puts mistakes into a copy of the checker. The proof has to find each
```
