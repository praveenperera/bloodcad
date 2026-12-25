# Copies in rows, grids and circles

Draw a foot, a rib or half of a part once, and repeat it.

```rust
use feruscad::{Direction, FaceName, Plane, Point3, Row, Solid, mm};

fn main() -> feruscad::Result<()> {
    let base = Solid::block(mm(80.0), mm(60.0), mm(4.0), Point3::ORIGIN)?;
    let post = Solid::cylinder(mm(3.0), mm(10.0), (mm(-30.0), mm(-20.0), mm(1.0)))?.named("post")?;

    // four posts, 60 mm apart along x and 40 mm along y
    let posts = post.in_grid(
        Row { along: Direction::X, count: 2, spacing: mm(60.0) },
        Row { along: Direction::Y, count: 2, spacing: mm(40.0) },
    )?;
    let part = base.join(&posts)?;
    // two groups of three holes, where the holes of a group touch and make one slot
    let hole = Solid::cylinder(mm(2.0), mm(20.0), (mm(-15.0), mm(0.0), mm(-10.0)))?;
    let slot = hole.in_row(Row { along: Direction::Y, count: 3, spacing: mm(3.0) })?;
    let part = part.cut(&slot.with_mirror(Plane::facing(Point3::ORIGIN, Direction::X)?)?)?;
    assert_eq!((slot.surface_count(), part.surface_count()), (1, 1));

    // six ribs around the axis through the origin, and the solid itself counts
    let rib = Solid::block(mm(10.0), mm(2.0), mm(5.0), (mm(10.0), mm(0.0), mm(0.0)))?;
    let wheel = rib.in_circle(Direction::Z, 6)?;
    assert_eq!(wheel.surface_count(), 6);

    // every post has the same name, so the name alone does not say which one
    let end = FaceName::feature("post").side(0, 1);
    assert_eq!(part.named_surface(&end).unwrap_err().code.as_str(), "several");
    Ok(())
}
```

- `spacing` is the way from one copy to the next and not the gap between them
- `count` includes the solid itself, which stays where it is. One gives the solid back, and zero is refused as `bad_count`
- `in_circle(axis, count)` spaces them evenly on a full circle. `in_arc(axis, count, angle)` puts the last one at the angle
- `with_mirror(plane)` keeps the solid and joins its mirror image, so half of a part becomes the whole of it
- Copies that touch or overlap become one body. A row that has to stay in pieces needs a gap between them
- For copies that must be told apart by name, name each one before you join them: `post.named("post left")?`
- For many holes, repeat the tool and cut once. That is much faster than one cut for each
