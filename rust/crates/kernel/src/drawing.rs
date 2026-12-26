//! Several separate areas in one sketch

mod gather;
mod mix;
pub(crate) mod offset;
mod seen;
mod sort;
#[cfg(test)]
mod tests;
mod thin;
mod widths;

use crate::affine::Affine2;
use crate::bounds::{Bounds, Bounds2};
use crate::budget::{CURVES, Limit, step};
use crate::curve::{Curve, MEET};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{NoCorner, Nothing, SelfCrossing, Unclear},
};
use crate::fold::PLACE;
use crate::ids::Id;
use crate::path::{Corner, CornerCut, Loop};
use crate::profile::{FacetCounts, Faceted, Profile, count_points, facets_apart, loops_meet};
use crate::region::{Region, check_apart};
use crate::side::PointSide;
use crate::tolerance::{JOIN, Tolerance, is_off};
use crate::tree::BoxTree;
use crate::vector::V2;

use gather::gather_profiles;
use mix::{Contact, Member, Mix, Strand, Winding, check_drawn, mix_strands};
pub use offset::CornerJoin;
pub(crate) use seen::SeenLine;
pub use sort::FillRule;
pub use widths::{DrawingWidths, WidthAt};

/// One or more separate profiles in one sketch. No two of them touch, and it is never empty
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    profiles: Vec<Profile>,
}

impl From<Profile> for Drawing {
    /// A drawing of a single profile
    fn from(p: Profile) -> Self {
        Self { profiles: vec![p] }
    }
}

/// The outlines of a drawing as the first operand and those of all others as the second
fn strands_of(d: &Drawing, others: &[&Drawing]) -> Vec<Strand> {
    let rest = others.iter().enumerate().flat_map(|(i, other)| {
        let member = Some(Member::new(i));
        let strands = other.loops().flat_map(|l| l.strands(Winding::SECOND));
        strands.map(move |s| Strand { member, ..s })
    });
    d.loops()
        .flat_map(|l| l.strands(Winding::FIRST))
        .chain(rest)
        .collect()
}

/// A curve of a drawing, with the first curve and the number of curves of its loop
struct Homed {
    curve: Curve,
    first: usize,
    count: usize,
}

impl Drawing {
    /// Everything that at least one loop goes around, for outlines that overlap or cross themselves
    ///
    /// The winding number decides, so a loop inside another one is a hole if it runs the other way.
    /// Fonts and SVG files describe their outlines like this
    pub fn filled(loops: &[Loop]) -> Result<Self, ShapeError> {
        let strands: Vec<Strand> = loops
            .iter()
            .flat_map(|l| l.strands(Winding::FIRST))
            .collect();
        Self::from_mix(&strands, Mix::Join, Contact::Refuse)
    }

    fn from_mix(strands: &[Strand], mix: Mix, contact: Contact) -> Result<Self, ShapeError> {
        Self::checked(gather_profiles(mix_strands(strands, mix, contact)?)?)
    }

    fn mixed(&self, others: &[&Self], mix: Mix) -> Result<Self, ShapeError> {
        Self::from_mix(&strands_of(self, others), mix, Contact::Refuse)
    }

    /// Everything in either drawing. Lines stay lines and arcs stay arcs
    ///
    /// Fails with `Touching` where parts meet in a point, as no printer can make that
    pub fn join(&self, other: &Self) -> Result<Self, ShapeError> {
        self.mixed(&[other], Mix::Join)
    }

    /// What is left of a drawing without the other
    pub fn cut(&self, other: &Self) -> Result<Self, ShapeError> {
        self.mixed(&[other], Mix::Cut)
    }

    /// Everything in both drawings
    pub fn common(&self, other: &Self) -> Result<Self, ShapeError> {
        self.mixed(&[other], Mix::Common)
    }

    /// Everything in any of the drawings, in one step
    ///
    /// One drawing comes back unchanged, and none at all fails with `Nothing`. The outlines can come
    /// in another order than after one join after the other. Gaps of about
    /// 0.00003 mm and less can close in one and stay in the other. Only the whole must not
    /// touch itself in a point, so this also joins what would do so on the way
    pub fn join_all(drawings: &[&Self]) -> Result<Self, ShapeError> {
        match drawings {
            [] => Err(Nothing.into()),
            &[one] => Ok(one.clone()),
            [first, rest @ ..] => first.mixed(rest, Mix::Join),
        }
    }

