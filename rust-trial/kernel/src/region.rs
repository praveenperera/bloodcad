//! `cad/region.blood`, only what the clipper asks for

use crate::math::V2;

pub fn segment_gap(p: V2, a: V2, b: V2) -> f64 {
    let d = b.minus(a);
    let n = d.dot(d);
    let t = if n > 0.0 { p.minus(a).dot(d) / n } else { 0.0 };
    // like Blood's clamp, which lets no number through as it is
    let t = t.clamp(0.0, 1.0);
    p.minus(a.plus(d.times(t))).len()
}
