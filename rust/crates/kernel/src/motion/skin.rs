//! What stays of the surface of a part when everything near its surface is taken away
//!
//! Two parts share a ball of a radius just when the two sets of points that are at least that deep
//! in them meet. While the parts move, these sets first meet where their surfaces do, as long as
//! they are apart at the start. So a proof that the two skins stay apart over the whole way also
//! proves that the parts never go deeper into each other, however thin they are

use std::f64::consts::PI;

use super::search::Facets;
use crate::ball::{NearSurface, facet_gap2};
use crate::bounds::Bounds;
use crate::ids::{PointId, Table, Triangle};
use crate::slide::touch::square_to;
use crate::solid::Solid;
use crate::tree::BoxTree;
use crate::trig::{atan2, sin_cos};
use crate::vector::{ORIGIN, V3, v3};

/// How far a skin may miss the exact surface around edges and corners, as a share of the depth
const OFF: f64 = 0.04;

/// The most that one flat piece turns around an edge, in radians. Its middle is then 0.031 of the
/// depth away from the round surface
const TURN: f64 = 0.5;

/// A gap between two flat pieces that turns by less needs no piece of its own, in radians. The
/// middle of the gap is half of that share of the depth away from both
const SMALL_TURN: f64 = 2.0 * OFF;

/// A corner needs pieces of a ball when the ways into the material around it do not fit into a ball
/// of this size, however little each of its edges turns
///
/// What a corner adds to the skin lies between these ways. A point between some points in a ball is
/// no farther than its radius from one of them, and the round surface is no farther than half of
/// the square of it from there. Both together are less than `OFF`
const SMALL_CONE: f64 = 0.038;

/// An edge that turns by less is flat, in radians
const FLAT: f64 = 1e-9;

/// How often an eighth of a ball around a corner is parted, so that a piece is at most as large as
/// one around an edge
const PARTINGS: u32 = 2;

/// Two skins that are this close may meet, as a share of the depth. Both may be off
pub(super) const CLEAR: f64 = 2.0 * OFF;

/// And from here on they count as meeting, so that a search always ends
pub(super) const MEET: f64 = CLEAR + 0.01;

/// Two skins that meet are deep in both parts where the place between them is at least this share
/// of the depth away from both surfaces. Pieces that are cut off as not deep enough, and the
/// largest ones that are not cut any more, leave more than that
pub(super) const BETWEEN: f64 = 0.86;

/// What a piece of a skin that is all inside of another skin has at least, as a share of the depth
pub(super) const INSIDE: f64 = 1.0 - OFF;

/// Pieces are not cut any smaller than this share of the depth
const SMALLEST: f64 = 0.025;

/// Corners of pieces after a cut that are nearer than this are one, in mm
const SAME: f64 = 1e-9;

/// The surface of what lies deeper in a solid than some depth, and a little more
///
/// Every point of that surface is within `OFF` of a piece. Pieces that reach into places which are
/// not that deep stay where they are hard to cut off, and [`Skin::cut_at`] removes them on demand
#[derive(Clone)]
pub(super) struct Skin<'a> {
    solid: &'a Solid,
    near: NearSurface,
    depth: f64,
    pieces: Vec<[V3; 3]>,
}

/// The way into the material from each triangle, if it has an area
type Ways = Table<Triangle, Option<V3>>;

/// A side of a cut: what lies ahead of the plane goes away
struct Cut {
    along: V3,
    at: f64,
}

impl Cut {
    fn through(p: V3, along: V3) -> Self {
        Self {
            along,
            at: along.dot(p),
        }
    }

    fn past(&self, p: V3) -> f64 {
        self.along.dot(p) - self.at
    }
}

impl<'a> Skin<'a> {
    pub(super) fn of(solid: &'a Solid, depth: f64) -> Self {
        let mut skin = Self {
            solid,
            near: NearSurface::of(solid),
            depth,
            pieces: Vec::with_capacity(solid.triangle_count() * 2),
        };
        let inward = inward_of(solid);
        let moved = |(p, n): ([V3; 3], &Option<V3>)| n.map(|n| p.map(|x| x + n * depth));
        let mut raw: Vec<_> = solid
            .places()
            .zip(inward.iter())
            .filter_map(moved)
            .collect();
        let mut zones = skin.wrap_edges(&inward, &mut raw);
        let near = depth * (1.0 - OFF);
        let faces = solid.places().zip(inward.iter());
        zones.extend(faces.filter_map(|(t, n)| Some(Zone::over(t, (*n)?, near))));
        skin.trim(&zones, raw);
        skin
    }

