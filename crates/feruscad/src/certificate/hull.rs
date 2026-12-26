//! A plane between two clouds of points, or the places where their hulls come closest
//!
//! The search walks towards the shortest way between both hulls, after Gilbert, Johnson and Keerthi.
//! It proves nothing. Its planes are proven afterwards, by code that shares nothing with it

use feruscad_kernel::{ORIGIN, V3};

/// A search that turns in a circle, where rounding hides which way is shorter, ends after so many
/// steps. Most need less than ten
const MOST_STEPS: usize = 200;

/// Between a plane and the points on both sides of it, in mm. It is far more than rounding can move
/// a point of a printer, and far less than any gap that somebody asks for
pub(super) const SPARE: f64 = 1e-9;

/// A plane with room on both sides
#[derive(Clone, Copy, Debug)]
pub(super) struct Slab {
    /// From the first cloud to the second one, 1 long
    pub(super) normal: V3,
    /// Where the first cloud ends along the normal, and where the second one begins
    pub(super) from: f64,
    pub(super) to: f64,
}

impl Slab {
    /// Both clouds against one direction
    pub(super) fn along(normal: V3, first: &[V3], second: &[V3]) -> Self {
        let far = |points: &[V3], pick: fn(f64, f64) -> f64, start| {
            points.iter().map(|p| p.dot(normal)).fold(start, pick)
        };
        Self {
            normal,
            from: far(first, f64::max, f64::NEG_INFINITY),
            to: far(second, f64::min, f64::INFINITY),
        }
    }

    pub(super) fn gap(&self) -> f64 {
        self.to - self.from
    }

    /// The place of the plane in the middle of the gap
    pub(super) fn offset(&self) -> f64 {
        (self.from + self.to) / 2.0
    }
}

/// A corner of the set of all ways from the second cloud to the first one
#[derive(Clone, Copy)]
struct Way {
    way: V3,
    first: V3,
    second: V3,
}

/// The direction along which two clouds are at least `want` apart, or none when their hulls are
/// closer than that
pub(super) fn slab(first: &[V3], second: &[V3], want: f64) -> Option<Slab> {
    let corner = |first: V3, second: V3| Way {
        way: first - second,
        first,
        second,
    };
    let mut held: Vec<Way> = vec![corner(*first.first()?, *second.first()?)];
    let mut near = held[0].way;
    for _ in 0..MOST_STEPS {
        let long = near.len();
        if long < want || long == 0.0 {
            return None;
        }
        let normal = near * (-1.0 / long);
        let (a, b) = (farthest(first, normal), farthest(second, -normal));
        let found = Slab {
            normal,
            from: a.dot(normal),
            to: b.dot(normal),
        };
        if found.gap() >= want {
            return Some(found);
        }
        // no corner is nearer than the best way so far
        let is_done = long - found.gap() <= long * 1e-13;
        if is_done || held.iter().any(|w| w.first == a && w.second == b) {
            return None;
        }
        held.push(corner(a, b));
        let weights = nearest(&held.iter().map(|w| w.way).collect::<Vec<_>>());
        near = sum(&held, &weights);
        let mut left = weights.iter();
        held.retain(|_| left.next().is_some_and(|&w| w > 0.0));
    }
    None
}

fn sum(held: &[Way], weights: &[f64]) -> V3 {
    let parts = held.iter().zip(weights);
    parts.fold(ORIGIN, |sum, (w, &weight)| sum + w.way * weight)
}

fn farthest(points: &[V3], way: V3) -> V3 {
    let mut best = (f64::NEG_INFINITY, points[0]);
    for &p in points {
        let far = p.dot(way);
        if far > best.0 {
            best = (far, p);
        }
    }
    best.1
}

/// The weights of the place nearest to the origin in the hull of up to four corners
///
/// Each group of corners is asked for its nearest place, and only one between its corners counts. So
/// flat and doubled corners are no special case
pub(super) fn nearest(corners: &[V3]) -> Vec<f64> {
    let mut best = (f64::INFINITY, vec![0.0; corners.len()]);
    for group in 1_u32..1 << corners.len() {
        let own: Vec<usize> = (0..corners.len())
            .filter(|&k| group >> k & 1 == 1)
            .collect();
        let Some(some) = between(&own.iter().map(|&k| corners[k]).collect::<Vec<_>>()) else {
            continue;
        };
        let at = own
            .iter()
            .zip(&some)
            .fold(ORIGIN, |at, (&k, &w)| at + corners[k] * w);
        if at.dot(at) < best.0 {
            let mut weights = vec![0.0; corners.len()];
            for (&k, &w) in own.iter().zip(&some) {
                weights[k] = w;
            }
            best = (at.dot(at), weights);
        }
    }
    best.1
}

