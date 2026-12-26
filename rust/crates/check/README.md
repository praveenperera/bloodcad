# feruscad-check

Judges finished files: STL in either form and 3MF. It shares no code with the geometry engine, so a mistake there cannot hide
itself here.

```sh
cargo install --locked feruscad-check
feruscad-check part.stl                      # closed, without crossings, folds and walls of no thickness
feruscad-check first.stl second.stl 0.05     # are both surfaces within 0.05 mm of each other
feruscad-check over first.stl second.stl     # the same, after a turn and a move that lay one over the other
feruscad-check parts folder                  # the parts of a kit, and whether they overlap
feruscad-check certificate folder own.json   # does a certificate prove the gaps between the parts of a kit
feruscad-check facts part.stl facts.txt      # does a part have what a list of facts says
```

The exit status is 0 when all is well, 1 when something is wrong or could not be told, and 2 for a wrong command line or when
no fact was measured. A reader that leaves early, such as `head`, does not change it.

[docs/facts.md](https://github.com/praveenperera/feruscad/blob/master/docs/facts.md) describes the lines of a list, and `feruscad-check facts --kinds` prints them all.
[docs/certificates.md](https://github.com/praveenperera/feruscad/blob/master/rust/docs/certificates.md) says what a certificate proves and how that is looked at.
[PORTED.md](https://github.com/praveenperera/feruscad/blob/master/rust/crates/check/PORTED.md) says where this judge and the one written in Blood differ.

## What `free` and `stopped` promise

Both judge the whole way and not only some places on it. What docs/facts.md says about 40 to 240 places, between which a
contact can stay unseen, holds for the judge written in Blood only.

- Parts that touch or slide along each other are free. Two parts overlap where a ball of 0.01 mm fits into both
- `ok` for `free` means that no ball of 0.02 mm fits into both parts anywhere on the way. With `min`, the gap is kept up to
  0.01 mm
- An overlap between these two sizes is found when the judge looks at that place, and can be missed between two looks

The step from two looks to the time between them is proven. It takes for granted that one look finds every ball of 0.0112 mm.
**For two parts without dents that is certain, however their surfaces lie to each other.** When neither lies in the other, two
of their faces that are not parallel share a place, if only one of an edge or a corner. When one does, each place of its
surface will do. Such a place belongs to both parts. The judge begins there and takes the largest ball behind the faces around
it, until the ball fits or is too small. A part without dents lies behind all of its faces, so nothing that both have is cut
off on the way.

Beside a dent, such as a groove or a hole, this is tried out and not proven, and a ball could be missed. Random pairs with a
ball of a known size in both were moved into each other: blocks, wedges, gems and round bodies, and also combs, racks, frames,
rings, posts on a plate and shapes like an L or a U. They were turned, had all walls in line, or had a corner in line with a
corner, an edge or a face of the other, or 0.000000001 to 0.02 mm beside it. No ball was missed. Where parts only touch
beside a dent, the search goes on from one of these places and not from all.

`parts` asks the same about parts and bodies at rest, with much smaller balls: 0.0005 mm between parts, and 0.0012 mm between
the bodies of one part, where a slicer decides about less. `gap`, `free` and `stopped` ask that of the parts where they begin
as well. When it says that two of them share material and the movement does not, the line is answered with `????`. Both are
right then as a rule: the parts are pressed into each other by a little that counts at rest, and a movement calls it a touch.

The size is that of a ball and not of the overlap between two planes. In a sharp corner a ball is smaller: a corner that cuts
0.023 mm into an edge can hold no ball of 0.02 mm, and is then not promised to be found.

`stopped ... after X` tells where such a ball first fits, which is a little later than the first touch. Faces that meet
squarely are 0.01 mm into each other there. The flatter the way leads onto the face, the further along it that is:

| Angle between the way and the face | Later than the first touch |
|---|---|
| 90° | 0.01 mm |
| 30° | 0.02 mm |
| 6° | 0.10 mm |
| 3° | 0.19 mm |
| 1° | 0.57 mm |

The corner of a box that meets a face or another corner is up to about twice as late, and a sharper one later still. Without
`within` the limit is 0.1 mm of way, so give a flat way a `within` that leaves room for this.

Where nothing proves that parts stay clear, the judge looks again after each 0.0177 mm of movement. A line that needs more than
about 30,000,000 pairs of triangles for this is answered with `????`:

```text
????    1 free pin turn 3600 around z 0 0
          pin turn 3600: pin and cup come as close as 0 mm after 0 degrees. To look at all of it closely takes too long, ...
0 of 3 facts do not hold, and 1 could not be told
```

Such a line does not hold, and the exit status is 1. Nothing says that it is wrong either. A shorter way, or `against` with
the part that matters, is looked at more closely. An overlap that was found is told as always, however long the way is.

One look follows at most 1000 places at which two parts meet further than to the faces right beside them. Parts without dents
need one. When more are left and no overlap was found, the answer is `????` too. Between two parts, `parts` follows as many
as there are. Between two bodies of one mesh it says when not all was checked.
