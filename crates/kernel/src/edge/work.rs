//! What takes the place of each edge, and the chains and sections that follow from it

use crate::edge::corner::{EdgeCorner, MixedId, PatchPlace};
use crate::edge::cut::{EdgeCut, Lean, ridge_over, tool_margin};
use crate::edge::error::Flaw;
use crate::edge::fit::{Touch, rolling_ball, walk_along};
use crate::edge::miter::MiterEnd;
use crate::edge::walk::{Crossing, CutPlane, FLAT_EDGE, TrailSpot};
use crate::ids::{Side, Table};
use crate::solid::Solid;
use crate::surface::beside::squared;
use crate::tolerance::{SPECK, Tolerance};
use crate::topology::angle_between;
use crate::trig::tan;
use crate::vector::{ORIGIN, V2, V3, v2};

/// The radius of a round at a share of the way along each edge
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilletStop {
    /// The share of the way, from 0 to 1
    pub share: f64,
    /// The radius there, in mm
    pub radius: f64,
}

/// What takes the place of one edge
#[derive(Clone, Debug)]
pub(super) enum EdgeShape {
    /// A round whose radius is given at rising shares of the way along the edge, from 0 to 1
    Round(Vec<FilletStop>),
    /// A flat that starts `left` and `right` of the edge, measured along both faces
    Flat { left: f64, right: f64 },
}

impl EdgeShape {
    /// A round with one radius everywhere
    pub(super) fn even(radius: f64) -> Self {
        Self::Round(vec![
            FilletStop { share: 0.0, radius },
            FilletStop { share: 1.0, radius },
        ])
    }

    /// The radius of a round that has the same one everywhere
    pub(super) fn even_radius(&self) -> Option<f64> {
        match self {
            Self::Round(stops) if stops.iter().all(|s| s.radius == stops[0].radius) => {
                Some(stops[0].radius)
            }
            _ => None,
        }
    }

    pub(super) fn is_round(&self) -> bool {
        matches!(self, Self::Round(_))
    }

    /// The same shape with the mean radius everywhere
    pub(super) fn evened(&self) -> Self {
        match self {
            Self::Flat { .. } => self.clone(),
            Self::Round(stops) => {
                let sum = stops.iter().fold(0.0, |sum, s| sum + s.radius);
                Self::even(sum / stops.len() as f64)
            }
        }
    }

    /// The largest radius or width
    fn widest(&self) -> f64 {
        match self {
            Self::Round(stops) => stops.iter().map(|s| s.radius).fold(0.0, f64::max),
            Self::Flat { left, right } => left.max(*right),
        }
    }
}

/// What takes the place of all edges of a piece of work
#[derive(Clone, Debug)]
pub(super) enum EdgeForm {
    /// The same for each of them
    All(EdgeShape),
    /// Rounds with a radius for each chosen side of a triangle, or none where only the sides beside
    /// it tell
    Each(Table<Side, Option<f64>>),
}

/// Whether the solid bulges at an edge, so that the work takes material away, or not
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Turn {
    Outer,
    Inner,
}

impl Turn {
    /// The turn of an edge from the sine that [`Solid::edge_bulge`] gives
    pub(super) fn of(bulge: f64) -> Self {
        if bulge > 0.0 {
            Self::Outer
        } else {
            Self::Inner
        }
    }

    /// 1 for an outer edge and -1 for an inner one
    pub(super) fn sign(self) -> f64 {
        match self {
            Self::Outer => 1.0,
            Self::Inner => -1.0,
        }
    }
}

/// Edges in a row
#[derive(Clone, Debug)]
pub(super) struct EdgeChain {
    pub(super) sides: Vec<Side>,
    pub(super) is_closed: bool,
    pub(super) turn: Turn,
    /// How far along the chain each corner is, from 0 to 1
    pub(super) share: Vec<f64>,
    /// The miter where it starts
    pub(super) low: Option<MiterEnd>,
    /// The miter where it ends
    pub(super) high: Option<MiterEnd>,
}

