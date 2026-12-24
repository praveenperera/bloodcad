//! Smooth patches for corners that no ball fits

use std::f64::consts::PI;

use crate::edge::corner::{MixedId, Patch, planes_meet};
use crate::edge::cut::arc_share;
use crate::edge::error::Flaw;
use crate::edge::work::{EdgeForm, EdgeShape, EdgeWork, Turn};
use crate::ids::Side;
use crate::plane::Direction;
use crate::surface::beside::squared;
use crate::tolerance::SPECK;
use crate::topology::angle_between;
use crate::trig::{cos, sin, tan};
use crate::vector::{ORIGIN, V2, V3, v2};

/// How far from its edge each round at a corner of flat faces touches them
pub(super) fn contact_widths(normals: &[V3], radii: &[f64]) -> Vec<f64> {
    let n = normals.len();
    (0..n)
        .map(|i| radii[i] * tan(angle_between(normals[i], normals[(i + n - 1) % n]) / 2.0))
        .collect()
}

/// How far from a corner of flat faces each round has to stop for those beside it, from their
/// widths on the faces
///
/// `least` is the share of the largest width that all of them keep
pub(super) fn set_backs(along: &[V3], normals: &[V3], wide: &[f64], least: f64) -> Vec<f64> {
    let n = along.len();
    let most = wide.iter().copied().fold(0.0, f64::max);
    let mut set = vec![least * most; n];
    // two rounds touch the face between them along lines that cross. Neither may go on beyond that
    // place
    for i in 0..n {
        let next = (i + 1) % n;
        let sin = normals[i].dot(along[i].cross(along[next]));
        let cos = along[i].dot(along[next]);
        // edges that go on straight, or turn away from the face, do not come near each other on it
        if sin < 1e-6 {
            continue;
        }
        set[i] = set[i].max((wide[next] + wide[i] * cos) / sin);
        set[next] = set[next].max((wide[i] + wide[next] * cos) / sin);
    }
    set
}

/// The course of one side of a patch
#[derive(Clone, Copy, Debug)]
enum SkinCourse {
    /// Around `center` from `start` to `end`, both seen from there
    Arc {
        center: V3,
        start: V3,
        end: V3,
        radius: f64,
    },
    Line {
        from: V3,
        to: V3,
    },
    /// A quarter of an ellipse that starts towards `tip` and ends coming from there. At a right
    /// angle with sides of the same length it is a circle
    Bow {
        from: V3,
        tip: V3,
        to: V3,
    },
}

/// One side of a patch that has no map yet
#[derive(Clone, Copy, Debug)]
pub(super) struct SkinBorder {
    course: SkinCourse,
    /// The way across the middle of this side into the patch, of length 1
    into: V3,
}

impl SkinBorder {
    /// A side along a round, given by its center and the ways from there to both ends
    pub(super) fn round(center: V3, [start, end]: [V3; 2], radius: f64, into: V3) -> Self {
        Self {
            course: SkinCourse::Arc {
                center,
                start,
                end,
                radius,
            },
            into,
        }
    }

    /// The side of the patch on the face with this normal between two rounds, which touch it along
    /// lines in the directions `along` and `next`. The patch lies to the left of it
    pub(super) fn on_face(normal: V3, from: V3, along: V3, to: V3, next: V3) -> Self {
        let up = along.cross(next);
        // the place where both lines cross
        let tip = from + along * ((to - from).cross(next).dot(up) / up.dot(up).max(1e-9));
        let is_bow = up.len() > 1e-3 && (tip - from).len() > SPECK && (tip - to).len() > SPECK;
        Self {
            course: if is_bow {
                SkinCourse::Bow { from, tip, to }
            } else {
                SkinCourse::Line { from, to }
            },
            into: normal.cross(to - from).unit(),
        }
    }

    /// The point at a share of the way along the side
    pub(super) fn at(&self, share: f64) -> V3 {
        match self.course {
            SkinCourse::Arc {
                center,
                start,
                end,
                radius,
            } => center + arc_share(start, end, share, radius),
            SkinCourse::Line { from, to } => from + (to - from) * share,
            SkinCourse::Bow { from, tip, to } => {
                let angle = share * PI / 2.0;
                tip + (from - tip) * (1.0 - sin(angle)) + (to - tip) * (1.0 - cos(angle))
            }
        }
    }
}

/// One side of a patch. In the flat map of the patch it is a line
#[derive(Clone, Copy, Debug)]
struct SkinSide {
    from: V2,
    to: V2,
    /// Its way into the patch is in mm for each unit on the map
    border: SkinBorder,
}

impl SkinSide {
    /// The way into the patch at a share of the way along the side
    fn inward_at(&self, share: f64) -> V3 {
        let into = self.border.into;
        let SkinCourse::Bow { from, tip, to } = self.border.course else {
            return into;
        };
        let angle = share * PI / 2.0;
        let way = (tip - from) * cos(angle) + (to - tip) * sin(angle);
        // square to the bow and in the plane of both, turned like the one in the middle
        let up = (tip - from).cross(to - tip);
        let across = way.cross(up).unit();
        across
            * if across.dot(into) < 0.0 {
                -into.len()
            } else {
                into.len()
            }
    }

