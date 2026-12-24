//! Parts of a drawing that are too thin

use std::f64::consts::PI;

use super::gather::gather_profiles;
use super::mix::{Contact, Mix, mix_strands};
use super::offset::{CornerJoin, OFFSET_FIT};
use super::{Drawing, strands_of};
use crate::bounds::Bounds2;
use crate::curve::{Curve, MEET};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{BadSize, Nothing, SelfCrossing, Touching},
};
use crate::path::Loop;
use crate::profile::loops_meeting;
use crate::tolerance::{MOST_DRAWN, REACH};
use crate::tree::{BoxTree, TreeKind};
use crate::trig::cos;
use crate::vector::V2;

/// How much a stroke may be thinner than asked for, in mm. One of exactly that width passes
const THIN_SLACK: f64 = 1e-3;

/// The tip of every corner is thin. Only corners sharper than this count, in degrees
const THIN_CORNER: f64 = 30.0;

/// Arcs that turn by less than this from one to the next belong to the same disc, in radians
const DISC_CORNER: f64 = 0.01;

impl Drawing {
    /// What is left of a drawing without the other, with every separate part on its own
    ///
    /// [`Drawing::cut`] fails with `Touching` where two parts meet in a point, as they make no
    /// solid together. Here each part is a drawing of its own. A part that runs around a hole and
    /// meets itself in a point ends 0.001 mm before it. Empty when nothing is left
    pub fn cut_parts(&self, other: &Self) -> Result<Vec<Self>, ShapeError> {
        let strands = strands_of(self, std::slice::from_ref(other));
        let loops = match mix_strands(&strands, Mix::Cut, Contact::Part) {
            Err(e) if e.kind == Nothing => return Ok(Vec::new()),
            made => made?,
        };
        match gather_profiles(loops.clone()) {
            Err(e) if e.kind == SelfCrossing => {
                let at = loops_meeting(&loops, true)?;
                Err(Touching.in_sketch(at.unwrap_or(loops[0].curves()[0].from_point())))
            }
            made => Ok(made?.into_iter().map(Self::from).collect()),
        }
    }

    /// The parts of a drawing that are thinner than `width`, such as strokes that a printer leaves
    /// out
    ///
    /// No disc of that width fits into them. The rounding of corners does not count, unless the
    /// corner is sharper than 30 degrees. Strokes up to 0.001 mm thinner than `width` pass. Curves
    /// become arcs within 0.0001 mm. Empty when every stroke is wide enough
    pub fn thin_parts(&self, width: f64) -> Result<Vec<Self>, ShapeError> {
        let is_usable = (10.0 * THIN_SLACK..=REACH).contains(&width);
        if !is_usable {
            return Err(BadSize.into());
        }
        // the offset follows arcs exactly, so what is left lies between edges and not beside a
        // fitted curve
        let own = self.as_arcs(OFFSET_FIT, MOST_DRAWN)?;
        let far = (width - THIN_SLACK) / 2.0;
        let wide = match own.offset(-far, CornerJoin::Round) {
            Err(e) if e.kind == Nothing => {
                return Ok(own.profiles.into_iter().map(Self::from).collect());
            }
            small => small?.offset(far, CornerJoin::Round)?,
        };
        let (rim, cut) = (Edges::new(&own), Edges::new(&wide));
        let mut parts = own.cut_parts(&wide)?;
        parts.retain(|part| part.is_thin(&rim, &cut));
        Ok(parts)
    }

    /// Whether no disc gets through this part of `rim`, the outline of the whole, that `cut` leaves
    /// over
    ///
    /// A disc cannot pass where the part touches the rim in two places, or where the discs on both
    /// sides leave a corner between them. The tip of a corner touches the rim in one place, and so
    /// does the end of a stroke, where the rim turns back
    fn is_thin(&self, rim: &Edges, cut: &Edges) -> bool {
        let mut places = 0;
        let mut ways: Vec<V2> = Vec::new();
        for l in self.loops() {
            let n = l.curves().len();
            let known: Vec<(usize, Origin)> = l
                .curves()
                .iter()
                .enumerate()
                .filter_map(|(k, &c)| Some((k, origin(c, rim, cut)?)))
                .collect();
            for (j, &(k, from)) in known.iter().enumerate() {
                let (next, after) = known[(j + 1) % known.len()];
                match (from, after) {
                    (Origin::Rim, _) => {
                        let c = l.curves()[k];
                        ways.extend([0.0f64, 0.25, 0.5, 0.75, 1.0].map(|t| c.heading(t)));
                        places += usize::from(after == Origin::Disc);
                    }
                    (Origin::Disc, Origin::Disc) if next == (k + 1) % n => {
                        let a = l.curves()[k].heading(1.0);
                        let b = l.curves()[next].heading(0.0);
                        if a.dot(b) < 0.0 || a.cross(b).abs() > DISC_CORNER {
                            return true;
                        }
                    }
                    (Origin::Disc, _) => {}
                }
            }
            // a loop that is all rim
            if !known.is_empty() && known.iter().all(|&(_, from)| from == Origin::Rim) {
                places += 1;
            }
        }
        let least = -cos(THIN_CORNER * PI / 180.0);
        places > 1 || ways.iter().any(|a| ways.iter().any(|&b| a.dot(b) < least))
    }
}

/// What an edge of a leftover part is a piece of
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    /// The outline of the whole
    Rim,
    /// The edge of a disc that fits
    Disc,
}

/// Where an edge comes from. Beside a corner that is nearly straight nobody can tell
fn origin(c: Curve, rim: &Edges, cut: &Edges) -> Option<Origin> {
    let farthest = |edges: &Edges| {
        [0.25f64, 0.5, 0.75]
            .iter()
            .fold(0.0, |far: f64, &t| far.max(edges.gap(c.at(t))))
    };
    let (near, far) = (farthest(rim), farthest(cut));
    if near.max(far) <= 10.0 * MEET {
        None
    } else if near < far {
        Some(Origin::Rim)
    } else {
        Some(Origin::Disc)
    }
}

/// All edges of a drawing in a tree
struct Edges {
    curves: Vec<Curve>,
    tree: BoxTree,
}

impl Edges {
    fn new(d: &Drawing) -> Self {
        let curves: Vec<Curve> = d.loops().flat_map(Loop::curves).copied().collect();
        let tree = BoxTree::new(curves.iter().map(|c| c.bounds().flat()).collect());
        Self { curves, tree }
    }

    /// The distance from a point to the nearest edge
    fn gap(&self, p: V2) -> f64 {
        let at = Bounds2::around(p).flat();
        let mut near = f64::INFINITY;
        let mut stack = vec![0u32];
        while let Some(i) = stack.pop() {
            let node = &self.tree.nodes[i as usize];
            if node.bounds.gap2(at) >= near * near {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    for &k in &self.tree.order[TreeKind::leaf(first, count)] {
                        let k = k as usize;
                        if self.tree.boxes[k].gap2(at) < near * near {
                            near = near.min(self.curves[k].nearest(p).distance);
                        }
                    }
                }
                TreeKind::Branch { right } => {
                    let gap = |k: u32| self.tree.nodes[k as usize].bounds.gap2(at);
                    // the closer half first, as it can rule out the other one
                    if gap(i + 1) <= gap(right) {
                        stack.extend([right, i + 1]);
                    } else {
                        stack.extend([i + 1, right]);
                    }
                }
            }
        }
        near
    }
}
