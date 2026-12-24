//! The thinnest wall and the narrowest gap of a solid, exact for its triangles

mod across;
mod floor;

use std::collections::HashSet;

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::error::{ShapeError, ShapeErrorKind::BadAngle};
use crate::faces::FaceNumber;
use crate::ids::{Id, Triangle};
use crate::solid::Solid;
use crate::tolerance::LEVEL;
use crate::trig::sin_cos_degrees;
use crate::vector::{V2, V3};

use across::{Lists, Sides};
use floor::{Ceiling, Floor, convex_area};

/// A way has to be shorter than the best one by this to replace it, in mm. All ways through a plate
/// are as long as each other but for rounding, and none of them is worth a look then
const GAIN: f64 = 1e-9;

/// Two faces whose overlap is smaller than this, in mm², only pass each other
const LEAST_AREA: f64 = 1e-8;

/// So many triangles in a row look for the ones across from them together. They mostly lie next to
/// each other
const RUN: usize = 16;

/// The steps of a look from one triangle to another one across from it
const ACROSS: usize = 16;

/// Faces that come this close meet, in mm. Rounding in a file can leave a little between them
const MEETS: f64 = 1e-3;

/// The shortest way through a wall or across a gap, straight away from the face at `from`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    /// How long the way is, in mm
    pub size: f64,
    /// Where it leaves the face
    pub from: V3,
    /// Where it meets the other face
    pub to: V3,
}

/// The thinnest place of a solid, told apart by whether two faces meet there
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thinnest {
    /// The thinnest wall between faces that do not meet in a sharp edge
    pub wall: Option<Span>,
    /// A place where two faces meet at less than the taper, as on a wedge. Its size is 0 but for
    /// rounding
    pub edge: Option<Span>,
}

/// How far from parallel the two sides of a wall may be, in degrees
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Taper(f64);

impl Default for Taper {
    fn default() -> Self {
        Self::STANDARD
    }
}

impl Taper {
    /// 30 degrees, so the edges of a box do not count as thin
    pub const STANDARD: Self = Self(30.0);

    /// Fails with `BadAngle` unless the angle is from 0 to 80 degrees
    pub fn new(degrees: f64) -> Result<Self, ShapeError> {
        if (0.0..=80.0).contains(&degrees) {
            Ok(Self(degrees))
        } else {
            Err(BadAngle.into())
        }
    }

    /// In degrees from parallel
    pub fn degrees(self) -> f64 {
        self.0
    }
}

/// On which side of a face the ways are
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Through {
    Material,
    Air,
}

/// Which spans count: those between faces that lean less than `steep` allows, except between the
/// faces in `apart`
struct Search {
    /// The cosine of the taper
    steep: f64,
    through: Through,
    apart: HashSet<(FaceNumber, FaceNumber)>,
}

impl Search {
    fn new(taper: Taper, through: Through) -> Self {
        let (_, steep) = sin_cos_degrees(taper.0);
        Self {
            steep,
            through,
            apart: HashSet::new(),
        }
    }
}

/// What becomes of the spans that are short enough
trait Finds {
    /// Takes one, and gives how short the next has to be
    fn take(&mut self, faces: (FaceNumber, FaceNumber), span: Span, most: f64) -> f64;
}

/// Keeps the shortest
impl Finds for Option<Span> {
    fn take(&mut self, _: (FaceNumber, FaceNumber), span: Span, _: f64) -> f64 {
        *self = Some(span);
        span.size
    }
}

/// Keeps every pair of faces that has one
impl Finds for HashSet<(FaceNumber, FaceNumber)> {
    fn take(&mut self, faces: (FaceNumber, FaceNumber), _: Span, most: f64) -> f64 {
        self.insert(faces);
        most
    }
}

impl Solid {
    /// The thinnest wall of the solid
    ///
    /// It measures from every point of every face straight into the material to the face on the
    /// other side, which has to be within `taper` of parallel. So a knife edge sharper than that
    /// has a thickness of 0, and the edges of a box do not count as thin. Where the way leads out
    /// through a steeper face, there is no thickness. The answer is exact for the triangles, not
    /// sampled. `None` when no two faces are that close to parallel, as in a pyramid. Fails only when the
    /// budget is used up
    pub fn thinnest_wall(&self, taper: Taper) -> Result<Option<Span>, Limit> {
        self.widening_search(&Sides::of(self), &Search::new(taper, Through::Material))
    }

    /// The thinnest wall that is no sharp edge, and a sharp edge if there is one
    ///
    /// It measures like [`thinnest_wall`](Self::thinnest_wall), where any sharp edge hides all
    /// walls. Two faces that meet in one are no wall for each other, also where they are apart, but
    /// each still counts against all other faces. Fails only when the budget is used up
    pub fn thinnest(&self, taper: Taper) -> Result<Thinnest, Limit> {
        let mut search = Search::new(taper, Through::Material);
        let sides = Sides::of(self);
        let first = self.widening_search(&sides, &search)?;
        if first.is_none_or(|span| span.size >= MEETS) {
            return Ok(Thinnest {
                wall: first,
                edge: None,
            });
        }
        // a flat side can come from two solids, and both halves of it belong to the same edge. The
        // triangles stay as they are, and so do the sides
        let joined = self.with_flush_faces_joined();
        let mut apart = HashSet::new();
        joined.spans_within(&sides, MEETS, &search, &mut apart)?;
        search.apart = apart;
        Ok(Thinnest {
            wall: joined.widening_search(&sides, &search)?,
            edge: first,
        })
    }

