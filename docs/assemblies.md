# Rigid groups in assemblies

A bracket with its pin and its screws is several parts, and it moves as one. A rigid group says so: its parts keep their places against
each other, and whatever moves one of them moves all. Parts that mates place one by one go into a plain `assembly`, and
[gears, mates and motions](mechanisms.md) have a page of their own.

## Groups in a model

```fcad carriage.fcad
//! A carriage with a post, which goes over a rail as one

/// Along the rail
input length: Length = 80mm in 60mm..=120mm

fn build() -> Result<Design> {
    let rail = part("rail", box(width: length, depth: 20mm, height: 6mm, center: (0mm, 0mm, 3mm))?)?
    let base = part("base", box(width: 30mm, depth: 20mm, height: 6mm, center: (0mm, 0mm, 3mm))?)?
    // the post stands on the base, where glue holds it
    let post = part("post", cylinder(radius: 6mm, height: 14mm, at: (0mm, 0mm, 0mm))?, place: Z * 6mm)?
    let carriage = rigid_group("carriage", parts: [base, post])?

    // the mate names the post, and the base goes along
    let foot = plane(at: (0mm, 0mm, 0mm), facing: Z)?
    let top = plane(at: (0mm, 0mm, 6mm), facing: Z)?
    let above = top.seat(of: rail).distance(foot.seat(of: post), gap: 6.3mm)?
    let mated = assembly("slide", parts: [rail], groups: [carriage])?.mated([above], held: [rail])?

    // the post may touch its base, and both keep their distance from the rail
    mated.assembly().check_clearance(least: 0.2mm)?
    design(parts: mated.parts()?)?.with_rigid_group(mated.rigid_group(carriage)?)
}
```

- `rigid_group("carriage", parts: [base, post], groups: [clamp], place: X * 5mm)?` binds each part where its own `place` has it. Groups in
  `groups` are bound the same way. Every name in a group is unique, also beside the names of the groups, and a group without a part is refused
- `group.move_group(turn(90deg, around: Z))?` turns or moves all of it from where it is. `group.parts()?` gives the parts in their places, and
  `group.place_of(post)?` one place
- A group goes into the `groups:` of an `assembly`, beside other assemblies. In a mate, a seat of any part in it moves all of it, and so does a
  seat of the group itself: `foot.seat(of: carriage)`. To hold one of its parts in `held:` holds the rest
- Mates that want two parts of one group in other places against each other are refused with the code `torn`. Mates that agree with the group are fine
- `mated.rigid_group(carriage)?` is the group where the mates have put it
- `design(..)?.with_rigid_group(group)?` notes in the design what belongs together

## What is checked in a group

| Check | Two parts of one group | All other pairs |
| --- | --- | --- |
| `assembly.check_clearance(least: 0.2mm)?` | may touch, and must not overlap | keep the gap, unless `touching` names them |
| `assembly.check_inter_group_clearance(least: 0.2mm)?` | nobody looks at them | the same |
| `group.check_clearance(least: 0.2mm, touching: [pair(base, post)])?` | keep the gap, unless `touching` names them | are not in the group |

The second one is for a pin that is pressed into its plate and overlaps it on purpose. No check lets two groups touch, or a group and a loose part,
because of a group. How a pressed pair fits is a question for the design, as in `base.press(post)?`.

## Groups in Rust

```rust
use feruscad::{
    Assembly, Direction, FaultCode, Mate, Motion, Part, PartPlay, Plane, Point3, Pushed, Reach, Requirement, RigidGroup,
    Seat, Solid, mm,
};

/// A box by its size and its middle, in mm
fn boxed(name: &str, [x, y, z]: [f64; 3], [a, b, c]: [f64; 3]) -> feruscad::Result<Part> {
    Part::new(name, &Solid::block(mm(x), mm(y), mm(z), Point3::new(mm(a), mm(b), mm(c)))?)
}

fn main() -> feruscad::Result<()> {
    // a base with a post on it, and a wall with a lip that hangs down in the way of the post
    let base = boxed("base", [10.0, 10.0, 4.0], [0.0, 0.0, 2.0])?;
    let post = boxed("post", [2.0, 2.0, 6.0], [0.0, 0.0, 7.0])?;
    let wall = boxed("wall", [4.0, 10.0, 10.0], [30.0, 0.0, 13.3])?;
    let rail = boxed("rail", [80.0, 10.0, 4.0], [0.0, 0.0, -2.0])?;
    let carriage = RigidGroup::new("carriage")?.with_parts([&base, &post])?;

    // the group goes 0.3 mm above the rail by a mate of one of its parts
    let ground = Plane::facing(Point3::ORIGIN, Direction::Z)?;
    let above = Mate::distance(&Seat::plane("rail", ground), &Seat::plane("post", ground), mm(0.3))?;
    let mated = Assembly::group("slide")?
        .with(Assembly::of(&rail)?)?
        .with(Assembly::of(&wall)?)?
        .with_rigid_group(&carriage)?
        .mated(&["rail"], &[above])?;
    let slide = mated.assembly();
    slide.check_clearance(mm(0.2), &[])?;
    let carriage = slide.rigid_group("carriage")?;

    // the base passes below the lip, and the post meets it after 27 mm
    let push = |far: f64| {
        Motion::new(mm(0.0), mm(far))?
            .with_group(&carriage, &[Pushed::along(Direction::X)])?
            .with_part(&rail, &[])?
            .with_part(&wall, &[])
    };
    push(25.0)?.check(mm(0.2))?;
    let fault = push(40.0)?.check(mm(0.2)).unwrap_err();
    assert_eq!((fault.code, fault.subject.as_str()), (FaultCode::Collides, "post, wall"));

    // how far it goes, as a number and as something that a design has to hold
    let play = carriage.play_along(&[&rail, &wall], Direction::X)?;
    let stop = play.stop.expect("the lip");
    assert_eq!((stop.member.as_str(), stop.part.as_str()), ("post", "wall"));
    assert!((play.travel - mm(27.0)).abs() < mm(0.01));
    let _held: Requirement = PartPlay::group_along(&carriage, Direction::X, Reach::AtMost(mm(28.0)))?.into();
    Ok(())
}
```

- `group.moved(by)?` goes on from where the group is, and `with_place` starts anew. The places in the group never change, so nothing drifts apart however
  often it moves
- `Motion::with_group` gives all parts of a group the same moves, and `with_fixed_group` none. The parts are joined, so the motion does not compare
  them with each other. Each of them is proven against everything else over the whole range. `with_assembly` does the same for the
  groups in an assembly, and naming one part of a group in `moving` moves the group. Two names of one group have to get the same moves there, or the
  code is `torn`
- `play_along` and `play_around` tell how far a group goes, which part of it is stopped and by what. Leave the parts of the group out of the others
- `PartPlay::group_along` and `group_around` ask the same of a design. `with_group` takes a group along with a part, and `without_group` leaves
  one out that was taken off before
- `Design::with_rigid_group` compares the group with the parts of the design. It refuses a group in another place, and a requirement that moves only
  some parts of the group. A motion of the design has all parts of the group or none, and takes them as one even where it does not join them itself.
  `Design::rigid_groups` has the groups, and `member_names` their parts. Only a design with groups has them in its digest
- Each step in `assembly_order` inserts one part. A group with two or more members must stay entirely in the base or entirely outside the order.
  Inserting one member alone gives `torn`
- `RigidGroup::of` takes all parts and groups at once, and `RigidGroup::new` waits for them. Without a part, a group is refused wherever it is used
