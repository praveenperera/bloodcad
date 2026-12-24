# Longer and shorter parts

A bracket is 10 mm too short, but its holes and rounds are right. `stretched` moves one end of a part and fills the gap, so everything
else keeps its size.

```rust
use bloodcad::{Direction, FaceName, Plane, Point3, Solid, Surface, faces, mm};

fn main() -> bloodcad::Result<()> {
    let bar = Solid::block(mm(60.0), mm(20.0), mm(6.0), Point3::ORIGIN)?;
    let hole = Solid::cylinder(mm(3.0), mm(20.0), (mm(20.0), mm(0.0), mm(-10.0)))?.named("hole")?;
    let bracket = bar.cut(&hole)?;

    // everything to the right of the plane moves by 10 mm, also the hole
    let middle = Plane::facing(Point3::ORIGIN, Direction::X)?;
    let long = bracket.stretched(middle, mm(10.0))?;
    assert_eq!(long.bounds().size().x, mm(70.0));
    let Surface::Cylinder { axis, radius, .. } = long.named_surface(&FaceName::feature("hole").side(0, 1))? else {
        unreachable!("a hole is round")
    };
    assert_eq!((axis.through.x, radius), (mm(30.0), mm(3.0)));

    // the end face alone moves up to the hole, which stays where it is
    let end = bracket.find_face(&faces().facing(Direction::X))?;
    let short = bracket.stretched_at(&end, mm(-4.0))?;
    assert_eq!(short.bounds().size().x, mm(56.0));

    // there are 7 mm between the hole and the end, and some material has to stay
    let fault = bracket.stretched_at(&end, mm(-8.0)).unwrap_err();
    assert_eq!(fault.code.as_str(), "not_straight");
    assert!(fault.required.is_some());
    Ok(())
}
```

- `stretched(plane, by)` moves everything in front of the plane. A distance below zero takes a slab out behind it
- `stretched_at(face, by)` moves a flat face with the rounds and holes beside it, up to the nearest place where the part runs straight
- The part has to run straight where it is cut: no wall may lean, bend or end there. The fault names the place, and for a face the most
  that can go away
- Something has to stand at the plane. In the open air between two bodies nothing would get longer or shorter, so both are refused
  as `missed`. Move one of the bodies instead
- Faces keep their names, and the walls along the gap get longer