/// The sides that arrive at a corner of a chain and leave it
#[derive(Clone, Copy, Debug)]
pub(super) struct Passing {
    pub(super) into: Side,
    pub(super) out: Side,
}

impl EdgeChain {
    pub(super) fn beside(&self, at: usize) -> Passing {
        let n = self.sides.len();
        Passing {
            into: self.sides[(at + n - 1) % n],
            out: self.sides[at % n],
        }
    }

    pub(super) fn first(&self) -> Side {
        self.sides[0]
    }

    pub(super) fn last(&self) -> Side {
        self.sides[self.sides.len() - 1]
    }

    /// The sides that leave both ends along the chain
    pub(super) fn ends(&self, s: &Solid) -> [Side; 2] {
        [self.first(), s.pair()[self.last()]]
    }
}

/// A solid with the sides that are to be worked on
#[derive(Clone, Copy)]
pub(super) struct EdgeWork<'a> {
    pub(super) solid: &'a Solid,
    /// Both sides of every chosen edge
    pub(super) chosen: &'a Table<Side, bool>,
    /// Only the side of each with the first face on its left
    pub(super) leads: &'a Table<Side, bool>,
    pub(super) form: &'a EdgeForm,
    pub(super) tolerance: Tolerance,
    /// Corners where outer and inner edges meet, which every step of the work has to know as they
    /// were at first
    pub(super) mixed: &'a Table<MixedId, EdgeCorner>,
    /// Each round gets at least this many facets
    pub(super) least: usize,
}

/// The work along one chain, which is one smooth edge and has one shape
pub(super) struct ChainWork<'a> {
    pub(super) solid: &'a Solid,
    chosen: &'a Table<Side, bool>,
    pub(super) shape: EdgeShape,
    pub(super) tolerance: Tolerance,
    pub(super) least: usize,
}

/// How a chain ends
#[derive(Clone, Copy, Debug)]
pub(super) enum ChainEnd {
    /// Past the end by this vector, where there is nothing to work on any more
    Beyond(V3),
    /// In the plane with this normal, where a wall stops the tool or the solid ends
    Flush(V3),
    /// At a corner patch
    Patch(PatchPlace),
    /// At a miter, and the way to it from the last section in mm
    Miter(f64),
}

/// Points of two neighboring sections that are closer than this are one point
pub(super) fn weld(tolerance: Tolerance) -> f64 {
    0.5 * tolerance.chord
}

