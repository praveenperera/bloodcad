//! Whether a wall goes on to a thinner place, looked at in the plane in which its two sides run together

/// A wall that gets thinner by less than this share of the way along it is no tip, however thin it gets
pub(super) const SLOW: f64 = 0.1;

/// The cosine of the angle at which an edge is an end and no part of a curve. That is 50 degrees
pub(super) const BEND: f64 = 0.642_787_609_686_539_3;

/// The sine of the least angle between a side and the way across the wall that is looked at. That is 10 degrees
pub(super) const ALONG: f64 = 0.173_648_177_666_930_33;

/// A wall that is thinner than this is nothing, as it comes from rounding, in mm
pub(super) const NOTHING: f64 = 1e-4;

/// An end that is thinner than this is sharp, in mm. Files cut the sharp edges of curves off by some microns, and no printer
/// can tell
pub(super) const SHARP: f64 = 0.02;

/// How far a side may go on before its end, as a share of the thickness, for a wall that ends where it is
pub(super) const AT_ONCE: f64 = 0.01;

/// A place in the plane: how far along the wall it is, and how far across from its first side
pub(super) type Spot = [f64; 2];

/// What lies further on from a way through a wall
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Further {
    /// The sides run together until nothing is between them
    Nothing,
    /// There is a thinner place
    Thinner,
    /// No thinner one, and one of the sides ends right here
    End,
    /// No thinner one, and both sides go on
    Same,
}

/// Looks along both sides of a wall that is `thick` where they begin. The first one begins at the origin and the second one
/// across from it, and both go on along the first axis. What is further on has to be thinner than `least`, the thickness
/// right at the end that the way is beside
pub(super) fn further(first: &[Spot], second: &[Spot], thick: f64, least: f64) -> Further {
    // across from the second side is the other way
    let mirrored =
        |side: &[Spot]| -> Vec<Spot> { side.iter().map(|&[x, y]| [x, thick - y]).collect() };
    let one = thinnest_from(first, second, thick, least);
    let other = thinnest_from(&mirrored(second), &mirrored(first), thick, least);
    let found = one.min(other);
    if found <= SHARP {
        return Further::Nothing;
    }
    if found.is_finite() {
        return Further::Thinner;
    }
    let long = |side: &[Spot]| side.last().map_or(0.0, |s| s[0]);
    if long(first).min(long(second)) <= AT_ONCE * thick {
        Further::End
    } else {
        Further::Same
    }
}

/// The shortest way that goes straight in from one side and comes out of the other one, among those that are thinner enough
/// for how far along they are. Infinite when there is none
fn thinnest_from(from: &[Spot], to: &[Spot], thick: f64, least: f64) -> f64 {
    let mut found = f64::INFINITY;
    for a in from.array_windows::<2>() {
        let [[ax, ay], [bx, by]] = *a;
        let (dx, dy) = (bx - ax, by - ay);
        let long = (dx * dx + dy * dy).sqrt();
        if long <= 0.0 {
            continue;
        }
        let (dx, dy) = (dx / long, dy / long);
        // only as far aside as a way that is shorter than the wall is thick can lead
        let aside = thick * dy.abs() + NOTHING;
        let begin = to.partition_point(|s| s[0] < ax - aside).saturating_sub(1);
        for b in to[begin..].array_windows::<2>() {
            if b[0][0] > bx + aside {
                break;
            }
            let place = |[x, y]: Spot| {
                let (x, y) = (x - ax, y - ay);
                (x * dx + y * dy, y * dx - x * dy)
            };
            let ((s, near), (t, far)) = (place(b[0]), place(b[1]));
            // seen from the first side, the second one has to go on the same way too
            let size = ((t - s) * (t - s) + (far - near) * (far - near)).sqrt();
            if t - s <= ALONG * size {
                continue;
            }
            let (low, high) = (s.max(0.0), t.min(long));
            if low > high {
                continue;
            }
            for at in [low, high] {
                let across = near + (far - near) * (at - s) / (t - s);
                let along = (ax + at * dx).max(0.0);
                if across >= -NOTHING && across < least - (SLOW * along).max(NOTHING / 2.0) {
                    found = found.min(across.max(0.0));
                }
            }
        }
    }
    found
}
