//! The looks that thin walls need, which the regular ones may pass by
//!
//! On a line along the way, the moments at which the moving part and the other one share a stretch
//! are known exactly: from where a front of the part comes to a wall until its back has left it

use super::{DEEP, LOOKS, SlideError};
use crate::bounds::Bounds;
use crate::budget::step;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::tree::BoxTree;
use crate::vector::{V2, V3, v2};

/// Facets that are closer than this to parallel to the way have no front, as a cosine
const ALONG: f64 = 1e-6;

/// What two facets share across the way counts from this width on, in mm. A ball that stops a part
/// is 200 times as wide, so it lies in front of wider ones too
const SLIVER: f64 = 1e-4;

/// More than how deep a part has to be in the other one to stop, for looks that are not at the very
/// edge
const DEEP_ENOUGH: f64 = 1.1 * DEEP;

/// Moments this close are the same, in mm
const SAME: f64 = 1e-6;

/// Looks that miss nothing that is thin, as long as there are not too many
pub(super) struct ThinLooks {
    /// In mm along the way, in order
    pub(super) at: Vec<f64>,
    /// Where the next one would be if there were not too many
    pub(super) cut_off: Option<f64>,
}

/// A stretch of the way in which two thin things are deep in each other
#[derive(Clone, Copy)]
struct Stay {
    from: f64,
    to: f64,
}

/// A facet as seen along the way
struct Seen {
    corners: [V2; 3],
    /// How far along the way its first corner is, and how much farther it is for every mm across
    base: f64,
    rise: V2,
    /// Of the angle between its normal and the way
    cos: f64,
}

/// The facets of a solid that look one way
struct Side {
    facets: Vec<Seen>,
    tree: BoxTree,
}

/// Finds a look for every place where a wall is so thin that the part goes through it between two of
/// `looks`, which are in order
pub(super) fn thin_looks(
    part: &Solid,
    other: &Solid,
    along: Direction,
    first: f64,
    looks: &[f64],
) -> Result<ThinLooks, SlideError> {
    let (part_ahead, part_behind) = sides_of(part, along);
    let (other_behind, other_ahead) = sides_of(other, along);
    let mut stays = Vec::new();
    let mut stack = Vec::new();
    let mut near = Vec::new();
    for front in &part_ahead.facets {
        near.clear();
        other_ahead
            .tree
            .collect(front.bounds(), &mut stack, &mut near);
        step(1 + near.len())?;
        for &i in &near {
            let wall = &other_ahead.facets[i as usize];
            let Some(at) = middle_of_shared(front.corners, wall.corners) else {
                continue;
            };
            let way = wall.height(at) - front.height(at);
            let long = front.height(at) - part_behind.next(at, front.height(at), -1.0)?;
            let thick = other_behind.next(at, wall.height(at), 1.0)? - wall.height(at);
            // how deep they are in each other at most is a line across what the two facets share,
            // so it is nowhere more than 3 times what it is in the middle
            if 3.0 * (long * front.cos).min(thick * wall.cos) < DEEP {
                continue;
            }
            let deep = (DEEP_ENOUGH / front.cos.min(wall.cos)).min(long).min(thick);
            let stay = Stay {
                from: (way + deep).max(first),
                to: way + long + thick - deep,
            };
            if stay.to >= first && !stay.holds_one_of(looks) {
                stays.push(stay);
            }
        }
    }
    step(stays.len())?;
    Ok(looks_for(stays))
}

/// As few looks as possible with one in every stay
fn looks_for(mut stays: Vec<Stay>) -> ThinLooks {
    stays.sort_unstable_by(|a, b| a.to.total_cmp(&b.to));
    let mut at: Vec<f64> = Vec::new();
    for stay in stays {
        if at.last().is_some_and(|&last| last >= stay.from - SAME) {
            continue;
        }
        // not at the end of the stay, where the two leave each other
        let look = stay.to - 0.25 * (stay.to - stay.from);
        if at.len() == LOOKS {
            return ThinLooks {
                at,
                cut_off: Some(look),
            };
        }
        at.push(look);
    }
    ThinLooks { at, cut_off: None }
}

impl Stay {
    fn holds_one_of(self, looks: &[f64]) -> bool {
        looks
            .get(looks.partition_point(|&l| l < self.from))
            .is_some_and(|&l| l <= self.to)
    }
}

