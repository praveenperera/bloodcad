//! STEP files of the random solids

use feruscad_kernel::{ShapeError, Solid, v3};

use crate::cases::{Case, Family, block_at};

/// A block around a solid that has the solid as a hollow
fn around(s: &Solid) -> Result<Solid, ShapeError> {
    let b = s.bounds();
    let size = b.size();
    // the sizes of a random case go from a micron to a meter
    let wall = size.len() / 4.0;
    block_at(size + v3(wall, wall, wall), b.center())?.cut(s)
}

/// The solids of one seed that become files, each with a name
pub(crate) fn step_solids(family: Family, seed: u64) -> Vec<(&'static str, Solid)> {
    let Ok(Case { p, q, .. }) = Case::build(family, seed) else {
        return Vec::new();
    };
    let made = [
        ("union", p.union(&q)),
        ("cut", p.cut(&q)),
        ("both", p.intersect(&q)),
    ];
    let mut out: Vec<(&'static str, Solid)> = made
        .into_iter()
        .filter_map(|(what, s)| Some((what, s.ok()?)))
        .collect();
    // no family has a hollow of its own
    if let Some(s) = out.first().and_then(|(_, s)| around(s).ok()) {
        out.push(("hollow", s));
    }
    out
}
