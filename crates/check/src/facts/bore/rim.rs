//! Places all along an outline

use std::f64::consts::PI;

use super::degrees_between;
use crate::facts::asked::Outline;
use crate::trig::sin_cos;

/// A place on an outline, the way out from it, and how many degrees around the middle it stands for
#[derive(Clone, Copy, Debug)]
pub(super) struct Rim {
    pub x: f64,
    pub y: f64,
    pub nx: f64,
    pub ny: f64,
    pub degrees: f64,
}

/// The most places that a round outline is looked at, which is one for each 0.8 mm of a circle of 1 m
const MOST_PLACES: f64 = 4000.0;

impl Rim {
    /// A place whose share of the turn is not known yet, or does not matter
    fn new([x, y]: [f64; 2], [nx, ny]: [f64; 2]) -> Self {
        Self {
            x,
            y,
            nx,
            ny,
            degrees: 0.0,
        }
    }

    pub(super) fn distance(&self, other: &Self) -> f64 {
        let (x, y) = (other.x - self.x, other.y - self.y);
        (x * x + y * y).sqrt()
    }

    /// Places all along an outline, less than 0.8 mm apart. `within` is the tolerance, which decides how close to a sharp
    /// corner it looks. A piece of a circle of `arc` degrees gets at least eight of them
    pub(super) fn around(o: &Outline, within: f64, arc: f64) -> Vec<Self> {
        let least = (8.0 * 360.0 / arc).max(48.0);
        let turns =
            |n: f64| (0..n as u32).map(move |k| sin_cos((f64::from(k) + 0.5) / n * 2.0 * PI));
        let mut out: Vec<Self> = match *o {
            Outline::Circle { across } => turns((across * 4.0).max(least).min(MOST_PLACES).round())
                .map(|(s, c)| Self::new([c * across / 2.0, s * across / 2.0], [c, s]))
                .collect(),
            Outline::Ellipse { wide, high, grown } => {
                turns(((wide + high) * 2.0).max(least).min(MOST_PLACES).round())
                    .map(|(s, c)| {
                        let (nx, ny) = (c * high, s * wide);
                        let long = (nx * nx + ny * ny).sqrt();
                        let at = [
                            c * wide / 2.0 + grown * nx / long,
                            s * high / 2.0 + grown * ny / long,
                        ];
                        Self::new(at, [nx / long, ny / long])
                    })
                    .collect()
            }
            Outline::Rectangle { wide, high, corner } => {
                Self::around_rectangle(wide, high, corner, within)
            }
            Outline::Hexagon { across } => {
                let long = across / 3.0_f64.sqrt();
                let along = stops(long, (across / 12.0).clamp(0.4, 0.8), 3.0 * within);
                (0..6)
                    .flat_map(|k| {
                        let (s, c) = sin_cos(f64::from(k) * PI / 3.0);
                        let place =
                            move |&t: &f64| [c * across / 2.0 - s * t, s * across / 2.0 + c * t];
                        along.iter().map(move |t| Self::new(place(t), [c, s]))
                    })
                    .collect()
            }
        };
        // each one stands for half of the way to both of its neighbors
        let n = out.len();
        let degrees: Vec<f64> = (0..n)
            .map(|k| degrees_between(&out[(k + n - 1) % n], &out[(k + 1) % n]) / 2.0)
            .collect();
        for (r, own) in out.iter_mut().zip(degrees) {
            r.degrees = own;
        }
        out
    }

    fn around_rectangle(wide: f64, high: f64, corner: f64, within: f64) -> Vec<Self> {
        let step = ((wide + high) / 60.0).clamp(0.4, 0.8);
        let mut out = Vec::new();
        // each side with the corner after it, turned by a quarter from the last
        for (k, (nx, ny)) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)]
            .into_iter()
            .enumerate()
        {
            let (long, off) = if k % 2 == 0 {
                (high, wide / 2.0)
            } else {
                (wide, high / 2.0)
            };
            let close = if corner > 0.0 { 0.0 } else { 3.0 * within };
            for t in stops(long - 2.0 * corner, step, close) {
                out.push(Self::new([nx * off - ny * t, ny * off + nx * t], [nx, ny]));
            }
            if corner == 0.0 {
                continue;
            }
            let n = (corner * PI / 2.0 / step).max(4.0).round();
            let (a, b) = (off - corner, long / 2.0 - corner);
            let (cx, cy) = (nx * a - ny * b, ny * a + nx * b);
            for i in 0..n as u32 {
                let (s, c) = sin_cos((k as f64 + (f64::from(i) + 0.5) / n) * PI / 2.0);
                out.push(Self::new([cx + c * corner, cy + s * corner], [c, s]));
            }
        }
        out
    }
}

/// Places along a side around its middle. At sharp corners, one more is `close` to each end, where a rounding would show
fn stops(long: f64, step: f64, close: f64) -> Vec<f64> {
    if long <= 1e-9 {
        return Vec::new();
    }
    let n = (long / step).ceil();
    let has_ends = close > 0.0 && close < long / n / 2.0;
    let mut out = Vec::new();
    if has_ends {
        out.push(close - long / 2.0);
    }
    out.extend((0..n as u32).map(|i| ((f64::from(i) + 0.5) / n - 0.5) * long));
    if has_ends {
        out.push(long / 2.0 - close);
    }
    out
}

/// Some places of an outline that lie next to each other, and all places between them
pub(super) struct Spots<'a> {
    pub outline: &'a Outline,
    /// At least two
    pub places: &'a [Rim],
}

impl Spots<'_> {
    /// The place at a number, which lies between two of the places when it is not whole. It goes by way of the sharp corner
    /// between them
    pub(super) fn at(&self, at: f64) -> Rim {
        let k = at.min((self.places.len() - 2) as f64).floor();
        let (a, b, part) = (
            &self.places[k as usize],
            &self.places[k as usize + 1],
            at - k,
        );
        let is_straight = matches!(
            self.outline,
            Outline::Rectangle { .. } | Outline::Hexagon { .. }
        );
        let turn = a.nx * b.ny - a.ny * b.nx;
        if is_straight && turn.abs() > 0.7 {
            let (p, q) = (a.x * a.nx + a.y * a.ny, b.x * b.nx + b.y * b.ny);
            let (x, y) = ((p * b.ny - q * a.ny) / turn, (q * a.nx - p * b.nx) / turn);
            return if part < 0.5 {
                Rim::new(
                    [a.x + (x - a.x) * 2.0 * part, a.y + (y - a.y) * 2.0 * part],
                    [a.nx, a.ny],
                )
            } else {
                let on = 2.0 * part - 1.0;
                Rim::new([x + (b.x - x) * on, y + (b.y - y) * on], [b.nx, b.ny])
            };
        }
        let (nx, ny) = (a.nx + (b.nx - a.nx) * part, a.ny + (b.ny - a.ny) * part);
        let long = (nx * nx + ny * ny).sqrt();
        let (nx, ny) = (nx / long, ny / long);
        let at = match *self.outline {
            Outline::Circle { across } => [nx * across / 2.0, ny * across / 2.0],
            _ => [a.x + (b.x - a.x) * part, a.y + (b.y - a.y) * part],
        };
        Rim::new(at, [nx, ny])
    }
}
