//! Edges that a flat or conical cut took off

use crate::ids::Table;
use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::tolerance::Tolerance;
use crate::topology::{EdgeKind, FaceId};
use crate::vector::V3;

use super::rims::{ConeEnds, FaceRim};
use super::rounds::middle_way;
use super::{FeatureKind, Find, Search};
use crate::order::by_key;

/// A cone wider than this part of its radius is a shape of its own and no chamfer
const CONE_WIDTH: f64 = 0.35;

/// A face that cuts an edge off
#[derive(Clone, Copy, Debug)]
struct CutStrip {
    width: f64,
    /// Whether it fills a corner
    inner: bool,
    /// Whether it can be a chamfer by itself. A wide cone is only one as the corner between two
    /// others
    alone: bool,
}

impl Search<'_, '_> {
    fn chamfer_of(&self, f: FaceId) -> Option<CutStrip> {
        // between two free curves it is a part of them, such as the tip of a gear tooth
        let is_sharp = |r: &&FaceRim| {
            !r.smooth && (10.0..=80.0).contains(&r.turn) && !self.rims.surface(r.other).is_free()
        };
        let sharp: Vec<&FaceRim> = self.rims.of(f).iter().filter(is_sharp).collect();
        match self.rims.surface(f) {
            Surface::Cone { axis, degrees, .. } => self.conical_strip(f, axis, degrees, &sharp),
            Surface::Flat { outward, .. } => self.flat_strip(f, outward, &sharp),
            _ => None,
        }
    }

    fn conical_strip(
        &self,
        f: FaceId,
        axis: Axis,
        degrees: f64,
        sharp: &[&FaceRim],
    ) -> Option<CutStrip> {
        let ConeEnds { small, large } = self.rims.cone_ends(f, axis, degrees);
        let (across, up) = (large.out - small.out, large.along - small.along);
        let width = (across * across + up * up).sqrt();
        // a conical strip narrower than chord sag cannot be told from facet mismatch on a rim
        if width < Tolerance::STANDARD.chord || up <= 0.0 {
            return None;
        }
        let (mut at_small, mut at_large) = (None, None);
        for r in sharp {
            let path = self.rims.edge(r).points();
            let along = axis.view(path[path.len() / 2]).along;
            if along - small.along < 0.2 * up {
                at_small = Some(r.convex);
            }
            if large.along - along < 0.2 * up {
                at_large = Some(r.convex);
            }
        }
        let (one, two) = (at_small?, at_large?);
        (one == two).then_some(CutStrip {
            width,
            inner: !one,
            alone: width <= CONE_WIDTH * large.out,
        })
    }

    fn flat_strip(&self, f: FaceId, outward: Direction, sharp: &[&FaceRim]) -> Option<CutStrip> {
        let mut sides: Vec<(&FaceRim, V3)> = sharp
            .iter()
            .filter_map(|&r| match self.rims.edge(r).kind() {
                EdgeKind::Straight { along } => Some((r, along.vector())),
                _ => None,
            })
            .collect();
        let key = |r: &FaceRim| (-self.rims.length(r), r.edge);
        sides.sort_by(|a, b| by_key(&key(a.0), &key(b.0)));
        let &[(a, along), (b, other), ..] = &sides[..] else {
            return None;
        };
        if a.convex != b.convex
            || a.other == b.other
            || along.dot(other).abs() < 0.9999
            || a.turn + b.turn > 130.0
        {
            return None;
        }
        let across = outward.vector().cross(along).unit();
        let start = |r: &FaceRim| self.rims.edge(r).points()[0];
        let width = (start(b) - start(a)).dot(across).abs();
        let length = self.rims.length(a);
        // a side of a prism is as wide as its neighbors, and a chamfer is a small cut between large
        // faces
        let area = self.rims.face(f).area();
        if width < 1e-3 || width > length || area > 1.5 * width * length {
            return None;
        }
        for r in [a, b] {
            let Surface::Flat {
                outward: theirs, ..
            } = self.rims.surface(r.other)
            else {
                continue;
            };
            let line = Axis {
                through: start(r),
                direction: Direction::of_unit(theirs.vector().cross(along).unit()),
            };
            if self.t().reach_along(&[r.other], line).size() < 1.5 * width {
                return None;
            }
        }
        Some(CutStrip {
            width,
            inner: !a.convex,
            alone: true,
        })
    }

    pub(super) fn add_chamfers(&mut self) {
        let ids = self.t().faces().ids();
        let strip = |f: FaceId| self.chamfer_of(f).filter(|_| self.is_free(f));
        let cuts: Table<FaceId, Option<CutStrip>> = ids.clone().map(strip).collect();
        let mut seen = Table::filled(cuts.len(), false);
        for f in ids {
            let Some(CutStrip {
                width,
                inner,
                alone: true,
            }) = cuts[f]
            else {
                continue;
            };
            if seen[f] {
                continue;
            }
            seen[f] = true;
            // around a rounded corner the flat pieces go on in a cone
            let mut chain = vec![f];
            let mut next = 0;
            while next < chain.len() {
                for r in self.rims.of(chain[next]) {
                    let Some(theirs) = cuts[r.other] else {
                        continue;
                    };
                    let is_other =
                        theirs.inner != inner || (theirs.width - width).abs() > 1e-3 + 0.01 * width;
                    if r.smooth && !seen[r.other] && !is_other {
                        seen[r.other] = true;
                        chain.push(r.other);
                    }
                }
                next += 1;
            }
            let area = |f: FaceId| self.rims.face(f).area();
            let mut best = f;
            let mut length = 0.0;
            for &c in &chain {
                length += area(c) / width;
                if area(c) > 1.001 * area(best) {
                    best = c;
                }
            }
            let (at, axis) = self.strip_place(best);
            self.add(Find {
                kind: FeatureKind::Chamfer {
                    width,
                    inner,
                    length,
                },
                at,
                axis: axis.filter(|_| chain.len() == 1),
                faces: chain,
            });
        }
    }

    /// A place in the middle of a chamfer, and the way that it runs or turns around
    fn strip_place(&self, f: FaceId) -> (V3, Option<Direction>) {
        let face = self.rims.face(f);
        if let Surface::Cone { axis, degrees, .. } = face.surface() {
            let ConeEnds { small, large } = self.rims.cone_ends(f, axis, degrees);
            let out = middle_way(axis, face.center(), large.out);
            let at =
                axis.at((small.along + large.along) / 2.0) + out * ((small.out + large.out) / 2.0);
            return (at, Some(axis.direction.upward()));
        }
        let mut along = None;
        let mut most = 0.0;
        for r in self.rims.of(f) {
            let e = self.rims.edge(r);
            if let EdgeKind::Straight { along: way } = e.kind()
                && e.length() > most
            {
                most = e.length();
                along = Some(way.upward());
            }
        }
        (face.center(), along)
    }
}
