# Frames and trusses

A stand, a truss or a cage is a list of round bars between points. Each point gets a ball, so the bars meet in one clean body.

```rust
use feruscad::{Bar, FrameBodies, FrameOptions, Point3, Solid, degrees, mm};

fn main() -> feruscad::Result<()> {
    // a stand for a plate: four legs that lean inward, with a ring of bars at the top
    let foot = |x: f64, y: f64| Point3::new(mm(30.0 * x), mm(30.0 * y), mm(0.0));
    let top = |x: f64, y: f64| Point3::new(mm(15.0 * x), mm(15.0 * y), mm(40.0));
    let around = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
    let mut bars = Vec::new();
    for (i, &(x, y)) in around.iter().enumerate() {
        let (nx, ny) = around[(i + 1) % 4];
        bars.push(Bar::new(foot(x, y), top(x, y), mm(2.0)));
        bars.push(Bar::new(top(x, y), top(nx, ny), mm(1.5)));
    }
    // legs that lean this little print without supports
    assert!(bars[0].lean()? < degrees(30.0));

    // cut the lower half of the balls away, so that it stands flat
    let above = Solid::block(mm(100.0), mm(100.0), mm(100.0), (mm(0.0), mm(0.0), mm(50.0)))?;
    let stand = Solid::frame(&bars, &FrameOptions { trim: Some(above), ..FrameOptions::default() })?;
    assert!(stand.bounds().low().z.abs() < mm(1e-9));

    // without the ring the legs would be four bodies, and the fault says which one is apart
    let legs: Vec<Bar> = bars.iter().step_by(2).copied().collect();
    let fault = Solid::frame(&legs, &FrameOptions::default()).unwrap_err();
    assert_eq!(fault.code.as_str(), "apart");
    let posts = FrameOptions { bodies: FrameBodies::Several, ..FrameOptions::default() };
    assert!(Solid::frame(&legs, &posts)?.volume() < stand.volume() * 2.0);
    Ok(())
}
```

- Bars meet where they start or end at the same point. Ends that are nearly in one place are refused, as they would leave a sliver
- A bar that passes a point where others end is refused too. End it there, and go on with a second one. Two bars may cross away from
  all points
- `ball` gives all balls one radius. It has to be a little more than that of the thickest bar, and the fault says how much
- `trim` keeps what lies inside of another solid
- `Bar::solid` is one bar with flat ends
- A bar that hangs from its upper end starts in the air, however steep it is. The checks of the printer find it
