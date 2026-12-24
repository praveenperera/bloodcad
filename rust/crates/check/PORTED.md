# What was ported from the reference judge

The judge in `check/` is written in Blood. This crate answers the same questions with the same words and the same exit
status, so either one can stand in for the other. `bloodcad-check` takes the same command lines as `build/check`.

## Where things went

| Reference | Here | Notes |
| --- | --- | --- |
| `main.blood` | `src/main.rs` | `--help` ends with 0. Plain `FILE` takes text STL and 3MF too |
| `mesh.blood`: triangles, corners, bounds, area | `src/mesh.rs`, `src/point.rs` | |
| `mesh.blood`: report, deviation | `src/report.rs`, `src/deviation.rs` | A report gives an `Answer` for each question, and a question that was not looked at has an answer of its own |
| `mesh.blood`: STL | `src/read/stl.rs` | |
| `fold.blood`, `line.blood` | `src/contact.rs`, `src/patch.rs` | Folds, crossings along edges, walls without thickness |
| `tree.blood` | `src/tree.rs` | Built with all cores |
| `overlap.blood` | `src/overlap.rs` | |
| `lay.blood` | `src/overlay.rs` | |
| `parts.blood` | `src/parts.rs`, `src/read/folder.rs`, `src/place.rs` | The list is read once into parts with all their places |
| `threemf.blood` | `src/read/threemf.rs`, `src/read/threemf/xml.rs` | |
| `facts.blood`, `facts_measure.blood` | `src/facts.rs`, `src/facts/measure.rs`, `src/facts/shape.rs`, `src/facts/edges.rs`, `src/facts/found.rs` | |
| `facts_lines.blood` | `src/facts/reader.rs`, `src/facts/clauses.rs`, `src/facts/asked.rs` | A line becomes a `Question` with everything it needs, or says why not |
| `facts_words.blood` | `src/facts/words.rs`, `src/text.rs` | |
| `facts_kinds.blood` | `src/facts/kinds.rs` | |
| `facts_model.blood` | `src/facts/model.rs`, `src/read/listed.rs` | |
| `facts_bore.blood`, `facts_ray.blood` | `src/facts/bore.rs`, `src/facts/bore/rim.rs`, `src/facts/skins.rs` | |
| `facts_cut.blood` | `src/facts/cut.rs` | |
| `facts_move.blood`, `facts_steps.blood` | `src/facts/meet.rs`, `src/facts/ride.rs`, `src/facts/steps.rs` | |
| `mesh_tests.blood` | `tests/judge/meshes.rs`, `src/mesh.rs` | |
| `lay_tests.blood` | `src/overlay.rs` | |
| `parts_tests.blood` | `tests/judge/folders.rs`, `tests/judge/skins.rs`, `src/overlap.rs`, `src/tree.rs`, `src/contact.rs` | |
| `facts_tests.blood` | `tests/judge/facts.rs`, `tests/judge/walls.rs`, `tests/judge/ways.rs`, `tests/judge/lines.rs` | |
| `facts_steps_tests.blood` | `tests/judge/ways.rs`, `src/facts/steps.rs` | |

Every test of the reference has one here with the same cases. New are `tests/judge/planted.rs`, which plants one fault at a
time in a sound part, the garbled files and lines, and `src/read/threemf/project.rs` and `src/read/threemf/settings.rs`, which
read what a slicer finds in a 3MF file for `crates/compare`. `src/farthest.rs` proves the largest distance of two surfaces for
`crates/compare`, where `A B LIMIT SPACING` still measures the places of the reference.

## Left out

| Reference | Reason |
| --- | --- |
| `Mesh.placed` and other helpers that only tests or other packages call | Nothing here needs them |
| The capabilities (`needs { Fs }`) and the effects that tests replace | Rust has no such thing. Tests use folders that are deleted again |

## Where the answer differs

On purpose. Each of these is a file or a line that the reference reads wrongly or not at all, or where it would not come to
an end:

- A 3MF file with an object that closes itself (`<object/>`), or with two objects of one number. The first is skipped, the
  second is refused
- Coordinates that do not fit into 32 bits are refused, as no binary STL file can hold them
- A mesh, a body or a plate whose file is outside of the folder is refused
- `pid`, `p1`, `p2`, `p3` and `pindex` in a 3MF file have to be whole numbers. Whether they name a base material that is
  there is asked only where materials are read, for `crates/compare`, as other lists of colors carry no shape. A triangle
  with `p1` and no `pid` means the list of its object, and one whose corners name different materials is refused there
- A byte order mark before XML or JSON is skipped
- A closed surface that faces inward with no material around it, such as a small body that is inside out beside a sound one, is
  a fault of a file and of a list of facts too, with status 1. The reference looks at the volume of the whole file, which
  stays above zero, and finds such a body only in `parts`, where the words are the same
- An edge goes through a triangle only when rounding cannot have made it do so. A triangle 0.003 mm high tilts so much
  when a corner is rounded to 32 bits that edges lying flat on it seem to go through, and the reference then says that two
  parts overlap which only touch, as for `channel` with `radius=490 turn=90`. Here a crossing counts when the edge is
  farther from the border of the triangle, and its ends are farther from the triangle, than rounding can have moved the
  corners. Other crossings of two bodies count when a ball of 0.0004 mm fits into both beside them, so an overlap is still
  found. Eight kits of `rust/reference/kits.json` pass `parts` by this and fail there: `channel` with `floor=20`,
  `height=15`, `height=80`, `radius=900`, `turn=90`, `wall=10`, `width=40` and `width=120`. A flat plane lies between all
  neighbors of each, up to 0.00002 mm. In damaged files the count of crossings can be lower by those that rounding
  explains. One planted fold of 892 passes for that reason, a flap 0.007 mm wide. Both judges pass most flaps under 0.01
  mm
- Bodies of one mesh that share material are a fault, `overlapping: ...`, also where no triangles cross: when they overlap by
  as little as 0.0005 mm with their sides in line, or when one lies within the other. The reference passes both in a file,
  and finds a body within another one only in `parts`. The question is the one that is asked of two meshes, whether a ball of
  0.0004 mm fits into both, or a larger one far from the origin, where rounding is coarser. Bodies that touch pass. A
  hollow that comes out of its body by less than a crossing of triangles shows is not found
- `free` and `stopped` prove what they say about the whole way. The reference looks at 40 to 240 places and lets thin parts
  and fine meshes through each other between them: a box of 0.5 mm that slides 300 mm goes through a wall of 0.5 mm, `free`
  holds, and `stopped` says that nothing stops it. Between two looks it lets two faces come 0.005 mm into each other along any
  direction, so a face that went through another one is clear of it again on the far side, and triangles lower than that never
  meet. Here two triangles stay clear only with room between them, while one lies on the outer side of the other, or while the
  plane of a face beside them keeps them apart. Where none of that proves a stretch, the judge looks again after 0.0177 mm of
  movement. An overlap is still a ball of 0.01 mm in both parts at a place that is looked at. What is promised for the way
  between two looks is that no ball of 0.02 mm fits anywhere, and that a smallest gap is kept up to 0.01 mm
- Whether a ball fits into two solids is tried beside each line in which two of their faces meet, at eleven places of it and
  not at five. The reference tries only faces whose edges go through each other. Those of two parts with one outline never
  do, as each edge lies in one of the other part. So two square posts of 10 mm, the upper one cut off at 45 degrees, pass
  `parts` there with 0.04 mm of one in the other, and `free` holds for posts of 0.4 mm with a ball of 0.026 mm in both. What
  passes grows with the parts, up to nearly 1 % of their width: 1.9 mm of one in the other for posts of 200 mm. Only thin
  wedges between ends that lean are missed so, and never bodies that share a layer, lie half in each other or are the same.
  Where no ball fits beside a line, the search goes on from the line itself, which both parts share, to the largest ball
  behind the faces around it. That finds it wherever neither part has a dent. The reference also lets a gem with eight faces
  slide along in a plate that it is 2 mm deep in, when its sharp edge is at the plate's top or less than 0.005 mm below it
