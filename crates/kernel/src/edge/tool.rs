//! The mesh of the solid that takes edges away or fills them

use crate::edge::blend::{CornerSkin, SkinBorder, SkinRoom};
use crate::edge::corner::{EdgeCorner, Patch};
use crate::edge::cut::{AROUND, EdgeCut, out_weld, swing};
use crate::edge::error::Flaw;
use crate::edge::work::Turn;
use crate::error::{ShapeError, ShapeErrorKind::InsideOut};
use crate::faces::{FaceGeometry, FaceNumber};
use crate::ids::{Id, PointId, Table, Triangle, id};
use crate::plane::{Axis, Direction};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::sweep::Soup;
use crate::tolerance::{LEVEL, SPECK};
use crate::vector::{ORIGIN, V2, V3, v2};

id! {
    /// One of the known surfaces that a tool leaves
    RoundId
}

/// Where a triangle of a tool lies
#[derive(Clone, Copy, Debug)]
enum Place {
    /// On a surface that the tool leaves
    On(RoundId),
    /// On its far side, behind this surface
    ///
    /// Only slivers of it can show, where a face bends between two facets. A flat one is a face of
    /// its own, as at the end of an edge, and a bent one belongs to the surface before it
    Behind(RoundId),
}

/// The tool as a mesh under construction
#[derive(Default)]
pub(super) struct EdgeTool {
    soup: Soup,
    rounds: Table<RoundId, Surface>,
    of: Table<Triangle, Place>,
    lids: Vec<[V3; 3]>,
    backs: Vec<[V3; 3]>,
}

/// A finished tool, or one of several that are joined to one
pub(super) struct EdgePart {
    pub(super) solid: Solid,
    /// The triangles that close it far off the surface at mixed corners. They must not show
    /// afterwards
    pub(super) lids: Vec<[V3; 3]>,
    /// Those behind its rounds, which must not show either
    pub(super) backs: Vec<[V3; 3]>,
}

/// Points of the tool in the order of [`EdgeCut::ring`](super::cut::EdgeCut::ring)
pub(super) type Ring = Vec<PointId>;

/// The end of a tube that a fan closes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TubeEnd {
    Start,
    Finish,
}

/// The numbers of a ring in the order of an edge that runs the other way
pub(super) fn against<T: Copy>(ring: &[T]) -> Vec<T> {
    let (round, around) = ring.split_at(ring.len() - AROUND);
    round
        .iter()
        .rev()
        .chain(around.iter().rev())
        .copied()
        .collect()
}

impl Soup {
    /// Proves the triangles closed and free of crossings, whichever way they face
    pub(crate) fn proven_either_way(mut self) -> Result<Solid, ShapeError> {
        match Solid::from_triangles(self.points.clone(), self.triangles.clone(), None) {
            Err(e) if e.kind == InsideOut => {
                self.flip();
                Solid::from_triangles(self.points, self.triangles, None)?.proven()
            }
            made => made?.proven(),
        }
    }
}

impl Solid {
    /// A tool whose triangles know the surfaces that it leaves, none of them unknown
    fn with_places(self, of: &Table<Triangle, Place>, rounds: &Table<RoundId, Surface>) -> Self {
        let old = self.faces();
        let first = old.face_count();
        let is_known = |f: FaceNumber| !matches!(old.surface(f), Surface::Unknown { .. });
        // a triangle without size is left out, and then the numbers no longer fit
        if of.len() != self.triangle_count() {
            let geometries = old
                .geometries
                .iter()
                .map(|g| match g {
                    FaceGeometry::Plain(Surface::Unknown { .. }) => {
                        FaceGeometry::Plain(Surface::Free)
                    }
                    known => known.clone(),
                })
                .collect();
            let faces = old.clone().with_geometries_table(geometries);
            return self.with_faces(faces);
        }
        let geometries = old
            .geometries
            .iter()
            .cloned()
            .chain(rounds.iter().map(|&s| FaceGeometry::Plain(s)))
            .collect();
        let numbers = of
            .numbered()
            .map(|(t, &place)| match place {
                Place::Behind(_) if is_known(old.of[t]) => old.of[t],
                Place::On(r) | Place::Behind(r) => Id::new(first + r.row()),
            })
            .collect();
        let faces = old
            .clone()
            .with_geometries_table(geometries)
            .with_triangles(numbers);
        self.with_faces(faces)
    }
}

