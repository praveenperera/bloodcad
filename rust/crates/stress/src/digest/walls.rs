//! The thinnest walls and narrowest gaps of a solid

use bloodcad_kernel::{Affine, Axis, Direction, ORIGIN, Solid, Span, Taper, v3};

use super::Hash;
use crate::cases::{Case, Family};

fn digest_span(span: Option<Span>) -> String {
    let Some(s) = span else {
        return "none".into();
    };
    let mut h = Hash::new();
    h.number(s.size);
    h.place(s.from);
    h.place(s.to);
    h.done("", 0)
}

fn digest_thickness(s: &Solid) -> String {
    let taper = Taper::STANDARD;
    let thinnest = s.thinnest(taper);
    [
        s.thinnest_wall(taper),
        thinnest.wall,
        thinnest.edge,
        s.narrowest_gap(taper),
    ]
    .map(digest_span)
    .join(" ")
}

/// Walls and gaps of both solids of a case and their union, as they are and turned so that no face
/// lies along an axis
pub fn digest_walls(family: Family, seed: u64) -> String {
    let Ok(Case { p, q, .. }) = Case::build(family, seed) else {
        return "unbuilt".into();
    };
    let Ok(direction) = Direction::new(v3(3.0, 1.0, 2.0)) else {
        return "unmeasured".into();
    };
    let turn = Affine::turn(
        28.0,
        Axis {
            through: ORIGIN,
            direction,
        },
    );
    let union = p.union(&q).ok();
    let mut out = Vec::new();
    for s in [Some(p), Some(q), union].into_iter().flatten() {
        out.push(digest_thickness(&s));
        out.push(match s.moved(turn) {
            Ok(s) => digest_thickness(&s),
            Err(_) => "refused".into(),
        });
    }
    out.join(" | ")
}
