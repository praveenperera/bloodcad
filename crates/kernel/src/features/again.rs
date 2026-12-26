//! Round holes that close and are drilled again, with another radius or at another place
//!
//! The rim of a hole in a round wall gets other corners when the hole changes, so its faces cannot
//! just move

use std::f64::consts::{PI, TAU};

use crate::affine::Affine;
use crate::faces::FaceNumber;
use crate::faces::names::face_areas;
use crate::ids::{Table, Triangle};
use crate::machining::DrillHead;
use crate::order::by_size;
use crate::plane::{Axis, Plane};
use crate::primitive::{RingOptions, RoundOptions, cone, cylinder, sphere};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{SPECK, Tolerance};
use crate::topology::{FaceId, Topology};
use crate::trig::{cos, sin, tan};
use crate::vector::{V3, v3};

use super::Feature;
use super::edit::EditError;
use super::kinds::{FeatureKind, HoleEnd};

/// How many lines around a drill tell where it meets a wall. One more runs in its middle
const LINES: usize = 48;

/// The turn of the first line, which meets no ridge by chance
const FIRST_TURN: f64 = 0.0123;

/// Two holes with axes this close are on one line, in mm
pub(super) const ONE_LINE: f64 = 1e-3;

/// The floor of a hole that a drill or a mill can make again
#[derive(Clone, Copy, Debug, PartialEq)]
enum Floor {
    /// None, the hole goes through a wall
    Open,
    Flat,
    Pointed {
        degrees: f64,
    },
    Ball,
}

/// A round hole that was found, as a drill can make it again
#[derive(Clone, Copy, Debug)]
pub(super) struct FoundHole {
    axis: Axis,
    radius: f64,
    depth: f64,
    head: DrillHead,
    floor: Floor,
}

/// Where a line goes through the surface of a solid
#[derive(Clone, Copy, Debug)]
struct Crossing {
    /// How far along the line
    place: f64,
    /// Whether it enters the material there
    into: bool,
    triangle: Triangle,
}

/// Where a line enters a wall and leaves it again, and the places of the crossings before and after
#[derive(Clone, Copy, Debug)]
struct DrillLine {
    enter: Crossing,
    leave: Crossing,
    before: f64,
    next: f64,
}

/// Where the lines of a drill leave a wall: the last of these places, and the first at which
/// something else comes
#[derive(Clone, Copy, Debug)]
struct FarSide {
    last: f64,
    next: f64,
}

impl FarSide {
    const NONE: Self = Self {
        last: f64::NEG_INFINITY,
        next: f64::INFINITY,
    };

    fn add(&mut self, place: f64, next: f64) {
        self.last = self.last.max(place);
        self.next = self.next.min(next);
    }

    /// How far a drill goes to be 1 mm beyond the wall on all lines, or halfway to what comes next
    fn beyond(self) -> Option<f64> {
        (self.next > self.last).then(|| self.last + (0.5 * (self.next - self.last)).min(1.0))
    }
}

/// The faces that a hole starts in and those that it ends in
pub(super) struct HoleEnds<I> {
    pub(super) mouth: Table<I, bool>,
    pub(super) end: Table<I, bool>,
}

impl HoleEnds<FaceNumber> {
    /// Whether a face number is marked. One that an earlier hole added is not
    fn is_marked(faces: &Table<FaceNumber, bool>, number: FaceNumber) -> bool {
        faces.get(number).copied().unwrap_or(false)
    }

    fn has(&self, number: FaceNumber) -> bool {
        Self::is_marked(&self.mouth, number) || Self::is_marked(&self.end, number)
    }
}

impl FoundHole {
    /// None for another feature, and for a hole that is closed by something that no tool makes, or
    /// that goes on in one with a size of its own
    pub(super) fn of(feature: &Feature) -> Option<Self> {
        let FeatureKind::Hole {
            radius,
            depth,
            mouth,
            floor,
        } = feature.kind()
        else {
            return None;
        };
        let head = match mouth {
            HoleEnd::Open => DrillHead::Plain,
            HoleEnd::Counterbore { radius, depth } => DrillHead::Counterbore { radius, depth },
            HoleEnd::Countersink { radius, degrees } => DrillHead::Countersink { radius, degrees },
            _ => return None,
        };
        let floor = match floor {
            HoleEnd::Open => Floor::Open,
            HoleEnd::Flat => Floor::Flat,
            HoleEnd::Pointed { degrees } => Floor::Pointed { degrees },
            HoleEnd::Ball => Floor::Ball,
            _ => return None,
        };
        let axis = Axis {
            through: feature.at(),
            direction: feature.axis()?,
        };
        Some(Self {
            axis,
            radius,
            depth,
            head,
            floor,
        })
    }