/// A piece of a ball between arcs that meet around a corner
pub(crate) struct CornerBall {
    pub(crate) center: V3,
    pub(crate) radius: f64,
    /// Where two arcs meet
    pub(crate) touch: Vec<V3>,
    /// The points inside of each arc. The one with number `i` runs from the place before it to
    /// place `i`
    pub(crate) arcs: Vec<Vec<V3>>,
    /// The point that closes the piece
    pub(crate) tip: V3,
}

impl CornerBall {
    pub(crate) fn solid(&self) -> Result<Solid, ShapeError> {
        let mut t = EdgeTool::default();
        let touch = t.ring(&self.touch);
        let n = touch.len();
        let rows: Vec<Vec<PointId>> = (0..n)
            .map(|i| {
                let mut row = vec![touch[(i + n - 1) % n]];
                row.extend(self.arcs[i].iter().map(|&p| t.point(p)));
                row.push(touch[i]);
                row
            })
            .collect();
        let ball = PatchBall {
            center: self.center,
            radius: self.radius,
        };
        t.fan_patch(&touch, &rows, ball);
        let tip = t.point(self.tip);
        for w in rows.iter().flat_map(|row| row.windows(2)) {
            t.soup.triangle([tip, w[1], w[0]]);
        }
        t.soup.proven_either_way()
    }
}

/// The solid through rings of points around an edge, each in the order of
/// [`EdgeCut::ring`](super::cut::EdgeCut::ring)
///
/// With `is_closed`, the last ring is the first one again
pub(crate) fn tube_through(rings: &[Vec<V3>], is_closed: bool) -> Result<Solid, ShapeError> {
    let mut t = EdgeTool::default();
    let round = t.name(Surface::Free);
    let first = t.ring(&rings[0]);
    if !is_closed {
        t.cap(&first, TubeEnd::Start, round);
    }
    let mut last = first.clone();
    for (i, ring) in rings.iter().enumerate().skip(1) {
        let next = if is_closed && i + 1 == rings.len() {
            first.clone()
        } else {
            t.ring(ring)
        };
        t.tube(&last, &next, round);
        last = next;
    }
    if !is_closed {
        t.cap(&last, TubeEnd::Finish, round);
    }
    t.soup.proven_either_way()
}

impl EdgeTool {
    /// Tells where all triangles since the last call lie
    fn mark(&mut self, place: Place) {
        while self.of.len() < self.soup.triangles.len() {
            self.of.push(place);
        }
    }

    /// Remembers the surface of a round or a chamfer
    pub(super) fn name(&mut self, surface: Surface) -> RoundId {
        self.rounds.push(surface)
    }

    fn point(&mut self, p: V3) -> PointId {
        self.soup.points.push(p)
    }

    pub(super) fn ring(&mut self, points: &[V3]) -> Ring {
        points.iter().map(|&p| self.point(p)).collect()
    }

    pub(super) fn places(&self, ring: &[PointId]) -> Vec<V3> {
        ring.iter().map(|&i| self.soup.points[i]).collect()
    }