    /// The place on the map that is a share of the way along the side, and then a share of the way
    /// from the middle of the map to there
    fn on_map(&self, along: f64, out: f64) -> V2 {
        (self.from + (self.to - self.from) * along) * out
    }
}

/// A smooth surface between arcs and lines, which it leaves in a direction given for each
#[derive(Clone, Debug)]
pub(super) struct CornerSkin {
    sides: Vec<SkinSide>,
}

/// How far the direction at a side holds, as a share of the way to where all of them come together
///
/// 0.45 gives three equal rounds at the corner of a block almost exactly a ball. Unequal ones need
/// more, or the middle of the patch comes out flat and bends hard at its sides
const SKIN_HOLD: f64 = 0.6;

/// How far a patch may stand out of a face that cuts it off, as a share of the widest radius, or of
/// ten times the thinnest. The crease that this leaves has about 5 degrees
const SKIN_OUT: f64 = 0.003;

/// The faces around a corner that no patch may stand out of
pub(super) struct SkinRoom {
    pub(super) corner: V3,
    /// The ways out of the faces beside each edge
    pub(super) outs: Vec<V3>,
    pub(super) radii: Vec<f64>,
    pub(super) facets: usize,
}

impl CornerSkin {
    /// The patch between these sides
    pub(super) fn new(borders: &[SkinBorder]) -> Result<Self, Flaw> {
        Self::holding(borders, SKIN_HOLD)
    }

    /// The patch between these sides that stays inside of the faces around it
    ///
    /// Where a thin round stands between wide ones, the patch can swing out through a face, which
    /// would cut it off at a crease. With less hold it stays closer to its sides
    pub(super) fn within(borders: &[SkinBorder], room: &SkinRoom) -> Result<Self, Flaw> {
        let widest = room.radii.iter().copied().fold(0.0, f64::max);
        let thinnest = room.radii.iter().copied().fold(f64::INFINITY, f64::min);
        let most = SKIN_OUT * widest.min(10.0 * thinnest);
        let mut hold = SKIN_HOLD;
        let mut skin = Self::holding(borders, hold)?;
        while skin.stands_out(room, most) {
            hold *= 0.75;
            if hold < 0.05 {
                return Err(Flaw::TooLarge);
            }
            skin = Self::holding(borders, hold)?;
        }
        Ok(skin)
    }

    fn holding(borders: &[SkinBorder], hold: f64) -> Result<Self, Flaw> {
        let n = borders.len();
        let length: Vec<f64> = borders
            .iter()
            .map(|k| (k.at(1.0) - k.at(0.0)).len())
            .collect();
        let whole = length.iter().fold(0.0, |sum, l| sum + l);
        // the corners of the map lie on a circle, farther apart where a side is longer
        let share: Vec<f64> = length
            .iter()
            .map(|l| (l + 0.25 * whole / n as f64) / (1.25 * whole) * 2.0 * PI)
            .collect();
        // the point that is nearest to all lines from the middle of a side into the patch
        let mut rows = [ORIGIN; 3];
        let mut sum = ORIGIN;
        let middles: Vec<V3> = borders.iter().map(|k| k.at(0.5)).collect();
        for (border, &middle) in borders.iter().zip(&middles) {
            let axes = [Direction::X, Direction::Y, Direction::Z];
            for (row, axis) in rows.iter_mut().zip(axes) {
                *row = *row + squared(axis.vector(), border.into);
            }
            sum = sum + squared(middle - middles[0], border.into);
        }
        let [x, y, z] = rows;
        let heart = planes_meet([(x, sum.x), (y, sum.y), (z, sum.z)]).ok_or(Flaw::BadEdge)?;
        let heart = middles[0] + heart;
        let mut turned = 0.0;
        let mut sides = Vec::with_capacity(n);
        for (i, border) in borders.iter().enumerate() {
            let on_circle = |angle: f64| v2(cos(angle), sin(angle));
            let from = on_circle(turned);
            turned += share[i];
            let to = if i + 1 == n {
                v2(1.0, 0.0)
            } else {
                on_circle(turned)
            };
            let reach = (heart - middles[i]).dot(border.into).max(0.1 * length[i]);
            let into = border.into * (hold * reach / cos(share[i] / 2.0).max(0.05));
            sides.push(SkinSide {
                from,
                to,
                border: SkinBorder { into, ..*border },
            });
        }
        Ok(Self { sides })
    }

    /// How many sides the patch has
    pub(super) fn side_count(&self) -> usize {
        self.sides.len()
    }

    /// The place on the map at step `k` of `j` along a side, on ring `j` of `facets` around the
    /// middle
    pub(super) fn on_map(&self, side: usize, (j, k): (usize, usize), facets: usize) -> V2 {
        self.sides[side].on_map(k as f64 / j as f64, j as f64 / facets as f64)
    }