    /// The hole with its mouth at another place
    pub(super) fn moved_by(self, by: V3) -> Self {
        let axis = Axis {
            through: self.axis.through + by,
            ..self.axis
        };
        Self { axis, ..self }
    }

    /// Whether a way does not just run along the axis
    pub(super) fn lies_across(&self, way: V3) -> bool {
        way.cross(self.axis.direction.vector()).len() > SPECK
    }

    pub(super) fn with_radius(self, radius: f64) -> Self {
        Self { radius, ..self }
    }

    pub(super) fn is_in_line_with(&self, other: &Self) -> bool {
        self.axis.is_near(other.axis, ONE_LINE)
    }

    /// The radius of the head and how deep it goes. Those of the hole and 0 for a plain one
    fn head(&self) -> (f64, f64) {
        match self.head {
            DrillHead::Plain => (self.radius, 0.0),
            DrillHead::Counterbore { radius, depth } => (radius, depth),
            DrillHead::Countersink { radius, degrees } => {
                (radius, (radius - self.radius) / tan(degrees * PI / 360.0))
            }
        }
    }

    /// How far the floor goes on below the depth of the hole
    fn tip(&self) -> f64 {
        match self.floor {
            Floor::Open | Floor::Flat => 0.0,
            Floor::Pointed { degrees } => self.radius / tan(degrees * PI / 360.0),
            Floor::Ball => self.radius,
        }
    }

    /// Whether a flat face of the tool at `through` is a real floor or counterbore step rather than
    /// a facet-mismatch sliver where two round tool primitives meet
    fn owns_flat(&self, through: V3) -> bool {
        let along = (through - self.axis.through).dot(self.axis.direction.vector());
        let near = |at: f64| (along - at).abs() <= Tolerance::STANDARD.chord;
        let is_floor = self.floor == Floor::Flat && near(self.depth);
        let is_step = matches!(self.head, DrillHead::Counterbore { depth, .. } if near(depth));
        is_floor || is_step
    }

    /// The tool around the z axis, with the mouth in the origin and the hole on the way up
    fn tool(&self, start: f64, deep: f64) -> Result<Solid, EditError> {
        let from = |z: f64| RoundOptions {
            at: v3(0.0, 0.0, z),
            ..RoundOptions::default()
        };
        let rod = |radius: f64, height: f64| cylinder(radius, height, from(-start));
        let taper =
            |wide: f64, narrow: f64, height: f64, z: f64| cone(wide, narrow, height, from(z));
        let mut bit = rod(self.radius, start + deep)?;
        // the parts of the tool are joined upright, where faces at one height match exactly
        match self.head {
            DrillHead::Plain => {}
            DrillHead::Counterbore { radius, depth } => {
                bit = bit.union(&rod(radius, start + depth)?)?;
            }
            DrillHead::Countersink { radius, .. } => {
                let (_, deep) = self.head();
                bit = bit.union(&rod(radius, start)?)?;
                bit = bit.union(&taper(radius, self.radius, deep, 0.0)?)?;
            }
        }
        let floor = match self.floor {
            Floor::Open | Floor::Flat => return Ok(bit),
            Floor::Pointed { .. } => taper(self.radius, 0.0, self.tip(), self.depth)?,
            Floor::Ball => {
                let at = RingOptions {
                    at: v3(0.0, 0.0, self.depth),
                    ..RingOptions::default()
                };
                sphere(self.radius, at)?
            }
        };
        Ok(bit.union(&floor)?)
    }
}

impl Solid {
    /// Where a line goes through the surface, in order
    fn crossings(&self, from: V3, way: V3) -> Vec<Crossing> {
        let mut out: Vec<Crossing> = self
            .triangles()
            .filter_map(|t| {
                let corners = self.triangle(t).map(|p| p - from);
                let sides = [0, 1, 2].map(|i| corners[i].cross(corners[(i + 1) % 3]).dot(way));
                if !(sides.iter().all(|&x| x >= 0.0) || sides.iter().all(|&x| x < 0.0)) {
                    return None;
                }
                let normal = self.normal(t);
                let slope = normal.dot(way);
                (slope != 0.0).then(|| Crossing {
                    place: corners[0].dot(normal) / slope,
                    into: slope < 0.0,
                    triangle: t,
                })
            })
            .collect();
        out.sort_by(|a, b| by_size(&a.place, &b.place));
        out
    }

