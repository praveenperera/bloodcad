//! Drawings that fall onto random balls along a direction

use feruscad_kernel::{
    Affine, Affine2, Direction, Drawing, Loop, MOST_STRETCH, Plane, Profile, RingOptions,
    ShapeError, Solid, Tolerance, V2, V3, sphere,
    trig::{hypot, sin_cos_degrees},
    v2, v3,
};

use super::{SIDE_SLACK, SkinVerdict, check_file, places_along};
use crate::dice::Dice;
use crate::drawings::Flat;

/// A ball with a plane over it and a drawing on the plane
struct Fall {
    ball: Solid,
    center: V3,
    radius: f64,
    plane: Plane,
    shape: Drawing,
    /// How far the drawing goes out of the ball, or into it when below zero
    height: f64,
}

/// A polygon with long straight sides, which cross many facets, and often a round hole
fn star(d: &mut Dice) -> Result<Drawing, ShapeError> {
    let count = 3 + d.row(8);
    let first = d.between(0.0, 360.0);
    let corners: Vec<V2> = (0..count)
        .map(|i| {
            let at = first + (i as f64 + d.between(-0.3, 0.3)) * 360.0 / count as f64;
            let (sin, cos) = sin_cos_degrees(at);
            v2(cos, sin) * d.between(0.45, 1.0)
        })
        .collect();
    let outline = Loop::polygon(&corners)?;
    let holes = if d.one_in(2) {
        vec![Loop::circle(d.between(0.05, 0.15))?]
    } else {
        vec![]
    };
    Ok(Profile::with_holes(outline, holes)?.into())
}

impl Fall {
    /// The case of a seed. `None` when the shapes of the drawing only touch
    fn new(seed: u64) -> Option<Self> {
        let mut d = Dice::new(seed);
        let drawn = if d.one_in(2) {
            star(&mut d)
        } else {
            Flat::ALL[d.row(Flat::ALL.len())].shape(&mut d)
        };
        let drawn = drawn.ok()?;
        let radius = d.between(8.0, 30.0);
        let b = drawn.bounds();
        let c = b.center();
        // a line may get 1.25 times longer, which it does at 0.6 of the radius
        let scale = d.between(0.1, 0.55) * radius / (hypot(b.width(), b.height()) / 2.0);
        let place = Affine2::shift(-c.x, -c.y)
            .then(Affine2::turn(d.between(0.0, 360.0)))
            .then(Affine2::scale(scale, scale));
        let shape = drawn.moved(place).ok()?;
        // far from the origin the numbers of a file have wider steps
        let far = v3(
            d.between(-80.0, 80.0),
            d.between(-80.0, 80.0),
            d.between(-20.0, 80.0),
        );
        let m = d.turn().then(Affine::shift(far));
        let turned = |v: V3| Direction::new(m.vector(v)).ok();
        let plane = Plane::new(
            m.point(v3(0.0, 0.0, radius + 10.0)),
            turned(v3(1.0, 0.0, 0.0))?,
            turned(v3(0.0, 0.0, 1.0))?,
        );
        let ball = sphere(radius, RingOptions::default()).ok()?.moved(m).ok()?;
        Some(Self {
            ball,
            center: m.point(v3(0.0, 0.0, 0.0)),
            radius,
            plane: plane.ok()?,
            shape,
            height: d.sign() * d.between(0.3, 0.15 * radius),
        })
    }

    fn made(&self) -> Result<Solid, feruscad_kernel::DetailError> {
        let (areas, usual) = (self.shape.profiles(), Tolerance::STANDARD);
        let made = if self.height > 0.0 {
            let Self { height, plane, .. } = *self;
            self.ball
                .raised_along(areas, plane, height, MOST_STRETCH, usual)
        } else {
            let Self { height, plane, .. } = *self;
            self.ball
                .engraved_along(areas, plane, -height, MOST_STRETCH, usual)
        };
        made.map(|p| p.solid)
    }

    /// All that is wrong with the part
    fn faults(&self, made: &Solid) -> Vec<String> {
        let mut faults = Vec::new();
        // the drawing moves the surface as it is, so facets of the ball do not matter
        let moved = made.volume() - self.ball.volume();
        let wanted = self.shape.area() * self.height;
        let slack = 0.012 * self.height.abs() * self.shape.edge_length();
        if (moved - wanted).abs() > slack {
            faults.push(format!("moves {moved} mm3 and not {wanted}"));
        }
        // the sides go straight along the fall
        let n = self.plane.normal().vector();
        let sides = places_along(&self.shape, self.radius).unwrap_or_default();
        if sides.is_empty() {
            faults.push("has no sides to look at".into());
        }
        for (p, share) in sides {
            let at = self.plane.to_world(p);
            let level = (at - self.center).dot(n);
            let on_ball = (self.radius * self.radius - p.dot(p)).sqrt();
            let there = at + n * (on_ball - level + share * self.height);
            let off = made
                .nearest(there)
                .map_or(f64::INFINITY, |p| p.distance_to(there));
            if off > SIDE_SLACK {
                faults.push(format!("has a side that is {off} mm off at {there:?}"));
                break;
            }
        }
        faults.extend(check_file(made).err());
        faults
    }
}

/// Lets a random drawing fall onto a random ball, and judges what comes out
pub(super) fn fall_judge(seed: u64) -> SkinVerdict {
    let mut v = SkinVerdict::default();
    let Some(case) = Fall::new(seed) else {
        return v;
    };
    let what = format!("{} mm on a radius of {}", case.height, case.radius);
    match case.made() {
        Ok(made) => {
            let faults = case.faults(&made);
            v.is_built = faults.is_empty();
            v.faults
                .extend(faults.into_iter().map(|why| format!("{what} {why}")));
        }
        Err(e) => {
            // all of the drawing lies on the ball, far from its rim
            v.refused = Some(e);
            v.faults.push(format!("{what} fails: {e}"));
        }
    }
    v
}