    /// What is left of a drawing without all the others, in one step
    ///
    /// No others leave it unchanged. It differs from one cut after the other as `join_all` does
    pub fn cut_all(&self, others: &[&Self]) -> Result<Self, ShapeError> {
        if others.is_empty() {
            return Ok(self.clone());
        }
        self.mixed(others, Mix::Cut)
    }

    /// The same areas with more holes, each of them inside the material of one area
    ///
    /// Unlike a cut, this never opens an outline, lets two holes run together or makes an area of its
    /// own. A hole that would do so fails with `SelfCrossing` or `StrayHole`. All other curves stay as
    /// they are, and the direction of the holes does not matter
    pub fn with_holes(&self, holes: &[Loop]) -> Result<Self, ShapeError> {
        if holes.is_empty() {
            return Ok(self.clone());
        }
        let bounds: Vec<_> = self.profiles.iter().map(Profile::bounds).collect();
        let mut found: Vec<Vec<Loop>> = vec![Vec::new(); self.profiles.len()];
        for hole in holes {
            let home = self.hole_home(hole, &bounds)?;
            found[home].push(hole.clone());
        }
        let holed = |(p, new): (&Profile, Vec<Loop>)| {
            if new.is_empty() {
                return Ok(p.clone());
            }
            let old = p.loops()[1..].iter().cloned();
            Profile::with_holes(p.loops()[0].clone(), old.chain(new).collect())
        };
        let profiles = self.profiles.iter().zip(found).map(holed);
        Self::checked(profiles.collect::<Result<_, _>>()?)
    }

    /// The profile that contains a start of the hole, or a crossing if every start is outside
    fn hole_home(&self, hole: &Loop, bounds: &[Bounds2]) -> Result<usize, ShapeError> {
        let room = hole.bounds();
        let mut nearby = Vec::new();
        for (i, (profile, bounds)) in self.profiles.iter().zip(bounds).enumerate() {
            step(1)?;
            if !bounds.comes_within(room, MEET) {
                continue;
            }
            nearby.push(profile);
            let curves: usize = profile.loops().iter().map(|l| l.curves().len()).sum();
            for curve in hole.curves() {
                step(CURVES * curves)?;
                if profile.side_of(curve.from_point()) != PointSide::Outside {
                    return Ok(i);
                }
            }
        }

        for profile in nearby {
            let edges = profile.loops().iter().flat_map(Loop::curves);
            for &edge in edges {
                for &curve in hole.curves() {
                    step(CURVES)?;
                    if let Some(at) = curve.meeting(edge).points.first() {
                        return Err(SelfCrossing.in_sketch(curve.at(at.s)));
                    }
                }
            }
        }
        // A hole that lies in no area gets the usual refusal from the first profile.
        Ok(0)
    }

    /// Copies at several places, joined where they overlap
    pub fn copies(&self, places: &[Affine2]) -> Result<Self, ShapeError> {
        let curves: usize = self.loops().map(|l| l.curves().len()).sum();
        check_drawn(curves.saturating_mul(places.len()))?;
        let all: Vec<Self> = places
            .iter()
            .map(|&m| self.moved(m))
            .collect::<Result<_, _>>()?;
        Self::join_all(&all.iter().collect::<Vec<_>>())
    }

    /// A drawing of profiles that are known to stay apart
    pub(crate) fn of_profiles(profiles: Vec<Profile>) -> Self {
        Self { profiles }
    }

    /// Makes sure that the profiles stay apart, and that no edge lies on another one
    pub(crate) fn checked(profiles: Vec<Profile>) -> Result<Self, ShapeError> {
        if profiles.is_empty() {
            return Err(Nothing.into());
        }
        let d = Self { profiles };
        d.regions(Tolerance::STANDARD)?;
        match d.film_at()? {
            Some(p) => Err(Unclear.in_sketch(p)),
            None => Ok(d),
        }
    }

