//! Random outlines for lofts, with guides, tips and directions

use bloodcad_kernel::trig::sin_cos_degrees;
use bloodcad_kernel::{
    Direction, FreeSurface, FreeformError, GuidedLoftOptions, LoftEnd, Loop, Path, Plane,
    RectanglePosition, ShapeError, TurnOptions, V3, Wire, v2, v3,
};

use crate::dice::Dice;

/// One outline of a random loft, with the middle and the way of its plane
#[derive(Clone, Debug)]
pub struct Slice {
    /// The outline, drawn either way around
    pub wire: Wire,
    /// The middle
    pub middle: V3,
    /// The way square to its plane, along the loft
    pub onward: V3,
    /// Whether it has sharp corners
    pub has_corners: bool,
}

impl Slice {
    /// A circle, an oval, a box, a box with round corners or a small rib, or a wavy ring
    fn new(middle: V3, onward: V3, size: f64, d: &mut Dice) -> Result<Self, ShapeError> {
        let plane = Plane::facing(middle, Direction::new(onward)?)?;
        let (width, depth) = (1.6 * size, 1.2 * size);
        let centered = RectanglePosition::default();
        let kind = d.pick(6);
        let wire = match kind {
            0 => {
                let turn = TurnOptions {
                    at: middle,
                    axis: plane.normal(),
                    ..TurnOptions::default()
                };
                Wire::circle(size, turn)?
            }
            1 => {
                let place = |i| {
                    let (s, k) = sin_cos_degrees(30.0 * f64::from(i));
                    plane.to_world(v2(size * k, size * 0.6 * s))
                };
                Wire::ring_through(&(0..12).map(place).collect::<Vec<_>>())?
            }
            2 => Loop::rectangle(width, depth, centered)?.on(plane),
            4 => {
                let radius = size * d.between(0.02, 0.3);
                Loop::rounded_rectangle(width, depth, radius, centered)?.on(plane)
            }
            5 => {
                let share = d.between(0.1, 0.9);
                ribbed(width, depth, share, d.between(0.2, 1.0))?.on(plane)
            }
            _ => {
                let place = |i| {
                    let (s, k) = sin_cos_degrees(45.0 * f64::from(i));
                    let r = size * d.between(0.75, 1.1);
                    plane.to_world(v2(r * k, r * s))
                };
                Wire::ring_through(&(0..8).map(place).collect::<Vec<_>>())?
            }
        };
        Ok(Self {
            wire: if d.one_in(4) { wire.reversed() } else { wire },
            middle,
            onward: plane.normal().vector(),
            has_corners: kind == 2 || kind == 5,
        })
    }

    /// The place on the outline that lies in this direction from its middle, seen from above
    fn toward(&self, degrees: f64) -> V3 {
        let (sin, cos) = sin_cos_degrees(degrees);
        let places = self
            .wire
            .curves()
            .iter()
            .flat_map(|c| (0..100).map(|i| c.at(f64::from(i) / 100.0)));
        let nearest = places.fold((-2.0, self.middle), |best, p| {
            let way = v3(p.x - self.middle.x, p.y - self.middle.y, 0.0).unit();
            let near = way.x * cos + way.y * sin;
            if near > best.0 { (near, p) } else { best }
        });
        nearest.1
    }
}

/// A box with a round rib on its lower side, at a share of the way along that side
fn ribbed(width: f64, depth: f64, share: f64, radius: f64) -> Result<Loop, ShapeError> {
    let (x, y) = (width * (share - 0.5), -depth / 2.0);
    let mut path = Path::start(v2(-width / 2.0, y))?;
    if x - radius > -width / 2.0 + 0.01 {
        path.line_to(v2(x - radius, y))?;
    }
    path.arc_through(v2(x, y - radius), v2(x + radius, y))?;
    path.line_to(v2(width / 2.0, y))?;
    path.line_to(v2(width / 2.0, -y))?;
    path.line_to(v2(-width / 2.0, -y))?;
    path.close()
}

/// Outlines above each other, and how the loft runs through them
#[derive(Clone, Debug)]
pub struct LoftPlan {
    /// The outlines
    pub slices: Vec<Slice>,
    /// Its ends and guides
    pub options: GuidedLoftOptions,
}

/// How often the guides go around, how far they bend out and how far they may miss an outline
struct Rails {
    turn: f64,
    count: usize,
    bump: f64,
    miss: f64,
}