    /// Line `i` of a drill through the wall that starts nearest to the mouth. Line [`LINES`] runs in
    /// the middle
    fn drill_line(&self, axis: Axis, radius: f64, i: usize) -> Option<DrillLine> {
        let (x, y) = axis.direction.sides();
        let turn = FIRST_TURN + TAU * i as f64 / LINES as f64;
        let out = if i == LINES { 1e-3 * radius } else { radius };
        let from = axis.through + x * (out * cos(turn)) + y * (out * sin(turn));
        let found = self.crossings(from, axis.direction.vector());
        let enters = (0..found.len()).filter(|&k| found[k].into);
        let nearer = |best: usize, k: usize| {
            if found[k].place.abs() < found[best].place.abs() {
                k
            } else {
                best
            }
        };
        let first = enters.reduce(nearer)?;
        let before = first.checked_sub(1).map(|k| found[k].place);
        Some(DrillLine {
            enter: found[first],
            leave: *found.get(first + 1)?,
            before: before.unwrap_or(f64::NEG_INFINITY),
            next: found.get(first + 2).map_or(f64::INFINITY, |c| c.place),
        })
    }

    /// Drills a hole into a part where that hole is closed
    ///
    /// The drill comes out of the wall around the mouth on all sides, also where that is round, and
    /// does not touch what stands behind the hole or before it. It starts and ends only in the faces
    /// of `ends`, and a blind hole needs walls all around and material below its floor. Fails with
    /// `MeetsOther` where that is not so
    pub(super) fn drilled_like(
        &self,
        hole: &FoundHole,
        ends: &HoleEnds<FaceNumber>,
    ) -> Result<Self, EditError> {
        let at = hole.axis.through;
        let other = || EditError::MeetsOther(at);
        let (wide, seat) = hole.head();
        if wide < hole.radius || seat >= hole.depth {
            return Err(EditError::TooLarge(at));
        }
        let (mut above, mut below) = (FarSide::NONE, FarSide::NONE);
        let number = |c: Crossing| self.face_numbers()[c.triangle];
        for i in 0..=LINES {
            let is_middle = i == LINES;
            let line = |radius: f64| self.drill_line(hole.axis, 1.0003 * radius, i);
            let mouth = line(wide).ok_or_else(other)?;
            let wall = line(hole.radius).ok_or_else(other)?;
            if !HoleEnds::is_marked(&ends.mouth, number(mouth.enter)) {
                return Err(other());
            }
            let fits = if hole.floor == Floor::Open {
                HoleEnds::is_marked(&ends.end, number(wall.leave))
                    && wall.leave.place > seat + SPECK
            } else {
                let tip = if is_middle { hole.tip() } else { 0.0 };
                wall.enter.place < hole.depth - SPECK && wall.leave.place > hole.depth + SPECK + tip
            };
            // a head that ends above the wall would leave a plain hole
            let is_loose = is_middle && seat > 0.0 && wall.enter.place > seat - SPECK;
            if !fits || is_loose {
                return Err(other());
            }
            above.add(-mouth.enter.place, -mouth.before);
            below.add(wall.leave.place, wall.next);
        }
        let start = match (hole.head, above.beyond().ok_or_else(other)?) {
            // a wall that begins below the mouth on all sides leaves the head in the open, where it
            // needs some length too
            (DrillHead::Counterbore { .. } | DrillHead::Countersink { .. }, start)
                if start <= SPECK =>
            {
                let room = (0.5 * above.next).min(1.0);
                (room > SPECK).then_some(room).ok_or_else(other)?
            }
            (_, start) => start,
        };
        let deep = match hole.floor {
            Floor::Open => below.beyond().ok_or_else(other)?,
            _ => hole.depth,
        };
        let place = Affine::onto(Plane::facing(at, hole.axis.direction)?);
        let tool = hole.tool(start, deep)?.moved(place)?;
        let done = self.cut(&tool)?.proven()?;
        let (before, after) = (self.areas(), done.areas());
        let changed = before.numbered().find(|&(n, &old)| {
            !ends.has(n) && (old - after.get(n).copied().unwrap_or(0.0)).abs() > 1e-6 * (1.0 + old)
        });
        match changed {
            Some(_) => Err(other()),
            None => Ok(done),
        }
    }

    /// The area behind each face number
    fn areas(&self) -> Table<FaceNumber, f64> {
        face_areas(self.places(), self.face_numbers(), self.face_count())
    }
}

