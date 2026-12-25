//! Looks for a direction in which one set of places lies wholly behind another one
//!
//! This is the search of Gilbert, Johnson and Keerthi for the place of the difference of both hulls that is nearest to zero

use feruscad_kernel::{ORIGIN, V3};

/// What the search found
#[derive(Clone, Copy, Debug)]
pub enum Hulls {
    /// Seen along this way, the second hull begins at least so far beyond the first one as asked for
    Parted(V3),
    /// The hulls are only this far apart, about
    TooClose(f64),
}

/// The place of the hull of up to four places that is nearest to zero, and the fewest of them that hold it
fn nearest(corners: &[V3]) -> (V3, Vec<V3>) {
    match *corners {
        [a] => (a, vec![a]),
        [a, b] => {
            let way = b - a;
            let t = -a.dot(way) / way.dot(way);
            if t > 0.0 && t < 1.0 {
                (a + way * t, vec![a, b])
            } else if t >= 1.0 {
                (b, vec![b])
            } else {
                (a, vec![a])
            }
        }
        [a, b, c] => {
            let n = (b - a).cross(c - a);
            let nn = n.dot(n);
            let within = |p: V3, q: V3| p.cross(q).dot(n) > 0.0;
            if nn > 0.0 && within(a, b) && within(b, c) && within(c, a) {
                (n * (a.dot(n) / nn), vec![a, b, c])
            } else {
                nearest_of(&[&[a, b], &[b, c], &[c, a]])
            }
        }
        [a, b, c, d] => {
            // zero is inside when it lies on the same side of each face as the fourth corner
            let inner = |p: V3, q: V3, r: V3, s: V3| {
                let n = (q - p).cross(r - p);
                let (zero, other) = (-p.dot(n), (s - p).dot(n));
                zero * other > 0.0
            };
            if inner(a, b, c, d) && inner(b, c, d, a) && inner(c, d, a, b) && inner(d, a, b, c) {
                (ORIGIN, corners.to_vec())
            } else {
                nearest_of(&[&[a, b, c], &[b, c, d], &[c, d, a], &[d, a, b]])
            }
        }
        _ => unreachable!("a corner of up to three dimensions has up to four neighbors"),
    }
}

fn nearest_of(faces: &[&[V3]]) -> (V3, Vec<V3>) {
    faces
        .iter()
        .map(|f| nearest(f))
        .min_by(|a, b| a.0.dot(a.0).total_cmp(&b.0.dot(b.0)))
        .expect("there are faces")
}

/// Looks for a direction that parts two sets of places by `need`
pub fn parted(first: &[V3], second: &[V3], need: f64) -> Hulls {
    let farthest = |set: &[V3], way: V3| {
        set.iter()
            .copied()
            .max_by(|a, b| a.dot(way).total_cmp(&b.dot(way)))
            .expect("a piece has corners")
    };
    // the corner of the difference that lies farthest back along a way
    let back = |way: V3| farthest(second, way * -1.0) - farthest(first, way);
    let mut held = vec![second[0] - first[0]];
    let mut at = held[0];
    for _ in 0..100 {
        let long = at.len();
        if long < need || long == 0.0 {
            return Hulls::TooClose(long);
        }
        let corner = back(at);
        if corner.dot(at) >= need * long {
            return Hulls::Parted(at);
        }
        if held.contains(&corner) || at.dot(at) - corner.dot(at) <= 1e-14 * at.dot(at) {
            return Hulls::TooClose(long);
        }
        held.push(corner);
        let (next, by) = nearest(&held);
        if next.dot(next) >= at.dot(at) {
            return Hulls::TooClose(long);
        }
        (at, held) = (next, by);
    }
    Hulls::TooClose(at.len())
}