    /// A ring behind another one, which it shares every point with that is closer than `weld`
    ///
    /// Around a rim as wide as the ball, all contacts on one face are a single point
    pub(super) fn ring_after(&mut self, points: &[V3], last: &[PointId], weld: f64) -> Ring {
        let n = points.len();
        // the last three points go around the edge, and the first and last of them lie outside of
        // the solid
        let wide = out_weld(weld, (points[n - 3] - points[n - 4]).len());
        points
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let near = if i + 3 == n || i + 1 == n { wide } else { weld };
                match last.get(i) {
                    Some(&own) if (self.soup.points[own] - p).len() < near => own,
                    _ => self.point(p),
                }
            })
            .collect()
    }

    /// Joins two rings. Their first points, up to the last three, run over the round
    pub(super) fn tube(&mut self, a: &[PointId], b: &[PointId], round: RoundId) {
        let n = a.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let old = self.soup.triangles.len();
            if a[i] == b[i] {
                self.soup.triangle([a[i], a[j], b[j]]);
            } else if a[j] == b[j] {
                self.soup.triangle([a[i], a[j], b[i]]);
            } else {
                self.soup.quad([a[i], a[j], b[j], b[i]]);
            }
            // the last strips go around the edge, from one face to the other
            if i + 1 + AROUND < n {
                self.mark(Place::On(round));
                continue;
            }
            self.mark(Place::Behind(round));
            self.hide(old);
        }
    }

    /// Closes a ring with a fan around the outer corner
    ///
    /// Beside a face that bends, that corner may not see the ends of the round. The corners over
    /// the contacts do
    pub(super) fn cap(&mut self, ring: &[PointId], end: TubeEnd, behind: RoundId) {
        let (round, around) = ring.split_at(ring.len() - AROUND);
        let &[right, hub, left] = around else {
            unreachable!("a ring ends with the three points around its edge")
        };
        let points = &self.soup.points;
        let middle = points[hub];
        let from_hub = |p: PointId| points[p] - middle;
        let turn = (0..ring.len()).fold(ORIGIN, |sum, i| {
            sum + from_hub(ring[i]).cross(from_hub(ring[(i + 1) % ring.len()]))
        });
        let sees: Vec<bool> = round
            .windows(2)
            .map(|w| {
                let (a, b) = (from_hub(w[0]), points[w[1]] - points[w[0]]);
                a.cross(b).dot(turn.unit()) > 1e-3 * a.len() * b.len()
            })
            .collect();
        // the part of the round that the outer corner sees
        let first = sees.iter().position(|&s| s);
        let last = sees.iter().rposition(|&s| s);
        let (from, to) = match (first, last) {
            (Some(from), Some(last)) => (from, last + 1),
            _ => (0, sees.len()),
        };
        let strip = |hub: PointId| move |w: &[PointId]| [hub, w[0], w[1]];
        let steps: Vec<&[PointId]> = round.windows(2).collect();
        let mut fan: Vec<[PointId; 3]> = Vec::with_capacity(steps.len() + 2);
        fan.extend(steps[..from].iter().map(|w| strip(left)(w)));
        fan.push([hub, left, round[from]]);
        fan.extend(steps[from..to].iter().map(|w| strip(hub)(w)));
        fan.push([hub, round[to], right]);
        fan.extend(steps[to..].iter().map(|w| strip(right)(w)));
        for [a, b, c] in fan {
            self.soup.triangle(match end {
                TubeEnd::Finish => [a, b, c],
                TubeEnd::Start => [a, c, b],
            });
        }
        self.mark(Place::Behind(behind));
    }

    /// The same for an end that must not show on the result
    pub(super) fn hidden_cap(&mut self, ring: &[PointId], end: TubeEnd, round: RoundId) {
        let old = self.soup.triangles.len();
        self.cap(ring, end, round);
        self.hide(old);
    }

    /// Remembers all triangles from `old` on as ones that must not show
    fn hide(&mut self, old: usize) {
        for t in &self.soup.triangles[old..] {
            self.backs.push(t.map(|p| self.soup.points[p]));
        }
    }

    /// A solid behind a wall, from rows of points on it and the way back from each row
    ///
    /// Only the wall itself may show on the result
    pub(super) fn behind_wall(rows: &[Vec<V3>], ways: &[V3]) -> Result<EdgePart, Flaw> {
        let mut t = Self::default();
        let rings: Vec<[Ring; 2]> = rows
            .iter()
            .zip(ways)
            .map(|(row, &way)| {
                let back: Vec<V3> = row.iter().map(|&p| p + way).collect();
                [t.ring(row), t.ring(&back)]
            })
            .collect();
        for pair in rings.windows(2) {
            let ([a, _], [b, _]) = (&pair[0], &pair[1]);
            t.strips(a, b);
        }
        let old = t.soup.triangles.len();
        for pair in rings.windows(2) {
            let ([a, p], [b, q]) = (&pair[0], &pair[1]);
            t.strips(q, p);
            let last = a.len() - 1;
            t.soup.quad([a[last], p[last], q[last], b[last]]);
            t.soup.quad([p[0], a[0], b[0], q[0]]);
        }
        if let [[first, back], .., [last, far]] = &rings[..] {
            t.strips(back, first);
            t.strips(last, far);
        }
        t.hide(old);
        let wall = t.name(Surface::Free);
        t.mark(Place::Behind(wall));
        t.finished()
    }

    /// Joins two rows of points
    fn strips(&mut self, a: &[PointId], b: &[PointId]) {
        for (from, to) in a.windows(2).zip(b.windows(2)) {
            self.soup.quad([from[0], from[1], to[1], to[0]]);
        }
    }

    /// Fills a triangle whose sides have the same number of points
    ///
    /// `left` and `right` start at the same point, and `base` runs from the end of one to the
    /// other. `place` gives the point number `i` of row `j` between them
    fn patch(
        &mut self,
        left: &[PointId],
        right: &[PointId],
        base: &[PointId],
        place: impl Fn(usize, usize) -> V3,
    ) {
        let n = base.len() - 1;
        let mut above = vec![left[0]];
        for j in 1..=n {
            let mut row = vec![left[j]];
            for (i, &on_base) in base.iter().enumerate().take(j).skip(1) {
                row.push(if j == n {
                    on_base
                } else {
                    self.point(place(j, i))
                });
            }
            row.push(right[j]);
            for i in 0..j {
                self.soup.triangle([above[i], row[i], row[i + 1]]);
                if i + 1 < j {
                    self.soup.triangle([above[i], row[i + 1], above[i + 1]]);
                }
            }
            above = row;
        }
    }

    /// The same on a ball
    fn ball_patch(
        &mut self,
        left: &[PointId],
        right: &[PointId],
        base: &[PointId],
        ball: PatchBall,
    ) {
        let PatchBall { center, radius } = ball;
        let seen = |row: &[PointId]| -> Vec<V3> {
            row.iter().map(|&k| self.soup.points[k] - center).collect()
        };
        let (from, to) = (seen(left), seen(right));
        self.patch(left, right, base, |j, i| {
            center + swing(from[j], to[j], i, j, radius)
        });
    }

    /// Fills the space between three or more rows in a circle, with a piece of a ball or flat for
    /// radius 0
    ///
    /// Row `i` runs from corner `i - 1` to corner `i`
    fn fan_patch(&mut self, touch: &[PointId], rows: &[Vec<PointId>], ball: PatchBall) {
        let PatchBall { center, radius } = ball;
        let facets = rows[0].len() - 1;
        if let [first, second, third] = rows {
            let right: Vec<PointId> = first.iter().rev().copied().collect();
            self.ball_patch(second, &right, third, ball);
            return;
        }
        let n = touch.len();
        // around a corner with more edges, triangles from the middle of the patch
        let sum = touch
            .iter()
            .fold(ORIGIN, |sum, &i| sum + (self.soup.points[i] - center));
        let middle = center
            + if radius > 0.0 {
                sum.unit() * radius
            } else {
                sum * (1.0 / n as f64)
            };
        let hub = self.point(middle);
        let mut spokes = Vec::with_capacity(n);
        for &i in touch {
            let (from, to) = (middle - center, self.soup.points[i] - center);
            let mut spoke = vec![hub];
            for k in 1..facets {
                spoke.push(self.point(center + swing(from, to, k, facets, radius)));
            }
            spoke.push(i);
            spokes.push(spoke);
        }
        for i in 0..n {
            self.ball_patch(&spokes[(i + n - 1) % n], &spokes[i], &rows[i], ball);
        }
    }

    /// Adds the patch of a corner. Returns the ring where each of its edges begins, or none for an
    /// edge that turns the other way than the tool
    pub(super) fn corner_patch(
        &mut self,
        c: &EdgeCorner,
        facets: usize,
        turn: Turn,
    ) -> Result<Vec<Option<Ring>>, Flaw> {
        match &c.patch {
            Patch::Even {
                radius,
                tip,
                behind,
            } => {
                let ball = PatchBall {
                    center: c.center,
                    radius: *radius,
                };
                let rings = self.even_patch(c, behind, (ball, *tip), facets);
                Ok(rings.into_iter().map(Some).collect())
            }
            Patch::Free { turns, up } => FreePatch {
                corner: c,
                turns,
                turn,
                facets,
            }
            .add_to(self, *up),
        }
    }

    fn even_patch(
        &mut self,
        c: &EdgeCorner,
        behind: &[Option<EdgeCut>],
        (ball, tip_place): (PatchBall, V3),
        facets: usize,
    ) -> Vec<Ring> {
        let n = c.sides.len();
        // the sections where the ball leaves the edges
        let at_ball: Vec<&EdgeCut> = c
            .cuts
            .iter()
            .zip(behind)
            .map(|(cut, behind)| behind.as_ref().unwrap_or(cut))
            .collect();
        let over: Vec<(PointId, PointId)> = at_ball
            .iter()
            .map(|cut| {
                (
                    self.point(cut.at + cut.left),
                    self.point(cut.at + cut.left_out),
                )
            })
            .collect();
        // without the outer corner, which only counts where an edge begins
        let arcs: Vec<Vec<PointId>> = at_ball
            .iter()
            .enumerate()
            .map(|(i, cut)| {
                let mut arc = vec![over[i].0];
                for k in 1..facets {
                    arc.push(self.point(cut.on_round(k, facets)));
                }
                arc.push(over[(i + n - 1) % n].0);
                arc
            })
            .collect();
        let rings: Vec<Ring> = (0..n)
            .map(|i| {
                let outer = [over[(i + n - 1) % n].1, over[i].1];
                match &behind[i] {
                    None => {
                        let mut ring = arcs[i].clone();
                        ring.extend([outer[0], self.point(c.cuts[i].outer_corner()), outer[1]]);
                        ring
                    }
                    Some(_) => {
                        let ring = self.ring(&c.cuts[i].ring(facets));
                        self.lead(&arcs[i], outer, &ring, (ball, tip_place));
                        ring
                    }
                }
            })
            .collect();
        let tip = self.point(tip_place);
        for i in 0..n {
            let (own, next) = (&rings[i], &rings[(i + 1) % n]);
            // an edge that begins farther on has points of its own there
            let around = [own[facets + 3], own[facets + 2], tip, next[facets + 2]];
            let around = around.into_iter().chain([next[facets + 1]]);
            let around: Vec<PointId> = around.filter(|&p| p != over[i].1).collect();
            for w in around.windows(2) {
                self.soup.triangle([over[i].1, w[0], w[1]]);
            }
        }
        // from the contact before each edge to the one after it
        let arcs: Vec<Vec<PointId>> = arcs
            .into_iter()
            .map(|arc| arc.into_iter().rev().collect())
            .collect();
        let touch: Vec<PointId> = over.iter().map(|o| o.0).collect();
        let surface = if ball.radius > 0.0 {
            Surface::Sphere {
                center: ball.center,
                radius: ball.radius,
                hollow: true,
            }
        } else {
            self.flat_through(&touch, tip_place)
                .unwrap_or(Surface::Free)
        };
        let round = self.name(surface);
        self.mark(Place::Behind(round));
        self.fan_patch(&touch, &arcs, ball);
        self.mark(Place::On(round));
        rings
    }

    /// The piece of a tool from the place behind a corner where a ball leaves an edge up to the
    /// ring where that edge begins
    ///
    /// `outer` are the points over the right and the left end of the arc of the ball
    fn lead(
        &mut self,
        arc: &[PointId],
        outer: [PointId; 2],
        ring: &[PointId],
        (ball, tip): (PatchBall, V3),
    ) {
        let last = arc.len() - 1;
        let [right, left] = outer;
        let ends = [arc[last], arc[0], ring[0], ring[last]];
        let surface = if ball.radius > 0.0 {
            let way = self.soup.points[ring[0]] - self.soup.points[arc[0]];
            Surface::Cylinder {
                axis: Axis {
                    through: ball.center,
                    direction: Direction::of_unit(way.unit()),
                },
                radius: ball.radius,
                hollow: true,
            }
        } else {
            self.flat_through(&ends, tip).unwrap_or(Surface::Free)
        };
        let round = self.name(surface);
        for i in 0..last {
            self.soup.quad([arc[i], arc[i + 1], ring[i + 1], ring[i]]);
        }
        self.mark(Place::On(round));
        let old = self.soup.triangles.len();
        self.soup
            .quad([arc[last], right, ring[last + 1], ring[last]]);
        self.soup.quad([left, arc[0], ring[0], ring[last + 3]]);
        self.mark(Place::Behind(round));
        self.hide(old);
    }

    /// The plane through some points, with the material of the tool at `inside`. `None` where they lie
    /// in no plane
    fn flat_through(&self, ring: &[PointId], inside: V3) -> Option<Surface> {
        let p = |i: usize| self.soup.points[ring[i]];
        let normal = (p(1) - p(0)).cross(p(2) - p(0)).unit();
        let over = |q: V3| (q - p(0)).dot(normal);
        let is_flat = (3..ring.len()).all(|i| over(p(i)).abs() <= LEVEL);
        let out = if over(inside) > 0.0 { -1.0 } else { 1.0 };
        is_flat.then(|| Surface::Flat {
            through: p(0),
            outward: Direction::of_unit(normal * out),
        })
    }

    /// Adds a triangle on the far side of a tool at a mixed corner, and remembers it
    fn lid(&mut self, t: [PointId; 3]) {
        self.soup.triangle(t);
        self.lids.push(t.map(|p| self.soup.points[p]));
    }

    /// The finished tool as a solid
    pub(super) fn finished(self) -> Result<EdgePart, Flaw> {
        let Self {
            soup,
            rounds,
            of,
            lids,
            backs,
        } = self;
        let made = soup.proven_either_way().map_err(|e| match Flaw::from(e) {
            // tools that cross each other or themselves have no room on the faces
            Flaw::Tangled => Flaw::TooLarge,
            other => other,
        })?;
        Ok(EdgePart {
            solid: made.with_places(&of, &rounds),
            lids,
            backs,
        })
    }
}

