//! What `rust/proofs/geometry/solids` proves about edges and pieces, asked of finished ones

use std::collections::{HashMap, HashSet};

use super::{Edges, Source};
use crate::boolean::Woven;
use crate::ids::PointId;

/// What the pieces of one face are like beside its outline
pub(in super::super) struct Covered {
    /// Whether they go around every place as often as the outline does. The sides that two pieces
    /// do not share have to be those of the outline, each once
    pub(in super::super) covers: bool,
    /// Whether there are two pieces fewer than sides for each loop, and two more for one that is a
    /// hole. Which loops are holes is not asked
    pub(in super::super) count_fits: bool,
    /// How many of its loops are holes, as far as the number of pieces tells
    pub(in super::super) holes: usize,
}

/// Counts one side of a triangle or an outline, and takes the same side the other way back
fn go(way: &mut HashMap<[PointId; 2], i64>, [from, to]: [PointId; 2], times: i64) {
    if from < to {
        *way.entry([from, to]).or_default() += times;
    } else {
        *way.entry([to, from]).or_default() -= times;
    }
}

impl Edges {
    /// Compares the pieces of each face with its outline
    pub(in super::super) fn covered_by(&self, woven: &Woven) -> Vec<Covered> {
        let mut outlines: HashMap<Source, Vec<[PointId; 2]>> = HashMap::new();
        for e in &self.all {
            outlines.entry(e.left).or_default().push([e.from, e.to]);
            outlines.entry(e.right).or_default().push([e.to, e.from]);
        }
        // a list that ends early would hide the rest of the other one
        assert_eq!(woven.weave.corners.len(), woven.from.len());
        let mut pieces: HashMap<Source, Vec<[PointId; 3]>> = HashMap::new();
        for (&t, &source) in woven.weave.corners.iter().zip(&woven.from) {
            pieces.entry(source).or_default().push(t);
            // pieces without an outline would be missed below
            outlines.entry(source).or_default();
        }
        let judged = outlines.iter().map(|(source, sides)| {
            let own = pieces.get(source).map_or(&[][..], Vec::as_slice);
            let mut way = HashMap::new();
            for &side in sides {
                go(&mut way, side, -1);
            }
            for &[a, b, c] in own {
                for side in [[a, b], [b, c], [c, a]] {
                    go(&mut way, side, 1);
                }
            }
            let loops = loops_of(sides);
            // an outline has two pieces fewer than sides, and each hole in it adds two more than its
            // own sides, for the way there and back
            let least = sides.len() as i64 - 2 * loops as i64;
            let more = own.len() as i64 - least;
            Covered {
                covers: way.values().all(|&n| n == 0),
                count_fits: more % 4 == 0 && (0..=4 * (loops as i64 - 1)).contains(&more),
                holes: usize::try_from(more / 4).unwrap_or_default(),
            }
        });
        judged.collect()
    }

    /// Whether each point starts as many sides of a face as it ends, for every face, and never more
    /// than one
    pub(in super::super) fn has_each_point_once(&self) -> bool {
        let mut sides: Vec<(Source, PointId, bool)> = (self.all.iter())
            .flat_map(|e| {
                [
                    (e.left, e.from, true),
                    (e.left, e.to, false),
                    (e.right, e.to, true),
                    (e.right, e.from, false),
                ]
            })
            .collect();
        sides.sort_unstable();
        let points = sides.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1));
        points
            .into_iter()
            .all(|p| p.len() == 2 && !p[0].2 && p[1].2)
    }

    /// Whether no stop between two faces was left over
    pub(in super::super) fn has_even_lines(&self) -> bool {
        let mut starts: Vec<_> = (self.traces.iter())
            .map(|t| (t.first, t.second, t.starts))
            .collect();
        starts.sort_unstable();
        starts
            .chunk_by(|a, b| (a.0, a.1) == (b.0, b.1))
            .all(|line| 2 * line.iter().filter(|t| t.2).count() == line.len())
    }
}

/// How many loops the sides of a face make, when each point starts one of them
fn loops_of(sides: &[[PointId; 2]]) -> usize {
    let next: HashMap<PointId, PointId> = sides.iter().map(|&[from, to]| (from, to)).collect();
    let mut seen: HashSet<PointId> = HashSet::new();
    let mut count = 0;
    for &[from, _] in sides {
        if !seen.insert(from) {
            continue;
        }
        count += 1;
        let mut at = next[&from];
        while seen.insert(at) {
            at = next[&at];
        }
    }
    count
}
