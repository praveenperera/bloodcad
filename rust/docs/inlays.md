# Inlays, and what a nozzle can print

A logo in a second color is an inlay: a piece of its own that lies in the part, flush with the surface. Lay it like any drawing
(see [detail.md](detail.md)), and give both pieces to one part as two bodies.

```rust
use bloodcad::{Direction, Inlay, InlayLip, Loop, Nozzle, Point3, PrintedFace, Solid, mm};

fn main() -> bloodcad::Result<()> {
    let knob = Solid::cylinder(mm(15.0), mm(30.0), Point3::ORIGIN)?;
    let side = knob.skin_at(Point3::new(mm(0.0), mm(-15.0), mm(15.0)), Direction::Z)?;
    let ring = Loop::circle(mm(6.0))?.drawing().cut(&Loop::circle(mm(3.0))?.drawing())?;

    // 2 mm thick, with a lip that is 1 mm wider below 0.8 mm and holds it in the knob
    let held = Inlay::new(mm(2.0)).with_lip(InlayLip { width: mm(1.0), below: mm(0.8) });
    let made = knob.inlaid(&ring, &side, held)?;
    let both = made.body.volume() + made.inlay.volume();
    assert!((both - knob.volume()).in_mm3().abs() < 0.001);

    // the lip of a ring with a small hole would close below it, and the middle would fall out
    let tight = Loop::circle(mm(6.0))?.drawing().cut(&Loop::circle(mm(0.8))?.drawing())?;
    let fault = knob.inlaid(&tight, &side, held).unwrap_err();
    assert_eq!(fault.code.as_str(), "loose_piece");

    // a piece that goes in later has 0.15 mm of room at the sides and at the floor
    let apart = knob.inlaid(&ring, &side, Inlay::new(mm(2.0)).with_gap(mm(0.15)))?;
    assert!(apart.body.volume() + apart.inlay.volume() < knob.volume());

    // a slicer leaves out what is thinner than the line, so ask before printing
    let nozzle = Nozzle::STANDARD;
    nozzle.check_drawing(&ring)?;
    let hair = Loop::rectangle(mm(5.0), mm(0.3))?.drawing();
    let fault = nozzle.check_drawing(&hair).unwrap_err();
    assert_eq!((fault.code.as_str(), fault.required), ("unprintable", Some(mm(0.5).into())));
    nozzle.check_relief(mm(0.6), PrintedFace::Upright)?;
    Ok(())
}
```

- `Inlay::new(depth)` has straight sides, and only the bond of the two materials holds it. A lip keeps it in, also when they do not
  stick to each other
- The depth is even, square to the surface. Body and inlay share their sides and their floor, so there is no overlap and no gap
- For a piece that you print on its own and put in later, ask for room around it: `Inlay::new(mm(2.0)).with_gap(mm(0.15))`. The room in the part
  keeps the size of the drawing, and the piece is smaller at all sides and at the floor. Around a knob the gap gets a little narrower
  towards the axis, as the piece itself does
- `inlaid_along` lets the drawing fall onto a part of any shape, such as a handle, also over an edge. Each area gets one inlay, in the first
  surface below the plane, see [detail.md](detail.md)
- An inlay that comes out on another side is refused with the deepest one that does not. A lip that runs over the edge of the face is refused too

## What a nozzle can print

`Nozzle::STANDARD` has lines of 0.45 mm in layers of 0.2 mm, as most profiles for a nozzle of 0.4 mm. `Nozzle::new(line, layer)` makes others.

| Call | Fails when |
| --- | --- |
| `check_drawing(&drawing)` | a stroke is thinner than 10/9 of the line, a gap fills up, or letters break or join. It tells the place and the width |
| `check_relief(depth, face)` | a height or depth has less than two layers on a face that looks up, or less than half a line on an upright one. There it also may not stick out by more than two lines |
| `check_grip(&gripped)` | a line fills more than half of the grooves, or a flank leans out by more than 45 degrees |
| `check_texture(&textured, face)` | a line smooths more than half of the texture, what the line leaves of it is too flat, or it leans out by more than 45 degrees |

- `legibility`, `relief`, `grip` and `texture` give the numbers behind each check
- Of the bold font that comes with BloodCAD, capitals print from a size of 9 mm on and small letters from 11 mm
- These are rules of thumb. Print a small piece first when a detail is close to a limit