/// The ball that a patch lies on, or a flat for radius 0
#[derive(Clone, Copy)]
struct PatchBall {
    center: V3,
    radius: f64,
}

/// A free patch that is added to a tool for outer or inner edges
///
/// The tool lies in front of the patch if it takes away, and behind it if it fills. Along edges of
/// the other kind it ends in a wall that stands on their rounds. Its far side is a fan around the
/// outer corner where all edges turn the same way, and otherwise follows the patch
struct FreePatch<'a> {
    corner: &'a EdgeCorner,
    turns: &'a [Turn],
    /// The turn of the edges that this tool works on
    turn: Turn,
    facets: usize,
}

/// A contact at a free patch: the point on the face, and the one over it on the side of the tool
#[derive(Clone, Copy)]
struct Rim {
    on: PointId,
    over: PointId,
}

/// A side of a patch in the tool: the points along it, and the far end of the wall that stands on
/// it
struct Border {
    row: Vec<PointId>,
    top: Vec<PointId>,
    side: SkinBorder,
}

impl FreePatch<'_> {
    fn add_to(&self, t: &mut EdgeTool, up: V3) -> Result<Vec<Option<Ring>>, Flaw> {
        let c = self.corner;
        let n = c.sides.len();
        let facets = self.facets;
        let is_mixed = self.turns.iter().any(|&x| x != self.turn);
        let (left, right) = self.rims(t);
        let tip = (!is_mixed).then(|| t.point(c.center + up * self.turn.sign()));
        let mut rings = Vec::with_capacity(n);
        let mut borders: Vec<Border> = Vec::with_capacity(2 * n);
        for i in 0..n {
            let next = (i + 1) % n;
            let (ring, border) = self.edge_border(t, i, [right[i], left[i]], tip);
            rings.push(ring);
            borders.push(border);
            let (here, ahead) = (left[i], right[next]);
            if here.on != ahead.on {
                borders.push(self.face_border(t, i, [here, ahead], tip));
            }
        }
        let sides: Vec<SkinBorder> = borders.iter().map(|b| b.side).collect();
        let height = c.cuts[0].margin();
        // a filling goes a little beyond the patch, and the tool that comes after it for the outer
        // edges leaves the patch itself. Two tools that both end in it would not match to the last
        // digit
        let mut extra = 0.0;
        let skin = if is_mixed {
            let skin = CornerSkin::new(&sides)?;
            let tops: Vec<&[PointId]> = borders.iter().map(|b| &b.top[..]).collect();
            self.far_side(t, &skin, &tops, height);
            if self.turn == Turn::Inner {
                extra = 0.25 * height;
            }
            skin
        } else {
            let room = SkinRoom {
                corner: c.center,
                outs: c.cuts.iter().map(|cut| cut.outs()[0]).collect(),
                radii: c.cuts.iter().map(|cut| cut.radius).collect(),
                facets,
            };
            CornerSkin::within(&sides, &room)?
        };
        let patch = t.name(Surface::Free);
        t.mark(Place::Behind(patch));
        self.near_side(t, &skin, &borders, extra);
        t.mark(Place::On(patch));
        Ok(rings)
    }

    /// The contacts on the left and on the right of each edge
    fn rims(&self, t: &mut EdgeTool) -> (Vec<Rim>, Vec<Rim>) {
        let cuts = &self.corner.cuts;
        let n = cuts.len();
        // both ends of a round come from its center, to the last digit as in the rows that join them
        let ends: Vec<[V3; 2]> = cuts
            .iter()
            .map(|cut| [0, self.facets].map(|k| cut.on_round(k, self.facets)))
            .collect();
        // the points over both contacts of an edge lie on the side of the tool
        let over: Vec<[V3; 2]> = cuts
            .iter()
            .zip(self.turns)
            .zip(&ends)
            .map(|((cut, &turn), &[left, right])| {
                if turn == self.turn {
                    [cut.place(cut.left_out), cut.place(cut.right_out)]
                } else {
                    [
                        left - (cut.left_out - cut.left),
                        right - (cut.right_out - cut.right),
                    ]
                }
            })
            .collect();
        let mut rim = |on: V3, over: V3| Rim {
            on: t.point(on),
            over: t.point(over),
        };
        let left: Vec<Rim> = (0..n).map(|i| rim(ends[i][0], over[i][0])).collect();
        // where two rounds reach the same place on the face between them, they share the points
        // there
        let right = (0..n)
            .map(|i| {
                let before = (i + n - 1) % n;
                if (ends[before][0] - ends[i][1]).len() < SPECK {
                    left[before]
                } else {
                    rim(ends[i][1], over[i][1])
                }
            })
            .collect();
        (left, right)
    }

    /// The side of the patch along the round of an edge, and the ring where that begins if the tool
    /// works on it
    fn edge_border(
        &self,
        t: &mut EdgeTool,
        i: usize,
        [right, left]: [Rim; 2],
        tip: Option<PointId>,
    ) -> (Option<Ring>, Border) {
        let facets = self.facets;
        let cut = &self.corner.cuts[i];
        let points: Vec<V3> = (1..facets)
            .map(|k| cut.on_round(facets - k, facets))
            .collect();
        // from the right contact over the round to the left one
        let mut row = vec![right.on];
        row.extend(points.iter().map(|&p| t.point(p)));
        row.push(left.on);
        let (ring, top) = if self.turns[i] == self.turn {
            let ridge = t.point(cut.outer_corner());
            let mut ring: Ring = row.iter().rev().copied().collect();
            ring.extend([right.over, ridge, left.over]);
            if let Some(tip) = tip {
                t.soup.triangle([tip, ridge, right.over]);
                t.soup.triangle([tip, left.over, ridge]);
            }
            (Some(ring), vec![right.over, ridge, left.over])
        } else {
            let height = cut.margin() * self.turn.sign();
            // the direction out of the material on the round
            let out = |p: V3| (p - cut.at - cut.center).unit() * self.turns[i].sign();
            let mut top = vec![right.over];
            top.extend(points.iter().map(|&p| t.point(p + out(p) * height)));
            top.push(left.over);
            wall_between(t, &row, &top);
            (None, top)
        };
        let side = SkinBorder::round(
            cut.at + cut.center,
            [cut.right - cut.center, cut.left - cut.center],
            cut.radius,
            cut.along * -1.0,
        );
        (ring, Border { row, top, side })
    }

    /// The side of the patch that follows the face from one round to the next
    fn face_border(
        &self,
        t: &mut EdgeTool,
        i: usize,
        [here, ahead]: [Rim; 2],
        tip: Option<PointId>,
    ) -> Border {
        let facets = self.facets;
        let cuts = &self.corner.cuts;
        let (cut, next) = (&cuts[i], &cuts[(i + 1) % cuts.len()]);
        let normal = cut.outs()[0] * self.turns[i].sign();
        let (from, to) = (t.soup.points[here.on], next.on_round(facets, facets));
        let side = SkinBorder::on_face(normal, from, cut.along, to, next.along);
        let mut row = vec![here.on];
        for k in 1..facets {
            row.push(t.point(side.at(k as f64 / facets as f64)));
        }
        row.push(ahead.on);
        let mut top = vec![here.over];
        if let Some(tip) = tip {
            t.soup.triangle([tip, ahead.over, here.over]);
            t.soup.triangle([here.over, ahead.over, ahead.on]);
            for w in row.windows(2) {
                t.soup.triangle([here.over, w[1], w[0]]);
            }
        } else {
            let lift = t.soup.points[here.over] - from;
            for &p in &row[1..facets] {
                let raised = t.soup.points[p] + lift;
                top.push(t.point(raised));
            }
            top.push(ahead.over);
            wall_between(t, &row, &top);
        }
        Border { row, top, side }
    }

    /// Triangles from the middle of the patch to each of its sides
    fn near_side(&self, t: &mut EdgeTool, skin: &CornerSkin, borders: &[Border], extra: f64) {
        let facets = self.facets;
        let hub = t.point(skin.place_over(v2(0.0, 0.0), extra));
        let spokes: Vec<Vec<PointId>> = borders
            .iter()
            .enumerate()
            .map(|(i, border)| {
                let mut spoke = vec![hub];
                for k in 1..facets {
                    spoke.push(t.point(skin.place_over(skin.towards_corner(i, k, facets), extra)));
                }
                spoke.push(border.row[0]);
                spoke
            })
            .collect();
        for (i, border) in borders.iter().enumerate() {
            let next = &spokes[(i + 1) % borders.len()];
            t.patch(&spokes[i], next, &border.row, |j, k| {
                skin.place_over(skin.on_map(i, (j, k), facets), extra)
            });
        }
    }

    /// Closes the tool of a mixed corner with a copy of its patch, `height` in front of a cut or
    /// behind a filling
    ///
    /// A fan around one point would cross itself, because no point sees all edges of such a tool.
    /// What lies past the copy is cut loose, or closed in, and `without_chips` drops it. The copy
    /// has the facets of the patch, so that the gap between them is as wide everywhere
    fn far_side(&self, t: &mut EdgeTool, skin: &CornerSkin, tops: &[&[PointId]], height: f64) {
        let facets = self.facets;
        let n = skin.side_count();
        let extra = height * self.turn.sign();
        let mut add = |p: V2| t.point(skin.place_over(p, extra));
        // the points lie on rings around the middle of the map, with one more for each side on
        // every ring
        let mut points: Vec<Vec<PointId>> = vec![vec![add(v2(0.0, 0.0))]];
        for j in 1..facets {
            let places = (0..n).flat_map(|i| (0..j).map(move |k| (i, k)));
            points.push(
                places
                    .map(|(i, k)| add(skin.on_map(i, (j, k), facets)))
                    .collect(),
            );
        }
        for [a, b, c] in skin_triangles(n, facets - 1) {
            t.lid([a, c, b].map(|(ring, k)| points[ring][k]));
        }
        let last = facets - 1;
        let edge = &points[last];
        for (i, high) in tops.iter().enumerate() {
            // a strip from the last ring to the wall, whose far end has points of its own
            let low: Vec<PointId> = (0..=last)
                .map(|k| edge[(i * last + k) % edge.len()])
                .collect();
            let (mut a, mut b) = (0, 0);
            while a < last || b + 1 < high.len() {
                // the one that is behind goes on. Where a round goes on there are three points, and
                // only the outer corner in the middle sees the whole ring over it
                let is_wall_behind = if high.len() == 3 {
                    b == 0
                } else {
                    (2 * b + 1) * last <= (2 * a + 1) * (high.len() - 1)
                };
                if a == last || b + 1 < high.len() && is_wall_behind {
                    t.lid([low[a], high[b + 1], high[b]]);
                    b += 1;
                } else {
                    t.lid([low[a], low[a + 1], high[b]]);
                    a += 1;
                }
            }
        }
    }
}

/// The wall between the side of a patch and its far end
fn wall_between(t: &mut EdgeTool, row: &[PointId], top: &[PointId]) {
    for (low, high) in row.windows(2).zip(top.windows(2)) {
        t.soup.quad([low[1], low[0], high[0], high[1]]);
    }
}

/// The triangles between `rings` rings around a point, each with one more point for every side. A
/// point is given by its ring and its place on that
fn skin_triangles(sides: usize, rings: usize) -> Vec<[(usize, usize); 3]> {
    let mut out = Vec::new();
    for j in 0..rings {
        let low = (sides * j).max(1);
        let high = sides * (j + 1);
        for i in 0..sides {
            for k in 0..=j {
                let a = (j, (i * j + k) % low);
                let c = (j + 1, (i * (j + 1) + k + 1) % high);
                out.push([a, (j + 1, (i * (j + 1) + k) % high), c]);
                if k < j {
                    out.push([a, c, (j, (i * j + k + 1) % low)]);
                }
            }
        }
    }
    out
}