impl<'a> EdgeWork<'a> {
    /// The work along edges that get this shape
    pub(super) fn with_shape(self, shape: EdgeShape) -> ChainWork<'a> {
        ChainWork {
            solid: self.solid,
            chosen: self.chosen,
            shape,
            tolerance: self.tolerance,
            least: self.least,
        }
    }

    /// The work along one chain
    ///
    /// Sides without a radius are those that an earlier round left between two parts of the edge
    pub(super) fn of_chain(self, c: &EdgeChain) -> Result<ChainWork<'a>, Flaw> {
        let radii = match self.form {
            EdgeForm::All(shape) => return Ok(self.with_shape(shape.clone())),
            EdgeForm::Each(radii) => radii,
        };
        let mut known = c.sides.iter().filter_map(|&h| radii[h]);
        let own = known.next().ok_or(Flaw::BadEdge)?;
        if known.any(|r| r != own) {
            return Err(Flaw::BadEdge);
        }
        Ok(self.with_shape(EdgeShape::even(own)))
    }

    /// The radius with which each edge arrives at the corner that these sides leave. `None` for
    /// flats
    pub(super) fn radii_at(self, sides: &[Side]) -> Result<Option<Vec<f64>>, Flaw> {
        match self.form {
            EdgeForm::All(EdgeShape::Flat { .. }) => Ok(None),
            // with several, the corner is at another share of the way along each edge
            EdgeForm::All(shape) => {
                let r = shape.even_radius().ok_or(Flaw::BadEdge)?;
                Ok(Some(vec![r; sides.len()]))
            }
            EdgeForm::Each(radii) => sides
                .iter()
                .map(|&k| self.edge_from(k).into_iter().find_map(|h| radii[h]))
                .map(|r| r.ok_or(Flaw::BadEdge))
                .collect::<Result<_, _>>()
                .map(Some),
        }
    }

    /// The largest radius or width of the work
    pub(super) fn widest(self) -> f64 {
        match self.form {
            EdgeForm::All(shape) => shape.widest(),
            EdgeForm::Each(radii) => radii.iter().flatten().copied().fold(0.0, f64::max),
        }
    }

    /// The number of chosen edges at the start of a side
    pub(super) fn degree(self, h: Side) -> usize {
        let n = self.solid.fan(h).filter(|&k| self.chosen[k]).count();
        let at = self.solid.corner(h);
        // the edges at a mixed corner are not all chosen in one step
        if n == 2 && self.mixed.iter().any(|c| (c.center - at).len() < SPECK) {
            3
        } else {
            n
        }
    }

    /// The other chosen side at the start of `back`, if there is one
    fn next_after(self, back: Side) -> Option<Side> {
        self.solid
            .fan(back)
            .filter(|&o| o != back && self.chosen[o])
            .last()
    }

    /// The sides of the chosen edge that leaves a corner with side `h`, up to the next corner
    pub(super) fn edge_from(self, h: Side) -> Vec<Side> {
        let mut out = vec![h];
        let mut last = h;
        loop {
            let back = self.solid.pair()[last];
            if self.degree(back) != 2 {
                return out;
            }
            match self.next_after(back) {
                Some(next) if next != h && next != last => {
                    out.push(next);
                    last = next;
                }
                _ => return out,
            }
        }
    }

    /// Links chosen sides into chains. They end at corners with one or more than two chosen edges
    pub(super) fn chains(self) -> Result<Vec<EdgeChain>, Flaw> {
        let s = self.solid;
        let mut used = Table::filled(s.corners().len(), false);
        let mut out = Vec::new();
        // first from the corners, and then what is left are closed rings
        for is_closed in [false, true] {
            for h in s.corners().ids() {
                if !self.chosen[h] || used[h] || !is_closed && self.degree(h) == 2 {
                    continue;
                }
                let mut sides = Vec::new();
                let mut length = vec![0.0];
                let mut whole = 0.0;
                let mut k = h;
                loop {
                    let bulge = s.edge_bulge(k);
                    if bulge * s.edge_bulge(h) <= 0.0 || bulge.abs() < FLAT_EDGE {
                        return Err(Flaw::BadEdge);
                    }
                    sides.push(k);
                    whole += (s.corner(k.after()) - s.corner(k)).len();
                    length.push(whole);
                    used[k] = true;
                    let back = s.pair()[k];
                    used[back] = true;
                    if self.degree(back) != 2 {
                        break;
                    }
                    let next = self.next_after(back).unwrap_or(back);
                    if used[next] {
                        break;
                    }
                    k = next;
                }
                if self.runs_back(&sides, is_closed)? {
                    sides = sides.iter().rev().map(|&h| s.pair()[h]).collect();
                    length = length.iter().rev().map(|l| whole - l).collect();
                }
                let whole = length[length.len() - 1];
                out.push(EdgeChain {
                    sides,
                    is_closed,
                    turn: Turn::of(s.edge_bulge(h)),
                    share: length.iter().map(|l| l / whole).collect(),
                    low: None,
                    high: None,
                });
            }
        }
        Ok(out)
    }

    /// Whether a chain has to be turned around: to bring the first face to its left, or to run
    /// towards greater x, then y, then z
    fn runs_back(self, sides: &[Side], is_closed: bool) -> Result<bool, Flaw> {
        if let EdgeForm::All(EdgeShape::Flat { left, right }) = self.form {
            if left == right {
                return Ok(false);
            }
            let ahead = sides.iter().filter(|&&h| self.leads[h]).count();
            if ahead != 0 && ahead != sides.len() {
                return Err(Flaw::BadEdge);
            }
            return Ok(ahead == 0);
        }
        if is_closed {
            return Ok(false);
        }
        let way = self.solid.corner(sides[sides.len() - 1].after()) - self.solid.corner(sides[0]);
        let first = [way.x, way.y, way.z].into_iter().find(|d| d.abs() > 1e-6);
        Ok(first.is_some_and(|d| d < 0.0))
    }

    /// Finds out what the tool meets behind the end of a chain. `h` leaves the end along the chain
    pub(super) fn chain_end(self, h: Side, cut: &EdgeCut, turn: Turn) -> Result<ChainEnd, Flaw> {
        let s = self.solid;
        let on = s.along(h) * -1.0;
        // leave out the two faces of the edge itself
        let fan: Vec<Side> = s.fan(h).collect();
        let mut low = 0;
        while low + 1 < fan.len() && s.runs_on(fan[low + 1]) {
            low += 1;
        }
        let mut high = fan.len() - 1;
        while high > low + 1 && s.runs_on(fan[high]) {
            high -= 1;
        }
        let mut wall: Option<V3> = None;
        let mut is_open = false;
        let mut farthest: f64 = 0.0;
        for &k in fan.get(low + 1..high).unwrap_or_default() {
            let n = s.unit_normal(k);
            let slope = n.dot(on);
            if slope.abs() < 0.02 {
                continue;
            }
            if slope * turn.sign() < 0.0 {
                // a tool can end in one flat face only
                if wall.is_some_and(|other| other.dot(n) < 1.0 - 1e-6) {
                    return Err(Flaw::BadEdge);
                }
                wall = Some(n);
            } else {
                is_open = true;
                for p in [cut.left, cut.right, cut.left_out, cut.right_out, cut.ridge] {
                    farthest = farthest.max(-(p.dot(n) / slope));
                }
            }
        }
        match (wall, is_open) {
            (Some(n), false) => Ok(ChainEnd::Flush(n)),
            (None, true) if farthest <= 20.0 * (cut.left.len() + cut.right.len()) => {
                Ok(ChainEnd::Beyond(on * (farthest + tool_margin(cut.width()))))
            }
            _ => Err(Flaw::BadEdge),
        }
    }
}

