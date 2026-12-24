//! Whether a ball fits into a solid

use std::collections::VecDeque;

use bloodcad_kernel::{Bounds, Solid, V2, V3, closest_on_triangle, v2, v3};

/// A flat piece of a surface, cut to a cell. `out` points away from the material and has length 1
struct Facet {
    corners: Vec<V3>,
    out: V3,
}

/// A box in which the middle of a ball is searched, with all of the surface that such a ball could
/// touch
struct Cell {
    bounds: Bounds,
    near: Vec<Facet>,
}

/// Whether the middle of a ball can be in a cell
#[derive(Clone, Copy, PartialEq, Eq)]
enum Room {
    Found,
    Nowhere,
    Unclear,
}

/// How many cells a search may look at. Large cells come first, so what is left then is small and
/// next to edges that bend inward
const MOST_CELLS: usize = 30_000;

/// How much smaller a ball may be than asked for, as a share of its radius. Points in files are
/// rounded
const LOOSE: f64 = 0.01;

/// How many directions are tried in one cell. Smaller cells have facets in fewer
const MOST_WAYS: usize = 48;

/// Whether a ball of this radius fits into a solid
///
/// A ball that fits can move until it touches the surface, so its middle is in a cell that has some
/// of the surface near it. The planes of these facets tell exactly whether there is room when no
/// edge bends inward. Around such an edge they may leave it open, and the cell is split. So the
/// answer is no only when no ball a tenth larger fits
pub(super) fn has_room(s: &Solid, radius: f64) -> bool {
    let all: Vec<Facet> = s
        .places()
        .filter_map(|[a, b, c]| {
            let out = (b - a).cross(c - a);
            (out.len() > 0.0).then(|| Facet {
                corners: vec![a, b, c],
                out: out * (1.0 / out.len()),
            })
        })
        .collect();
    let mut open = VecDeque::from([Cell::new(s.bounds(), &all, radius)]);
    for _ in 0..MOST_CELLS {
        let Some(cell) = open.pop_front() else { break };
        if cell.near.is_empty() {
            continue;
        }
        match cell.room(radius * (1.0 - LOOSE)) {
            Room::Found => return true,
            Room::Nowhere => {}
            Room::Unclear => {
                let size = cell.bounds.size();
                // a ball that is a tenth larger would have been found, since its middle can move by
                // that much
                if size.x.max(size.y).max(size.z) >= radius / 8.0 {
                    open.extend(
                        halves(cell.bounds).map(|half| Cell::new(half, &cell.near, radius)),
                    );
                }
            }
        }
    }
    false
}

/// Cuts a box across its longest side
fn halves(Bounds { low, high }: Bounds) -> [Bounds; 2] {
    let size = high - low;
    let half = (low + high) * 0.5;
    let long = size.x.max(size.y).max(size.z);
    let (first_end, second_start) = if long == size.x {
        (v3(half.x, high.y, high.z), v3(half.x, low.y, low.z))
    } else if long == size.y {
        (v3(high.x, half.y, high.z), v3(low.x, half.y, low.z))
    } else {
        (v3(high.x, high.y, half.z), v3(low.x, low.y, half.z))
    };
    [
        Bounds {
            low,
            high: first_end,
        },
        Bounds {
            low: second_start,
            high,
        },
    ]
}

impl Cell {
    /// Takes the facets that a ball with its middle in the box can touch
    fn new(bounds: Bounds, facets: &[Facet], radius: f64) -> Self {
        let edge = v3(radius, radius, radius);
        let reach = walls(bounds.low - edge, bounds.high + edge);
        let near = facets
            .iter()
            .filter_map(|f| {
                let mut corners = f.corners.clone();
                for wall in &reach {
                    corners = below(&corners, wall);
                    if corners.is_empty() {
                        break;
                    }
                }
                (corners.len() >= 3).then_some(Facet {
                    corners,
                    out: f.out,
                })
            })
            .collect();
        Self { bounds, near }
    }

