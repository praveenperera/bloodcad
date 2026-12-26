# Play and displacement

A gap in a model is that of parts right where they are drawn. A worn bearing, a shaft that sits off the center of its bore and an arm that sags
take some of it away. These checks ask whether the gap is still there wherever the parts can be.

## In a model

```fcad
//! A plate with a hole, and a shaft with play in it

/// How far the bearing lets the shaft go to each side
input worn: Length = 0.1mm in 0mm..=0.4mm

fn build() -> Result<Design> {
    let hole = cylinder(radius: 4mm, height: 20mm, at: (0mm, 0mm, -10mm))?
    let plate = part("plate", box(width: 30mm, depth: 30mm, height: 6mm, center: (0mm, 0mm, 0mm))?.cut(hole)?)?
    let shaft = part("shaft", cylinder(radius: 3.5mm, height: 20mm, at: (0mm, 0mm, -10mm))?)?

    // it shifts in its bearing, and what it drives pulls it to the right
    let bearing = Z.bearing_play(radial: worn)?
    let pull = load_displacement((0.05mm, 0mm, 0mm))?
    let loose = play_of([shaft], sources: [bearing, pull])?

    let clear = [plate, shaft].keeps_clear_with_play(least: 0.2mm, play: [loose])?
    design(parts: [plate, shaft], requirements: [clear])
}
```

- `bearing_play` is a part that shifts by up to `radial` to every side of an axis and by up to `axial` along it, either way. With `tilt` it leans
  too, around the point that the axis goes through
- `shaft_clearance` is a shaft in a bore, with the `gap` on each side of it. The `length` of the bore says how far it leans
- `load_displacement` shifts a part by up to so much toward one side, and `load_displacement_between` from a `least` to a `most` along each axis
- `play_of` puts them together for the parts that go to the same place, such as a shaft with its wheel
- `check_play_clearance` does the same for an `assembly`, and stops the model if the gap is not proven
- Use Rust to check play over the full range of a [motion](motion.md)

## In Rust

```rust
use feruscad::{
    Basis, BearingPlay, Direction, LoadDisplacement, Motion, PlayEnvelope, PlayEvidence, Point3, Pushed, ShaftClearance, Solid,
    Verdict, degrees, mm,
};

fn main() -> feruscad::Result<()> {
    let block = |x, y| Solid::block(mm(4.0), mm(4.0), mm(4.0), Point3::new(mm(x), mm(y), mm(0.0)));
    // a slider goes 20 mm to the right and passes a post, with 0.5 mm between them
    let slider = block(0.0, 0.0)?;
    let passes = Motion::new(mm(0.0), mm(20.0))?
        .with_moving("slider", &slider, &[Pushed::along(Direction::X)])?
        .with_still("post", &block(10.0, 4.5)?)?;

    // 0.1 mm of play on its rail, and up to 0.05 mm that a spring pushes it toward the post
    let rail = ShaftClearance::radial_gap(Direction::X, mm(0.1))?;
    let spring = LoadDisplacement::toward((mm(0.0), mm(0.05), mm(0.0)))?;
    let fine = passes.clone().with_play("slider", [rail.into(), spring.into()])?;
    let found = fine.check(mm(0.2))?;
    assert!(matches!(found, PlayEvidence::Proven { .. }));

    // a rail that is worn by 0.6 mm lets it hit the post on the way
    let worn = ShaftClearance::radial_gap(Direction::X, mm(0.6))?;
    let found = passes.with_play("slider", worn)?.evidence(mm(0.2))?;
    assert_eq!(found.verdict(), Verdict::Fails(Basis::Sampled));
    if let PlayEvidence::Collides { at_drive, off_center_pose, .. } = found {
        assert!(at_drive.is_some_and(|at| (at.value - 6.0).abs() < 0.01));
        assert_eq!(off_center_pose.parts[0].part, "slider");
    }

    // the most that any point of a part gets away, for a check of your own
    let bearing = BearingPlay::new(Direction::Z, mm(0.1))?.with_tilt(degrees(0.5))?;
    let loose = PlayEnvelope::new("slider", bearing)?;
    assert!(loose.max_point_shift(slider.bounds()) < mm(0.14));
    Ok(())
}
```

- `Assembly::check_clearance_with_play` is for parts that stand still, and `Requirement::clearance_with_play` asks the same of a design
- `Motion::with_play` goes last, after all parts. `check` and `evidence` of what comes out are about the whole range of the drive.
  `Motion::keeps_clear_with_play` asks it of a design
- `check` gives a fault for all that is not proven, and `evidence` tells what was found

## What an answer rests on

| Kind | Verdict | What it says |
| --- | --- | --- |
| `Proven` | holds | The gap is there for every place that the play allows, and at every place of the drive |
| `Collides` | fails | Here is a pose in which it is not, with the place, the drive and how each part is off |
| `Sampled` | not clear | All of the extreme poses that were looked at have room. Nobody looked between them |
| `NotProven` | not clear | Nobody can tell, for the reason that it gives |

The proof takes the smallest gap as modeled, less the most that the play moves any point of the two parts, less what facets leave out of round shapes,
and 0.004 mm for a part that follows a path. A turn moves a point by twice its distance from the pivot times the sine of half of the angle, so a long
part with a little tilt needs much room. That is more than any one place takes. So where the proof fails, extreme poses are looked at: the parts
straight toward each other, each play alone to all sides, and all of them together toward the faces, edges and corners of a cube. In a motion each
pose is followed over the whole range, without steps.

The `nominal_min_gap` of `Sampled` is `None` where the gap as modeled is only known to be no less than what was asked for. For programs, `play_evidence`
has the same fields and values in `feruscad check --json` as in `report.json`.

A list of poses never counts as a proof, however many there are. To get one, leave more room, take play away, or put the pivot nearer to where the
parts meet.

## What it takes for granted

- The numbers are yours. Nothing here knows how a bearing wears or how stiff an arm is. The report lists them with each answer
- `radial` is from the center to one side, which is half of what a gauge shows from side to side. `ShaftClearance::diametral` takes the difference
  of the two diameters
- The play, the tilt and the load of one part add up at their worst together. Only a shaft with the length of its bore is different: one that lies
  against the side of the bore has no room left to lean, so its two are never at their most together
- A bearing or a shaft goes along with its part, as the bushing in a carriage, and a load pulls the same way wherever the part is. `in_frame`
  changes that, such as for a rod in a wall. Axes and directions are those of the finished object, with the drive at zero
- Parts in `touching` are compared where they are modeled, and not where play lets them go, since play is what brings them together. Name the shaft
  and its bearing there, and nothing else
- Parts that a press fit or `with_joined` holds together belong into one envelope
- Parts are rigid, and gaps are those of the facets, as in all other checks
