//! The faces around a projected drawing, and a floor of even depth below them

use super::super::error::{DetailError, DetailErrorKind};
use super::super::landing::Landing;
use super::super::project::Patch;
use super::super::tool::{LEAST_AREA, Largest};
use crate::bounds::Bounds;
use crate::drawing::Drawing;
use crate::edge::FLAT_EDGE;
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::nearest::closest_on_triangle;
use crate::plane::Plane;
use crate::plane_fit::{PlaneFit, on_level};
use crate::region::{encloses, segment_gap};
use crate::skin::turned::triangle_middle;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{SPECK, Tolerance};
use crate::tree::BoxTree;
use crate::vector::{ORIGIN, V2, V3, v2};

/// The least cosine of the angle between a triangle and the plane. Steeper ones cannot carry a floor
const LEAST_FACING: f64 = 0.02;

/// How far a point of a cut piece may lie from the triangle that it came from, in mm
const NEAR: f64 = 10.0 * SPECK;

/// What a triangle of the part does for the floor
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    /// Nothing so far
    Open,
    /// It lies under the drawing or over its floor
    Kept,
    /// It has no floor, as it has none at the depth or is hidden under the drawing
    Gone,
}

/// What keeps two triangles beside each other together
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    /// A smooth edge
    Smooth,
    /// An edge that a floor goes over
    Passable,
    /// Both are kept
    Kept,
}

/// The part below a projected drawing
pub(super) struct Below<'a> {
    part: &'a Solid,
    /// Over the triangles of the part
    tree: BoxTree,
    plane: Plane,
    /// The outlines of the drawing on its plane, with straight sides
    drawn: Vec<Vec<V2>>,
    depth: f64,
    /// An edge between faces that lean by less than this tells does not end the floor
    least_cosine: f64,
    roles: Table<Triangle, Role>,
    /// What `way_out` found so far
    ways: Table<Side, Option<V3>>,
    /// What `joined_way` found so far
    joined: Table<Side, Option<V3>>,
}

impl<'a> Below<'a> {
    pub(super) fn new(
        part: &'a Solid,
        drawing: &Drawing,
        plane: Plane,
        depth: f64,
        most_stretch: f64,
        tolerance: Tolerance,
    ) -> Result<Self, DetailError> {
        let regions = drawing.regions(tolerance)?;
        let sides = part.corners().len();
        Ok(Self {
            part,
            tree: part.tree(SPECK),
            plane,
            drawn: regions.iter().flat_map(|r| r.loops()).cloned().collect(),
            depth,
            least_cosine: 1.0 / most_stretch,
            roles: Table::filled(part.triangle_count(), Role::Open),
            ways: Table::filled(sides, None),
            joined: Table::filled(sides, None),
        })
    }

    /// How far a triangle faces the drawing, as a cosine
    fn facing(&self, t: Triangle) -> f64 {
        self.part.normal(t).unit().dot(self.plane.normal().vector())
    }

    /// Whether the triangles on both sides of `h` hang together
    fn holds_over(&self, h: Side, by: Hold) -> bool {
        let sides = [h.triangle(), self.part.pair()[h].triangle()];
        let [own, next] = sides.map(|t| self.roles[t]);
        if own == Role::Gone || next == Role::Gone {
            return false;
        }
        match by {
            Hold::Smooth => self.part.is_smooth(h),
            Hold::Kept => own == Role::Kept && next == Role::Kept,
            Hold::Passable => {
                let facing = self.facing(sides[0]).min(self.facing(sides[1]));
                facing > LEAST_FACING && (self.part.is_smooth(h) || facing >= self.least_cosine)
            }
        }
    }

    /// The triangle of the part that a piece of it comes from
    fn source(&self, piece: [V3; 3]) -> Option<Triangle> {
        self.source_at(triangle_middle(piece))
    }

    /// The triangle of the part at a place that faces the drawing
    fn source_at(&self, p: V3) -> Option<Triangle> {
        let mut found = Vec::new();
        self.tree
            .collect(Bounds::point(p).grown(NEAR), &mut Vec::new(), &mut found);
        let mut nearest = (f64::INFINITY, None);
        for t in found.iter().map(|&k| Triangle::new(k as usize)) {
            let gap = self.gap_to(p, t);
            if self.facing(t) > 0.0 && gap < nearest.0 {
                nearest = (gap, Some(t));
            }
        }
        nearest.1
    }

    /// Whether some of the part that is hidden under the drawing got into the floor
    pub(super) fn keeps_hidden(&self, landed: &[Landing]) -> bool {
        let hidden = landed.iter().flat_map(|l| &l.hidden);
        hidden
            .filter_map(|&piece| self.source(piece))
            .any(|t| self.roles[t] == Role::Kept)
    }