    fn room(&self, radius: f64) -> Room {
        let mut planes = walls(self.bounds.low, self.bounds.high).to_vec();
        let mut limits = planes.clone();
        // from all over the list, since many neighbors in a row have about the same plane and tell
        // little
        let step = stride(self.near.len());
        let mut ways: Vec<V3> = Vec::new();
        for i in 0..self.near.len() {
            let f = &self.near[(i * step) % self.near.len()];
            planes.push(HalfSpace {
                out: f.out,
                most: f.out.dot(f.corners[0]) - radius,
            });
            if ways.len() < MOST_WAYS && !ways.iter().any(|w| w.dot(f.out) > 1.0 - 1e-9) {
                ways.push(f.out);
            }
        }
        // no facet reaches past its own plane, so this ball touches none, and it lies on the inner
        // side of all of them
        if has_place_below(&planes) {
            return Room::Found;
        }
        let middle = self.bounds.center();
        let (nearest, owner) = self.closest(middle);
        let is_whole = 2.0 * nearest > self.bounds.size().len();
        if nearest >= radius || is_whole {
            match self.has_inside(middle, owner) {
                Some(true) if nearest >= radius => return Room::Found,
                // no surface goes through the cell, so all of it is outside
                Some(false) if is_whole => return Room::Nowhere,
                _ => {}
            }
        }
        // the distance from a flat facet has no peak between the corners of the cell
        if self.is_all_close(owner, radius) {
            return Room::Nowhere;
        }
        // wherever the ball is, it reaches this far in each of these directions, and stays below
        // the end of the material there
        limits.extend(ways.into_iter().filter_map(|way| {
            self.end_along(way).map(|end| HalfSpace {
                out: way,
                most: end - radius,
            })
        }));
        if has_place_below(&limits) {
            Room::Unclear
        } else {
            Room::Nowhere
        }
    }

    /// Where the material near the cell ends in a direction. Absent when it goes on beyond the last
    /// facet
    fn end_along(&self, way: V3) -> Option<f64> {
        let corners = self.near.iter().flat_map(|f| &f.corners);
        let end = corners.fold(f64::NEG_INFINITY, |end, &p| end.max(way.dot(p)));
        let (mut rises, mut falls) = (false, false);
        for f in &self.near {
            let lean = f.out.dot(way);
            let there = f.corners.iter().filter(|&&p| way.dot(p) >= end - SAME);
            let there = there.count();
            if there == 0 {
                continue;
            }
            // what lies in the end as a whole is seen from beyond it, whatever its neighbors do
            if there == f.corners.len() {
                return (lean > 0.0).then_some(end);
            }
            rises |= lean > 0.1;
            falls |= lean < -1e-6;
        }
        (rises && !falls).then_some(end)
    }

    /// How far the closest facet is from a place in the cell, and that facet. The cell has one
    fn closest(&self, place: V3) -> (f64, &Facet) {
        let mut found = (f64::INFINITY, &self.near[0]);
        for f in &self.near {
            let away = (f.nearest_to(place) - place).len();
            if away < found.0 {
                found = (away, f);
            }
        }
        found
    }

    /// Whether a place in the cell is inside of the material. Absent when rounding hides it
    ///
    /// Looks from there at the middle of a facet, and asks which side of the first facet on the way
    /// it sees
    fn has_inside(&self, place: V3, toward: &Facet) -> Option<bool> {
        let share = 1.0 / toward.corners.len() as f64;
        let corners = toward.corners.iter();
        let end = corners.fold(v3(0.0, 0.0, 0.0), |end, &p| end + p * share);
        let way = end - place;
        let (mut first, mut second, mut is_inside) = (f64::INFINITY, f64::INFINITY, false);
        for f in &self.near {
            let lean = f.out.dot(way);
            if lean.abs() < 1e-9 * way.len() {
                continue;
            }
            let share = f.out.dot(f.corners[0] - place) / lean;
            let is_ahead = share > 0.0 && share < first + 1e-6;
            if !is_ahead || !f.has_on(place + way * share) {
                continue;
            }
            if share < first {
                second = first;
                first = share;
                is_inside = lean > 0.0;
            } else {
                second = share;
            }
        }
        // through an edge, it could be the wrong one of two
        (second - first > 1e-6 && first < 1.0 + 1e-6).then_some(is_inside)
    }

    /// Whether every place in the cell is closer to a facet than `reach`
    fn is_all_close(&self, f: &Facet, reach: f64) -> bool {
        let Bounds { low, high } = self.bounds;
        [low.x, high.x].iter().all(|&x| {
            [low.y, high.y].iter().all(|&y| {
                [low.z, high.z].iter().all(|&z| {
                    let p = v3(x, y, z);
                    (f.nearest_to(p) - p).len() < reach
                })
            })
        })
    }
}

impl Facet {
    /// Whether a place in the plane of the facet is on it, or a hair beside it
    fn has_on(&self, p: V3) -> bool {
        let count = self.corners.len();
        (0..count).all(|i| {
            let from = self.corners[i];
            let way = self.corners[(i + 1) % count] - from;
            self.out.cross(way).dot(p - from) >= -SAME * way.len()
        })
    }

    fn nearest_to(&self, p: V3) -> V3 {
        let first = self.corners[0];
        self.corners[1..].windows(2).fold(first, |best, pair| {
            let on = closest_on_triangle(p, [first, pair[0], pair[1]]);
            if (on - p).len() < (best - p).len() {
                on
            } else {
                best
            }
        })
    }
}

/// The places `p` with `out.dot(p) <= most`
#[derive(Clone, Copy)]
struct HalfSpace {
    out: V3,
    most: f64,
}

