//! Moves the edges of a drawing outward or inward

use super::Drawing;
use super::mix::{Contact, Mix, Strand, Winding, check_drawn};
use super::sort::FillRule;
use crate::curve::{Curve, MEET};
use crate::error::{
    Excess, ShapeError,
    ShapeErrorKind::{BadSize, OutOfReach, TooManyPoints, Unclear},
};
use crate::path::{Loop, Path, circle_arc};
use crate::tolerance::{JOIN, REACH, is_off};
use crate::vector::V2;

/// How an offset goes around a corner
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CornerJoin {
    /// An arc around the corner
    #[default]
    Round,
    /// A straight cut
    Bevel,
    /// Both edges carry on until they meet, or a straight cut when that is over four offsets away
    Miter,
}

/// Splines and ellipses follow arcs within this distance before they are offset, in mm
pub(crate) const OFFSET_FIT: f64 = 1e-4;

/// Rows of edges that lead no farther than this are left out where an offset fails with them, in mm
const SHORT_STEP: f64 = 4.0 * MEET;

/// On which side of the way along an edge its band lies
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hand {
    /// On the side of the material, for an inset
    Left,
    /// Away from the material, for growth
    Right,
}

impl Hand {
    fn sign(self) -> f64 {
        match self {
            Self::Left => 1.0,
            Self::Right => -1.0,
        }
    }

    /// The outline of the band, which has its inside on the left
    fn band(self) -> Winding {
        match self {
            Self::Left => Winding::SECOND,
            Self::Right => -Winding::SECOND,
        }
    }
}

impl Drawing {
    /// Moves all edges outward by `distance`, or inward when negative. Holes shrink when outlines
    /// grow
    ///
    /// Parts may join, split or vanish on the way. Lines give lines and circles give arcs. Other
    /// curves become smooth chains of arcs that stay within 0.0001 mm. Where steps shorter than
    /// that would make the offset fail, it leaves them out. A distance of 0 returns the drawing
    /// unchanged
    pub fn offset(&self, distance: f64, join: CornerJoin) -> Result<Self, ShapeError> {
        let is_in_reach = distance.abs() <= REACH;
        if !is_in_reach {
            return Err(OutOfReach.into());
        }
        if is_off(distance) {
            return Ok(self.clone());
        }
        if distance.abs() <= MEET {
            return Err(BadSize.into());
        }
        let loops = self
            .loops()
            .map(|l| arcs_of(l, OFFSET_FIT))
            .collect::<Result<Vec<_>, _>>()?;
        match offset_loops(&loops, distance, join) {
            // the ends around a step not much longer than `MEET` can form a row where each is close
            // to the next one, but the first is not close to the last. The offset cannot show such
            // a step anyway
            Err(e) if e.kind == Unclear => {
                let plain: Vec<Vec<Curve>> = loops.iter().map(|l| without_steps(l)).collect();
                if plain == loops {
                    return Err(e);
                }
                offset_loops(&plain, distance, join)
            }
            decided => decided,
        }
    }

    /// The same drawing out of lines and circular arcs only, which follow the curves within `fit`
    /// mm
    ///
    /// Ellipses and Beziers become arcs that run smoothly into each other. Fails with
    /// `TooManyPoints` when the drawing would need more than `most` lines and arcs, as machines
    /// that read them can have a limit
    pub fn as_arcs(&self, fit: f64, most: usize) -> Result<Self, ShapeError> {
        let is_usable = (MEET..=REACH).contains(&fit);
        if !is_usable {
            return Err(BadSize.into());
        }
        let mut loops: Vec<Loop> = Vec::new();
        let mut count = 0;
        for l in self.loops() {
            let curves = arcs_of(l, fit)?;
            count += curves.len();
            check_drawn(count)?;
            loops.push(Path::from_curves(&curves)?.close()?);
        }
        if count > most {
            return Err(TooManyPoints(Excess { count, most }).into());
        }
        // arcs may leave the curves by `fit`, which has to be too little for loops to meet
        Self::from_loops(&loops, FillRule::EvenOdd)
    }
}

fn arcs_of(l: &Loop, fit: f64) -> Result<Vec<Curve>, ShapeError> {
    let mut out = Vec::with_capacity(l.curves().len());
    for c in l.curves() {
        out.extend(c.as_arcs(fit)?);
        check_drawn(out.len())?;
    }
    Ok(out)
}

