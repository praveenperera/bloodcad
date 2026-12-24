//! Joins ends that are one point, and pieces that are one line

use std::collections::HashMap;

use super::{Joint, Link, Strand, Winding};
use crate::budget::{CURVES, step};
use crate::curve::{Curve, MEET, by_place};
use crate::error::{ShapeError, ShapeErrorKind::Unclear};
use crate::ids::{Id, Table};
use crate::vector::V2;

/// The farthest that an end moves to the point it is joined with, in mm
const MOST_JOINED: f64 = 2.0 * MEET;

/// Ends of strands, each with the one that stands for it
struct Joints {
    ends: Table<Joint, V2>,
    parent: Table<Joint, Joint>,
}

impl Joints {
    fn new(ends: Table<Joint, V2>) -> Result<Self, ShapeError> {
        let parent = ends.ids().collect();
        let mut joints = Self { ends, parent };
        let ends = &joints.ends;
        let mut order: Vec<Joint> = ends.ids().collect();
        order.sort_by(|&a, &b| by_place(&ends[a].x, &ends[b].x));
        for (i, &a) in order.iter().enumerate() {
            for &b in &order[i + 1..] {
                step(1)?;
                let (p, q) = (joints.ends[a], joints.ends[b]);
                if q.x - p.x > MEET {
                    break;
                }
                if (p - q).len() <= MEET {
                    let (a, b) = (joints.top(a), joints.top(b));
                    // the lower number stays, as original corners come before computed ones
                    joints.parent[a.max(b)] = a.min(b);
                }
            }
        }
        Ok(joints)
    }

    /// The end that stands for this one
    fn top(&mut self, end: Joint) -> Joint {
        let mut k = end;
        while self.parent[k] != k {
            self.parent[k] = self.parent[self.parent[k]];
            k = self.parent[k];
        }
        k
    }
}

/// Numbers the ends so that points within `MEET` are one, and joins pieces that coincide
///
/// Fails where many ends in a row would all fall on the first of them, far away from the last one
pub(super) fn link_strands(strands: &[Strand]) -> Result<Vec<Link>, ShapeError> {
    let ends = strands
        .iter()
        .flat_map(|s| [s.curve.from_point(), s.curve.to_point()]);
    let mut joints = Joints::new(ends.collect())?;
    for end in joints.ends.ids() {
        let top = joints.top(end);
        let p = joints.ends[end];
        if (p - joints.ends[top]).len() > MOST_JOINED {
            return Err(Unclear.in_sketch(p));
        }
    }
    let mut links: Vec<Link> = Vec::with_capacity(strands.len());
    let mut known: HashMap<(Joint, Joint), Vec<usize>> = HashMap::new();
    for (i, s) in strands.iter().enumerate() {
        let from = joints.top(Joint::new(2 * i));
        let to = joints.top(Joint::new(2 * i + 1));
        if from == to && s.curve.length() <= 8.0 * MEET {
            continue;
        }
        let c = s.curve.pinned(joints.ends[from], joints.ends[to]);
        let others = known.entry((from.min(to), from.max(to))).or_default();
        step(1 + CURVES * others.len())?;
        let twin = others
            .iter()
            .rev()
            .find(|&&k| lies_along(links[k].curve, c));
        if let Some(&k) = twin {
            let l = &mut links[k];
            let on = l.curve.nearest(c.at(0.5));
            let is_same_way = l.curve.heading(on.t).dot(c.heading(0.5)) > 0.0;
            l.step += if is_same_way { s.step } else { -s.step };
            if l.member != s.member {
                l.member = None;
            }
            continue;
        }
        others.push(links.len());
        links.push(Link {
            curve: c,
            from,
            to,
            step: s.step,
            member: s.member,
        });
    }
    // opposite sides of the same line cancel out
    links.retain(|l| l.step != Winding::default());
    Ok(links)
}

/// Whether two pieces between the same points are the same way
fn lies_along(c: Curve, d: Curve) -> bool {
    [0.5f64, 0.25, 0.75]
        .iter()
        .all(|&t| c.nearest(d.at(t)).distance <= 2.0 * MEET)
}