    /// Where the outline lies on another part of itself, from a corner on for at least `PLACE`
    ///
    /// Joining points tilts edges a little, so a strip only just thicker than `MEET` can close
    /// along its length. A file refuses its walls as a surface that lies on itself. Both sides of a
    /// sharp tip come as close over a shorter way
    fn film_at(&self) -> Result<Option<V2>, ShapeError> {
        let mut curves: Vec<Homed> = Vec::new();
        for l in self.loops() {
            let (first, count) = (curves.len(), l.curves().len());
            curves.extend(l.curves().iter().map(|&curve| Homed {
                curve,
                first,
                count,
            }));
        }
        let tree = BoxTree::new(curves.iter().map(|c| c.curve.bounds().flat()).collect());
        let mut stack = Vec::new();
        let mut near: Vec<u32> = Vec::new();
        for (i, home) in curves.iter().enumerate() {
            for is_ahead in [true, false] {
                let corner = if is_ahead {
                    home.curve.from_point()
                } else {
                    home.curve.to_point()
                };
                tree.around(corner, &mut stack, &mut near);
                step(1 + CURVES * near.len())?;
                // edges that begin or end in the corner are its own
                let is_beside = near.iter().any(|&k| {
                    let c = curves[k as usize].curve;
                    let is_own = (c.from_point() - corner).len() <= JOIN
                        || (c.to_point() - corner).len() <= JOIN;
                    !is_own && c.nearest(corner).distance <= MEET
                });
                if !is_beside {
                    continue;
                }
                let mut walked: Vec<usize> = Vec::new();
                let mut place: Option<V2> = None;
                for row in 0..home.count {
                    step(1)?;
                    let on = if is_ahead { row } else { home.count - row };
                    let k = home.first + (i - home.first + on) % home.count;
                    let c = if is_ahead {
                        curves[k].curve
                    } else {
                        curves[k].curve.reversed()
                    };
                    if let Some(p) = place {
                        // edges just ahead of the place are near it without lying on anything
                        if (c.from_point() - p).len() > 2.0 * MEET {
                            break;
                        }
                    } else if let Some(t) = c.way_out(corner, PLACE) {
                        place = Some(c.at(t));
                    }
                    walked.push(k);
                }
                let Some(p) = place else { continue };
                tree.around(p, &mut stack, &mut near);
                let lies_on = |&k: &u32| {
                    !walked.contains(&(k as usize))
                        && curves[k as usize].curve.nearest(p).distance <= MEET
                };
                if near.iter().any(lies_on) {
                    return Ok(Some(corner));
                }
            }
        }
        Ok(None)
    }

    /// The outlines as they become faces of a solid. Fails where facets of different profiles meet
    pub(crate) fn regions(&self, tolerance: Tolerance) -> Result<Vec<Region>, ShapeError> {
        let all = self.faceted(tolerance)?;
        Ok(all.into_iter().map(|f| f.shape).collect())
    }

    /// The same with the number of facets of each curve, which keep the profiles apart
    pub(crate) fn faceted(&self, tolerance: Tolerance) -> Result<Vec<Faceted>, ShapeError> {
        let facets: Vec<FacetCounts> = self.profiles.iter().map(|p| p.facets(tolerance)).collect();
        let loops: Vec<Loop> = self.loops().cloned().collect();
        facets_apart(
            || loops_meet(&loops),
            |times| self.faceted_with(&facets, times),
        )
    }

    fn faceted_with(
        &self,
        facets: &[FacetCounts],
        times: usize,
    ) -> Result<Vec<Faceted>, ShapeError> {
        let finer: Vec<FacetCounts> = self
            .profiles
            .iter()
            .zip(facets)
            .map(|(p, own)| p.finer(own, times))
            .collect();
        count_points(finer.iter().flatten().flatten().copied())?;
        let out: Vec<Faceted> = self
            .profiles
            .iter()
            .zip(finer)
            .map(|(p, facets)| {
                Ok(Faceted {
                    shape: p.region_with(&facets)?,
                    facets,
                })
            })
            .collect::<Result<_, ShapeError>>()?;
        if out.len() > 1 {
            let all = out.iter().flat_map(|f| f.shape.loops());
            let loops: Vec<Vec<V2>> = all.cloned().collect();
            check_apart(&loops)?;
        }
        Ok(out)
    }

    /// The separate profiles
    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    /// All loops of all profiles
    pub fn loops(&self) -> impl Iterator<Item = &Loop> {
        self.profiles.iter().flat_map(Profile::loops)
    }

    /// Exact area in mm²
    pub fn area(&self) -> f64 {
        self.profiles.iter().map(Profile::area).sum()
    }

    /// Length of all outlines and holes in mm
    pub fn edge_length(&self) -> f64 {
        self.loops().map(Loop::length).sum()
    }

