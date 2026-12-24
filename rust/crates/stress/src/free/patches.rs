//! Random loops for patches

use bloodcad_kernel::trig::sin_cos_degrees;
use bloodcad_kernel::{
    Direction, FreePatch, FreeformError, ORIGIN, PatchOptions, ShapeError, V3, Wire, v3,
};

use crate::dice::Dice;

/// A random loop, and what the patch across it has to keep to
///
/// The loop leaves a circle of radius `room` free around `middle`
#[derive(Clone, Debug)]
pub struct PatchPlan {
    /// The loop
    pub rim: Wire,
    /// Places inside that the patch goes through
    pub points: Vec<V3>,
    /// The radius of the free circle
    pub room: f64,
    /// The middle of the free circle
    pub middle: V3,
    /// The surface that the loop is cut from, for a patch that has to carry it on
    pub bowl: Option<Bowl>,
}

/// The surface z = a x² + b y² + c x y with an oval loop on it
#[derive(Clone, Copy, Debug)]
pub struct Bowl {
    bends: [f64; 3],
    /// Half the length of the oval along x, in mm
    pub size: f64,
    /// Its width as a share of its length
    pub flat: f64,
    /// Whether the patch is seen square to the mean plane of the loop and not from above
    ///
    /// From above it is an exact parabola, but not from there
    pub is_tilted: bool,
}

impl Bowl {
    /// The place of the bowl above or below x and y
    pub fn at(&self, x: f64, y: f64) -> V3 {
        let [a, b, c] = self.bends;
        v3(x, y, a * x * x + b * y * y + c * x * y)
    }

    fn front(&self, p: V3) -> Direction {
        let [a, b, c] = self.bends;
        let up = v3(-2.0 * a * p.x - c * p.y, -2.0 * b * p.y - c * p.x, 1.0);
        Direction::new(up).expect("its z is 1")
    }
}

impl PatchPlan {
    /// A loop of lines, arcs and splines around the origin, with some points inside
    pub(super) fn new(d: &mut Dice) -> Result<Self, ShapeError> {
        let count = 3 + d.row(5);
        let size = d.between(8.0, 30.0);
        let wobble = size * d.between(0.0, 0.35);
        let corners: Vec<V3> = (0..count)
            .map(|i| {
                let turn = i as f64 + d.between(-0.08, 0.08);
                let (s, k) = sin_cos_degrees(360.0 * turn / count as f64);
                let r = size * d.between(0.75, 1.0);
                v3(r * k, r * s, d.between(-wobble, wobble))
            })
            .collect();
        let sides = (0..count)
            .map(|i| side(corners[i], corners[(i + 1) % count], d))
            .collect::<Result<Vec<_>, _>>()?;
        let inside = d.row(4);
        let room = size * if count == 3 { 0.15 } else { 0.35 };
        let points = (0..inside)
            .map(|i| {
                // each in its own share of the turn, so that no two crowd together
                let turn = i as f64 + d.between(0.1, 0.9);
                let (s, k) = sin_cos_degrees(360.0 * turn / inside as f64);
                let r = room * d.between(0.3, 1.0);
                v3(r * k, r * s, d.between(-wobble, wobble))
            })
            .collect();
        Ok(Self {
            rim: Wire::joined(&sides)?,
            points,
            room,
            middle: ORIGIN,
            bowl: None,
        })
    }

    /// An oval loop on a bowl or a saddle
    pub(super) fn on_a_bowl(d: &mut Dice) -> Result<Self, ShapeError> {
        let size = d.between(8.0, 30.0);
        let bends = [(); 3].map(|()| d.between(-0.3, 0.3) / size);
        let flat = d.between(0.6, 1.0);
        let middle = d.shift(0.3 * size);
        let mut bowl = Bowl {
            bends,
            size,
            flat,
            is_tilted: false,
        };
        let places: Vec<V3> = (0..32)
            .map(|i| {
                let (s, k) = sin_cos_degrees(360.0 * f64::from(i) / 32.0);
                bowl.at(middle.x + size * k, middle.y + size * flat * s)
            })
            .collect();
        let rim = Wire::ring_through(&places)?;
        bowl.is_tilted = d.one_in(2);
        Ok(Self {
            rim,
            points: Vec::new(),
            room: 0.5 * size,
            middle,
            bowl: Some(bowl),
        })
    }

    /// The patch across the loop
    pub fn patch(&self) -> Result<FreePatch, FreeformError> {
        let is_from_above = self.bowl.is_some_and(|b| !b.is_tilted);
        let options = PatchOptions {
            points: self.points.clone(),
            guides: Vec::new(),
            facing: is_from_above.then_some(Direction::Z),
        };
        match self.bowl {
            Some(bowl) => FreePatch::meeting(&self.rim, &options, |p| bowl.front(p)),
            None => FreePatch::across(&self.rim, &options),
        }
    }
}

/// A line, an arc or a spline from corner to corner
fn side(from: V3, to: V3, d: &mut Dice) -> Result<Wire, ShapeError> {
    let way = to - from;
    let out = v3(way.y, -way.x, 0.0) * d.between(-0.03, 0.2);
    let lift = v3(0.0, 0.0, 0.1 * d.between(-1.0, 1.0) * way.len());
    let middle = (from + to) * 0.5 + out + lift;
    match d.pick(3) {
        0 => Wire::line(from, to),
        1 => Wire::arc_through(from, middle, to),
        _ => Wire::through(&[from, (from + middle) * 0.5 + out * 0.1, middle, to]),
    }
}
