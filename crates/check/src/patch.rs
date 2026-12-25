//! Places where a surface lies on itself or on another one

use crate::point::{Bounds, Point};

/// A place where a surface lies on itself counts when it is this wide, in mm. A face that consists of nothing but
/// needles is missed
///
/// The sides of a wedge of one degree are closer than a file can show over 0.001 mm
pub(crate) const WIDE: f64 = 0.01;

/// Places where a surface lies on itself, with their total area, the box around them, and the size and the middle of the
/// widest one
#[derive(Clone, Copy, Debug)]
pub(crate) struct Patch {
    pub widest: f64,
    pub area: f64,
    pub bounds: Bounds,
    pub middle: Point,
}

impl Patch {
    pub(crate) const NONE: Self = Self {
        widest: 0.0,
        area: 0.0,
        bounds: Bounds::NOTHING,
        middle: Point::ORIGIN,
    };

    /// The size of a flat convex outline
    pub(crate) fn of(outline: &[Point]) -> Self {
        let (mut twice, mut middle, mut long) = (Point::ORIGIN, Point::ORIGIN, 0.0_f64);
        let mut bounds = Bounds::NOTHING;
        for (i, &own) in outline.iter().enumerate() {
            middle = middle.along(own, 1.0 / outline.len() as f64);
            let p = own - outline[0];
            twice = twice + p.cross(outline[(i + 1) % outline.len()] - outline[0]);
            long = outline
                .iter()
                .fold(long, |most, &q| most.max((q - own).len()));
            bounds = bounds.with(own);
        }
        if long == 0.0 {
            return Self::NONE;
        }
        let area = 0.5 * twice.len();
        Self {
            widest: area / long,
            area,
            bounds,
            middle,
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            widest: self.widest.max(other.widest),
            area: self.area + other.area,
            bounds: self.bounds.join(other.bounds),
            middle: if other.widest > self.widest {
                other.middle
            } else {
                self.middle
            },
        }
    }

    /// The widest place, or all of them as one long strip, whatever is more
    ///
    /// So neither a wide place in narrow triangles nor a long edge in short ones is taken for something else
    pub(crate) fn width(&self) -> f64 {
        if self.area == 0.0 {
            0.0
        } else {
            self.widest.max(self.area / self.bounds.size().len())
        }
    }
}

/// A flat piece of such a place, with the corners around it. Another one closer than `near` belongs to the same place,
/// which is as far as the rounding of the file can move the two apart
#[derive(Clone, Debug)]
pub(crate) struct Spot {
    pub size: Patch,
    pub outline: Vec<Point>,
    pub near: f64,
}

impl Spot {
    pub(crate) fn new(outline: Vec<Point>, near: f64) -> Self {
        Self {
            size: Patch::of(&outline),
            outline,
            near,
        }
    }
}

/// The widest place that some pieces make
///
/// Only pieces beside each other make one place. Two narrow ones at the ends of a long part would look like a long thin
/// strip together, and many far apart like a wide place. Stops at the first place that counts
pub(crate) fn widest_place(spots: &[Spot]) -> Patch {
    let mut widest = Patch::NONE;
    for s in spots {
        if s.size.width() > widest.width() {
            widest = s.size;
        }
    }
    if widest.width() > WIDE {
        return widest;
    }
    let mut places: Vec<(Patch, Vec<usize>)> = Vec::new();
    for (n, spot) in spots.iter().enumerate() {
        let (mut one, mut own) = (spot.size, vec![n]);
        let mut k = 0;
        while k < places.len() {
            if !touches_some(spots, spot, &places[k]) {
                k += 1;
                continue;
            }
            let (size, mut members) = places.swap_remove(k);
            one = one.plus(size);
            members.append(&mut own);
            own = members;
        }
        if one.width() > WIDE {
            return one;
        }
        if one.width() > widest.width() {
            widest = one;
        }
        places.push((one, own));
    }
    widest
}

/// Whether a piece lies beside one of a place. The box around the place tells of most pieces that they do not
fn touches_some(spots: &[Spot], spot: &Spot, place: &(Patch, Vec<usize>)) -> bool {
    let around = spot.size.bounds.grown(spot.near);
    // neighbors in the list mostly lie next to each other
    around.meets(place.0.bounds)
        && place.1.iter().rev().any(|&other| {
            let other = &spots[other];
            around.meets(other.size.bounds)
                && outline_gap(&spot.outline, &other.outline) <= spot.near
        })
}

/// How far the edges of two outlines are apart
fn outline_gap(a: &[Point], b: &[Point]) -> f64 {
    let sides = |all: &[Point]| -> Vec<(Point, Point)> {
        all.iter()
            .copied()
            .zip(all.iter().copied().cycle().skip(1))
            .collect()
    };
    let others = sides(b);
    sides(a)
        .iter()
        .flat_map(|&(p, q)| others.iter().map(move |&(r, s)| edge_gap(p, q, r, s)))
        .fold(f64::INFINITY, f64::min)
}

/// How far two straight pieces are apart, from `a` to `b` and from `c` to `d`
fn edge_gap(a: Point, b: Point, c: Point, d: Point) -> f64 {
    let least = place_gap(a, c, d)
        .min(place_gap(b, c, d))
        .min(place_gap(c, a, b))
        .min(place_gap(d, a, b));
    // between their ends they are closest where a line stands square to both
    let (u, v, w) = (b - a, d - c, a - c);
    let n = u.cross(v);
    let square = n.dot(n);
    if square == 0.0 {
        return least;
    }
    let (s, t) = (v.cross(w).dot(n) / square, u.cross(w).dot(n) / square);
    if s > 0.0 && s < 1.0 && t > 0.0 && t < 1.0 {
        w.dot(n).abs() / square.sqrt()
    } else {
        least
    }
}

/// How far a place is from the straight piece between two others
fn place_gap(p: Point, a: Point, b: Point) -> f64 {
    let way = b - a;
    let long = way.dot(way);
    let t = if long > 0.0 {
        ((p - a).dot(way) / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - a.along(way, t)).len()
}

/// The part of a flat convex outline on one side of a plane
pub(crate) fn kept_side(outline: &[Point], base: Point, way: Point, sign: f64) -> Vec<Point> {
    let mut out = Vec::with_capacity(outline.len() + 1);
    for (i, &p) in outline.iter().enumerate() {
        let q = outline[(i + 1) % outline.len()];
        let (x, y) = (sign * (p - base).dot(way), sign * (q - base).dot(way));
        if x >= 0.0 {
            out.push(p);
        }
        if x * y < 0.0 {
            out.push(p.along(q - p, x / (x - y)));
        }
    }
    out
}