    /// Something that a search can use
    pub(super) fn facets(&self) -> Facets {
        let boxes = self.pieces.iter().map(Bounds::of).collect();
        Facets {
            triangles: self.pieces.clone(),
            tree: BoxTree::new(boxes),
        }
    }

    /// Whether a place is in the solid and at least this share of the depth away from its surface
    pub(super) fn holds(&self, p: V3, share: f64) -> bool {
        let least = self.depth * share;
        self.near.nearest2(p, least * least) >= least * least && self.solid.contains(p)
    }

    /// Places on all pieces. A skin that lies all inside of something has one of them there
    pub(super) fn places(&self) -> impl Iterator<Item = V3> {
        let pieces = self.pieces.iter();
        pieces.flat_map(|&p| [middle(p), p[0], p[1], p[2]])
    }

    pub(super) fn depth(&self) -> f64 {
        self.depth
    }

    /// Adds round pieces along hollow edges and around their ends. Elsewhere the moved triangles
    /// cross each other and leave no hole
    ///
    /// Each place on the skin belongs to the triangle, the edge or the corner that is the nearest to
    /// it. So it is enough that each of these has pieces within `OFF` of all of its own places, and
    /// many small turns behind each other do not add up
    ///
    /// Gives the zones along these edges that are too near to be on the skin
    fn wrap_edges(&self, inward: &Ways, out: &mut Vec<[V3; 3]>) -> Vec<Zone> {
        let near = self.depth * (1.0 - OFF);
        let mut zones = Vec::new();
        let s = self.solid;
        let mut is_hollow = Table::filled(s.points().len(), false);
        let cones = self.cones(inward);
        for (h, &back) in s.pair().numbered() {
            let (own, other) = (inward[h.triangle()], inward[back.triangle()]);
            // a triangle without an area hides how the surface turns on its other side
            let is_hidden = other.is_none();
            let Some(m) = own else { continue };
            let n = other.unwrap_or(m * -1.0);
            let (from, to) = (s.corner(h), s.corner(back));
            if (to - from).len() == 0.0 {
                continue;
            }
            let axis = (to - from).unit();
            let turn = atan2(axis.dot(m.cross(n)), m.dot(n));
            // the two sides of a slit without a width may look away from each other or not
            let is_slit = is_hidden || turn.abs() > PI - 1e-3;
            if turn > -FLAT && !is_slit {
                continue;
            }
            let has_gap = turn < -SMALL_TURN || is_slit;
            for end in [h, back].map(|h| s.corners()[h]) {
                is_hollow[end] |= has_gap || cones[end].size().len() / 2.0 > SMALL_CONE;
            }
            if h > back && !is_hidden {
                continue;
            }
            let ways: &[f64] = if is_slit { &[-PI, PI] } else { &[turn] };
            for turn in ways {
                let steps = (turn.abs() / TURN).ceil();
                let across = axis.cross(m);
                let spoke = |k: f64| {
                    let (sin, cos) = sin_cos(turn * k / steps);
                    m * cos + across * sin
                };
                let mut k = 0.0;
                while k < steps {
                    let (a, b) = (spoke(k), spoke(k + 1.0));
                    zones.push(Zone::beside([from, to], [a, b], near));
                    if has_gap {
                        let (a, b) = (a * self.depth, b * self.depth);
                        out.push([from + a, to + a, to + b]);
                        out.push([from + a, to + b, from + b]);
                    }
                    k += 1.0;
                }
            }
        }
        self.wrap_corners(inward, &is_hollow, out);
        zones
    }

    /// How far the ways into the material spread around each corner
    fn cones(&self, inward: &Ways) -> Table<PointId, Bounds> {
        let s = self.solid;
        let mut cones = Table::filled(s.points().len(), Bounds::NONE);
        for (h, &at) in s.corners().numbered() {
            if let Some(m) = inward[h.triangle()] {
                cones[at] = cones[at].with(m);
            }
        }
        cones
    }

