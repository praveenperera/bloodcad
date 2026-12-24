# Limits

## Limits of the printer

For a 0.4 mm nozzle and a 256 x 256 mm bed, 256 mm high. `kit` checks the rows marked
with a star; the rest are up to you.

| | Rule |
| --- | --- |
| Walls * | At least 0.8 mm, which is about two lines. 1.2 mm or more if they carry a load. Below 0.5 mm, OrcaSlicer may leave out a wall or rib, and `body-width` warns. If you want a wall of a single line, say so with `least_width`: [models.md](models.md#parts) |
| Floors and lids | At least 0.8 mm |
| Overhangs * | Angles up to 50° from vertical print without supports, as do ledges up to 1 mm wide, bridges up to 20 mm, horizontal round holes up to 8 mm, and rounded edges on the bed up to a 5 mm radius. `check` says nothing about the plain cases: a ledge up to 0.6 mm, or 1 mm where it is no longer than 10 mm, a level bridge held at both ends, and such a hole. It warns about the rest: [recipes.md](recipes.md#is-this-overhang-fine) |
| Edges in the air * | The lowest edge of a bar or link needs something below it, even when its sides are steep: [recipes.md](recipes.md#what-to-do-about-mid-air) |
| Tall parts * | A part up to 25 mm high needs a foot about 5 mm wide, 10 mm up to 50 mm high, 15 mm up to 130. A thin rim counts for less than its size. Lay it down with `print`, or give it a `brim` |
| Parts that reach out * | From 25 mm of height on, the weight has to be over the foot, or `foot` warns with the reason and what helps: turn the part with `print`, give it `supports` or the brim that the warning names, or a foot that reaches further on that side |
| Gaps between parts * | `printer.gap(.Sliding)` and other fits give the size, and `clearance` checks it. When the person gives a number, use that and check it with `.Gap(0.2)`: [models.md](models.md#fits). For a part with several `bodies` that prints in one piece, `body-gap` checks the gaps between them automatically. For a part that lies on another one, use `design.rests_on(lid, box)`. To know the gap on each side, add `sides: .Around(cad.Z_AXIS)` to the clearance |
| Round holes | Print slightly undersized. `printer.hole(8.0)` gives the size to model for an 8 mm vertical hole |
| Letters * | Strokes and gaps of at least 0.5 mm: [text.md](text.md#sizes) |
| Parts that move * | Loose parts settle until they touch, so leave room above and beside them for the combined gaps below them. `movement` checks a full turn or slide, including with the parts settled: [models.md](models.md#parts-that-move). `play` checks that a lid comes off, or that a stop catches a slider: [models.md](models.md#how-far-a-part-can-go) |
| Bed * | Each part must fit. Multiple parts are distributed across plates automatically: [models.md](models.md#parts). `split` cuts an oversized part into pieces with pins or dovetails: [models.md](models.md#parts-larger-than-the-bed) |

The gaps, hole allowance, and bed size are unmeasured defaults for the person's
printer. Say so when a fit matters, and offer the calibration plate first: `./bloodcad.sh calibrate`. Its
measurements, and a bed of another size, go into a `printer.json` in your folder, which all commands then use:
[printers.md](printers.md).

## Known limits

- Curves are flat facets within 0.01 mm, or [finer](recipes.md#finer-curves) if you ask. A STEP file has the same flat facets, see [step.md](step.md).
- `fillet` and `chamfer` refuse corners where edges of different sizes meet.
  [features.md](features.md) lists the limits of each feature. `blend` rounds the seam between any two solids, see [fields.md](fields.md#smooth-joins).
- `shell` and `offset` refuse a few parts, about 1 in 100 vases, pipes, handles and domed boxes. The error names
  the call that builds the wall on a grid instead, and that one says how far off it is.
- `to_stl` can refuse a plate made from a drawing that `offset` shrank, with `FlatTriangle`, which 1 of
  18,000 random drawings did. Shrink it by a slightly different amount.
- Many cuts, one after the other, into a part of about a million triangles can take seconds each instead of a fraction, when a cut
  leaves a film too thin for a file or strips too close to tell apart. The result is the same.
- The checks only inspect geometry. They know nothing about strength, the force of a spring or whether a fit works after
  printing. `check` prints the thinnest wall found by `cad.Solid.thinnest`. It judges only walls and
  strokes that are too thin seen from above, not thin floors or lids.
- Nothing made with BloodCAD has been printed yet.
