# Free-form surfaces

A handle, a bottle or a cover that bulges has no drawing to extrude. Make a smooth surface through points, through outlines or across a
loop of curves, and then a solid of it.

```rust
use feruscad::{
    Direction, FreePatch, FreeSurface, GuidedLoft, Length, LoftEnd, Loop, PatchOptions, Plane, Point3,
    SurfaceOptions, SurfaceSweep, SweepSize, WallSide, Wire, mm,
};

fn main() -> feruscad::Result<()> {
    let level = |height: f64| Plane::ground().moved((mm(0.0), mm(0.0), mm(height)));

    // a bottle: outlines one after the other, upright at the foot and at the neck
    let foot = Loop::rounded_rectangle(mm(44.0), mm(32.0), mm(10.0))?;
    let neck = Loop::circle(mm(9.0))?.on(level(60.0)?);
    let outlines = [foot.on(level(0.0)?), neck.clone()];
    let upright = LoftEnd::Along(Direction::Z);
    let how = GuidedLoft { start: upright, end: upright, ..GuidedLoft::default() };
    let bottle = FreeSurface::loft(&outlines, &how)?;
    let solid = bottle.filled()?;
    assert!(solid.bounds().size().x < mm(44.01) && solid.bounds().high().z == mm(60.0));
    // the same surface as a wall, open at both ends
    let shell = bottle.with_thickness(mm(1.6), WallSide::Back)?;
    assert!(shell.volume() < solid.volume() * 0.3);

    // between two equal outlines it swells before it leans in, and the fault says where and how far
    let outlines = [foot.on(level(0.0)?), foot.on(level(25.0)?), neck];
    let fault = FreeSurface::loft(&outlines, &GuidedLoft::default()).unwrap_err();
    assert_eq!(fault.code.as_str(), "bulges");
    assert!(fault.place.is_some() && fault.measured.is_some());

    // a horn: an outline along a smooth curve that grows to three times its size
    let curve = [(0.0, 0.0), (0.0, 30.0), (20.0, 40.0), (50.0, 40.0)].map(|(x, z)| Point3::new(mm(x), mm(0.0), mm(z)));
    let growing = SurfaceSweep { size: SweepSize::EasedTo(3.0), ..SurfaceSweep::default() };
    let horn = FreeSurface::sweep(&Loop::circle(mm(6.0))?, &Wire::bezier(&curve)?, &growing)?;
    assert!(horn.with_thickness(mm(1.6), WallSide::Front)?.bounds().high().x > mm(50.0));

    // a cover with a wave, down to a flat bottom
    let wave = |along: f64, up: f64| {
        let height = mm(8.0) + mm(2.0) * (up - 0.5) * (along - 0.5);
        Point3::new(mm(50.0) * along, mm(30.0) * up, height)
    };
    let cover = FreeSurface::along(4, 6, SurfaceOptions::default(), wave)?.down_to(Plane::ground())?;
    assert!((cover.volume().in_mm3() - 50.0 * 30.0 * 8.0).abs() < 1.0);

    // a skin across a ring, pulled up in the middle: a cap for a round post
    let ring = Wire::circle(mm(10.0), Direction::Z)?;
    let top = PatchOptions { points: vec![Point3::new(Length::ZERO, Length::ZERO, mm(3.0))], ..PatchOptions::default() };
    let cap = FreePatch::across(&ring, &top)?.filled()?;
    assert!((cap.bounds().high().z - mm(3.0)).abs() < mm(0.01));
    Ok(())
}
```

## Surfaces

- `FreeSurface::through` goes through a grid of points, and `along` through those that a function gives. A row or a column may be a ring
- `near` is for measured points: it stays within a distance of them and leaves out their noise
- `from_controls` takes control points, weights and knots, as a NURBS surface has them
- `loft` goes through outlines. `LoftEnd` says how it begins and ends: in a direction, leaning, in a sharp tip or in a round one.
  `guides` are curves that it follows from end to end
- `sweep` takes an outline along a smooth path, and `sweep_between` one that changes on its way. They turn and grow as in
  [sweeps.md](sweeps.md), and the surface can then become a wall or carry a detail. Use a single smooth curve (`Wire::bezier` or
  `Wire::through`) when a wall also grows, twists or changes shape, since a line-to-arc joint creases the inner bend
- `FreePatch::across` closes a loop with any number of sides. `meeting` goes on from the surface around it without an edge

## Solids

- `with_thickness` makes a wall. A bend that is too tight for it is refused with its place, and the fault says which wall fits
- `down_to` makes a block above a plane, and `filled` a solid of a surface that is closed or has flat ends
- A surface that folds, runs into itself or swells past its outlines by more than `bulge` is refused with the place. It never becomes a
  part that looks right and is not
- The facets of a free surface follow it like those of a round wall. `Surface::Free` is the kind of its faces, as nothing gives a radius
