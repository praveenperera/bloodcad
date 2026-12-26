# Parts that nobody prints

A motor, a bearing, a screw, a rail or a circuit board is bought or there already. As a `reference` it is a part of the finished object
like any other, and nobody asks whether it could print.

```fcad drive.fcad
//! A bracket for a motor that somebody bought

/// Of the shaft of the motor
input shaft: Length = 5mm in 3mm..=8mm
/// Around the shaft
input gap: Length = 0.3mm in 0.1mm..=1mm

fn build() -> Result<Design> {
    // the motor stands on the bracket, and its shaft goes down through it
    let can = cylinder(radius: 14mm, height: 25mm, at: (0mm, 0mm, 6mm))?
    let rod = cylinder(radius: shaft / 2, height: 20mm, at: (0mm, 0mm, -10mm))?
    let motor = reference("motor", can.join(rod)?, color: rgb(90, 100, 115))?

    let plate = box(width: 50mm, depth: 40mm, height: 6mm, center: (0mm, 0mm, 3mm))?
    let bore = cylinder(radius: shaft / 2 + gap, height: 8mm, at: (0mm, 0mm, -1mm))?
    let bracket = part("bracket", plate.cut(bore)?)?

    design(
        parts: [bracket, motor],
        fits: [
            // the two meet where the motor stands
            motor.seats(bracket)?,
            // lifted off its seat, the shaft keeps its gap in the bore
            bracket.clearance(motor, gap, pulled: Z * 2mm)?,
        ],
    )
}
```

`reference(name, solid, place, color)` takes no more than that. `place` moves it to where it goes, as in `place: (0mm, 0mm, 6mm)`.
Without a `color` it looks like bare metal. `print`, `plate`, `brim`, `supports`, `filament` and all else about printing belong to `part`, and
a `split` part cannot be a reference.

## What counts it and what does not

| It takes part in | It is left out of |
| --- | --- |
| `overlap`: a printed part in the same place as the motor stops the export | Every check about printing, such as `overhang`, `body-width`, `contact`, `foot`, `mid-air` and `bed` |
| Fits: `clearance`, `press`, `rests_on` and `seats` | Plates, and the room on them |
| Motions and play, in the library | `NAME.3mf`, `plate-1.3mf`, `parts/` and `part-order.json` |
| `assembly.3mf`, `assembled/motor.stl` and the STEP file | `pictures/parts/`, and the twelve parts that `pictures/overview.png` has room for |
| `pictures/assembled.png` and `viewer.html` | |

- Its file still has to be sound, so an open edge or triangles that cross are found in it too
- A design needs a part that prints. One that has only references is refused, since there would be nothing to print
- `parts.json` and `report.json` have a `role` for each part, `"printed"` or `"reference"`, and `part_counts` with how many there are of each. A
  split part counts once there
- A `volume` or `mass` that a requirement asks of a reference is that of its solids, and what several bodies of one part share counts once.
  `report.json` has the same volume
- `viewer.html` draws references with fine slanted lines and lists them below the printed parts. The button **Hardware**, or the key H, hides
  and shows all of them. They are not on the build plate

## Parts that touch

Printed parts need a gap, and a bought part mostly has a seat of its own size: a motor on its flange, a bearing in its bore, a rail in
its groove. `motor.seats(bracket)?` asks that the two meet. They may be 0.02 mm apart, or that deep in each other, which the flat pieces of round
walls take up. Anything deeper is an overlap as always, and anything farther apart fails.

A round part in a bore of its radius is such a seat. Both are made of flat pieces, so the edges of one go a few thousandths of a millimeter into
the other, unless the two are turned alike. `feruscad ready` and `feruscad-check parts` measure the files again and know nothing of the fits,
so `parts.json` tells them what may be:

```json
"overlaps": [{ "parts": ["bracket", "motor"], "at_most_mm": 0.02 }]
```

- Only a `seats` or a `press` between two parts puts a pair there. Any other two parts that share material fail in the files too
- `at_most_mm` is what the fit allows: 0.02 for a seat, and the overlap and its `within` for a press. Where walls meet in a corner, two parts
  are deeper in each other there than at the walls, and it is as much as the check of the fit has proven for the corner
- A pair that is deeper than that in the files fails, and so does a list that names an unknown part, one pair twice or no depth
- A design without such a fit has no `overlaps`, and its `parts.json` is as it was

It takes one reference at least. Two printed parts of the same size do not go together, so there a `clearance` or a `press` has to say what
is meant.

| The two | Ask for |
| --- | --- |
| touch, and the parts have the same size there | `motor.seats(bracket)?` |
| lie on each other by their weight | `motor.rests_on(bracket)?` |
| have a gap | `bracket.clearance(motor, gap: .Sliding)?` |
| have a gap beside a seat | the same with `pulled: Z * 2mm`, which lifts the motor off first |
| go together with force | `ring.press(bearing)?` |

## From Rust

```rust
use feruscad::{
    Clearance, Color, Design, Exceptions, Part, PartFit, PartRole, Point3, Printer, Solid, Subject, mm,
};

fn main() -> feruscad::Result<()> {
    let round = |radius: f64, height: f64, low: f64| {
        Solid::cylinder(mm(radius), mm(height), Point3::new(mm(0.0), mm(0.0), mm(low)))
    };
    let shaft = Part::reference("shaft", &round(4.0, 60.0, -20.0)?)?.with_color(Color::rgb(200, 205, 210))?;
    assert_eq!(shaft.role(), PartRole::Reference);

    // the sleeve has to keep 0.2 mm to the shaft
    let sleeve = |bore: f64| Part::new("sleeve", &round(12.0, 20.0, 0.0)?.cut(&round(bore, 22.0, -1.0)?)?);
    let ask = |bore: f64| {
        let sleeve = sleeve(bore)?;
        let fit = PartFit::clearance(&sleeve, &shaft, Clearance::new(mm(0.2))?)?;
        Design::new(&Printer::unmeasured(), vec![sleeve, shaft.clone()], vec![fit], vec![])
    };
    let verified = ask(4.2)?.verify(&Exceptions::none()).expect("it fits");
    assert_eq!(verified.pieces().len(), 1);
    let refused = ask(4.1)?.verify(&Exceptions::none()).unwrap_err();
    assert!(refused.report.open().all(|a| a.subject == Subject::Clearance));

    // nobody prints it, so it lies on no plate
    assert!(shaft.with_plate(1).is_err());
    // without a part that prints there is nothing to export
    assert!(Design::new(&Printer::unmeasured(), vec![shaft], vec![], vec![]).is_err());
    Ok(())
}
```

- `part.as_reference()` makes one from a part of several bodies. It is refused when the part has a filament, seams or anything else about printing
- A `Motion` or a `PartPlay` takes one like any part, whether it moves or stands still. A seat says nothing about force, so a motion does not take
  the other part along: name both in it
- `Assembly::check_clearance` compares parts without a design, also when all of them are references
- A reference has one color, also when it has several bodies