impl LoftPlan {
    pub(super) fn new(d: &mut Dice) -> Result<Self, ShapeError> {
        let count = 1 + d.row(4);
        let size = d.between(8.0, 25.0);
        let steps: Vec<f64> = (0..count).map(|_| size * d.between(0.7, 2.0)).collect();
        let mut z = 0.0;
        let mut slices = Vec::with_capacity(count);
        for step in steps {
            let drift = d.shift(0.25 * size);
            let tilt = d.shift(0.15);
            let wide = size * d.between(0.7, 1.2);
            let (middle, onward) = (v3(drift.x, drift.y, z), v3(tilt.x, tilt.y, 1.0));
            slices.push(Slice::new(middle, onward, wide, d)?);
            z += step;
        }
        let [first, last] = [&slices[0], &slices[count - 1]];
        let start = match d.pick(4) {
            0 => LoftEnd::Leaning(d.between(-30.0, 30.0)),
            1 => LoftEnd::Round(first.middle - first.onward * (size * d.between(0.4, 1.2))),
            2 => LoftEnd::Along(Direction::new(first.onward + d.shift(0.2))?),
            _ => LoftEnd::Free,
        };
        let end = if count == 1 || d.one_in(3) {
            LoftEnd::Round(last.middle + last.onward * (size * d.between(0.4, 1.2)))
        } else if d.one_in(2) {
            LoftEnd::Leaning(d.between(-30.0, 30.0))
        } else if d.one_in(3) {
            LoftEnd::Point(last.middle + last.onward * size)
        } else {
            LoftEnd::Free
        };
        let rails = Rails {
            turn: d.between(0.0, 90.0),
            count: if d.one_in(2) { 1 + d.row(4) } else { 0 },
            bump: if d.one_in(2) {
                0.15 * size
            } else {
                0.03 * size
            },
            // a guide may miss an outline by a hair
            miss: if d.one_in(3) { 0.004 } else { 0.0 },
        };
        let mut guides = Vec::new();
        for g in 0..rails.count {
            let degrees = rails.turn + 360.0 * g as f64 / rails.count as f64;
            guides.extend(rails.guide(&slices, [start, end], degrees, d)?);
        }
        let mut options = GuidedLoftOptions {
            start,
            end,
            start_pull: d.between(0.5, 1.5),
            end_pull: d.between(0.5, 1.5),
            guides,
            ..GuidedLoftOptions::default()
        };
        // most of these swell, so only some keep the default that refuses it
        if rails.turn < 60.0 {
            options.bulge = size;
        }
        Ok(Self { slices, options })
    }

    /// The surface through the outlines
    pub fn surface(&self) -> Result<FreeSurface, FreeformError> {
        let wires: Vec<Wire> = self.slices.iter().map(|s| s.wire.clone()).collect();
        FreeSurface::loft(&wires, &self.options)
    }
}

impl Rails {
    /// A curve through all outlines in one direction from their middles, and into the round tips
    ///
    /// Nothing for a single outline without a tip
    fn guide(
        &self,
        slices: &[Slice],
        ends: [LoftEnd; 2],
        degrees: f64,
        d: &mut Dice,
    ) -> Result<Option<Wire>, ShapeError> {
        let stops: Vec<V3> = slices
            .iter()
            .map(|s| s.toward(degrees) + d.shift(self.miss))
            .collect();
        let mut through = vec![stops[0]];
        for w in stops.windows(2) {
            let middle = (w[0] + w[1]) * 0.5;
            let out = v3(middle.x, middle.y, 0.0);
            let bend = if out.len() > 1.0 {
                out.unit() * (self.bump * d.between(0.0, 2.0))
            } else {
                d.shift(0.2)
            };
            through.extend([middle + bend, w[1]]);
        }
        let main = match through.len() {
            1 => None,
            _ => Some(Wire::through(&through)?),
        };
        let last = slices.len() - 1;
        let mut parts = Vec::new();
        if let Some(tip) = tip_of(ends[0]) {
            // on a single outline both tails meet, and have to go on straight
            let onward = slices[0].onward;
            let way = match &main {
                Some(w) => -w.tangent(0.0)?.vector(),
                None => -onward,
            };
            parts.push(tail(stops[0], way, tip, onward)?.reversed());
        }
        parts.extend(main.clone());
        if let Some(tip) = tip_of(ends[1]) {
            let onward = slices[last].onward;
            let way = match &main {
                Some(w) => w.tangent(1.0)?.vector(),
                None => onward,
            };
            parts.push(tail(stops[last], way, tip, onward)?);
        }
        if parts.is_empty() {
            Ok(None)
        } else {
            Wire::joined(&parts).map(Some)
        }
    }
}

/// The end of a guide, from the last outline to a tip where it is level
fn tail(from: V3, way: V3, tip: V3, normal: V3) -> Result<Wire, ShapeError> {
    let back = from - tip;
    let level = (back - normal * back.dot(normal)).unit();
    let reach = back.len() / 3.0;
    Wire::bezier(&[from, from + way * reach, tip + level * reach, tip])
}

fn tip_of(end: LoftEnd) -> Option<V3> {
    match end {
        LoftEnd::Round(p) | LoftEnd::Point(p) => Some(p),
        LoftEnd::Free | LoftEnd::Along(_) | LoftEnd::Leaning(_) => None,
    }
}
