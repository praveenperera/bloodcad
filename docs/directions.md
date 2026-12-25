# Which way up to print

A solid compares ways to lay itself on the bed, orders them and says why the first one won.

```rust
use feruscad::{Direction, DirectionOptions, Part, Point3, PrintGoal, Printer, Solid, mm};

fn main() -> feruscad::Result<()> {
    let printer = Printer::unmeasured();
    let leg = Solid::block(mm(20.0), mm(20.0), mm(31.0), Point3::new(mm(0.0), mm(0.0), mm(15.5)))?;
    let top = Solid::block(mm(60.0), mm(40.0), mm(4.0), Point3::new(mm(0.0), mm(0.0), mm(32.0)))?;
    let table = leg.join(&top)?;

    let ways = table.print_directions(&printer, &DirectionOptions::default())?;
    let best = ways.clearly_better().expect("the top lies flat on the bed");
    assert!(best.up.z() < -0.999 && best.places.is_empty());
    let _part = Part::new("table", &table)?.with_print(best.lay)?;

    // a bar that is pulled along z holds better with layers along it. That counts only among ways
    // that fit, stand and hold on
    let bar = Solid::block(mm(60.0), mm(12.0), mm(10.0), Point3::new(mm(0.0), mm(0.0), mm(5.0)))?;
    let pulled = DirectionOptions {
        loads: vec![Direction::Z],
        goals: vec![PrintGoal::AlongLayers],
        ..DirectionOptions::default()
    };
    let ways = bar.print_directions(&printer, &pulled)?;
    assert!(ways.best().up.z().abs() < 0.001, "{}", ways.why());
    Ok(())
}
```

It tries the part as it lies, on up to 8 of its largest flat faces and on up to 8 of the largest faces of its convex hull.
Each `PrintDirection` has these numbers, so you can choose by a rule of your own from `ways.all()`:

| Field | Meaning |
| --- | --- |
| `up`, `lay` | The direction of the part that points up, and the move that lays the part on the bed that way, for `with_print` |
| `is_present` | Whether the part lies this way now |
| `fits`, `bed_turn` | Whether it fits the printer, and how far `lay` turns it on the bed when only that makes it fit |
| `contact` | Area on the bed |
| `overhang`, `places` | Area that hangs over, and where, largest place first |
| `support` | Room straight below the overhangs |
| `starts` | Where the part starts in the air between steep sides |
| `height` | Height of the part |
| `margin`, `lean` | How far the center of gravity lies inside of the outline on the bed, and how far the part can lean before it falls. Of several bodies, the one that falls first. Both are below zero for a part that falls at once |
| `load_angle` | Angle between the layers and the worst load. 0 degrees is along the layers, 90 pulls them apart |

The order comes from steps. Each one keeps the ways that pass, or that are about as good as the best of those left:

1. It fits the printer, with `margin` around it
2. It can lean by `least_lean` without falling over, which is 5 degrees
3. It has `least_contact` on the bed, which is 10 mm²
4. `LeastSupport`, within 1 % of the volume of the part
5. `FewestStarts`
6. `AlongLayers`, within 5 degrees, when you name loads
7. `MostContact`, within 10 %
8. `Lowest`

`goals` puts what matters most first among the steps 4 to 8. When nothing passes step 2 or 3, the closest ways remain, and
`why` says so. When several remain, the present way wins if it is one of them.

`clearly_better` gives the best way only when turning the part is worth it: the present way does not fit, stand or hold on, or
the new one saves at least half of the support and 10 % of the volume of the part, or it starts nothing in the air anymore.
`clear_gain` says which of these it is. `with_contact` orders the ways again with a contact of your own, such as what a brim
adds.

## The tip in a report

When the bed, the contact, the foot, an overhang, its reach or a start in the air does not pass for a part, or passes with a warning,
the report also looks for a clearly better way up:

```text
note table: with `print: turn(180deg, around: X)` it needs no support, instead of support for 67680 mm3
```

It is a note, so it changes no answer and not whether the design passes. It is written as the [language](language.md) takes
it. In Rust, `with_print` takes the same turns.

- The search for a tip has to be quick. It measures support from longer pieces than `print_directions`, so the numbers can
  differ by some percent, and a close case can come out the other way
- A part with more than 100,000 triangles gets no search, and the note says so. A search that fails is told as well
- For a part with a `relief`, the contact is what its first layer keeps that way. A way without room for the relief is no tip
- The pieces of a split part have no `print` of their own and get no tip. A model that allows a place, as with
  `with_most_mid_air`, gets none for it either

## What the choice does not know

- **Strength.** The angle of a load is geometry and no strength. Name the directions of the stress inside of the part: a load on a
  shelf bends its bracket along both legs, so name both
- **Bridges.** A level face between two walls often prints without support, and counts as an overhang here
- **Support of a slicer.** `support` is all the room below, and a slicer fills only a part of it
- **Looks.** Layer lines, marks of support and the finish on the bed are not compared
- **Bodies above the bed.** They rest on support, which shows only in `overhang` and `support`
- **Other tilts.** A way that prints best at 30 degrees from every flat face is not tried

Nothing was printed to test this order. Its numbers agree with direct computations over random parts, as `stress laid` runs them.