/// The facets of a solid that look ahead along the way, and those that look back
fn sides_of(solid: &Solid, along: Direction) -> (Side, Side) {
    let (x, y) = along.sides();
    let (mut ahead, mut behind) = (Vec::new(), Vec::new());
    for id in solid.triangles() {
        let normal = solid.normal(id);
        let cos = normal.dot(along.vector()) / normal.len();
        let Some(seen) = Seen::new(solid.triangle(id), [x, y, along.vector()], cos.abs()) else {
            continue;
        };
        if cos > 0.0 {
            ahead.push(seen);
        } else {
            behind.push(seen);
        }
    }
    (Side::new(ahead), Side::new(behind))
}

impl Side {
    fn new(facets: Vec<Seen>) -> Self {
        let tree = BoxTree::new(facets.iter().map(Seen::bounds).collect());
        Self { facets, tree }
    }

    /// How far along the way the nearest facet over a point is that lies past `from`, going up or
    /// down
    ///
    /// There is none only where rounding decides at the edge of a solid. Nothing is deep there, so
    /// that gives `from` itself
    fn next(&self, at: V2, from: f64, up: f64) -> Result<f64, SlideError> {
        let (mut stack, mut near) = (Vec::new(), Vec::new());
        self.tree
            .collect(Bounds::point(at.at_height(0.0)), &mut stack, &mut near);
        step(1 + near.len())?;
        Ok(near
            .iter()
            .map(|&i| &self.facets[i as usize])
            .filter(|f| f.covers(at))
            .map(|f| (f.height(at) - from) * up)
            .filter(|&h| h > SLIVER)
            .min_by(f64::total_cmp)
            .map_or(from, |h| from + h * up))
    }
}

impl Seen {
    /// None for a facet that is no more than a line as seen along the way, the last of the axes
    fn new(corners: [V3; 3], [x, y, along]: [V3; 3], cos: f64) -> Option<Self> {
        // it may be no number, for a facet without a size
        if cos.is_nan() || cos < ALONG {
            return None;
        }
        let flat = corners.map(|p| v2(p.dot(x), p.dot(y)));
        let high = corners.map(|p| p.dot(along));
        let (one, two) = (flat[1] - flat[0], flat[2] - flat[0]);
        let area = one.cross(two);
        if area == 0.0 {
            return None;
        }
        let (up, more) = (high[1] - high[0], high[2] - high[0]);
        let rise = v2(up * two.y - more * one.y, more * one.x - up * two.x) * (1.0 / area);
        rise.is_finite().then_some(Self {
            corners: if area > 0.0 {
                flat
            } else {
                [flat[0], flat[2], flat[1]]
            },
            base: high[0],
            rise,
            cos,
        })
    }

    fn bounds(&self) -> Bounds {
        Bounds::of(&self.corners.map(|p| p.at_height(0.0)))
    }

    fn height(&self, at: V2) -> f64 {
        self.base + self.rise.dot(at - self.corners[0])
    }

    fn covers(&self, at: V2) -> bool {
        let [a, b, c] = self.corners;
        [(a, b), (b, c), (c, a)]
            .iter()
            .all(|&(p, q)| (q - p).cross(at - p) >= -SLIVER * SLIVER)
    }
}

/// The middle of what two triangles share, which go around to the left. None when that is nothing
/// or too narrow to count
fn middle_of_shared(one: [V2; 3], two: [V2; 3]) -> Option<V2> {
    let mut shared = one.to_vec();
    let [a, b, c] = two;
    for (p, q) in [(a, b), (b, c), (c, a)] {
        let side = |x: V2| (q - p).cross(x - p);
        let mut kept = Vec::with_capacity(shared.len() + 1);
        for (i, &here) in shared.iter().enumerate() {
            let next = shared[(i + 1) % shared.len()];
            let (now, then) = (side(here), side(next));
            if now >= 0.0 {
                kept.push(here);
            }
            if (now > 0.0 && then < 0.0) || (now < 0.0 && then > 0.0) {
                kept.push(here + (next - here) * (now / (now - then)));
            }
        }
        shared = kept;
    }
    let &from = shared.first()?;
    let (mut area, mut middle, mut long) = (0.0, v2(0.0, 0.0), 0.0f64);
    for pair in shared.windows(2) {
        let (p, q) = (pair[0] - from, pair[1] - from);
        let twice = p.cross(q);
        area += twice;
        middle = middle + (p + q) * (twice / 3.0);
        long = long.max(q.len());
    }
    (area > SLIVER * long).then(|| from + middle * (1.0 / area))
}