/// Sides that follow each other along one edge
pub(crate) struct SideRow {
    pub(crate) sides: Vec<Side>,
    pub(crate) is_closed: bool,
}

/// Links marked sides into rows. `None` where outward and inward edges meet in one
///
/// Rows end at corners with one or more than two marked edges
pub(crate) fn edge_rows(s: &Solid, marked: &Table<Side, bool>) -> Option<Vec<SideRow>> {
    let work = EdgeWork {
        solid: s,
        chosen: marked,
        leads: marked,
        form: &EdgeForm::All(EdgeShape::Flat {
            left: 1.0,
            right: 1.0,
        }),
        tolerance: Tolerance::STANDARD,
        mixed: &Table::new(),
        least: 1,
    };
    let rows = work.chains().ok()?.into_iter();
    Some(
        rows.map(|c| SideRow {
            sides: c.sides,
            is_closed: c.is_closed,
        })
        .collect(),
    )
}

/// Where on a side a section stands: a share of the way along the side, and along the whole chain
#[derive(Clone, Copy, Debug)]
pub(super) struct OnSide {
    pub(super) side: Side,
    pub(super) way: f64,
    pub(super) share: f64,
}

/// The planes of a section: the direction of its edge, and that of the section itself
struct Stance {
    /// The side whose faces tell how wide the round gets
    side: Side,
    along: V3,
    plane: CutPlane,
    share: f64,
}