    /// Keeps what is hidden under the drawing out of the floor, except for a triangle that also lies
    /// at the surface
    pub(super) fn bar_hidden(&mut self, landed: &[Landing]) {
        for l in landed {
            for &piece in &l.hidden {
                if let Some(t) = self.source(piece) {
                    self.roles[t] = Role::Gone;
                }
            }
        }
        for p in landed.iter().map(|l| &l.patch) {
            for t in &p.triangles {
                if let Some(t) = self.source(t.map(|q| p.points[q])) {
                    self.roles[t] = Role::Open;
                }
            }
        }
    }

    /// Finds the triangles that the drawing lands on, and those around them that the floor below it
    /// needs
    pub(super) fn keep_around(&mut self, landed: &[Landing]) -> Result<(), DetailError> {
        let mut open: Vec<Triangle> = Vec::new();
        for p in landed.iter().map(|l| &l.patch) {
            // the largest triangle has the clearest place, and one is enough, as each patch hangs
            // together
            let mut largest = Largest::default();
            for &t in &p.triangles {
                let [a, b, c] = t.map(|q| p.points[q]);
                largest.look((b - a).cross(c - a).len(), [a, b, c]);
            }
            let middle = largest.middle.unwrap_or_else(|| p.points.as_slice()[0]);
            let first = self
                .source_at(middle)
                .ok_or(DetailErrorKind::OffFace.at(middle))?;
            if self.roles[first] != Role::Kept {
                self.roles[first] = Role::Kept;
                open.push(first);
            }
        }
        while let Some(t) = open.pop() {
            for h in t.sides() {
                let next = self.part.pair()[h].triangle();
                if self.roles[next] != Role::Kept
                    && self.holds_over(h, Hold::Passable)
                    && self.is_needed(next)
                {
                    self.roles[next] = Role::Kept;
                    open.push(next);
                }
            }
        }
        Ok(())
    }

    fn gap_to(&self, p: V3, t: Triangle) -> f64 {
        closest_on_triangle(p, self.part.triangle(t)).distance_to(p)
    }

    /// Whether a triangle or the floor below it can lie under the drawing
    ///
    /// Those farther away must not get an inlay refused, as a small rounding there may bend more
    /// tightly than the depth
    fn is_needed(&mut self, t: Triangle) -> bool {
        let shadow = t.sides().map(|h| {
            let at = self.part.corner(h);
            let deep = at - self.joined_way(h) * self.depth;
            [at, deep].map(|p| self.plane.to_local(p))
        });
        let shadow = shadow.as_flattened();
        let (low, high) = shadow
            .iter()
            .fold((shadow[0], shadow[0]), |(low, high), q| {
                (
                    v2(low.x.min(q.x), low.y.min(q.y)),
                    v2(high.x.max(q.x), high.y.max(q.y)),
                )
            });
        let middle = (low + high) * 0.5;
        let reach = shadow
            .iter()
            .fold(SPECK, |reach, &q| reach.max((q - middle).len() + SPECK));
        let is_near = |l: &[V2]| {
            let ends = l.iter().cycle().skip(1);
            l.iter()
                .zip(ends)
                .any(|(&a, &b)| segment_gap(middle, a, b) <= reach)
        };
        self.drawn.iter().any(|l| is_near(l))
            || self.drawn.iter().filter(|l| encloses(l, middle)).count() % 2 == 1
    }

    /// The patch without triangles that have no floor at the depth, such as those of a small
    /// rounding beside the drawing
    ///
    /// The faces that are left go on without them. They have to reach under the whole drawing, which
    /// [`Patch::column`] checks
    pub(super) fn trimmed(&mut self) -> Result<Patch, DetailError> {
        loop {
            let mut patch = self.patch();
            patch.unfold(self.depth);
            let floor = patch.floor(self.depth);
            let kept: Vec<Triangle> = self.kept().collect();
            let flaws: Vec<(Triangle, V3)> = kept
                .iter()
                .zip(&patch.triangles)
                .filter_map(|(&t, &corners)| Some((t, patch.floor_flaw(&floor, corners)?)))
                .collect();
            let Some(&(_, place)) = flaws.first() else {
                return Ok(patch);
            };
            if flaws.len() == kept.len() {
                return Err(DetailErrorKind::TooDeep.at(place));
            }
            for (t, _) in flaws {
                self.roles[t] = Role::Gone;
            }
            self.ways = Table::filled(self.ways.len(), None);
            self.joined = Table::filled(self.joined.len(), None);
        }
    }

    fn kept(&self) -> impl Iterator<Item = Triangle> {
        self.part
            .triangles()
            .filter(|&t| self.roles[t] == Role::Kept)
    }

