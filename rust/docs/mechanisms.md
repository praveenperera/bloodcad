# Mechanisms

Parts that go together, with proof that they fit.

## Assemblies

An `Assembly` holds parts and groups of parts. Mates put them in their places, so nobody has to work out where a lid goes.

```rust
use bloodcad::{Assembly, Direction, Mate, Part, Plane, Point3, Seat, Solid, faces, mm};

fn main() -> bloodcad::Result<()> {
    // a tray with a pin on its floor, and a wheel that turns on the pin
    let floor = Solid::block(mm(60.0), mm(60.0), mm(4.0), Point3::ORIGIN)?;
    let pin = Solid::cylinder(mm(4.0), mm(12.0), Point3::ORIGIN)?;
    let tray = Part::new("tray", &floor.join(&pin)?)?;
    let hole = Solid::cylinder(mm(4.2), mm(8.0), Point3::new(mm(0.0), mm(0.0), mm(-1.0)))?;
    let wheel = Solid::cylinder(mm(20.0), mm(6.0), Point3::ORIGIN)?.cut(&hole)?;
    let wheel = Part::new("wheel", &wheel)?;

    // point at the faces that belong together
    let floor_top = Plane::facing(Point3::new(mm(0.0), mm(0.0), mm(2.0)), Direction::Z)?;
    let tray_solid = tray.bodies()[0].solid().clone();
    let top = tray_solid.find_face(&faces().on_plane(floor_top))?;
    let side = tray_solid.find_face(&faces().cylinder().with_radius(mm(4.0)))?;
    let wheel_solid = wheel.bodies()[0].solid().clone();
    let under = wheel_solid.find_face(&faces().facing(-Direction::Z))?;
    let bore = wheel_solid.find_face(&faces().cylinder().with_radius(mm(4.2)))?;

    let mated = Assembly::group("toy")?
        .with(Assembly::of(&tray)?)?
        .with(Assembly::of(&wheel)?)?
        .mated(
            &["tray"],
            &[
                Mate::concentric(&Seat::face(&tray, &side)?, &Seat::face(&wheel, &bore)?)?,
                Mate::distance(&Seat::face(&tray, &top)?, &Seat::face(&wheel, &under)?, mm(0.3))?,
            ],
        )?;
    // the wheel can turn, and nothing else
    assert_eq!(mated.freedom_of("wheel")?, 1);

    // every two parts keep 0.15 mm, and `parts` are ready for a design
    let toy = mated.assembly();
    toy.check_clearance(mm(0.15), &[])?;
    assert_eq!(toy.parts()?.len(), 2);

    // more than there is
    let fault = toy.check_clearance(mm(0.25), &[]).unwrap_err();
    assert_eq!((fault.code.as_str(), fault.subject.as_str()), ("too_close", "tray, wheel"));
    Ok(())
}
```

- `Seat::face` and `Seat::edge` read a plane or an axis from a part. `Seat::plane`, `Seat::axis` and `Seat::point` take one that you
  know. A round face needs at least 12 facets around it
- `Mate::coincident` lays planes in each other, or a point on a plane, an axis or another point. `concentric` lines up two axes,
  `distance` keeps a gap, and `angle` is between the ways that two planes face
- A gap from a plane counts along the way that it faces, so it can be negative
- Parts in `held` stay. So does everything that no mate moves, and a part of a group moves along with the group
- All mates hold at once, also in a loop. Where several places are right, a part ends near where it was. `with_place` gives a rough
  place first
- Mates that contradict each other are refused with the names of the two parts that miss each other by the most. The search
  can also miss a place that exists, above all in a loop. Then place the parts nearer to where they belong
- `check_clearance` measures the parts as they print, so facets take up to 0.01 mm of a gap between curves. Pairs that are meant to
  touch are named, and even those must not overlap