impl ChainWork<'_> {
    /// The same work with the mean radius everywhere
    pub(super) fn with_even_radius(&self) -> Self {
        ChainWork {
            shape: self.shape.evened(),
            ..*self
        }
    }

    pub(super) fn weld(&self) -> f64 {
        weld(self.tolerance)
    }

    /// The section at a corner of a chain, square to `n`
    pub(super) fn cut_at(&self, c: &EdgeChain, at: usize, n: V3) -> Result<EdgeCut, Flaw> {
        let Passing { into, out } = c.beside(at);
        let plane = CutPlane::new(self.solid.corner(out), n);
        let trails = self.leave(into, out, plane);
        let stance = Stance {
            side: into,
            along: n,
            plane,
            share: c.share[at],
        };
        self.solve_cut(stance, trails)
    }

    /// The section halfway around a sharp corner of a chain
    pub(super) fn cut_in_corner(&self, c: &EdgeChain, at: usize) -> Result<EdgeCut, Flaw> {
        let s = self.solid;
        let Passing { into, out } = c.beside(at);
        let halfway = s.along(into) + s.along(out);
        // a chain that turns straight back has no plane halfway around
        if halfway.len() < 0.02 {
            return Err(Flaw::BadEdge);
        }
        let plane = CutPlane::new(s.corner(out), halfway.unit());
        let trails = self.leave(into, out, plane);
        let from = |side| {
            let stance = Stance {
                side,
                along: s.along(side),
                plane,
                share: c.share[at],
            };
            self.solve_cut(stance, trails)
        };
        let first = from(into)?;
        // both sides have to arrive at the same section
        let second = from(out)?;
        let slack = self
            .tolerance
            .chord
            .min(0.02 * (first.left.len() + first.right.len()));
        let ([a, b], [p, q]) = (first.contacts(), second.contacts());
        if (a - p).len() > slack || (b - q).len() > slack {
            return Err(Flaw::BadEdge);
        }
        Ok(first)
    }

    /// Where a section enters the faces on both sides of a corner
    fn leave(&self, into: Side, out: Side, plane: CutPlane) -> [Option<TrailSpot>; 2] {
        let s = self.solid;
        let right = s.sector(s.pair()[into], s.pair()[out]);
        [
            s.leave_corner(&s.sector(out, into), plane, Crossing::Falling),
            s.leave_corner(&right, plane, Crossing::Rising),
        ]
    }

    /// The section part of the way along a side and square to `n`
    pub(super) fn cut_on(&self, on: OnSide, n: V3) -> Result<EdgeCut, Flaw> {
        let s = self.solid;
        let h = on.side;
        let at = s.corner(h) * (1.0 - on.way) + s.corner(h.after()) * on.way;
        let plane = CutPlane::new(at, n);
        let trails = [h, s.pair()[h]].map(|h| Some(s.leave_side(h, plane)));
        let stance = Stance {
            side: h,
            along: n,
            plane,
            share: on.share,
        };
        self.solve_cut(stance, trails)
    }

    /// The section where an open chain begins or ends
    pub(super) fn cut_at_end(&self, c: &EdgeChain, is_last: bool, n: V3) -> Result<EdgeCut, Flaw> {
        let (side, share, at) = if is_last {
            let h = c.last();
            (h, c.share[c.sides.len()], h.after())
        } else {
            (c.first(), c.share[0], c.first())
        };
        // at the end itself a face may stop short of the section, so take it from the middle of the
        // side, or from where a face that gets narrower along it still has room
        let mut own = Err(Flaw::TooLarge);
        for way in [0.5, 0.25, 0.75, 0.1, 0.9, 0.02, 0.98] {
            own = self.cut_on(OnSide { side, way, share }, n);
            if !matches!(own, Err(Flaw::TooLarge)) {
                break;
            }
        }
        Ok(EdgeCut {
            at: self.solid.corner(at),
            ..own?
        })
    }

    fn solve_cut(&self, stance: Stance, trails: [Option<TrailSpot>; 2]) -> Result<EdgeCut, Flaw> {
        let Stance {
            side,
            along,
            plane,
            share,
        } = stance;
        let s = self.solid;
        let at = plane.at;
        let (reach, radius) = match &self.shape {
            EdgeShape::Round(stops) => {
                let r = radius_at(stops, share);
                let turn = angle_between(s.unit_normal(side), s.unit_normal(s.pair()[side]));
                // on flat faces the ball touches at the radius times the tangent of half the turn
                (3.0 * r * tan(turn / 2.0) + 2.0 * r, r)
            }
            EdgeShape::Flat { left, right } => (left.max(*right) * 1.5, 0.0),
        };
        let stretch = 1.0 / along.dot(plane.normal);
        let [a, b] = trails.map(|first| s.trail(first, plane, reach * stretch, self.chosen));
        let (&[_, a1, ..], &[_, b1, ..]) = (&a[..], &b[..]) else {
            return Err(Flaw::TooLarge);
        };
        // both trails, slid into the plane square to the edge
        let x = squared(a1 - at, along).unit();
        let y = along.cross(x);
        let flat = |v: V3| v2(v.dot(x), v.dot(y));
        let place = |v: V2| x * v.x + y * v.y;
        let [row, other] =
            [a, b].map(|trail| trail.iter().map(|&p| flat(p - at)).collect::<Vec<V2>>());
        let touch = match &self.shape {
            EdgeShape::Round(_) => rolling_ball(&row, &other, radius),
            EdgeShape::Flat { left, right } => walk_along(&row, *left)
                .zip(walk_along(&other, *right))
                .map(|(a, b)| Touch {
                    a,
                    b,
                    center: v2(0.0, 0.0),
                }),
        };
        let touch = touch.ok_or(Flaw::TooLarge)?;
        let (left, right, center) = (place(touch.a), place(touch.b), place(touch.center));
        let inner = if radius == 0.0 { left + right } else { center };
        let z = squared(b1 - at, along).unit();
        // in a narrow crotch the faces can bend so far that the ball lies on the other side of
        // where they start
        let is_narrow = x.dot(z) > 0.0;
        let na = away_from(x, along, if is_narrow { z } else { inner });
        let nb = away_from(z, along, if is_narrow { x } else { inner });
        // where a face bulges between edge and contact, the tool has to clear the bulge
        let bulge = bulge_over(&row, touch.a, flat(na)).max(bulge_over(&other, touch.b, flat(nb)));
        let margin = tool_margin(left.len().max(right.len())) + 1.5 * bulge;
        Ok(EdgeCut {
            at,
            along,
            plane: plane.normal,
            left,
            right,
            center,
            radius,
            left_out: left + na * margin,
            right_out: right + nb * margin,
            ridge: ridge_over(na, nb, margin),
            lean: Lean::Slid,
            beside: ORIGIN,
        })
    }
}

/// The direction square to the edge and to a face, on the side away from the ball
fn away_from(face: V3, along: V3, inner: V3) -> V3 {
    let n = along.cross(face).unit();
    if n.dot(inner) > 0.0 { n * -1.0 } else { n }
}

/// How far a trail rises above the straight line to its contact, in the direction `up`
fn bulge_over(points: &[V2], contact: V2, up: V2) -> f64 {
    points
        .iter()
        .take_while(|p| p.len() < contact.len())
        .map(|p| p.dot(up) - contact.dot(up) * p.len() / contact.len())
        .fold(0.0, f64::max)
}

pub(super) fn radius_at(stops: &[FilletStop], share: f64) -> f64 {
    stops
        .windows(2)
        .find(|pair| share <= pair[1].share)
        .map(|pair| {
            let (a, b) = (pair[0], pair[1]);
            let t = ((share - a.share) / (b.share - a.share)).clamp(0.0, 1.0);
            a.radius + (b.radius - a.radius) * t
        })
        .unwrap_or(stops[stops.len() - 1].radius)
}