impl Topology<'_> {
    /// The faces that a hole starts in and those that it ends in, before anything closes
    ///
    /// A line around the hole that comes to more material before the hole ends has left it through
    /// the side of a pocket, or of another hole that it runs past. A drill that stopped there would
    /// leave the rest of the hole closed, so such a wall is no end
    pub(super) fn hole_ends(&self, feature: &Feature, hole: &FoundHole) -> HoleEnds<FaceId> {
        let none = || Table::filled(self.faces().len(), false);
        let mut own = none();
        for &t in feature.triangles() {
            own[self.face_of()[t]] = true;
        }
        let mut out = HoleEnds {
            mouth: none(),
            end: none(),
        };
        let (wide, _) = hole.head();
        // clear of the facets of the hole itself
        let line = |radius: f64, i: usize| self.solid().drill_line(hole.axis, 1.01 * radius, i);
        for i in 0..LINES {
            if let Some(m) = line(wide, i) {
                let f = self.face_of()[m.enter.triangle];
                out.mouth[f] |= !own[f];
            }
            if hole.floor == Floor::Open
                && let Some(w) = line(hole.radius, i)
                && w.next >= hole.depth - SPECK
            {
                let f = self.face_of()[w.leave.triangle];
                out.end[f] |= !own[f];
            }
        }
        out
    }

    /// The numbers that the solid has for some faces
    pub(super) fn numbers_of(&self, faces: &Table<FaceId, bool>) -> Table<FaceNumber, bool> {
        let mut out = Table::filled(self.solid().face_count(), false);
        for f in faces.marked() {
            for &t in self.faces()[f].triangles() {
                out[self.solid().face_numbers()[t]] = true;
            }
        }
        out
    }

    /// Closes a hole and drills it as `again` says. All other faces stay
    ///
    /// Fails with `MeetsOther` when the new hole starts or ends in another face than the old one, or
    /// meets another hole. So it does where rounds or other channels start in the hole
    pub(super) fn drilled_again(
        &self,
        feature: &Feature,
        old: &FoundHole,
        again: &FoundHole,
    ) -> Result<Solid, EditError> {
        let mut gone = Table::filled(self.solid().triangle_count(), false);
        for &t in feature.triangles() {
            gone[t] = true;
        }
        let closed = self.capped(&gone)?;
        let ends = self.hole_ends(feature, old);
        let ends = HoleEnds {
            mouth: self.numbers_of(&ends.mouth),
            end: self.numbers_of(&ends.end),
        };
        let done = closed.drilled_like(again, &ends)?;
        self.check_drilled_widths(&done, again, &ends, closed.face_count())?;
        Ok(done)
    }

    /// Twice the area of a face over its border length, or infinity for a closed surface
    fn mean_width(&self, f: FaceId) -> f64 {
        let s = self.solid();
        let face_of = self.face_of();
        let face = &self.faces()[f];
        let mut around = 0.0;
        for &t in face.triangles() {
            for h in t.sides() {
                if face_of[s.pair()[h].triangle()] != f {
                    let [p, q] = [h, h.after()].map(|h| s.corner(h));
                    around += (q - p).len();
                }
            }
        }
        if around > 0.0 {
            2.0 * face.area() / around
        } else {
            f64::INFINITY
        }
    }

    /// Refuses a redrilled hole that leaves any real new tool face or bordering end face narrower
    /// than 0.01 mm
    fn check_drilled_widths(
        &self,
        done: &Solid,
        again: &FoundHole,
        ends: &HoleEnds<FaceNumber>,
        tool_start: usize,
    ) -> Result<(), EditError> {
        let least = Tolerance::STANDARD.chord;
        let after = done.topology()?;
        let is_tool = |t| done.face_numbers()[t].index() >= tool_start;
        let mut wide_tool = Table::filled(done.face_count(), false);
        for (f, face) in after.faces().numbered() {
            if after.mean_width(f) > least {
                for &t in face.triangles() {
                    let n = done.face_numbers()[t];
                    if n.index() >= tool_start {
                        wide_tool[n] = true;
                    }
                }
            }
        }
        for (f, face) in after.faces().numbered() {
            if after.mean_width(f) > least {
                continue;
            }
            // real faces introduced by the new drill tool must stay wider than 0.01 mm
            if face.triangles().iter().any(|&t| is_tool(t)) {
                if let Surface::Flat { through, .. } = face.surface()
                    && !again.owns_flat(through)
                {
                    continue;
                }
                let has_wide_piece = face
                    .triangles()
                    .iter()
                    .any(|&t| is_tool(t) && wide_tool[done.face_numbers()[t]]);
                if !has_wide_piece {
                    return Err(EditError::TooLarge(face.center()));
                }
                continue;
            }
            // only end faces bordering the new drill could have been narrowed by it
            let borders_tool = face.triangles().iter().any(|&t| {
                t.sides()
                    .into_iter()
                    .any(|h| is_tool(done.pair()[h].triangle()))
            });
            if !borders_tool {
                continue;
            }
            let mut marked: Vec<FaceNumber> = face
                .triangles()
                .iter()
                .map(|&t| done.face_numbers()[t])
                .filter(|&n| ends.has(n))
                .collect();
            if marked.is_empty() {
                continue;
            }
            marked.sort_unstable();
            marked.dedup();
            let had_wide = self.faces().numbered().any(|(old_f, old_face)| {
                let shares = old_face.triangles().iter().any(|&t| {
                    marked
                        .binary_search(&self.solid().face_numbers()[t])
                        .is_ok()
                });
                shares && self.mean_width(old_f) > least
            });
            if had_wide {
                return Err(EditError::TooLarge(face.center()));
            }
        }
        Ok(())
    }
}