    fn wrap_corners(
        &self,
        inward: &Ways,
        is_hollow: &Table<PointId, bool>,
        out: &mut Vec<[V3; 3]>,
    ) {
        let s = self.solid;
        // the edges that leave each such corner, and the way into the material there
        let mut ways = Table::<PointId, Vec<V3>>::filled(is_hollow.len(), Vec::new());
        let mut into = Table::<PointId, V3>::filled(is_hollow.len(), ORIGIN);
        for (h, &back) in s.pair().numbered() {
            let at = s.corners()[h];
            if !is_hollow[at] {
                continue;
            }
            let along = s.corner(back) - s.corner(h);
            if along.len() == 0.0 {
                continue;
            }
            ways[at].push(along.unit());
            if let Some(m) = inward[h.triangle()] {
                let last = s.corner(h.before()) - s.corner(h);
                // weighted by the angle of each triangle, which tells inside from outside
                let angle = atan2(along.cross(last).len(), along.dot(last));
                into[at] = into[at] + m * angle;
            }
        }
        for (at, &p) in s.points().numbered() {
            if !is_hollow[at] {
                continue;
            }
            for x in [-1.0, 1.0] {
                for y in [-1.0, 1.0] {
                    for z in [-1.0, 1.0] {
                        let eighth = [v3(x, 0.0, 0.0), v3(0.0, y, 0.0), v3(0.0, 0.0, z)];
                        let around = Corner {
                            at: p,
                            ways: &ways[at],
                            into: into[at],
                            depth: self.depth,
                        };
                        around.wrap(eighth, PARTINGS, out);
                    }
                }
            }
        }
    }

    /// Cuts off what is nearer to some triangle than the depth. That is not on the surface that is
    /// looked for
    fn trim(&mut self, zones: &[Zone], raw: Vec<[V3; 3]>) {
        let tree = BoxTree::new(zones.iter().map(|z| z.around).collect());
        let (mut stack, mut found) = (Vec::new(), Vec::new());
        for piece in raw {
            let mut left = vec![piece.to_vec()];
            tree.neighbors(Bounds::of(&piece), &mut stack, &mut found);
            for &z in &found {
                let zone = &zones[z as usize];
                left = left.into_iter().flat_map(|p| zone.without(p)).collect();
                if left.is_empty() {
                    break;
                }
            }
            for shape in left {
                let (Some(&first), rest) = (shape.first(), &shape[1..]) else {
                    continue;
                };
                for w in rest.windows(2) {
                    self.keep([first, w[0], w[1]]);
                }
            }
        }
    }

    /// Adds a piece unless all of it is too near to the surface
    fn keep(&mut self, piece: [V3; 3]) {
        if !self.is_shallow(piece) {
            self.pieces.push(piece);
        }
    }

    fn is_shallow(&self, piece: [V3; 3]) -> bool {
        let center = middle(piece);
        let around = piece
            .iter()
            .fold(0.0, |r, p| f64::max(r, (*p - center).len()));
        let least = self.depth * (1.0 - OFF) - around;
        least > 0.0 && self.near.nearest2(center, least * least) < least * least
    }

    /// Cuts the pieces around a place, which is not deep in the solid, until only those stay that
    /// are deep enough. False when nothing was left to cut
    pub(super) fn cut_at(&mut self, p: V3) -> bool {
        let reach = self.depth * MEET;
        let is_near = |piece: [V3; 3]| facet_gap2(p, piece) <= reach * reach;
        let smallest = SMALLEST * self.depth;
        let (mut open, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pieces)
            .into_iter()
            .partition(|&piece| is_near(piece));
        self.pieces = kept;
        let mut is_cut = false;
        while let Some(piece) = open.pop() {
            let (e, long) = longest(piece);
            if !is_near(piece) {
                self.pieces.push(piece);
            } else if self.is_shallow(piece)
                || long <= smallest && !self.solid.contains(middle(piece))
            {
                is_cut = true;
            } else if long <= smallest {
                self.pieces.push(piece);
            } else {
                is_cut = true;
                let [a, b, c] = [e, (e + 1) % 3, (e + 2) % 3].map(|i| piece[i]);
                let half = (a + b) * 0.5;
                open.extend([[a, half, c], [half, b, c]]);
            }
        }
        is_cut
    }
}

/// The ways into the material from a corner
struct Corner<'a> {
    at: V3,
    /// Along the edges that leave it
    ways: &'a [V3],
    into: V3,
    depth: f64,
}

impl Corner<'_> {
    /// Adds what a part of the ball around the corner has in common with the skin. A point there
    /// has the corner as the nearest place, so it lies behind all edges
    fn wrap(&self, part: [V3; 3], partings: u32, out: &mut Vec<[V3; 3]>) {
        let is_ahead = |way: &V3| part.iter().all(|u| u.dot(*way) > 1e-9);
        if self.ways.iter().any(is_ahead) || part.iter().all(|u| u.dot(self.into) < 0.0) {
            return;
        }
        if partings == 0 {
            out.push(part.map(|u| self.at + u * self.depth));
            return;
        }
        let [a, b, c] = part;
        let [ab, bc, ca] = [(a, b), (b, c), (c, a)].map(|(p, q)| (p + q).unit());
        for smaller in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
            self.wrap(smaller, partings - 1, out);
        }
    }
}