- That search is `src/shared.rs`, and `src/pocket.rs` has the largest ball behind a few planes. The four planes that hold a
  ball show that no other one is larger, and where rounding leaves that open, `src/double.rs` repeats it with twice the
  digits. Movements, parts at rest and the bodies of one mesh all ask there. A search ends with a ball, with nothing or with
  places left over, and the last one is never told as clear: `????` for a line, and "not all was checked" for a mesh. The
  reference has a fixed list of places and says nothing about what lies between them
- `gap`, `free` and `stopped` also ask whether the parts share material where they begin, as `parts` does. When that says so
  and the movement does not, the answer is `????`. The reference says `ok`
- Sines, tangents and the like come from the crate libm by `src/trig.rs`, so that a verdict is the same on every system. The
  last bit of those in the standard library depends on the system, and `clippy.toml` keeps them out. The reference takes
  them from its own library
- A third answer to a line, `????`, for a movement that would take more than about 30,000,000 pairs of triangles to prove. The
  line says why, it does not hold, and the last line counts it apart. The reference looks at places farther apart then and
  says `ok` with a note. An overlap that is found is told as before, and `stopped` without `after` then holds
- `stopped` tells the place at which parts meet to 0.0005 mm of movement, and `free` tells the first place at which it saw them
  overlap, which can be some hundredths later. The reference tells both less closely, so numbers of both can differ by some
  hundredths of a mm: a pin with 0.5 mm of air below it runs into the floor after 0.517 mm here and after 0.55 mm there
- How close parts come is at most a tenth less than the number that `free` tells. The reference tells the closest of the
  places it looks at. After 3,000,000 pairs of triangles only for that number it is such a place here too. Use `min` where
  the number matters
- A triangle with two corners at one place is as far away as its line. The reference divides zero by zero for a place beside
  it and leaves the triangle out, so a file of nothing else is `inf` mm away
- Below the counts of a faulty file, `lying on each other` and `folded behind a needle` name only triangles that share a
  place. The reference also names some that lie side by side in one plane. The counts are the same, and in a file that is not
  closed `folded` can include such pairs in both
- An open surface cannot say whether it crosses itself in a line along its edges. That is told in a line of its own, and the
  status is 1 as before
- So many triangles on top of each other that they cannot all be compared are told as not checked, with status 1. The
  reference goes on for as long as it takes
- Two more lines that the reference does not have: `inside out: ...` for a fault that it shows only as a minus before the
  volume, and `note: sealed hollows inside: N`, which is no fault and leaves the status
- A wrong limit on the command line always ends with status 2, and `inf` is one
- In `parts`, a folder with a file that cannot be read shows only that, and not the notes on the parts before it
- `gap all ... when ...` refuses parts with open edges as every other movement does
- Two outlines that leave less than 0.000001 mm of each other have nothing left

Limits, as files and lists come from outside: 1,500,000,000 bytes, 30,000,000 triangles, 1,000,000 objects, 40 objects in each
other, 256 levels and 256 attributes in XML. In lists of facts: 16 MiB, 10,000 repeats of a line, 1,000,000 places of one line
and 3,000,000 of all, 100 brackets in each other, 10,000 mm for an outline and 360,000 degrees for a turn. Each has a message of
its own.

In the last digit. The sine and cosine of the reference differ from those of the system in the last bit for some angles, and
two sums of the same degrees can differ in the last digit. Where two places are equally good, the other one can be named. It
happened in 8 of 603 lists that were made up at random, and the verdict was the same in all of them. An explanation can also
count one degree of a missing edge more or less.
