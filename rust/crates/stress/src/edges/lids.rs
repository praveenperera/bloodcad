//! Lids under a dome whose rim gets a round

use bloodcad_kernel::trig::{acos, cos, sin};
use bloodcad_kernel::{
    Drawing, Loop, Plane, PlaneName, RectanglePosition, RingOptions, ShapeError, Solid, Tolerance,
    V3, sphere, v3,
};

use super::{EdgeCase, EdgeWork};

/// A place of an outline and the way that it faces
#[derive(Clone, Copy, Debug)]
pub struct OutlinePlace {
    /// The place
    pub x: f64,
    /// The place
    pub y: f64,
    /// The way out
    pub nx: f64,
    /// The way out
    pub ny: f64,
}

/// Adds points on a ball around `center`, on the way between the two directions in which it touches
/// the faces
pub fn add_ball(out: &mut Vec<V3>, center: V3, [one, two]: [V3; 2], r: f64) {
    let angle = acos(one.dot(two));
    for i in 0..=8 {
        let t = f64::from(i) / 8.0;
        let way = one * sin((1.0 - t) * angle) + two * sin(t * angle);
        out.push(center + way * (r / sin(angle)));
    }
}

/// A round corner of an outline that turns counterclockwise through a quarter, beginning at `start`
/// degrees
pub fn quarter_turn(x: f64, y: f64, soft: f64, start: f64) -> Vec<OutlinePlace> {
    (0..=12)
        .map(|i| {
            let a = (start + 7.5 * f64::from(i)) * std::f64::consts::PI / 180.0;
            let (nx, ny) = (cos(a), sin(a));
            OutlinePlace {
                x: x + soft * nx,
                y: y + soft * ny,
                nx,
                ny,
            }
        })
        .collect()
}

/// A lid of 90 x 60 mm with rounded uprights under a dome of 150 mm, whose rim gets a round
#[derive(Clone, Debug)]
pub struct DomedLid {
    corner: f64,
    body: Solid,
}

/// An upright prism of a rounded rectangle around the origin
pub fn rounded_block(x: f64, y: f64, corner: f64, height: f64) -> Result<Solid, ShapeError> {
    let outline = Loop::rounded_rectangle(x, y, corner, RectanglePosition::default())?;
    let sheet = Drawing::filled(&[outline])?.on(Plane::named(PlaneName::Xy, 0.0)?);
    sheet.extrude(height, Tolerance::STANDARD)
}

impl DomedLid {
    /// A lid with uprights of this radius
    pub fn new(corner: f64) -> Result<Self, ShapeError> {
        let dome = RingOptions {
            at: v3(0.0, 0.0, -110.0),
            ..RingOptions::default()
        };
        let body = rounded_block(90.0, 60.0, corner, 50.0)?.intersect(&sphere(150.0, dome)?)?;
        Ok(Self { corner, body })
    }

    /// The lid with a round on its rim
    pub fn case(&self, radius: f64) -> EdgeCase {
        EdgeCase {
            name: format!("corner {} round {radius}", self.corner),
            solid: self.body.clone(),
            places: vec![v3(0.0, -30.0, 21600.0_f64.sqrt() - 110.0)],
            work: EdgeWork::Round(radius),
        }
    }

    /// The radii of twelve rounds that fit
    pub fn radii(&self) -> [f64; 12] {
        std::array::from_fn(|i| self.corner * (0.31 + 0.061 * i as f64))
    }

    /// Points of the exact round, for a radius up to that of the uprights
    ///
    /// The ball is `r` away from the walls and from the dome, so its center runs along the outline
    /// moved in by `r`, on a sphere that is smaller by `r`
    pub fn exact_round(&self, r: f64) -> Vec<V3> {
        let inner = self.corner - r;
        let (x, y) = (45.0 - self.corner, 30.0 - self.corner);
        // a quarter of the outline: half of a short side, an upright and half of a long side. The
        // rest is its mirror image
        let mut row = quarter_turn(x, y, inner, 0.0);
        for i in 0..6 {
            let t = f64::from(i) / 6.0;
            row.push(OutlinePlace {
                x: x + inner,
                y: y * t,
                nx: 1.0,
                ny: 0.0,
            });
            row.push(OutlinePlace {
                x: x * t,
                y: y + inner,
                nx: 0.0,
                ny: 1.0,
            });
        }
        let small = 150.0 - r;
        let mut quarter = Vec::new();
        for on in row {
            let height = (small * small - on.x * on.x - on.y * on.y).sqrt();
            let center = v3(on.x, on.y, height - 110.0);
            let to_dome = (center + v3(0.0, 0.0, 110.0)).unit();
            add_ball(&mut quarter, center, [v3(on.nx, on.ny, 0.0), to_dome], r);
        }
        quarter
            .iter()
            .flat_map(|p| {
                [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)]
                    .map(|(a, b)| v3(a * p.x, b * p.y, p.z))
            })
            .collect()
    }
}
