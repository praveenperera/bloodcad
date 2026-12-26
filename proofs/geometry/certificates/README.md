# Certificates

A trial. The engine says that two finished parts are apart, or only touch. A certificate is a list of reasons for that, and a small checker,
which knows nothing of the engine, goes through them and says yes or no. **Its yes is proven**, on the code that runs: if it says yes, the claim
holds for the real numbers that the corners stand for.

No part of FerusCAD needs this. It is a package of its own, and no result of the engine passes through it.

## The answer in short

- **It works for solids at rest, and it is cheap.** Whether two finished parts are apart can be shown in a way that a proven checker of 550 lines
  verifies, faster than the engine finds the answer
- **It found no mistake in the engine.** In 17,130 random pairs, every contact that the engine told was shown to be right, and every gap but for parts that
  are closed in, where the claim is stricter on purpose, and three cages where no way out was found that is wide enough. That is good news about the engine, and a reason not to put certificates into the product
- **What it is good for is judging.** The checker shares no code with the engine and cannot be wrong about a yes, so tests of anything that
  makes gaps can use it
- **Motion is the one place to go on with, later.** Wrong answers were really found there. For Booleans and walls it is too much work for what it gives, see
  [below](#is-it-worth-it-elsewhere)

## The claim

Two parts are two lists of triangles. Their corners are `f64` in mm, and each stands for just the real number that it is, nothing is rounded.

- **The body of a part** is its triangles and every place from which no way leads up over the part without touching a triangle. A hollow without
  an opening counts as body. So a part that lies wholly inside another one is no part with a gap, however far away the surfaces are. Whichever solid
  has these triangles as its skin lies in this body, and that is proven too
- **`Apart(gap)`**: each place of the one body is at least `gap` away from each place of the other
- **`Touch(width)`**: no ball that is `width` wide lies in both bodies. The certificate has a move that is no longer than `width` and that takes the
  bodies apart

Somebody who wants to trust a yes has to read its words, about 150 lines: `src/checker/meaning.rs` up to the first proof says what bodies, gaps and contact are,
`src/checker/why.rs` up to `holds` which triangles a list of corners stands for, `is_number` and `value` in `src/checker/numbers.rs` which number the bits of an `f64`
are, and the line above `check` in `src/checker.rs` that a yes means this.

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
| It always ends. The walk takes each step of the certificate once at most | `check` and all that it calls | The same |
| The walk looks at triangles 4096 times as often at most as there are triangles, those of the ways out included. That is for all together: a single one can be looked at more often | `highest`, which counts each look, and `walk` | The same |
| The bits of an `f64` are read as the number that they stand for, also the smallest ones, and infinity and NaN are refused | `steps_of` | All 2⁶⁴ |
| Every solid with this skin lies in the body that the claim is about | About the words of the claim | Any solid that has no place above its skin |

These are proofs about the code itself, not about a model of it. When the checker changes, `cargo run -- proofs` proves the new one or
fails. Nothing is assumed inside: no `assume`, no `admit`, no function that is taken for granted. `proofs` looks for these words first.

`mistakes` puts 31 mistakes into copies of the checker, one at a time: a triangle left out, a corner not looked at, a gap rounded the wrong way, a list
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

**No false claim got a yes, in 775,012 tries.** 198 claims about random pairs of parts were made false on purpose: a gap that is larger than the way between two
places of the parts, or no shared ball where there is one. For each of them the maker writes the best certificate it can. All in it is right but for the
places where nothing right is to be had, and there it lies. That certificate is tried, and then with

- one bit changed, bytes changed, cut off or added
- a triangle left out, twice, or one that is not there
- each direction turned around, of no length, longer than it says, at the limits of its numbers
- steps left out, twice or swapped, or all of them gone, and empty lists
- corners of ways out at and beyond the limits, a move that is too far
- the right certificate for nearly the same parts, for the parts swapped, and for a smaller gap
- a part with NaN, infinity or 2²⁰ + 1 in one corner, with no triangles or no corners

Every reason that the checker has for a no came up but for a walk that looks too often, which takes thousands of triangles and has a test of its own. The tests add claims that are wrong although the certificate is honest: gaps of three broken searches,
which leave out pairs, look at the corners of one part only, or forget edges that cross, and four that the engine or its judge really got wrong
before. For example, a gem extends 2 mm into a plate that ends just above its rim. Both `feruscad-check` and the certificate
checker reject the claim that the gem only touches the plate. Both accept contact when the plate ends at the tip of the gem.

## The engine against the certificates

`hunt` lets the engine answer for random pairs and then asks for a certificate. `Solid::gap_to` tells the gap. For pairs without one, a design with both
parts is judged, which is how `Relation::of` is reached. Seeds from 100,000 on:

| Family | Pairs | Gap told, and shown | Told to touch only, and shown | Told to share material, nothing shown | Not shown |
| --- | --- | --- | --- | --- | --- |
| Two bodies side by side, turned | 3,000 | 2,087 | 0 | 913 | 0 |
| Pin in a hole | 4,000 | 4,000 | 0 | 0 | 0 |
| Ball in a cage | 400 | 395 | 0 | 2 | 3, one with an opening too narrow for the gap, and two where the maker missed the way |
| Links of a chain | 400 | 400 | 0 | 0 | 0 |
| Flush blocks, up to 0.001 mm and down to 10⁻¹² mm off | 4,000 | 1,080 | 2,920 | 0 | 0 |
| A gem deep in a plate | 2,000 | 0 | 0 | 2,000 | 0 |
| Several bodies between each other | 400 | 257 | 0 | 143 | 0 |
| Up to 900 m from the origin | 1,000 | 667 | 0 | 333 | 0 |
| Bodies as flat as 0.01 mm, 0.000001 to 0.1 mm apart or in each other | 700 | 398 | 197 | 101 | 4, where the engine [cannot tell either](#where-neither-can-tell) |
| Ordinary bodies, 0.00001 to 0.005 mm apart or in each other | 700 | 369 | 256 | 75 | 0 |
| Small bodies in the wall of a box and beside it | 100 | 23 | 0 | 71 | 6 in a closed hollow |
| Swallowed | 30 | 0 | 0 | 30 | 0 |
| Ball in a closed hollow | 400 | 0 | 0 | 0 | 400, as the claim says |

So 9,676 gaps and 3,373 contacts that the engine told were shown to be right, 406 gaps of parts that are closed in and 3 in cages were not shown, and **no answer of the engine was found
to be wrong**. A gap counts as shown when
at least the millionth part and 10⁻⁸ mm less is. For no pair could a gap be shown that is larger than told by a ten-thousandth, or one where the engine tells none.

This is evidence and no proof for the engine: it holds for these pairs. For the result of a single pair it is a proof.

### Where neither can tell

In six pairs that `hunt` ever found, all of them flat bodies, the engine tells no gap and finds nothing in common, and no certificate shows that they only touch. The product
says the same in all six: **not clear**, with the words "they touch on several sides in the finished object, so an overlap cannot be ruled out. Leave a gap between them". That is right, as a
corner of the one lies in the other each time, a little deeper or steeper than what counts as contact. These depths are measured, not proven:

| Pair of the family `Thin` | A corner lies this deep in the other part | A move that frees them is this long | The product says |
| --- | --- | --- | --- |
| 100067 | 0.0020 mm | 0.003 to 0.005 mm | Not clear, leave a gap |
| 100148 | 0.0015 mm | 0.0015 to 0.002 mm | Not clear, leave a gap |
| 100266 | 0.0008 mm | 0.005 to 0.01 mm | Not clear, leave a gap |
| 100386 | 0.0021 mm | 0.002 to 0.003 mm | Not clear, leave a gap |
| 7487106609484474774 | 0.0012 mm | 0.0011 to 0.0015 mm | Not clear, leave a gap |
| 8417231521975908106 | 0.0010 mm | 0.0010 to 0.0011 mm | Not clear, leave a gap |

A test holds the product to these words. It stops, too, when one of them becomes clear, or when the random numbers change.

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

**In the product, no.** The engine was right about every pair here, and a certificate would double the time of a comparison. The checker stays what it is good for: a judge
for tests, whose yes nobody has to doubt.

### Motion: yes, later

This is a plan. Nothing of it is written, and sizes and work are estimates.

- **The claim**: at every moment of a movement that is given by turns and shifts, the bodies of two parts are at least so far apart, or share no ball that is wider than
  what they may touch by
- **The certificate**: the movement cut into spans, and for one moment of each a certificate as described here, with a gap that is larger than how far any corner gets
  until the end of the span. Far apart parts need few and coarse spans. A few MB for a hinge, and some ten times that for gears
- **What has to be proven besides**: where a corner is after a turn, with turns given by fractions so that no sine is needed, that no corner gets farther than its
  arc is long, and that the spans follow each other without a hole
- **What it would have refused**: a review found nine kinds of movements that the engine wrongly called free. Going by the tests of their cure, a certificate refuses four: parts
  that may touch and were never compared, a part all inside another one, bars that cross, and a gap that is up to a tenth too small. It does not refuse the five about loose parts: over a hole, over
  a deeper floor, up a rib twice as high as allowed, in a chain, and hooked into each other. These ask for another claim, that something holds a part up
- **What it would never refuse**: a right answer to the wrong question, such as a gear with one tooth looked at, or a ball joint tried in one plane only
- **Work**: about as much as all of this folder, and first of all the two proofs about turns

### Booleans: no

A result has rounded corners, so the most that could be shown is that it is right but for a thin layer around the skins, and that takes a theorem which is not proven here: that every
line crosses a closed surface as often into it as out of it. This is several times the work of this folder, while tests that a result is closed, lies on the skins of its parts and has the
right volume find most mistakes for far less.

### Walls: no

"No wall is thinner than this" is false for every part with a sharp edge, so there is no claim to prove until somebody defines a wall in a way that survives edges. It would also
need the same theorem about closed surfaces, to show that a ball lies inside.

### What no certificate finds

The wrong question: other units, a part in another place than in the finished object, skins from before the last edit, or a gap that is too small for the printer.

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
