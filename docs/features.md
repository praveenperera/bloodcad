# Holes, bosses and slots

`features()` of a solid tells what a part has: its holes, slots, pockets, bosses, posts, rounded edges and chamfers, with sizes and
places. It goes by the shape alone, so it does not matter how the part was made.

```rust
use feruscad::{FeatureKind, HoleEnd, Point3, Solid, features, mm};

fn main() -> feruscad::Result<()> {
    let plate = Solid::block(mm(60.0), mm(40.0), mm(8.0), Point3::ORIGIN)?;
    let middle = Point3::new(mm(0.0), mm(0.0), mm(-5.0));
    let left = Point3::new(mm(-20.0), mm(0.0), mm(1.0));
    let part = plate
        .cut(&Solid::cylinder(mm(6.0), mm(10.0), middle)?)?
        .cut(&Solid::cylinder(mm(2.1), mm(10.0), left)?)?;

    // a list to read. The first width is the diameter, as on a drill
    let told: Vec<String> = part.features()?.iter().map(ToString::to_string).collect();
    assert_eq!(
        told,
        [
            "hole, 4.2 mm, blind, 3 mm deep, flat floor, at (-20, 0, 4) along -z",
            "hole, 12 mm, through, 8 mm long, at (0, 0, 4) along -z",
        ]
    );

    // one of them, by what it is
    let screw = part.find_feature(&features().holes().blind())?;
    let FeatureKind::Hole { depth, floor, .. } = screw.kind() else {
        unreachable!("only holes were asked for")
    };
    assert_eq!((screw.radius(), floor), (Some(mm(2.1)), HoleEnd::Flat));
    assert!((depth - mm(3.0)).in_mm().abs() < 1e-9);

    // no hole has a radius of 4.2 mm, and the fault says which one comes nearest
    let fault = part.find_feature(&features().holes().with_radius(mm(4.2))).unwrap_err();
    assert_eq!(fault.code.as_str(), "not_found");
    assert_eq!(fault.measured, Some(mm(6.0).into()));
    Ok(())
}
```

- `find_feature` wants exactly one, and `find_features` at least one. `nearest_feature` of `solid.topology()` takes the one that is
  nearest to a point
- `feature.at()` is the middle of the mouth of a hole, or of the foot of a boss. `axis()` is the way that a drill goes, or up the boss
- `feature.faces()` gives its walls and its floor to a step that works on faces, or to `with_faces_named`
- `feature.bore()` is the whole hole or shaft with all its widths, and how it ends. `flats_on` gives the flats of a shaft
- A hole goes through only when a drill could leave on the other side. With a bar across, it is as deep as the way to the bar, and
  with one at each end it is closed at both ends. What leaves half of the width free, such as a key, stops nothing. A slot or a
  window with a bar anywhere across does not go through either
- A flat face alone is no feature. Ask for it with `faces()`
- A feature belongs to the solid that it was found on. After a cut, find it again
- [editing.md](editing.md) moves, widens and removes what was found