    /// The place on the map after `k` of `facets` steps from the middle to the start of a side
    pub(super) fn towards_corner(&self, side: usize, k: usize, facets: usize) -> V2 {
        self.sides[side].from * (k as f64 / facets as f64)
    }

    /// The point of the patch for a point inside of the map
    ///
    /// Each side alone gives a surface that goes on straight. The nearer the point is to a side,
    /// the more its surface counts, so that at the side itself only that one is left, with its
    /// direction
    fn place(&self, p: V2) -> V3 {
        let n = self.sides.len();
        let ways: Vec<V2> = self
            .sides
            .iter()
            .map(|k| (k.to - k.from) * (1.0 / (k.to - k.from).len()))
            .collect();
        let gaps: Vec<f64> = self
            .sides
            .iter()
            .zip(&ways)
            .map(|(k, way)| way.cross(p - k.from))
            .collect();
        let mut sum = ORIGIN;
        let mut weights = 0.0;
        for (i, side) in self.sides.iter().enumerate() {
            let (before, next) = ((i + n - 1) % n, (i + 1) % n);
            let low = gaps[before] / ways[before].cross(ways[i]).abs();
            let high = gaps[next] / ways[i].cross(ways[next]).abs();
            let weight = 1.0 / (gaps[i] * gaps[i]);
            let share = low / (low + high);
            sum = sum + (side.border.at(share) + side.inward_at(share) * gaps[i]) * weight;
            weights += weight;
        }
        sum * (1.0 / weights)
    }

    /// The point that is `extra` in front of the patch
    pub(super) fn place_over(&self, p: V2, extra: f64) -> V3 {
        let at = self.place(p);
        if extra == 0.0 {
            at
        } else {
            at + self.out_at(p) * extra
        }
    }

    /// Whether the patch goes through one of the faces around its corner by `most`
    fn stands_out(&self, room: &SkinRoom, most: f64) -> bool {
        (0..self.sides.len()).any(|side| {
            (1..room.facets).any(|j| {
                (0..j).any(|k| {
                    let from = self.place(self.on_map(side, (j, k), room.facets)) - room.corner;
                    room.outs.iter().any(|&n| from.dot(n) > most)
                })
            })
        })
    }

    /// The direction square to the patch, out of the material
    fn out_at(&self, p: V2) -> V3 {
        let step = 1e-4;
        let along = |d: V2| self.place(p + d) - self.place(p - d);
        along(v2(step, 0.0)).cross(along(v2(0.0, step))).unit()
    }
}

impl EdgeWork<'_> {
    /// The mixed corner and its edge that a side runs along, away from the corner
    ///
    /// A filling may have covered the corner and the start of the edge
    pub(super) fn mixed_end(self, h: Side) -> Option<(MixedId, usize)> {
        let turn = Turn::of(self.solid.edge_bulge(h));
        self.mixed.numbered().find_map(|(corner, m)| {
            let Patch::Free { turns, .. } = &m.patch else {
                return None;
            };
            let edge = m.cuts.iter().zip(turns).position(|(cut, &own)| {
                if own != turn || self.solid.along(h).dot(cut.along) < 1.0 - 1e-9 {
                    return false;
                }
                let from = self.solid.corner(h) - m.center;
                let far = from.dot(cut.along);
                squared(from, cut.along).len() < SPECK
                    && far > -SPECK
                    && far < (cut.at - m.center).len()
            })?;
            Some((corner, edge))
        })
    }

    /// Facets that are enough for each of the chosen edges, seen between the faces right beside it
    pub(super) fn most_facets(self) -> usize {
        let s = self.solid;
        let radius = self.widest();
        s.pair()
            .numbered()
            .filter(|&(h, &other)| self.chosen[h] && h <= other)
            .map(|(h, &other)| {
                let turn = angle_between(s.unit_normal(h), s.unit_normal(other));
                self.tolerance.facets(radius, turn)
            })
            .fold(1, usize::max)
    }

    /// Whether the sections of two edges that leave the same corner meet in the plane half way
    /// between them
    ///
    /// This holds only if they have the same radius, and the faces that they do not share lean the
    /// same way. Otherwise their rounds or flats cross in a line that is in no such plane
    pub(super) fn meets_halfway(self, h: Side, k: Side) -> bool {
        let s = self.solid;
        match self.form {
            EdgeForm::Each(radii) => {
                if let (Some(a), Some(b)) = (radii[h], radii[k])
                    && a != b
                {
                    return false;
                }
            }
            // stops count along the whole chain, so it stays in one piece
            EdgeForm::All(shape @ EdgeShape::Round(_)) if shape.even_radius().is_none() => {
                return true;
            }
            EdgeForm::All(_) => {}
        }
        for (a, b) in [(h, k), (k, h)] {
            let other = |h: Side| s.unit_normal(s.pair()[h]);
            // the shared face lies to the left of `a` and to the right of `b`
            let up = s.unit_normal(a);
            if (up - other(b)).len() > 1e-6 {
                continue;
            }
            return (up.dot(other(a)) - up.dot(s.unit_normal(b))).abs() < 1e-6;
        }
        true
    }
}
