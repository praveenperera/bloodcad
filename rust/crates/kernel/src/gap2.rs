//! Squared distances between points, segments and triangles

use crate::vector::V3;

/// The nearest place on the segment from `a` to `b`
pub(crate) fn nearest_on(p: V3, a: V3, b: V3) -> V3 {
    let d = b - a;
    let size = d.dot(d);
    let t = if size > 0.0 {
        ((p - a).dot(d) / size).clamp(0.0, 1.0)
    } else {
        0.0
    };
    a + d * t
}

/// Squared distance from a point to a triangle
pub(crate) fn point_gap2(p: V3, [a, b, c]: [V3; 3]) -> f64 {
    let n = (b - a).cross(c - a);
    let nn = n.dot(n);
    if nn > 0.0 {
        let is_inside = n.dot((b - a).cross(p - a)) >= 0.0
            && n.dot((c - b).cross(p - b)) >= 0.0
            && n.dot((a - c).cross(p - c)) >= 0.0;
        if is_inside {
            let d = (p - a).dot(n);
            return d * d / nn;
        }
    }
    edge_gap2([p, p], [a, b])
        .min(edge_gap2([p, p], [b, c]))
        .min(edge_gap2([p, p], [c, a]))
}

/// Squared distance between two segments, either of which may be a point
pub(crate) fn edge_gap2([a, b]: [V3; 2], [c, d]: [V3; 2]) -> f64 {
    let u = b - a;
    let v = d - c;
    let w = a - c;
    let (uu, vv, uv) = (u.dot(u), v.dot(v), u.dot(v));
    let (uw, vw) = (u.dot(w), v.dot(w));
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