fn inward_of(s: &Solid) -> Ways {
    let ways: Vec<_> = s
        .places()
        .map(|p| {
            let across = square_to(p);
            (across.len() > 0.0).then(|| across.unit() * -1.0)
        })
        .collect();
    ways.into()
}

fn middle(p: [V3; 3]) -> V3 {
    (p[0] + p[1] + p[2]) * (1.0 / 3.0)
}

/// The longest side of a triangle, and its length
fn longest(p: [V3; 3]) -> (usize, f64) {
    (0..3)
        .map(|e| (e, (p[(e + 1) % 3] - p[e]).len()))
        .fold((0, 0.0), |best, x| if x.1 > best.1 { x } else { best })
}

/// Places that are nearer to something of the surface than the depth
struct Zone {
    /// It lies behind all of these
    sides: [Cut; 5],
    around: Bounds,
}

impl Zone {
    /// Everything straight above or below a triangle and nearer to it than `near`
    fn over(t: [V3; 3], inward: V3, near: f64) -> Self {
        let side = |e: usize| {
            let along = t[(e + 1) % 3] - t[e];
            // the triangle goes around to the left as seen from outside
            Cut::through(t[e], inward.cross(along).unit())
        };
        let up = inward * near;
        let ends = t.iter().flat_map(|&p| [p + up, p - up]);
        Self {
            around: ends.fold(Bounds::NONE, Bounds::with),
            // the plane that lies deeper in the solid comes first, so that most cuts leave one
            // large piece
            sides: [
                Cut::through(t[0] + up, inward),
                Cut::through(t[0] - up, inward * -1.0),
                side(0),
                side(1),
                side(2),
            ],
        }
    }

    /// Everything between two directions square to an edge and nearer to it than `near`
    fn beside([from, to]: [V3; 2], [a, b]: [V3; 2], near: f64) -> Self {
        let along = (to - from).unit();
        // the flat end between the two is a little nearer than the round one
        let out = (a + b).unit();
        let far = near * out.dot(a);
        let turn = a.cross(b).dot(along).signum();
        let corners = [from, to].map(|p| [p, p + a * near, p + b * near]);
        Self {
            around: corners
                .into_iter()
                .flatten()
                .fold(Bounds::NONE, Bounds::with),
            sides: [
                Cut::through(from + out * far, out),
                Cut::through(from, a.cross(along) * turn),
                Cut::through(from, along.cross(b) * turn),
                Cut::through(from, along * -1.0),
                Cut::through(to, along),
            ],
        }
    }

    /// The pieces of a flat shape that are outside of at least one side
    fn without(&self, shape: Vec<V3>) -> Vec<Vec<V3>> {
        // most shapes are beside the zone
        let is_beside = |c: &Cut| shape.iter().all(|&p| c.past(p) >= -SAME);
        if self.sides.iter().any(is_beside) {
            return vec![shape];
        }
        let mut common = shape.clone();
        for c in &self.sides {
            common = parted(&common, c).1;
            if common.len() < 3 {
                return vec![shape];
            }
        }
        // a side that does not touch what goes away would only make more pieces of the rest
        let bounds_it = |c: &&Cut| common.iter().any(|&p| c.past(p) >= -SAME);
        let mut out = Vec::new();
        let mut inside = shape;
        for c in self.sides.iter().filter(bounds_it) {
            let (ahead, behind) = parted(&inside, c);
            if ahead.len() >= 3 {
                out.push(ahead);
            }
            inside = behind;
        }
        out
    }
}

/// What of a flat shape lies ahead of a plane, and what behind it
fn parted(shape: &[V3], c: &Cut) -> (Vec<V3>, Vec<V3>) {
    let past: Vec<f64> = shape.iter().map(|&p| c.past(p)).collect();
    if past.iter().all(|&x| x <= SAME) {
        return (Vec::new(), shape.to_vec());
    }
    if past.iter().all(|&x| x >= -SAME) {
        return (shape.to_vec(), Vec::new());
    }
    let (mut ahead, mut behind) = (Vec::new(), Vec::new());
    for (i, &p) in shape.iter().enumerate() {
        let j = (i + 1) % shape.len();
        let (here, there) = (past[i], past[j]);
        if here >= 0.0 {
            ahead.push(p);
        }
        if here <= 0.0 {
            behind.push(p);
        }
        if (here > 0.0 && there < 0.0) || (here < 0.0 && there > 0.0) {
            let on = p + (shape[j] - p) * (here / (here - there));
            ahead.push(on);
            behind.push(on);
        }
    }
    (ahead, behind)
}
