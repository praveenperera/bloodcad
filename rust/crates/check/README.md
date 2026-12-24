# bloodcad-check

Judges finished files: STL in either form and 3MF. It shares no code with the geometry engine, so a mistake there cannot hide
itself here.

```sh
cargo build --release -p bloodcad-check
bloodcad-check part.stl                      # closed, without crossings, folds and walls of no thickness
bloodcad-check first.stl second.stl 0.05     # are both surfaces within 0.05 mm of each other
bloodcad-check over first.stl second.stl     # the same, after a turn and a move that lay one over the other
bloodcad-check parts folder                  # the parts of a kit, and whether they overlap
bloodcad-check facts part.stl facts.txt      # does a part have what a list of facts says
```

The exit status is 0 when all is well, 1 when something is wrong or could not be told, and 2 for a wrong command line or when
no fact was measured. A reader that leaves early, such as `head`, does not change it.

[docs/facts.md](../../../docs/facts.md) describes the lines of a list, and `bloodcad-check facts --kinds` prints them all.
[PORTED.md](PORTED.md) says where this judge and the one written in Blood differ.

## What `free` and `stopped` promise

Both judge the whole way and not only some places on it. What docs/facts.md says about 40 to 240 places, between which a
contact can stay unseen, holds for the judge written in Blood only.

- Parts that touch or slide along each other are free. Two parts overlap where a ball of 0.01 mm fits into both
- `ok` for `free` means that no ball of 0.02 mm fits into both parts anywhere on the way. With `min`, the gap is kept up to
  0.01 mm
- An overlap between these two sizes is found when the judge looks at that place, and can be missed between two looks

The size is that of a ball and not of the overlap between two planes. In a sharp corner a ball is smaller: a corner that cuts
0.023 mm into an edge can hold no ball of 0.02 mm, and is then not promised to be found.

Where nothing proves that parts stay clear, the judge looks again after each 0.02 mm of movement. A line that needs more than
about 30,000,000 pairs of triangles for this is answered with `????`:

```text
????    1 free pin turn 3600 around z 0 0
          pin turn 3600: pin and cup come as close as 0 mm after 0 degrees. To look at all of it closely takes too long, ...
0 of 3 facts do not hold, and 1 could not be told
```

Such a line does not hold, and the exit status is 1. Nothing says that it is wrong either. A shorter way, or `against` with
the part that matters, is looked at more closely. An overlap that was found is told as always, however long the way is.