/// The weights of the place nearest to the origin on the line, plane or space through corners, if it
/// lies between them
fn between(corners: &[V3]) -> Option<Vec<f64>> {
    let [first, rest @ ..] = corners else {
        return None;
    };
    let sides: Vec<V3> = rest.iter().map(|&c| c - *first).collect();
    // the place is square to every side
    let shares = match sides[..] {
        [] => vec![],
        [u] => {
            let square = u.dot(u);
            if square == 0.0 {
                return None;
            }
            vec![-first.dot(u) / square]
        }
        [u, v] => {
            let across = u.cross(v);
            let square = across.dot(across);
            if square == 0.0 {
                return None;
            }
            let share = |w: V3| across.dot(w) / square;
            vec![share(v.cross(*first)), share(first.cross(u))]
        }
        [u, v, w] => {
            let volume = u.dot(v.cross(w));
            if volume == 0.0 {
                return None;
            }
            let to = -*first;
            vec![
                to.dot(v.cross(w)) / volume,
                u.dot(to.cross(w)) / volume,
                u.dot(v.cross(to)) / volume,
            ]
        }
        _ => return None,
    };
    let own = 1.0 - shares.iter().sum::<f64>();
    let weights: Vec<f64> = [own].into_iter().chain(shares).collect();
    weights
        .iter()
        .all(|w| (0.0..=1.0).contains(w))
        .then_some(weights)
}

#[cfg(test)]
mod tests {
    use super::*;
    use feruscad_kernel::v3;

    fn cube(at: V3, half: f64) -> Vec<V3> {
        (0..8)
            .map(|i| {
                let side = |k: usize| if i >> k & 1 == 0 { -half } else { half };
                at + v3(side(0), side(1), side(2))
            })
            .collect()
    }

    #[test]
    fn cubes_side_by_side_have_a_plane_as_wide_as_the_gap() {
        let (a, b) = (cube(ORIGIN, 1.0), cube(v3(3.0, 0.3, 0.1), 1.0));
        let found = slab(&a, &b, 0.999_999).unwrap();
        assert!((found.gap() - 1.0).abs() < 1e-6, "{found:?}");
        assert!((found.normal - v3(1.0, 0.0, 0.0)).len() < 1e-6);
        assert!(slab(&a, &b, 1.000_001).is_none());
    }

    #[test]
    fn cubes_corner_to_corner_have_one_along_the_diagonal() {
        let far = v3(2.5, 2.5, 2.5);
        let (a, b) = (cube(ORIGIN, 1.0), cube(far, 1.0));
        let gap = 0.75_f64.sqrt();
        assert!(slab(&a, &b, gap - 1e-9).is_some());
        assert!(slab(&a, &b, gap + 1e-9).is_none());
    }

    #[test]
    fn clouds_that_touch_or_share_room_have_none() {
        let a = cube(ORIGIN, 1.0);
        for x in [0.0, 0.5, 1.999, 2.0] {
            assert!(slab(&a, &cube(v3(x, 0.2, 0.1), 1.0), 1e-6).is_none());
        }
    }

    #[test]
    fn the_nearest_place_of_a_triangle_has_its_weights() {
        let corners = [v3(0.0, 0.0, 1.0), v3(4.0, 0.0, 1.0), v3(0.0, 4.0, 1.0)];
        assert_eq!(nearest(&corners), [1.0, 0.0, 0.0]);
        let moved = corners.map(|c| c - v3(1.0, 1.0, 0.0));
        let weights = nearest(&moved);
        for (weight, want) in weights.into_iter().zip([0.5, 0.25, 0.25]) {
            assert!((weight - want).abs() < 1e-12);
        }
        // a corner that is there twice makes no plane, and the line through both is enough
        let line = [v3(-1.0, 0.0, 2.0), v3(-1.0, 0.0, 2.0), v3(3.0, 0.0, 2.0)];
        let weights = nearest(&line);
        assert!((weights[2] - 0.25).abs() < 1e-12, "{weights:?}");
    }
}
