//! Corners of an outline and of a path as the wall beside them sees them

use super::moved::{MovedRing, side_before};
use super::{WALL_SLACK, WALL_SMOOTH, WallSide};
use crate::tolerance::JOIN;
use crate::vector::V3;

/// A corner of an outline as the moved wall sees it
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum WallCorner {
    /// A step along a curve. The moved corner is `further` times as far from the old one as the
    /// wall is thick, where the curve opens
    Smooth { further: f64 },
    /// The wall goes around the inside of it
    Sharp,
    /// The wall goes around the outside of it
    SharpOpen,
}

impl WallCorner {
    pub(super) fn new(row: &[V3], i: usize, normal: V3, side: WallSide) -> Self {
        let n = row.len();
        let (a, b) = (row[i] - row[(i + n - 1) % n], row[(i + 1) % n] - row[i]);
        if a.len() <= JOIN || b.len() <= JOIN {
            return Self::Smooth { further: 1.0 };
        }
        let cos = a.dot(b) / (a.len() * b.len());
        let opens = a.cross(b).dot(normal) * side.signed() < 0.0;
        match (cos < WALL_SMOOTH, opens) {
            (true, true) => Self::SharpOpen,
            (true, false) => Self::Sharp,
            (false, true) => Self::Smooth {
                further: (2.0 / (1.0 + cos)).sqrt(),
            },
            (false, false) => Self::Smooth { further: 1.0 },
        }
    }

    pub(super) fn is_smooth(self) -> bool {
        matches!(self, Self::Smooth { .. })
    }

    /// Whether the wall goes around the outside of a sharp corner
    pub(super) fn is_open(self) -> bool {
        self == Self::SharpOpen
    }

    pub(super) fn further(self) -> f64 {
        match self {
            Self::Smooth { further } => further,
            Self::Sharp | Self::SharpOpen => 1.0,
        }
    }
}

/// How each point of a ring moves from the ring before it, and on to the one after it
pub(super) struct CornerWays {
    pub(super) before: Vec<V3>,
    pub(super) after: Vec<V3>,
}

/// The ways of the points of ring `k`. None at an open end
pub(super) fn corner_ways(rows: &[Vec<V3>], shift: Option<usize>, k: usize) -> Option<CornerWays> {
    let n = rows[0].len();
    let last = rows.len() - 1;
    if k == last {
        return None;
    }
    let ways = |from: &[V3], to: &[V3]| to.iter().zip(from).map(|(&b, &a)| b - a).collect();
    let before = match k.checked_sub(1) {
        Some(j) => ways(&rows[j], &rows[k]),
        None => {
            let by = shift?;
            (0..n)
                .map(|i| rows[0][i] - rows[last - 1][(i + n - by) % n])
                .collect()
        }
    };
    Some(CornerWays {
        before,
        after: ways(&rows[k], &rows[k + 1]),
    })
}

/// The plane of a flat face, with its normal toward the inside of the outline
#[derive(Clone, Copy)]
struct WallFace {
    at: V3,
    normal: V3,
}

/// A line in space
#[derive(Clone, Copy)]
struct WallLine {
    at: V3,
    way: V3,
}

impl WallFace {
    /// Where two faces meet, both moved along their normals
    fn edge(self, g: Self, by: f64) -> Option<WallLine> {
        let way = self.normal.cross(g.normal);
        let square = way.dot(way);
        if square < 1e-6 {
            return None;
        }
        let (a, b) = (self.normal.dot(self.at) + by, g.normal.dot(g.at) + by);
        Some(WallLine {
            at: (g.normal.cross(way) * a + way.cross(self.normal) * b) * (1.0 / square),
            way: way.unit(),
        })
    }
}

impl WallLine {
    /// The place in the middle between two lines that pass each other, and how far they are apart
    /// there
    fn nearest(self, b: Self) -> Option<(V3, f64)> {
        let c = self.way.dot(b.way);
        let square = 1.0 - c * c;
        if square < 1e-6 {
            return None;
        }
        let off = b.at - self.at;
        let s = (off.dot(self.way) - c * off.dot(b.way)) / square;
        let t = (c * off.dot(self.way) - off.dot(b.way)) / square;
        let (p, q) = (self.at + self.way * s, b.at + b.way * t);
        Some(((p + q) * 0.5, (p - q).len()))
    }
}

/// The place close to `start` that is at least as far from each face as the wall is thick
fn kept_away(start: V3, faces: [WallFace; 4], thickness: f64) -> V3 {
    let mut p = start;
    let side = if thickness > 0.0 { 1.0 } else { -1.0 };
    for _ in 0..50 {
        let mut is_still = true;
        for f in faces {
            let short = side * thickness - side * (p - f.at).dot(f.normal);
            if short > 1e-6 {
                p = p + f.normal * (side * short);
                is_still = false;
            }
        }
        if is_still {
            break;
        }
    }
    p
}

impl MovedRing {
    /// Puts the points of a ring at a sharp corner of the path where the walls of both pieces
    /// beside it meet
    ///
    /// An outline that grows or turns leans one way before the corner and another way after it. So
    /// the inside of the two walls does not meet in the plane between the pieces, but in a line that
    /// leaves it
    pub(super) fn mitre(
        &mut self,
        row: &[V3],
        ways: &CornerWays,
        corners: &[WallCorner],
        side: WallSide,
    ) {
        let n = row.len();
        let CornerWays { before, after } = ways;
        for i in 0..n {
            if self.gone[i] {
                continue;
            }
            let e = side_before(&self.gone, i);
            let end = (e + 1) % n;
            let first = (row[end] - row[e]).unit();
            let second = (row[(i + 1) % n] - row[i]).unit();
            let place = if end == i && corners[i].is_smooth() {
                // one curved face on each side of the corner
                let along = (first + second).unit();
                let (a, b) = (before[i].cross(along).unit(), after[i].cross(along).unit());
                let by = side.signed() * corners[i].further() / (1.0 + a.dot(b));
                let p = row[i] + (a + b) * by;
                // along the ring it stays beside its neighbors
                Some(p + along * (self.points[i] - p).dot(along))
            } else {
                // the edge between two faces of the first piece, and the one of the second piece,
                // which pass each other closely
                let face = |k: usize, ways: &[V3], line: V3| WallFace {
                    at: row[k],
                    normal: ways[k].cross(line).unit(),
                };
                let faces = [
                    face(end, before, first),
                    face(i, before, second),
                    face(end, after, first),
                    face(i, after, second),
                ];
                let edges = (
                    faces[0].edge(faces[1], side.signed()),
                    faces[2].edge(faces[3], side.signed()),
                );
                let near = match edges {
                    (Some(a), Some(b)) => a.nearest(b),
                    _ => None,
                };
                near.map(|(p, apart)| {
                    // the sides beside it bend with a twist, and may come a little closer in their
                    // middle
                    let spare = side.sign() * apart.min(WALL_SLACK);
                    kept_away(p, faces, side.signed() + spare)
                })
            };
            if let Some(p) = place {
                self.gather(i, p);
            }
        }
    }
}