    /// The kept triangles as a patch whose ways go square to the surface, so that a floor below them
    /// has an even depth
    fn patch(&mut self) -> Patch {
        let mut ids: Table<Side, Option<PointId>> = Table::filled(self.part.corners().len(), None);
        let mut patch = Patch {
            points: Table::new(),
            ways: Table::new(),
            triangles: Vec::new(),
            surface: Surface::Free,
        };
        let kept: Vec<Triangle> = self.kept().collect();
        let faces = self.part.faces();
        // more than one face makes a free surface
        if let Some(&first) = kept.first()
            && kept.iter().all(|&t| faces.of[t] == faces.of[first])
        {
            patch.surface = faces.surfaces[faces.of[first]];
        }
        for t in kept {
            patch.triangles.push(t.sides().map(|h| {
                if let Some(id) = ids[h] {
                    return id;
                }
                let id = patch.points.push(self.part.corner(h));
                patch.ways.push(self.joined_way(h));
                // pieces of the patch that only share a point get one each
                for k in self.corners_around(h, Hold::Kept) {
                    ids[k] = Some(id);
                }
                id
            }));
        }
        patch
    }

    /// The way of the start of side `h`, where several faces can meet. The floors of two sides of a
    /// sharp edge meet farther in
    fn joined_way(&mut self, h: Side) -> V3 {
        if let Some(known) = self.joined[h] {
            return known;
        }
        let mut fit = PlaneFit::default();
        let around = self.corners_around(h, Hold::Passable);
        for &k in &around {
            let own = self.way_out(k);
            let normal = own.unit();
            // rounding would move the place where nearly equal planes meet far to one side
            let is_known = fit
                .normals()
                .iter()
                .any(|&n| (n - normal).len() < FLAT_EDGE);
            if !is_known {
                fit.add(normal, own.len());
            }
        }
        let way = if fit.normals().len() > 1 {
            fit.solve()
        } else {
            self.way_out(h)
        };
        for k in around {
            self.joined[k] = Some(way);
        }
        way
    }

    /// Where the start of side `h` goes when the smooth face around it rises by 1 mm
    fn way_out(&mut self, h: Side) -> V3 {
        if let Some(known) = self.ways[h] {
            return known;
        }
        let around = self.corners_around(h, Hold::Smooth);
        let mut fit = PlaneFit::default();
        let mut main = ORIGIN;
        for &k in &around {
            let normal = self.part.normal(k.triangle());
            if normal.len() > main.len() {
                main = normal;
            }
            fit.add(normal.unit(), 1.0);
        }
        // one way for all triangles around the point, as the order in which they come changes the
        // last digits, and which of them is the largest
        let way = on_level(fit.solve(), main.unit(), 1.0);
        for k in around {
            self.ways[k] = Some(way);
        }
        way
    }

    /// The corners at the start of side `h` in all triangles around that point which hang together
    /// with the one of `h`, in their order
    fn corners_around(&self, h: Side, by: Hold) -> Vec<Side> {
        let pair = self.part.pair();
        let mut first = h;
        loop {
            if !self.holds_over(first, by) {
                break;
            }
            first = pair[first].after();
            if first == h {
                break;
            }
        }
        let mut around = vec![first];
        let mut k = first;
        while self.holds_over(k.before(), by) {
            k = pair[k.before()];
            if k == first {
                break;
            }
            around.push(k);
        }
        around
    }
}

/// Refuses an inlay with more of the part on its surface than what the drawing lands on, such as a
/// step or a cavity that is in the way, or a second surface under the first one
pub(super) fn check_inlay(
    part: &Solid,
    inlay: &Solid,
    landed: &[Landing],
) -> Result<(), DetailError> {
    let surface: Vec<[V3; 3]> = landed
        .iter()
        .flat_map(|l| {
            let corners = |t: &[PointId; 3]| t.map(|p| l.patch.points[p]);
            l.patch.triangles.iter().map(corners)
        })
        .collect();
    let tree = BoxTree::new(surface.iter().map(|t| Bounds::of(t).grown(SPECK)).collect());
    let (mut stack, mut found) = (Vec::new(), Vec::new());
    let mut strange = 0.0;
    let mut largest = Largest::default();
    for t in inlay.triangles() {
        if inlay.faces().of[t].index() >= part.face_count() {
            continue;
        }
        let corners = inlay.triangle(t);
        let middle = triangle_middle(corners);
        found.clear();
        tree.collect(Bounds::point(middle).grown(NEAR), &mut stack, &mut found);
        let is_wanted = found
            .iter()
            .any(|&k| closest_on_triangle(middle, surface[k as usize]).distance_to(middle) < NEAR);
        if is_wanted {
            continue;
        }
        let size = inlay.normal(t).len() / 2.0;
        strange += size;
        largest.look(size, corners);
    }
    match largest.middle {
        Some(place) if strange > LEAST_AREA => Err(DetailErrorKind::OffFace.at(place)),
        _ => Ok(()),
    }
}