fn offset_loops(
    loops: &[Vec<Curve>],
    distance: f64,
    join: CornerJoin,
) -> Result<Drawing, ShapeError> {
    // material is on the left, so growth goes to the right
    let (hand, mix) = if distance > 0.0 {
        (Hand::Right, Mix::Join)
    } else {
        (Hand::Left, Mix::Cut)
    };
    let mut bands = Bands {
        width: distance.abs(),
        hand,
        join,
        strands: Vec::new(),
    };
    for edges in loops {
        bands.add(edges);
    }
    let is_in_reach = |s: &Strand| s.curve.if_in_reach().is_some();
    if !bands.strands.iter().all(is_in_reach) {
        return Err(OutOfReach.into());
    }
    Drawing::from_mix(&bands.strands, mix, Contact::Refuse)
}

/// A loop of lines and round arcs without its short steps. The edge before a step goes on to the
/// end of it
///
/// Every edge goes on once at most, and no farther than `SHORT_STEP`. So a curve of nothing but
/// short edges keeps its shape
fn without_steps(edges: &[Curve]) -> Vec<Curve> {
    let n = edges.len();
    let Some(first) = edges.iter().position(|c| c.length() > SHORT_STEP) else {
        return edges.to_vec();
    };
    let mut kept = Vec::with_capacity(n);
    let mut k = 0;
    while k < n {
        let mut edge = edges[(first + k) % n];
        let from = edge.to_point();
        k += 1;
        // the longest row of short edges from here
        let row = (k..n)
            .map(|k| edges[(first + k) % n])
            .take_while(|c| c.length() <= SHORT_STEP && (c.to_point() - from).len() <= SHORT_STEP);
        let ends: Vec<V2> = row.map(Curve::to_point).collect();
        if let Some(longer) = ends.last().and_then(|&to| ending_at(edge, to))
            && longer.length() > MEET
        {
            edge = longer;
            k += ends.len();
        }
        kept.push(edge);
    }
    kept
}

/// The line or round arc from the same start to another end close by
fn ending_at(c: Curve, to: V2) -> Option<Curve> {
    match c {
        Curve::Line { from, .. } => Some(Curve::Line { from, to }),
        Curve::Arc { from, .. } => Curve::arc_through(from, c.at(0.5), to).ok(),
        Curve::Bezier { .. } => None,
    }
}

/// The far side of the strip along an edge
#[derive(Clone, Copy)]
enum FarSide {
    Along(Curve),
    /// Beyond the center of an arc a strip would turn inside out, and other strips reach there
    /// anyway. So this one ends in the center
    AtCenter(V2),
}

/// One edge with its strip
#[derive(Clone, Copy)]
struct OffsetEdge {
    curve: Curve,
    far: FarSide,
    /// The shifted start
    p: V2,
    /// The shifted end
    q: V2,
}

impl OffsetEdge {
    fn new(curve: Curve, width: f64, hand: Hand) -> Self {
        let by = |t: f64| curve.heading(t).left() * (hand.sign() * width);
        let p = curve.from_point() + by(0.0);
        let q = curve.to_point() + by(1.0);
        let far = match curve {
            Curve::Arc {
                center,
                u,
                v,
                start,
                sweep,
                ..
            } => {
                let r = u.len();
                let bends_in = (u.cross(v) * sweep > 0.0) == (hand == Hand::Left);
                let wide = if bends_in { r - width } else { r + width };
                if wide <= MEET {
                    FarSide::AtCenter(center)
                } else {
                    FarSide::Along(Curve::Arc {
                        from: p,
                        to: q,
                        center,
                        u: u * (wide / r),
                        v: v * (wide / r),
                        start,
                        sweep,
                    })
                }
            }
            Curve::Line { .. } | Curve::Bezier { .. } => {
                FarSide::Along(Curve::Line { from: p, to: q })
            }
        };
        Self { curve, far, p, q }
    }

    /// Where the strip ends on its far side
    fn far_end(self) -> V2 {
        match self.far {
            FarSide::Along(_) => self.q,
            FarSide::AtCenter(center) => center,
        }
    }