/// Planes and places closer than this are the same
const SAME: f64 = 1e-9;

/// The six sides of a box, first those with the high coordinates
fn walls(low: V3, high: V3) -> [HalfSpace; 6] {
    [
        (v3(1.0, 0.0, 0.0), high.x),
        (v3(0.0, 1.0, 0.0), high.y),
        (v3(0.0, 0.0, 1.0), high.z),
        (v3(-1.0, 0.0, 0.0), -low.x),
        (v3(0.0, -1.0, 0.0), -low.y),
        (v3(0.0, 0.0, -1.0), -low.z),
    ]
    .map(|(out, most)| HalfSpace { out, most })
}

/// The part of a flat outline on one side of a plane
fn below(outline: &[V3], s: &HalfSpace) -> Vec<V3> {
    let mut out = Vec::with_capacity(outline.len() + 1);
    for (i, &p) in outline.iter().enumerate() {
        let q = outline[(i + 1) % outline.len()];
        let (x, y) = (s.most - s.out.dot(p), s.most - s.out.dot(q));
        if x >= 0.0 {
            out.push(p);
        }
        if x * y < 0.0 {
            out.push(p + (q - p) * (x / (x - y)));
        }
    }
    out
}

/// A step that reaches every number below `count` once, going around
fn stride(count: usize) -> usize {
    let steps = [7919, 7907, 104_729];
    steps
        .into_iter()
        .find(|step| !count.is_multiple_of(*step))
        .unwrap_or(1)
}

/// The way that the searches below prefer. Any fixed one does, as long as no usual face is square
/// to it
const AIM: V3 = v3(0.5377, 0.6181, 0.5734);

/// Whether any place is on the right side of all planes. The first six have to be walls of a box
///
/// Keeps the farthest such place along `AIM`. When the next plane cuts it off, the new one lies in
/// that plane
fn has_place_below(sides: &[HalfSpace]) -> bool {
    let mut at = v3(sides[0].most, sides[1].most, sides[2].most);
    let middle = (at - v3(sides[3].most, sides[4].most, sides[5].most)) * 0.5;
    for (i, side) in sides.iter().enumerate().skip(6) {
        if side.out.dot(at) <= side.most + SAME {
            continue;
        }
        let Some(next) = place_in(side, &sides[..i], middle) else {
            return false;
        };
        at = next;
    }
    true
}

/// The same with one plane fixed, where the others are lines
fn place_in(plane: &HalfSpace, sides: &[HalfSpace], middle: V3) -> Option<V3> {
    let base = middle + plane.out * (plane.most - plane.out.dot(middle));
    let u = if plane.out.x.abs() < 0.6 {
        plane.out.cross(v3(1.0, 0.0, 0.0))
    } else {
        plane.out.cross(v3(0.0, 1.0, 0.0))
    };
    let u = u * (1.0 / u.len());
    let v = plane.out.cross(u);
    let aim = v2(AIM.dot(u), AIM.dot(v));
    let corner = v3(sides[0].most, sides[1].most, sides[2].most);
    let wide = (corner - middle).len() + (base - middle).len();
    // a square around the box, whose corner is the first place
    let mut lines: Vec<(V2, f64)> = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]
        .map(|(x, y)| (v2(x, y), wide))
        .to_vec();
    let ahead = |x: f64| if x > 0.0 { wide } else { -wide };
    let mut at = v2(ahead(aim.x), ahead(aim.y));
    for s in sides {
        let (out, most) = (v2(s.out.dot(u), s.out.dot(v)), s.most - s.out.dot(base));
        if out.dot(at) > most + SAME {
            at = farthest_on(out, most, &lines, aim)?;
        }
        lines.push((out, most));
    }
    Some(base + u * at.x + v * at.y)
}

/// The place on the border of `out.dot(p) <= most` that is the farthest along `aim`, inside of all
/// lines
fn farthest_on(out: V2, most: f64, lines: &[(V2, f64)], aim: V2) -> Option<V2> {
    let size = out.len();
    // about the same plane, on its wrong side
    if size < 1e-9 {
        return None;
    }
    let (on, way) = (
        out * (most / (size * size)),
        v2(-out.y / size, out.x / size),
    );
    let (mut from, mut to) = (f64::NEG_INFINITY, f64::INFINITY);
    for &(other, limit) in lines {
        let (slope, left) = (other.dot(way), limit - other.dot(on));
        if slope.abs() < 1e-12 {
            if left < -SAME {
                return None;
            }
        } else if slope > 0.0 {
            to = to.min(left / slope);
        } else {
            from = from.max(left / slope);
        }
    }
    let end = if aim.dot(way) > 0.0 { to } else { from };
    (from <= to + SAME).then_some(on + way * end)
}
