//! Walls that programs would take for nothing

use bloodcad_kernel::{
    Affine, Limit, ORIGIN, REACH, ShapeErrorKind::OverBudget, Solid, Taper, V3, v3,
};

use super::APART;

/// How many degrees two faces may lean for a wall between them. More would call every sharp edge a
/// wall, and at this one a wall thinner than [`APART`] is less than 0.02 mm wide
const TAPER: f64 = 0.001;

/// A place where the wall of a body is thinner than [`APART`]
///
/// Open CASCADE takes both sides of such a wall for one. Then a hollow beside it becomes a second
/// body, and a plate can come out with its inside out. A hollow that touches the outside in a point
/// or along an edge is read right. This does not see a wide hollow that narrows to a face of less
/// than 0.000003 mm at the wall. Fails only when the budget is used up
pub(super) fn lost_wall(s: &Solid) -> Result<Option<V3>, Limit> {
    let b = s.bounds();
    // measured around its own middle, as places far away leave no room to enlarge. Moving by whole
    // numbers and enlarging by a power of two change no digit
    let c = b.center();
    let c = v3(c.x.round(), c.y.round(), c.z.round());
    let (up, down) = (b.high - c, c - b.low);
    let half = [up.x, down.x, up.y, down.y, up.z, down.z]
        .into_iter()
        .fold(f64::NEG_INFINITY, f64::max);
    // as it is, the search leaves out the whole face of a tiny hollow, and takes a slit of less
    // than 0.000001 mm for a wall. Much larger, blocks that touch along an edge would have a wall
    // there from nothing but rounding
    let mut times = 1.0;
    while times < 32.0 && 2.0 * times * half <= REACH {
        times *= 2.0;
    }
    let enlarge = Affine::shift(c * -1.0).then(Affine::scale(times, times, times, ORIGIN));
    // what cannot be measured is not proven, so it counts as lost
    let unproven = || Ok(s.points().iter().next().copied());
    let Ok(taper) = Taper::new(TAPER) else {
        return unproven();
    };
    let large = match s.moved(enlarge) {
        Ok(large) => large,
        Err(e) => match e.kind {
            OverBudget(limit) => return Err(limit),
            _ => return unproven(),
        },
    };
    Ok(large
        .thinnest_wall(taper)?
        .filter(|found| found.size < APART * times)
        .map(|found| found.from * (1.0 / times) + c))
}