    /// Where the strip starts on its far side
    fn far_start(self) -> V2 {
        match self.far {
            FarSide::Along(_) => self.p,
            FarSide::AtCenter(center) => center,
        }
    }

    fn has_far_side(self) -> bool {
        matches!(self.far, FarSide::Along(_))
    }
}

/// The edges as the first operand, and bands beside them as the second
struct Bands {
    width: f64,
    hand: Hand,
    join: CornerJoin,
    strands: Vec<Strand>,
}

impl Bands {
    fn line(&mut self, from: V2, to: V2, step: Winding) {
        if (from - to).len() > JOIN {
            self.strands.push(Strand {
                curve: Curve::Line { from, to },
                step,
            });
        }
    }

    /// Adds a loop and its band
    ///
    /// The band consists of a strip along every edge and a wedge at every corner that opens towards
    /// it, each with its inside on the left. Sides that two of them share cancel out and are left
    /// away
    fn add(&mut self, edges: &[Curve]) {
        let into = self.hand.band();
        let all: Vec<OffsetEdge> = edges
            .iter()
            .map(|&c| OffsetEdge::new(c, self.width, self.hand))
            .collect();
        for (i, &e) in all.iter().enumerate() {
            self.strands.push(Strand {
                curve: e.curve,
                step: Winding::FIRST + into,
            });
            if let FarSide::Along(curve) = e.far {
                self.strands.push(Strand { curve, step: -into });
            }
            let f = all[(i + 1) % all.len()];
            let corner = e.curve.to_point();
            let is_smooth = (e.q - f.p).len() <= JOIN;
            let opens = corner_turn(e.curve, f.curve) * self.hand.sign() < 0.0 && !is_smooth;
            // the end of this strip and the start of the next one
            let ends = e.has_far_side();
            let starts = f.has_far_side();
            if !(ends && (opens || is_smooth && starts)) {
                self.line(corner, e.far_end(), into);
            }
            if !(starts && (opens || is_smooth && ends)) {
                self.line(f.far_start(), corner, into);
            }
            if opens {
                if !ends {
                    self.line(corner, e.q, -into);
                }
                if !starts {
                    self.line(f.p, corner, -into);
                }
                self.wedge(e, f, corner);
            }
        }
    }

    /// The far side of the wedge between two strips
    fn wedge(&mut self, e: OffsetEdge, f: OffsetEdge, corner: V2) {
        let step = -self.hand.band();
        match self.join {
            CornerJoin::Round => self.strands.push(Strand {
                curve: circle_arc(e.q, f.p, corner, self.hand == Hand::Left),
                step,
            }),
            CornerJoin::Bevel => self.line(e.q, f.p, step),
            CornerJoin::Miter => match miter_tip(e.curve.heading(1.0), f.curve.heading(0.0)) {
                Some(tip) => {
                    let at = corner + tip * (self.hand.sign() * self.width);
                    self.line(e.q, at, step);
                    self.line(at, f.p, step);
                }
                None => self.line(e.q, f.p, step),
            },
        }
    }
}

/// Where the lines to the left of a corner at the origin meet, both at distance one. `None` when
/// that is over four away
pub(crate) fn miter_tip(before: V2, after: V2) -> Option<V2> {
    let (a, b) = (before.left(), after.left());
    let middle = a.dot(b);
    if middle <= -1.0 + 1e-9 {
        return None;
    }
    // the tip is 1 / cos of half the turn away
    let tip = (a + b) * (1.0 / (1.0 + middle));
    // corners at the limit may not change their kind from one distance to the next
    (tip.len() <= 4.0 + JOIN).then_some(tip)
}

/// Positive where the way from one edge into the next turns left, and negative where it turns right
pub(crate) fn corner_turn(c: Curve, d: Curve) -> f64 {
    let h = c.heading(1.0);
    let turn = h.cross(d.heading(0.0));
    if turn.abs() > 1e-2 || h.dot(d.heading(0.0)) > 0.0 {
        return turn;
    }
    // the way turns back on itself. Joined points can tilt an edge by more than such a turn, so the
    // side on which the next edge leaves decides
    let r = 0.1 * c.length().min(d.length());
    h.cross(d.at(r / d.length()) - c.at(1.0 - r / c.length()))
}
