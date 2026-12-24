# Drawings on faces

A label on a knob, an arrow in a lever or a slot in a tube starts as a flat drawing. Lay it onto a face, and it follows the
face. The height is the same everywhere, and the part is never damaged: what does not fit is a fault with the place, and
where a size is to blame, with a size that works.

```rust
use bloodcad::{Direction, Drawing, Loop, Plane, Point2, Point3, Solid, mm};

fn main() -> bloodcad::Result<()> {
    let tube = Solid::cylinder(mm(15.0), mm(40.0), Point3::ORIGIN)?
        .cut(&Solid::cylinder(mm(12.0), mm(42.0), Point3::new(mm(0.0), mm(0.0), mm(-1.0)))?)?;

    // the wall in front, with the drawing upright
    let front = tube.skin_at(Point3::new(mm(0.0), mm(-15.0), mm(20.0)), Direction::Z)?;
    let arrow: Drawing = Loop::polygon(&[
        Point2::new(mm(-6.0), mm(-3.0)),
        Point2::new(mm(6.0), mm(0.0)),
        Point2::new(mm(-6.0), mm(3.0)),
    ])?
    .into();
    let marked = tube.raised(&arrow, &front, mm(0.8))?;
    assert!(marked.volume() > tube.volume());

    // the edge of a label of 12 by 6 mm, as a line in space that follows the wall
    let edge = Loop::rectangle(mm(12.0), mm(6.0))?.on_skin(&front)?;
    assert!(edge.is_closed() && (edge.length() - mm(36.0)).abs() < mm(0.01));

    // the wall is 3 mm thick, so this cut would come out in the bore
    let fault = tube.engraved(&arrow, &front, mm(3.5)).unwrap_err();
    assert_eq!(fault.code.as_str(), "through_wall");
    assert_eq!(fault.measured, Some(mm(3.5).into()));

    // a slot through the wall leaves the far side whole
    let slot = Loop::rounded_rectangle(mm(14.0), mm(5.0), mm(2.5))?.drawing();
    let vented = tube.pierced(&slot, &front)?;
    assert_eq!(vented.surface_count(), 1);

    // onto any other shape a drawing falls along a direction
    let egg = Solid::sphere(mm(20.0), Point3::ORIGIN)?;
    let above = Plane::facing(Point3::new(mm(0.0), mm(0.0), mm(30.0)), Direction::Z)?;
    let marked = egg.engraved_along(&arrow, above, mm(1.0))?;
    assert!(marked.longest_stretch < 1.1 && marked.least_depth > mm(0.9));
    Ok(())
}
```

- `skin_at` takes a place on a flat face or on any that turns around an axis: a cylinder, a cone, a ball, a ring, the side of
  a vase. The second value is the direction where the drawing is upright. In a hole it works the same way. One skin serves many
  drawings, and every part made from the first one
- A cylinder and a cone bend the drawing like paper, so its lengths stay. On a ball it gets narrower farther out, and may reach 1.13
  radii from the place. On other turned faces it is as wide as drawn at the height of the place, and up to 1.25 times wider or
  narrower elsewhere. On a cylinder and a vase it may go on over the edge to a face that continues it smoothly
- `skin.place(point, height)` tells where a point of the drawing ends up, and `skin.turn_length()` how long a drawing around the
  part can be
- `on_skin` of a `Loop` or a `Path` gives its line on the face as a `Wire`, for a [surface](surfaces.md) that starts there. A path may go around
  the part more than once
- The sides of a cut or a raised drawing follow its lines at every depth, to within 0.03 mm at the standard fineness, also where a slanted
  line crosses a round wall
- `pierced` stops in the first space behind the wall. A solid part has none, so cut a long solid out of it instead
- `raised_along` and `engraved_along` work on every shape. The surface may lean until a line of the drawing gets 1.25 times as long.
  `Projection::from(plane).with_stretch(1.6)?` allows more
- The plane is where the fall starts. Each area lands on the first surface below it, and what lies over the plane does not count. So lay the
  plane above the whole part, or between a roof and a floor to reach the floor. A plane inside of the material is refused with `blocked`. All of an
  area has to land on one piece of surface: half on a shelf and half on the floor beside it, across a step, or over a hole, is refused with `off_face`
- `solid.unrolled_at` gives the edge of a face as a drawing. Change it, and lay it back with its `skin()`, as for a frame
- Text is a drawing as well: `font.draw_with("MAX", mm(6.0), &options)?`. Around a cone a straight line of text climbs away from the edge.
  Set `bend` of its options to `skin.bend()` and it stays level
- `with_new_faces_named("label", &before)` names the faces of a detail for later steps, see [faces.md](faces.md)
- Give all areas that belong together in one call. Areas that meet on the surface are refused

Grooves for the hand and patterns all over a face are in [textures.md](textures.md). A drawing in a second color, and what a nozzle can
print of a detail, are in [inlays.md](inlays.md).
