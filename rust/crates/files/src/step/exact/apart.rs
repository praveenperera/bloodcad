//! Whether the exact edges of a face stay apart
//!
//! An arc bulges past the facets that it stands for. So the edges of a face can cross although those
//! of its facets do not: a line that leaves a corner of a round hole a little too flat goes through
//! the hole first. The facets that prove the body are too coarse to show it

use std::collections::BTreeSet;

use feruscad_kernel::{
    EdgeNumber, SplineQuery, Tolerance, TrimmedBody, TrimmedEdge, TrimmedFace, TrimmedSurface, V3,
    v3,
};

/// How closely lines follow the edges here, in mm. An overlap that is less deep stays hidden
const CLOSE: f64 = 1e-4;

/// Lines that follow the edges where those get too many places from the finer ones, in mm
const COARSE: f64 = 1e-2;

/// Edges without a shared corner that come closer than this touch, in mm. Lines along both miss them
/// by as much as they follow them
const TOUCHING: f64 = 2.0 * CLOSE;

/// A box around some places
#[derive(Clone, Copy)]
struct Room {
    low: V3,
    high: V3,
}

/// A straight piece of an edge
struct Step {
    edge: EdgeNumber,
    ends: [V3; 2],
}

impl Room {
    fn around(places: &[V3], margin: f64) -> Self {
        let all = |start: f64, pick: fn(f64, f64) -> f64, by: f64| {
            let most = |of: fn(&V3) -> f64| places.iter().map(of).fold(start, pick) + by;
            v3(most(|p| p.x), most(|p| p.y), most(|p| p.z))
        };
        Self {
            low: all(f64::INFINITY, f64::min, -margin),
            high: all(f64::NEG_INFINITY, f64::max, margin),
        }
    }

    fn meets(self, o: Self) -> bool {
        self.low.x <= o.high.x
            && o.low.x <= self.high.x
            && self.low.y <= o.high.y
            && o.low.y <= self.high.y
            && self.low.z <= o.high.z
            && o.low.z <= self.high.z
    }
}

/// Tells all pairs whose boxes meet
fn pairs<T>(mut all: Vec<(Room, T)>, mut found: impl FnMut(&T, &T)) {
    all.sort_by(|a, b| a.0.low.x.total_cmp(&b.0.low.x));
    // from left to right, a box can only meet those that begin before it ends
    let mut open: Vec<&(Room, T)> = Vec::new();
    for next in &all {
        open.retain(|o| o.0.high.x >= next.0.low.x);
        for o in open.iter().filter(|o| o.0.meets(next.0)) {
            found(&o.1, &next.1);
        }
        open.push(next);
    }
}

/// How far a place is from a straight step
fn gap(p: V3, [a, b]: [V3; 2]) -> f64 {
    let way = b - a;
    let along = way.dot(way);
    let share = if along > 0.0 {
        ((p - a).dot(way) / along).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + way * share).distance_to(p)
}

/// Whether two steps cross as seen against a direction
fn cross([a, b]: [V3; 2], [p, q]: [V3; 2], out: V3) -> bool {
    let side = |from: V3, to: V3, at: V3| (to - from).cross(at - from).dot(out) > 0.0;
    side(a, b, p) != side(a, b, q) && side(p, q, a) != side(p, q, b)
}

fn share_a_corner(a: &TrimmedEdge, b: &TrimmedEdge) -> bool {
    [a.from, a.to].iter().any(|&c| c == b.from || c == b.to)
}

impl Step {
    /// Whether two steps of a face touch, other than at a corner of both edges
    fn meets(
        &self,
        o: &Self,
        body: &TrimmedBody,
        face: &TrimmedFace,
        query: Option<&SplineQuery>,
    ) -> bool {
        if self.edge == o.edge {
            return false;
        }
        let ([p, q], [r, s]) = (self.ends, o.ends);
        let out = match (&face.surface, query) {
            (TrimmedSurface::Plain(surface), _) => surface.round_gap(p).map(|g| g.way),
            (_, Some(query)) => query.gap(p).map(|g| g.way),
            _ => None,
        };
        let is_across = || out.is_some_and(|out| cross(self.ends, o.ends, out));
        if share_a_corner(&body.edges[self.edge], &body.edges[o.edge]) {
            // two steps from one corner meet there and nowhere else
            let is_beside = [p, q].iter().any(|&c| c == r || c == s);
            return !is_beside && is_across();
        }
        let ends = [
            gap(p, o.ends),
            gap(q, o.ends),
            gap(r, self.ends),
            gap(s, self.ends),
        ];
        ends.iter().any(|&far| far <= TOUCHING) || is_across()
    }
}

/// The places along an edge, or none where its curve does not lead from one corner to the other
fn places(body: &TrimmedBody, edge: EdgeNumber, chord: f64) -> Option<Vec<V3>> {
    let fine = Tolerance::new(chord, 8.0).ok()?;
    body.edges[edge].places(&body.corners, fine).ok()
}

/// The edges that cross or touch another one around the same face
pub(super) fn meeting(body: &TrimmedBody) -> BTreeSet<EdgeNumber> {
    let mut found = BTreeSet::new();
    for face in body.faces.iter() {
        let used: BTreeSet<EdgeNumber> = face.outlines.iter().flatten().map(|u| u.edge).collect();
        let mut rooms = Vec::with_capacity(used.len());
        for edge in used {
            match places(body, edge, COARSE) {
                Some(row) => rooms.push((Room::around(&row, 2.0 * COARSE), edge)),
                None => {
                    found.insert(edge);
                }
            }
        }
        // most edges of a large face are holes that are far from anything else
        let mut near = BTreeSet::new();
        pairs(rooms, |&a, &b| near.extend([a, b]));
        let mut steps = Vec::new();
        for edge in near {
            let row = places(body, edge, CLOSE).or_else(|| places(body, edge, COARSE));
            for ends in row.unwrap_or_default().windows(2) {
                let step = Step {
                    edge,
                    ends: [ends[0], ends[1]],
                };
                steps.push((Room::around(ends, TOUCHING), step));
            }
        }
        let query = match &face.surface {
            TrimmedSurface::Plain(_) => None,
            TrimmedSurface::Spline { spline, outward } => Some(spline.query(*outward)),
        };
        pairs(steps, |a: &Step, b: &Step| {
            if a.meets(b, body, face, query.as_ref()) {
                found.extend([a.edge, b.edge]);
            }
        });
    }
    found
}