    /// The narrowest gap: a slot, the diameter of a hole or the room between two bodies
    ///
    /// It measures like [`thinnest_wall`](Self::thinnest_wall), but away from the material. `None`
    /// when no two faces look at each other. Fails only when the budget is used up
    pub fn narrowest_gap(&self, taper: Taper) -> Result<Option<Span>, Limit> {
        self.widening_search(&Sides::of(self), &Search::new(taper, Through::Air))
    }

    fn widening_search(&self, sides: &Sides, search: &Search) -> Result<Option<Span>, Limit> {
        let size = self.bounds().size().len();
        // a small reach keeps the search near each triangle, and most parts have a short span
        // somewhere
        let mut reach = size / 256.0;
        loop {
            let mut found = None;
            self.spans_within(sides, reach, search, &mut found)?;
            if found.is_some() || reach > size {
                return Ok(found);
            }
            reach *= 4.0;
        }
    }

    /// Hands the spans up to `reach` long to `finds`, which says how short the next one has to be
    fn spans_within(
        &self,
        sides: &Sides,
        reach: f64,
        search: &Search,
        finds: &mut impl Finds,
    ) -> Result<(), Limit> {
        let looks = Looks {
            solid: self,
            sides,
            search,
        };
        let mut most = reach;
        let mut lists = Lists::default();
        let (mut together, mut near) = (Vec::new(), Vec::new());
        let mut looks_together = false;
        for t in self.triangles() {
            // no span is shorter than nothing
            if most <= GAIN {
                break;
            }
            if t.row().is_multiple_of(RUN) {
                let end = self.triangle_count().min(t.row() + RUN);
                let run = (t.row()..end).map(Triangle::new);
                looks_together = looks.collect_across(run, most, &mut lists.stack, &mut together);
            }
            let normal = sides.units[t];
            if looks_together && together.is_empty() || normal.len() == 0.0 {
                continue;
            }
            let way = match search.through {
                Through::Material => normal * -1.0,
                Through::Air => normal,
            };
            let floor = Floor::new(self.triangle(t), normal, way);
            if !looks_together {
                sides.collect_over(&floor, most, search.steep, &mut lists.stack, &mut near);
            }
            let across = if looks_together { &together } else { &near };
            step(ACROSS * (1 + across.len()))?;
            for &u in across {
                let (one, two) = (self.face_numbers()[t], self.face_numbers()[u]);
                let faces = (one.min(two), one.max(two));
                if u == t || search.apart.contains(&faces) {
                    continue;
                }
                let far = Ceiling::of(self, u);
                for p in looks.clear_corners(&floor, &far, most, &mut lists) {
                    let height = floor.height(&far, p);
                    let size = if height > 0.0 { height } else { 0.0 };
                    if size < most - GAIN {
                        let from = floor.place(p);
                        let to = from + way * size;
                        most = finds.take(faces, Span { size, from, to }, most);
                    }
                }
            }
        }
        Ok(())
    }
}

/// A search on one solid
struct Looks<'a> {
    solid: &'a Solid,
    sides: &'a Sides,
    search: &'a Search,
}

impl Looks<'_> {
    /// The corners of the patches of the floor from which a way shorter than `most` leads straight
    /// to `far`. The shortest way starts at one of them
    fn clear_corners(&self, floor: &Floor, far: &Ceiling, most: f64, lists: &mut Lists) -> Vec<V2> {
        let steep = self.search.steep;
        if far.facing.dot(floor.normal) > -steep * far.facing.len() {
            return Vec::new();
        }
        // a shorter way may have come up since the search
        if !floor.is_under(Bounds::of(&far.at), most) {
            return Vec::new();
        }
        let shared = floor.shared(far);
        if convex_area(&shared) <= LEAST_AREA {
            return Vec::new();
        }
        // the other triangle has to lie ahead over the whole overlap, or it belongs to another wall
        if shared.iter().any(|&p| floor.height(far, p) < -LEVEL) {
            return Vec::new();
        }
        if !shared.iter().any(|&p| floor.height(far, p) < most - GAIN) {
            return Vec::new();
        }
        let (patch, high) = floor.room(far, &shared);
        let Lists { stack, between } = lists;
        self.sides.collect_over(&patch, high, 0.0, stack, between);
        let steeper: Vec<Ceiling> = between
            .iter()
            .map(|&w| Ceiling::of(self.solid, w))
            .filter(|c| {
                let turn = c.facing.dot(floor.normal);
                turn < 0.0 && turn > -steep * c.facing.len()
            })
            .collect();
        floor.unblocked(far, shared, &steeper).concat()
    }
}

#[cfg(test)]
mod tests;
