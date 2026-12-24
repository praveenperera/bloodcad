//! How far points, segments and triangles are from each other, and where they come closest

use crate::nearest::{closest_on_segment, closest_on_triangle, is_above};
use crate::vector::V3;

/// The squared distance between two triangles
pub(crate) fn triangle_gap2(p: [V3; 3], q: [V3; 3]) -> f64 {
    if pierce_point(p, q).is_some() || pierce_point(q, p).is_some() {
        return 0.0;
    }
    let mut best = f64::INFINITY;
    for i in 0..3 {
        best = best
            .min(point_triangle_gap2(p[i], q))
            .min(point_triangle_gap2(q[i], p));
        for j in 0..3 {
            best = best.min(segment_gap2([p[i], p[(i + 1) % 3]], [q[j], q[(j + 1) % 3]]));
        }
    }
    best
}

/// Where an edge of `p` passes through `q`
///
/// Where rounding makes this miss, an edge or corner is so close that the distance comes out near
/// zero anyway
pub(crate) fn pierce_point(p: [V3; 3], q: [V3; 3]) -> Option<V3> {
    let n = (q[1] - q[0]).cross(q[2] - q[0]);
    let h = p.map(|x| (x - q[0]).dot(n));
    (0..3).find_map(|i| {
        let j = (i + 1) % 3;
        if (h[i] > 0.0) == (h[j] > 0.0) {
            return None;
        }
        let x = p[i] + (p[j] - p[i]) * (h[i] / (h[i] - h[j]));
        let is_inside = (0..3).all(|e| n.dot((q[(e + 1) % 3] - q[e]).cross(x - q[e])) >= 0.0);
        is_inside.then_some(x)
    })
}

/// The squared distance from a point to a triangle
pub(crate) fn point_triangle_gap2(p: V3, [a, b, c]: [V3; 3]) -> f64 {
    let n = (b - a).cross(c - a);
    let nn = n.dot(n);
    if nn > 0.0 && is_above(p, [a, b, c], n) {
        let d = (p - a).dot(n);
        return d * d / nn;
    }
    point_segment_gap2(p, [a, b])
        .min(point_segment_gap2(p, [b, c]))
        .min(point_segment_gap2(p, [c, a]))
}

/// The squared distance from a point to a segment
pub(crate) fn point_segment_gap2(p: V3, s: [V3; 2]) -> f64 {
    segment_gap2([p, p], s)
}

/// The squared distance between two segments, either of which may be a point
pub(crate) fn segment_gap2([a, b]: [V3; 2], [c, d]: [V3; 2]) -> f64 {
    let (u, v, w) = (b - a, d - c, a - c);
    let (uu, vv, uv, uw, vw) = (u.dot(u), v.dot(v), u.dot(v), u.dot(w), v.dot(w));
    let wide = uu * vv - uv * uv;
    let s = if wide > 1e-14 * uu * vv {
        ((uv * vw - vv * uw) / wide).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t = if vv > 0.0 {
        ((uv * s + vw) / vv).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let s = if uu > 0.0 {
        ((uv * t - uw) / uu).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let e = w + u * s - v * t;
    e.dot(e)
}

/// The points of two segments that are closest to each other
pub(crate) fn closest_on_segments([a, b]: [V3; 2], [c, d]: [V3; 2]) -> [V3; 2] {
    let (u, v, w) = (b - a, d - c, a - c);
    let wide = u.dot(u) * v.dot(v) - u.dot(v) * u.dot(v);
    let s = if wide > 1e-14 * u.dot(u) * v.dot(v) {
        ((u.dot(v) * v.dot(w) - v.dot(v) * u.dot(w)) / wide).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = closest_on_segment(a + u * s, c, d);
    [closest_on_segment(q, a, b), q]
}

/// The points of two triangles that are closest to each other
pub(crate) fn closest_on_triangles(p: [V3; 3], q: [V3; 3]) -> [V3; 2] {
    if let Some(x) = pierce_point(p, q).or_else(|| pierce_point(q, p)) {
        return [x, x];
    }
    let corners = (0..3).flat_map(|i| {
        [
            [p[i], closest_on_triangle(p[i], q)],
            [closest_on_triangle(q[i], p), q[i]],
        ]
        .into_iter()
        .chain(
            (0..3)
                .map(move |j| closest_on_segments([p[i], p[(i + 1) % 3]], [q[j], q[(j + 1) % 3]])),
        )
    });
    let first = [p[0], closest_on_triangle(p[0], q)];
    corners.fold(first, |best, pair| {
        if (pair[0] - pair[1]).len() < (best[0] - best[1]).len() {
            pair
        } else {
            best
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::v3;

    const FLOOR: [V3; 3] = [v3(0.0, 0.0, 0.0), v3(4.0, 0.0, 0.0), v3(0.0, 4.0, 0.0)];

    #[test]
    fn triangles_are_as_far_apart_as_their_nearest_places() {
        let lifted = FLOOR.map(|p| p + v3(1.0, 1.0, 3.0));
        assert!((triangle_gap2(FLOOR, lifted) - 9.0).abs() < 1e-12);
        let [a, b] = closest_on_triangles(FLOOR, lifted);
        assert!(((a - b).len() - 3.0).abs() < 1e-12);
        // side by side in one plane, only their edges face each other
        let beside = FLOOR.map(|p| p + v3(-6.0, 0.0, 0.0));
        assert!((triangle_gap2(FLOOR, beside) - 4.0).abs() < 1e-12);
    }

    #[test]
    fn a_triangle_through_another_leaves_no_gap() {
        let upright = [v3(1.0, 1.0, -1.0), v3(1.0, 1.0, 2.0), v3(9.0, 9.0, 2.0)];
        assert_eq!(triangle_gap2(FLOOR, upright), 0.0);
        assert_eq!(triangle_gap2(upright, FLOOR), 0.0);
        assert_eq!(pierce_point(upright, FLOOR), Some(v3(1.0, 1.0, 0.0)));
        // they share a line from (1, 1, 0) to the rim of the floor, and any place on it will do
        let [a, b] = closest_on_triangles(FLOOR, upright);
        assert_eq!((a, b), (v3(2.0, 2.0, 0.0), v3(2.0, 2.0, 0.0)));
    }

    #[test]
    fn points_and_segments_without_length_have_a_distance_too() {
        assert_eq!(point_triangle_gap2(v3(1.0, 1.0, 5.0), FLOOR), 25.0);
        assert_eq!(point_triangle_gap2(v3(-3.0, -4.0, 0.0), FLOOR), 25.0);
        let spot = v3(7.0, 0.0, 0.0);
        assert_eq!(segment_gap2([spot, spot], [FLOOR[0], FLOOR[1]]), 9.0);
        assert_eq!(segment_gap2([spot, spot], [spot, spot]), 0.0);
    }
}
