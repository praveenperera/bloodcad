# Grips and textures

A knob needs grooves for the hand, and a vase may want waves, scales or leather all over. Both follow a face as drawings do
(see [detail.md](detail.md)), close around the part without a seam, and are refused with a size that works when they do not fit.

```rust
use bloodcad::{
    Direction, FreeSurface, Grip, GripEnd, GripPattern, HeightMap, Length, OpenEnds, Point3, Solid, SurfaceOptions, Texture,
    TextureSpan, WallSide, degrees, mm,
};

fn main() -> bloodcad::Result<()> {
    let knob = Solid::cylinder(mm(15.0), mm(20.0), Point3::ORIGIN)?;
    let side = knob.skin_at(Point3::new(mm(0.0), mm(-15.0), mm(10.0)), Direction::Z)?;

    // crossed grooves of 0.6 mm in a band of 16 mm, which run out at both ends
    let grip = Grip {
        pattern: GripPattern::Diamond(degrees(30.0)),
        pitch: mm(2.5),
        ..Grip::new(mm(16.0))
    };
    let gripped = knob.gripped(&side, grip)?;
    assert_eq!(gripped.grooves, 38);
    assert!(gripped.overhang < degrees(45.0));

    // straight grooves over all of the side, out at both ends
    let coin = Grip {
        pattern: GripPattern::Straight,
        ..Grip::new(mm(22.0)).ending(GripEnd::Open, GripEnd::Open)
    };
    assert!(knob.gripped(&side, coin)?.solid.volume() < knob.volume());

    // a map of heights: 24 bumps around the part and 5 up, from end to end
    let bump = |x: f64, y: f64| (16.0 * x * (1.0 - x) * y * (1.0 - y)).min(1.0);
    let map = HeightMap::from_formula(24, 24 * 5, |x, y| bump(x, (5.0 * y).fract()))?;
    let whole = knob.whole_skin_at(Point3::new(mm(0.0), mm(-15.0), mm(10.0)), Direction::Z)?;
    let bumps = Texture {
        relief: mm(0.8),
        ..Texture::new(TextureSpan::Around(24), whole.length)
    };
    let dented = knob.engraved_texture(&map, &whole.skin, bumps, OpenEnds::Both)?;
    assert!(dented.solid.volume() < knob.volume() && dented.triangles < 200_000);

    // a piece of it that runs out over 2 mm, so that it has no edge
    let patch = Texture {
        fade: mm(2.0),
        ..Texture::new(TextureSpan::Width(mm(12.0)), mm(12.0))
    };
    let raised = knob.raised_texture(&map, &side, patch)?;
    assert!(raised.solid.volume() > knob.volume());

    // a cover with a round ridge, which is no simple shape, and a texture over all of its front
    let ridge = |along: f64, up: f64| {
        let height = mm(4.0) * (std::f64::consts::PI * along).sin();
        Point3::new(mm(30.0) * along, mm(20.0) * up, height)
    };
    let cover = FreeSurface::along(3, 9, SurfaceOptions::default(), ridge)?;
    let wall = cover.with_thickness(mm(2.0), WallSide::Back)?;
    let front = cover.whole_skin(Length::ZERO)?;
    let size = front.size();
    let scales = Texture::new(TextureSpan::Width(size.x - mm(0.1)), size.y - mm(0.1));
    let covered = wall.raised_free_texture(&map, &front, scales)?;
    assert!(covered.solid.volume() > wall.volume());
    Ok(())
}
```

- A grip goes on every face that turns around an axis, outside or in a hole, with the up direction along the axis. Nothing stands
  out, so the part still fits where it fitted before. `gripped.pitch` is the pitch that made whole grooves fit
- Grooves run out over the last part of the band. `GripEnd::Open` is for a band that passes the end of the part on that side.
  There the grooves go out through a lid, a bevel, a shoulder or a slanted, coped or notched end. Where they would come out inside of a
  tube, or run over a hole, a groove around the part or a step that is lower than they are deep, the grip is refused
- A height map has rows of numbers from 0 to 1, from top to bottom. `HeightMap::stretched` takes any numbers, such as the grays of a
  photo
- `TextureSpan::Width` lays one map around the place, on every face that has a skin. `TextureSpan::Around` lays copies side by side all the way
  around, so the left edge of the map has to fit its right edge. On a ring that closes, the top has to fit the bottom too
- `whole_skin_at` measures a whole turned face from end to end, with its smooth neighbors: the side of a vase, a ball or a ring
- `raised_texture` ends on the face. `engraved_texture` can also leave the part, with `OpenEnds`, so that no rim stays
- `cell` is the resolution. Cells join where the map is flat, so a finer one costs little there. On a face that gets narrower the cells do too, and
  `least_cell` and `largest_cell` tell how much
- `overhang` tells how far the steepest place leans out when the part stands upright
- A free surface has no skin that the solid knows, so the surface itself gives one: `skin_at` at shares of its rows and columns, or
  `whole_skin` in the middle of all of it. Both take how far the face of the part lies in front of the surface: 0 for a filled one, and
  minus the wall for the other side of `WallSide::Back`. `raised_free_texture` and `engraved_free_texture` lay the map on it. It
  stretches with the surface, and `skew` tells how far its corners leave a right angle. Drawings go onto such a face with `raised_along`
- A relief or a depth has to be larger than the facets of the part are off, a few hundredths of a mm. The fault says from where on it shows