    /// The smallest box along the sketch axes
    pub fn bounds(&self) -> Bounds2 {
        let first = self.profiles[0].bounds();
        self.profiles.iter().fold(first, |b, p| b.join(p.bounds()))
    }

    /// Whether a point lies in the material of any profile
    pub fn side_of(&self, at: V2) -> PointSide {
        self.profiles
            .iter()
            .map(|p| p.side_of(at))
            .find(|&side| side != PointSide::Outside)
            .unwrap_or(PointSide::Outside)
    }

    /// The smallest distance between the outlines of two drawings
    ///
    /// Zero when they overlap or touch. Outlines within 0.00002 mm of each other touch, as
    /// everywhere else. Fails only when the budget is used up
    pub fn distance(&self, other: &Self) -> Result<f64, Limit> {
        // outlines that do not meet lie inside or outside as a whole, but each of them for itself
        let is_covered = |d: &Self, by: &Self| {
            d.loops()
                .any(|l| by.side_of(l.curves()[0].at(0.0)) != PointSide::Outside)
        };
        if is_covered(other, self) || is_covered(self, other) {
            return Ok(0.0);
        }
        let others = other.loops().map(|l| l.curves().len()).sum();
        let mut best = f64::INFINITY;
        for a in self.loops().flat_map(Loop::curves) {
            for b in other.loops().flat_map(Loop::curves) {
                if a.bounds().comes_within(b.bounds(), best) {
                    step(CURVES)?;
                    best = best.min(a.gap(*b));
                }
            }
            step(others)?;
        }
        Ok(if best <= MEET { 0.0 } else { best })
    }

    /// Moves, turns, mirrors or stretches the drawing
    pub fn moved(&self, m: Affine2) -> Result<Self, ShapeError> {
        Self::checked(
            self.profiles
                .iter()
                .map(|p| p.moved(m))
                .collect::<Result<_, _>>()?,
        )
    }

    /// Moves the drawing so that the middle of its bounds lies at a point
    pub fn centered(&self, at: V2) -> Result<Self, ShapeError> {
        let by = at - self.bounds().center();
        self.moved(Affine2::shift(by.x, by.y))
    }

    /// Cuts the same way into every corner that `pick` accepts. A radius of 0 returns the drawing
    /// unchanged
    ///
    /// Fails when a corner needs more room than its edges have, and when `pick` accepts none
    pub fn cut_corners(
        &self,
        cut: CornerCut,
        pick: impl Fn(&Corner) -> bool,
    ) -> Result<Self, ShapeError> {
        if is_off(cut.radius()) {
            return Ok(self.clone());
        }
        let mut found = false;
        let mut profiles = Vec::with_capacity(self.profiles.len());
        for p in &self.profiles {
            let mut loops = Vec::with_capacity(p.loops().len());
            for (k, l) in p.loops().iter().enumerate() {
                let chosen = |i| l.corner(i, k > 0).is_some_and(|c| pick(&c)).then_some(cut);
                let cuts: Vec<Option<CornerCut>> = (0..l.curves().len()).map(chosen).collect();
                found |= cuts.iter().any(Option::is_some);
                loops.push(l.cut_at(&cuts)?);
            }
            let outline = loops.remove(0);
            profiles.push(Profile::with_holes(outline, loops)?);
        }
        if !found {
            return Err(NoCorner.into());
        }
        Self::checked(profiles)
    }
}

impl BoxTree {
    /// Every box that comes within `MEET` of a place, in place of what `near` held
    pub(crate) fn around(&self, p: V2, stack: &mut Vec<u32>, near: &mut Vec<u32>) {
        near.clear();
        self.collect(Bounds::point(p.at_height(0.0)).grown(MEET), stack, near);
    }
}

impl Curve {
    /// Where the curve first is this far from a place that its start is nearer to
    pub(crate) fn way_out(self, place: V2, distance: f64) -> Option<f64> {
        let is_out = |t: f64| (self.at(t) - place).len() >= distance;
        let step = |i: u32| f64::from(i) / 16.0;
        let first = (1..=16).find(|&i| is_out(step(i)))?;
        let (mut low, mut high) = (step(first - 1), step(first));
        for _ in 0..60 {
            let middle = 0.5 * (low + high);
            if is_out(middle) {
                high = middle
            } else {
                low = middle
            }
        }
        Some(high)
    }
}
