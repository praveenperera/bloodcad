# Sketches, outlines and shadows

Most drawings start with sizes that you know. This page is for the others: points that follow from rules, the outline of a face or of a whole
part, and points from a scanner.

```rust
use bloodcad::{Loop, Plane, Point2, Point3, Sketch, SketchRule, Solid, mm};

fn main() -> bloodcad::Result<()> {
    // a triangle by its three sides. The points only have to start near their places
    let at = |x, y| Point2::new(mm(x), mm(y));
    let mut sketch = Sketch::new();
    let [a, b, tip] = [at(0.0, 0.0), at(30.0, 0.0), at(15.0, 20.0)].map(|p| sketch.pin(p));
    sketch.require(SketchRule::At(a, Point2::ORIGIN));
    sketch.require(SketchRule::Horizontal(a, b));
    sketch.require(SketchRule::Distance(a, b, mm(30.0)));
    sketch.require(SketchRule::Distance(a, tip, mm(18.0)));
    sketch.require(SketchRule::Distance(b, tip, mm(24.0)));
    let solved = sketch.solve()?;
    assert_eq!(solved.freedom(), 0);
    let corners = [solved.place(a)?, solved.place(b)?, solved.place(tip)?];
    let wedge = Loop::polygon(&corners)?.extrude(mm(8.0))?;

    // a tray that the wedge drops into, with 0.2 mm around it
    let tray = Solid::block(mm(40.0), mm(30.0), mm(10.0), Point3::new(mm(15.0), mm(7.0), mm(3.0)))?;
    let pocket = wedge.shadow(Plane::ground())?.offset(mm(0.2))?;
    let tray = tray.cut(&pocket.extrude_on(Plane::ground(), mm(20.0))?)?;
    assert!(tray.common(&wedge.moved(Point3::new(mm(0.0), mm(0.0), mm(0.1)))?).is_err());
    Ok(())
}
```

- `freedom` says in how many ways the points can still move. 0 means that the rules fix all of them. Rules that contradict each other are
  refused, and the fault names the one that is farthest from being met
- `shadow` is the outline of the whole part as you see it from the front of a plane. A part fits straight into a pocket of its shadow, with
  all of its undercuts. Holes stay open where you can look through them
- `outline` takes flat faces of a part and gives their drawing and their plane, for a lid, a gasket or a boss right on the face
- `Wire::area_inside` makes a drawing of a closed wire that lies in one plane
- `Loop::near_points` draws a smooth outline close by scanned points. Give it the typical error of a point as `noise`: details that are larger
  stay and the rest goes. It rounds corners, so draw outlines with corners side by side, with `Path::near_points`
- `svg_path` gives a drawing as the text that a `path` element of an SVG file takes. Arcs stay arcs
