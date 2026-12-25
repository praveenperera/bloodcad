# Holes, pockets and later changes

`drill`, `pocket` and `boss` work on a finished part. The edits below them change what a part has already, also when it came from a file
and nobody knows how it was made: find the feature, then move it, give it another size or another edge.

```rust
use bloodcad::{Direction, Drawing, Drill, EdgeFinish, Loop, Point3, Solid, degrees, edges, faces, features, mm};

fn main() -> bloodcad::Result<()> {
    let plate = Solid::block(mm(60.0), mm(40.0), mm(8.0), Point3::ORIGIN)?;
    let top = faces().facing(Direction::Z);

    // a drawing lies in the middle of the face that it goes into
    let window = Drawing::from(Loop::rectangle(mm(20.0), mm(10.0))?);
    let sunk = plate.pocket(&plate.find_face(&top)?, &window, mm(3.0))?;

    // a hole for an M4 screw with a flat head, where the drill enters at the top and moves down
    let place = Point3::new(mm(20.0), mm(0.0), mm(4.0));
    let screw = Drill::through(place, -Direction::Z, mm(2.2)).countersunk(mm(4.2), degrees(90.0));
    let part = sunk.drill(screw)?;

    // the hole moves by 5 mm, with its head, and then gets wider
    let hole = part.find_feature(&features().holes())?;
    let part = part.move_feature(&hole, (mm(5.0), mm(0.0), mm(0.0)))?;
    let hole = part.find_feature(&features().holes())?;
    let part = part.resize_feature(&hole, mm(2.5))?;
    let hole = part.find_feature(&features().holes())?;
    assert_eq!((hole.at().x, hole.radius()), (mm(25.0), Some(mm(2.5))));

    // the plate gets 2 mm thicker at the bottom, so the hole gets longer and the pocket stays as deep
    let bottom = part.find_face(&faces().facing(-Direction::Z))?;
    let part = part.push_faces(&bottom, mm(2.0))?;
    assert!((part.bounds().size().z - mm(10.0)).in_mm().abs() < 1e-9);

    // a rounded edge becomes a chamfer
    let upright = part.find_edges(&edges().along(Direction::Z).within((mm(29.0), mm(19.0), mm(-9.0)), (mm(31.0), mm(21.0), mm(9.0))))?;
    let part = part.fillet(&upright, mm(3.0))?;
    let round = part.find_feature(&features().rounds())?;
    let part = part.change_edge(&round, EdgeFinish::Chamfer(mm(2.0)))?;
    assert_eq!(part.find_features(&features().chamfers())?.len(), 1);

    // the hole has no room so far out
    let hole = part.find_feature(&features().holes())?;
    let fault = part.move_feature(&hole, (mm(4.0), mm(0.0), mm(0.0))).unwrap_err();
    assert_eq!(fault.code.as_str(), "no_wall_room");
    assert!(fault.place.is_some());
    Ok(())
}
```

- `sketch_plane` tells where the drawing of a `pocket` or a `boss` lies: its origin is the middle of the face. On a level face x and y run
  like those of the part, and on a wall y points up
- `push_faces` moves flat faces the way they look, and makes the wall of a hole or a pin wider or narrower. A distance below zero goes
  into the material. Rounds, chamfers and countersinks beside the face keep their size and follow. `stretched_at` also takes along what
  lies in front, see [stretch.md](stretch.md)
- A chamfer around a pin that is wider than about a third of its radius is a cone, and a cone stays where it is. So the chamfer gets wider
  with a wider pin, and shorter when the end of the pin is pushed in. `change_edge` gives it the size that you want
- `move_feature` closes the old place and opens the new one. Along its own axis, a boss gets longer and a blind hole deeper. Holes in a boss
  stay where they are, and so does a pin that stands in a hole
- A blind hole gets no deeper than its part. To let it go through, take it away with `without_faces` and drill it through
- `resize_feature` keeps the place, the depth, the floor and the head of a hole, or the height of a boss
- `change_edge` takes `Sharp`, `Round` or `Chamfer`, for a round or a chamfer or the countersink of a hole
- `without_faces(&feature.faces())` takes a feature away
- A feature belongs to the solid that it was found on, so find it again after each step
- An edit that would run into something else is refused with the place where it does, and never gives half a part

## Pieces, sizes and roofs

- `halved(plane)` gives what lies in `front` of a plane and what lies in the `back`, each `None` without material. `split_by(&tools)`
  gives every piece inside and outside of the tools
- `resized(Resize::x(mm(80.0)).in_proportion())` stretches a part to a size, which helps with a file in a wrong unit or scale. Holes
  stretch too. `stretched` keeps them, see [stretch.md](stretch.md)
- `drawing.roof(degrees(30.0))` raises a slope over every edge of a drawing until they meet
