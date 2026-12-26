# Points that know their frame

A part is modeled in a place of its own, sits somewhere else in the finished object, and prints in a third place. So the same three
lengths can mean three different points. Units do not notice when they are mixed up, and a type for the coordinate frame does.

| Type | Is |
| --- | --- |
| `PointIn<F>` | a place in the frame `F` |
| `VectorIn<F>` | the way from one place of `F` to another, without a place of its own |
| `FrameMove<A, B>` | the way from the frame `A` to the frame `B`, which only turns and moves |

| Frame | Is |
| --- | --- |
| `PartFrame` | where the part is modeled |
| `AssemblyFrame` | the finished object, with each part in its place |
| `BedFrame` | the part the way it prints, with its lowest point on z = 0 |

A part knows the moves between its frames:

```rust
use feruscad::{Direction, Move, Part, PartFrame, PointIn, Solid, VectorIn, degrees, mm};

fn main() -> feruscad::Result<()> {
    // a lid that is modeled at the origin, goes on a box 40 mm tall, and prints upside down
    let shape = Solid::block(mm(60.0), mm(40.0), mm(4.0), (mm(0.0), mm(0.0), mm(2.0)))?;
    let lid = Part::new("lid", &shape)?
        .with_place((mm(0.0), mm(0.0), mm(40.0)))?
        .with_print(Move::turn(degrees(180.0), Direction::X))?;

    let screw = PointIn::<PartFrame>::new((mm(25.0), mm(15.0), mm(4.0)));
    let placed = lid.to_assembly_frame().apply_point(screw);
    assert_eq!(placed.point().z, mm(44.0));
    let laid = lid.to_bed_frame()?.apply_point(screw);
    assert!(laid.point().z.abs() < mm(1e-9));

    // a point turns and moves. A vector only turns, as it has no place
    let up = VectorIn::<PartFrame>::new((mm(0.0), mm(0.0), mm(1.0)));
    assert_eq!(lid.to_assembly_frame().apply_vector(up).into_raw().z, mm(1.0));
    assert_eq!(lid.to_bed_frame()?.apply_vector(up).into_raw().z, mm(-1.0));

    // the move over the finished object is the same as the direct one
    let over = lid.to_assembly_frame().then(lid.assembly_to_bed_frame()?);
    assert!(over.apply_point(screw).distance_to(laid) < mm(1e-9));
    // and it leads back
    assert!(over.inverse().apply_point(laid).distance_to(screw) < mm(1e-9));
    Ok(())
}
```

## What does not compile

The screw is a point of the part, and the hole one of the finished object. They have no distance:

```rust,compile_fail,E0308
use feruscad::{AssemblyFrame, PartFrame, PointIn, mm};

let screw = PointIn::<PartFrame>::new((mm(25.0), mm(15.0), mm(4.0)));
let hole = PointIn::<AssemblyFrame>::new((mm(25.0), mm(15.0), mm(40.0)));
let gap = screw.distance_to(hole);
```

They have no difference either:

```rust,compile_fail,E0277
use feruscad::{AssemblyFrame, PartFrame, PointIn, mm};

let screw = PointIn::<PartFrame>::new((mm(25.0), mm(15.0), mm(4.0)));
let hole = PointIn::<AssemblyFrame>::new((mm(25.0), mm(15.0), mm(40.0)));
let way = hole - screw;
```

Two moves go together only where the first one ends in the frame that the second one starts from:

```rust,compile_fail,E0308
use feruscad::{Part, Point3, Solid, mm};

fn main() -> feruscad::Result<()> {
    let lid = Part::new("lid", &Solid::block(mm(60.0), mm(40.0), mm(4.0), Point3::ORIGIN)?)?;
    // both start from the part. The second one has to be `lid.assembly_to_bed_frame()?`
    let both = lid.to_assembly_frame().then(lid.to_bed_frame()?);
    Ok(())
}
```

## Frames of your own

`PartFrame` is one type for all parts, so it does not keep the points of two parts apart. Where they meet, give each part a frame of its
own. `for_part` puts it in the place of `PartFrame`, and `FrameMove::new` makes a move that no part knows:

```rust
use feruscad::{AssemblyFrame, Frame, FrameMove, Part, Point3, PointIn, Solid, mm};

struct CarriageFrame;
struct RailFrame;
impl Frame for CarriageFrame {}
impl Frame for RailFrame {}

fn main() -> feruscad::Result<()> {
    let bar = Solid::block(mm(200.0), mm(10.0), mm(10.0), Point3::ORIGIN)?;
    let rail = Part::new("rail", &bar)?.with_place((mm(0.0), mm(0.0), mm(80.0)))?;
    let rail: FrameMove<RailFrame, AssemblyFrame> = rail.to_assembly_frame().for_part();

    // the carriage slides along the rail
    let slid = |by| FrameMove::<CarriageFrame, RailFrame>::new((by, mm(0.0), mm(5.0)));
    let tool = PointIn::<CarriageFrame>::new((mm(0.0), mm(12.0), mm(0.0)));
    let left = slid(mm(-60.0))?.then(rail).apply_point(tool);
    let right = slid(mm(60.0))?.then(rail).apply_point(tool);
    assert_eq!((right - left).len(), mm(120.0));
    Ok(())
}
```

`Assembly::to_assembly_frame` has the move of a part or a group by its name, with all the groups around it.

## Reckoning in one frame

- `point - point` is a vector, and `point + vector` a point. Vectors can be added, turned around with `-` and multiplied by a number
- `distance_to`, `len` and `components` give lengths, and `dot` an area
- `cross` is a vector of areas, `VectorIn<F, Area>`. So it cannot be added to a point by mistake, and it turns with its frame like the
  others

## In and out

- `PointIn::<F>::new` and `VectorIn::<F>::new` take a point or three lengths. You say which frame it is, and nothing can check that. So do
  it once, where the number is known, and use moves from there on
- `into_raw` gives back the plain `Point3` or `Move`, for calls such as `Solid::moved`. A point also has `point`. No value loses its frame
  without one of these
- `FrameMove::new` refuses what mirrors or stretches, as sizes would differ between the frames

## What to know

- `to_bed_frame` turns the whole part to find its lowest point, so keep the answer
- `BedFrame` comes before the layout of the plate, which moves a part and may turn it by a quarter. Each part has its own, so do not
  compare the bed points of two parts
- The pieces of a split part lie on the bed in different ways, so `to_bed_frame` refuses such a part. Its place in the finished object works
- These types are for models in Rust. The [language](language.md) has plain points, and its `frame` joins [bars](frames.md)
