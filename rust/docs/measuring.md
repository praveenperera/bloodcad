# Measuring

A solid answers questions about itself with typed values, so a length never passes for an area. A question that has no answer
is a fault with the reason and never a number.

```rust
use bloodcad::{Balance, Density, Direction, Mass, Point3, Solid, mm};

fn main() -> bloodcad::Result<()> {
    let post = Solid::cylinder(mm(6.0), mm(20.0), Point3::ORIGIN)?;

    // two materials that balance as one part
    let foot = Solid::block(mm(30.0), mm(30.0), mm(4.0), Point3::new(mm(0.0), mm(0.0), mm(-2.0)))?;
    let steel = foot.balance(Density::grams_per_cm3(7.8))?;
    let all = Balance::together(&[steel, post.balance(Density::grams_per_cm3(1.3))?])?;
    assert!(all.mass() > Mass::grams(30.0) && all.center().z < mm(0.0));

    // the nearest place of the surface
    let beside = Point3::new(mm(10.0), mm(0.0), mm(5.0));
    let gap = post.nearest_to(beside)?.distance_to(beside);
    assert!((gap - mm(4.0)).abs() < mm(0.001));

    // the wall of the post as a flat drawing, with a place on the wall for each point of it
    let wall = post.unrolled_at(Point3::new(mm(6.0), mm(0.0), mm(10.0)), Direction::Z)?;
    let around = wall.outline().bounds();
    assert!((around.high().y - around.low().y - mm(20.0)).abs() < mm(0.001));

    // nothing is there
    let fault = post.unrolled_at(beside, Direction::Z).unwrap_err();
    assert_eq!(fault.code.as_str(), "not_found");
    Ok(())
}
```

- `volume`, `area`, `centroid`, `bounds` and `summary` need no more than the solid. `balance` takes a density and counts the
  solid as filled, without the hollows of a print
- `main_box` is the box along the main axes of a part, so a long part that lies at an angle keeps its own sizes
- `nearest_to` looks at the whole surface, and `solid.topology()?.nearest_on(&face, point)` at one [face](faces.md)
- `unrolled_at` takes a place on a flat, cylindrical or conical face and the direction that is up there. Lengths in the drawing are those
  on the wall. A ball does not unroll, and a place on an edge belongs to no face
