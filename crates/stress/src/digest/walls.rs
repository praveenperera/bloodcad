//! The thinnest walls and narrowest gaps of a solid

use feruscad_kernel::{Affine, Axis, Direction, Limit, ORIGIN, Solid, Span, Taper, v3};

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

fn digest_thickness(s: &Solid) -> Result<String, Limit> {
    let taper = Taper::STANDARD;
    let thinnest = s.thinnest(taper)?;
    let spans = [
        s.thinnest_wall(taper)?,
        thinnest.wall,
        thinnest.edge,
        s.narrowest_gap(taper)?,
    ];
    Ok(spans.map(digest_span).join(" "))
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
        let turned = s
            .moved(turn)
            .and_then(|s| digest_thickness(&s).map_err(Into::into));
        out.extend([
            digest_thickness(&s).unwrap_or_else(|limit| limit.to_string()),
            turned.unwrap_or_else(|_| "refused".into()),
        ]);
    }
    out.join(" | ")
}
