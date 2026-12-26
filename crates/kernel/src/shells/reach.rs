//! What a layer over some faces of a solid is made of, to tell for any place whether it lies in it
//!
//! A distance to the faces alone does not tell, as a layer ends beside an open face. The rules for
//! that are those of the exact way, so that both ways to build a wall agree

use std::collections::HashMap;
use std::f64::consts::PI;

use crate::bounds::Bounds;
use crate::edge::SAME_FACE;
use crate::ids::{PointId, Side, Table, Triangle, id};
use crate::solid::Solid;
use crate::tolerance::SPECK;
use crate::topology::angle_between;
use crate::tree::BoxTree;
use crate::vector::V3;
use crate::winding::Surrounding;

/// How far strips go on beyond the place where the layer ends, in cells
const STRIP_LAP: f64 = 3.0;
/// Faces that meet at a smaller angle than this have no clear edge between them, as a sine
const LEAST_CREASE: f64 = 0.2;
/// How much farther than square to it a spot under the plane of an open face can be from the rim,
/// at a corner
const CORNER_REACH: f64 = 1.5;
/// How much farther it can be where the next facet of the face leans by up to 20 degrees more, in
/// depths
const FACET_REACH: f64 = 0.35;
/// A rim can turn by 20 degrees and still go on smoothly, so this angle ends its other side
const PAST_STRAIGHT: f64 = PI * 200.0 / 180.0;

id! {
    /// A triangle of [`WallReach::walls`], in the order of their tree
    Facet
}

id! {
    /// A plane in which a layer ends
    EndId
}

/// The side of the kept faces on which a layer lies
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReachSide {
    /// In the material
    Inside,
    /// Around it
    Outside,
}

impl ReachSide {
    /// 1 for the outside and -1 for the inside
    pub(super) fn sign(self) -> f64 {
        match self {
            Self::Inside => -1.0,
            Self::Outside => 1.0,
        }
    }
}

/// A layer of even depth over the kept faces
pub(super) struct WallReach {
    /// The kept triangles, and strips that carry their planes on over sharp rims
    pub(super) walls: Surrounding,
    pub(super) facets: Table<Facet, WallFacet>,
    /// The facets around each point
    pub(super) fans: Table<PointId, Vec<Facet>>,
    pub(super) ends: Table<EndId, WallEnd>,
    pub(super) ends_at: BoxTree,
    /// The farthest that a spot on `walls` lies from an end that counts for it
    pub(super) longest: f64,
    pub(super) side: ReachSide,
    pub(super) depth: f64,
    /// Whether no face is open, so that the distance to the solid says it all
    pub(super) is_whole: bool,
}

/// A triangle of the walls
#[derive(Clone, Copy, Debug)]
pub(super) struct WallFacet {
    pub(super) corners: [PointId; 3],
    pub(super) part: WallPart,
    /// The side of a strip that continues an edge between two kept faces
    pub(super) edge: Option<StripEdge>,
}

/// What a triangle of the walls belongs to
#[derive(Clone, Copy, Debug)]
pub(super) enum WallPart {
    Face,
    /// A strip on which the layer ends at this end
    Stopped(EndId),
    /// A strip that carries the layer on through an open face. It counts only on the side of that
    /// face where the layer comes from, as `out` points to the other one
    Through {
        from: V3,
        out: V3,
    },
}

/// A side of a strip that continues the edge between its face and another one. The layer has a round
/// over it, up to the other face
#[derive(Clone, Copy, Debug)]
pub(super) struct StripEdge {
    /// The place of the side in its triangle, and of the corner at the rim
    pub(super) side: usize,
    pub(super) rim: usize,
    /// The direction of the other face
    pub(super) other: V3,
}

/// A plane in which the layer over a face ends, at a side that the face shares with an open one
#[derive(Clone, Copy, Debug)]
pub(super) struct WallEnd {
    pub(super) from: V3,
    pub(super) to: V3,
    /// The direction of the kept face
    pub(super) face: V3,
    /// Points out of the layer
    pub(super) out: V3,
    pub(super) counts: EndCounts,
    /// Whether it also counts for spots beyond the start of the side, and beyond its end
    pub(super) past_from: bool,
    pub(super) past_to: bool,
}

/// For which spots of its face an end counts
#[derive(Clone, Copy, Debug)]
pub(super) enum EndCounts {
    /// Only for those on the side itself, as it is square to the face or the side is a point
    OnSide,
    /// Also for those near it, as its plane moves along the face by this much for each mm above it
    Leaning(f64),
}

impl EndCounts {
    fn lean(self) -> f64 {
        match self {
            Self::OnSide => 0.0,
            Self::Leaning(lean) => lean,
        }
    }
}

impl WallEnd {
    /// How far from the side the spot under a place can be for the end to count, if the place is
    /// `gap` above it
    pub(super) fn reach(&self, gap: f64, depth: f64) -> f64 {
        match self.counts {
            EndCounts::Leaning(lean) => CORNER_REACH * lean * gap + FACET_REACH * depth,
            EndCounts::OnSide => 0.0,
        }
    }

    /// How far a place is past the plane, below zero in front of it
    pub(super) fn past(&self, p: V3) -> f64 {
        (p - self.from).dot(self.out)
    }
}

/// A side between a kept face and an open one
#[derive(Clone, Copy, Debug)]
struct Rim {
    from: PointId,
    to: PointId,
    /// The direction of the kept face
    face: V3,
    /// Along the kept face, across the side
    over: V3,
    /// How far the plane of the kept face goes on in that direction
    length: f64,
    part: WallPart,
}

impl Rim {
    fn ends(&self) -> [PointId; 2] {
        [self.from, self.to]
    }
}

/// How the side of a strip goes on from the point where its rim meets another one
#[derive(Clone, Copy, Debug)]
struct Beyond {
    way: V3,
    /// Whether both strips have it as their side
    is_shared: bool,
    /// Whether it continues the edge between their faces
    is_edge: bool,
}

impl Rim {
    /// Straight on, without a word from the other one
    fn alone(&self) -> Beyond {
        Beyond {
            way: self.over * self.length,
            is_shared: false,
            is_edge: false,
        }
    }

    fn beyond(&self, other: &Self) -> Beyond {
        let length = self.length.max(other.length);
        let edge = self.face.cross(other.face);
        if edge.len() > LEAST_CREASE {
            // the edge between the two faces goes on straight, as it lies in both planes
            let edge = if edge.dot(self.over) < 0.0 {
                edge * -1.0
            } else {
                edge
            };
            let (own, across) = (edge.dot(self.over), edge.dot(other.over));
            return if own <= LEAST_CREASE {
                self.alone()
            } else if across > LEAST_CREASE && other.length > 0.0 {
                Beyond {
                    way: edge * (length / own.min(across)),
                    is_shared: true,
                    is_edge: true,
                }
            } else {
                Beyond {
                    way: edge * (self.length / own),
                    is_shared: false,
                    is_edge: true,
                }
            };
        }
        // the more the ways turn, the shorter their sum gets and the farther out the corner lies
        let sum = self.over + other.over;
        if sum.dot(sum) > 0.5 && other.length > 0.0 {
            Beyond {
                way: sum * (2.0 * length / sum.dot(sum)),
                is_shared: true,
                is_edge: false,
            }
        } else {
            self.alone()
        }
    }
}

/// The kept triangles and strips, before there is a tree over them
struct Pieces {
    points: Table<PointId, V3>,
    facets: Vec<WallFacet>,
}

impl WallReach {
    /// A layer over the kept triangles of a solid. The strips beside them go on far enough for a
    /// grid with cells of this size
    pub(super) fn new(
        s: &Solid,
        kept: &Table<Triangle, bool>,
        side: ReachSide,
        depth: f64,
        cell: f64,
    ) -> Self {
        let mut pieces = Pieces {
            points: s.points().clone(),
            facets: Vec::new(),
        };
        for t in kept.marked() {
            pieces.facets.push(WallFacet {
                corners: t.sides().map(|h| s.corners()[h]),
                part: WallPart::Face,
                edge: None,
            });
        }
        let is_rim = |h: Side| kept[h.triangle()] && !kept[s.pair()[h].triangle()];
        let sides: Vec<Side> = s.corners().ids().filter(|&h| is_rim(h)).collect();
        let mut ends: Table<EndId, WallEnd> = Table::new();
        let mut rims: Vec<Rim> = Vec::new();
        for &h in &sides {
            rims.push(s.rim(kept, h, (side, depth, cell), &mut ends));
        }
        lean_together(&rims, &mut ends);
        for &h in &sides {
            for at in [RimEnd::Start, RimEnd::Finish] {
                s.ends_at_point(kept, h, at, side, &mut ends);
            }
        }
        // a strip can go on far along an edge that leans, and the end at its rim holds for all of it
        let strips = pieces.add_strips(&rims, side);
        let longest = ends
            .iter()
            .fold(strips, |most, e| most.max(e.reach(depth, depth)));
        let place = |f: &WallFacet| f.corners.map(|v| pieces.points[v]);
        let boxes = pieces.facets.iter().map(|f| Bounds::of(&place(f)));
        let order = BoxTree::new(boxes.collect());
        let walls = Surrounding::over(&order, |t| place(&pieces.facets[t]));
        let own = order.order.iter().map(|&t| pieces.facets[t as usize]);
        let facets: Table<Facet, WallFacet> = own.collect();
        let mut fans = Table::filled(pieces.points.len(), Vec::new());
        for (t, f) in facets.numbered() {
            for v in f.corners {
                fans[v].push(t);
            }
        }
        Self {
            walls,
            facets,
            fans,
            ends_at: BoxTree::new(ends.iter().map(|e| Bounds::of(&[e.from, e.to])).collect()),
            ends,
            longest,
            side,
            depth,
            is_whole: kept.iter().all(|&k| k),
        }
    }
}

/// Over the edge between two faces the layer leans by all angles between theirs, so an end there
/// reaches as far as the one that leans more
fn lean_together(rims: &[Rim], ends: &mut Table<EndId, WallEnd>) {
    let stopped = |r: &Rim| match r.part {
        WallPart::Stopped(end) => Some((r.ends(), end)),
        WallPart::Face | WallPart::Through { .. } => None,
    };
    let mut most: HashMap<PointId, f64> = HashMap::new();
    for (points, end) in rims.iter().filter_map(stopped) {
        let lean = ends[end].counts.lean();
        for v in points {
            let known = most.entry(v).or_insert(0.0);
            *known = known.max(lean);
        }
    }
    for (points, end) in rims.iter().filter_map(stopped) {
        let [a, b] = points.map(|v| most[&v]);
        ends[end].counts = EndCounts::Leaning(a.max(b));
    }
}

/// One end of the side between a kept face and an open one
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RimEnd {
    Start,
    Finish,
}

impl RimEnd {
    /// The side of a triangle that leaves or enters the point, as the rim does there, and the other
    /// one
    fn sides(self, h: Side) -> [Side; 2] {
        match self {
            Self::Start => [h, h.before()],
            Self::Finish => [h.after(), h],
        }
    }

    /// The side over which the next triangle around the point lies, away from the rim
    fn next(self, h: Side) -> Side {
        match self {
            Self::Start => h.before(),
            Self::Finish => h.after(),
        }
    }
}

impl Solid {
    /// The angle of the triangle at a point of a rim
    fn corner_angle(&self, at: RimEnd, h: Side) -> f64 {
        let [on, back] = at.sides(h);
        angle_between(self.along(on), self.along(back) * -1.0)
    }

    /// The rim at a side between a kept face and an open one. Adds the end of the layer there
    fn rim(
        &self,
        kept: &Table<Triangle, bool>,
        h: Side,
        (side, depth, cell): (ReachSide, f64, f64),
        ends: &mut Table<EndId, WallEnd>,
    ) -> Rim {
        let [a, b] = [h, h.after()];
        let (from, to) = (self.corner(a), self.corner(b));
        let (face, open) = (self.unit_normal(h), self.unit_normal(self.pair()[h]));
        let over = self.along(h).cross(face);
        let turn = face.dot(open);
        let end = WallEnd {
            from,
            to,
            face,
            out: over,
            counts: EndCounts::OnSide,
            past_from: true,
            past_to: true,
        };
        let rim = Rim {
            from: self.corners()[a],
            to: self.corners()[b],
            face,
            over,
            length: 0.0,
            part: WallPart::Face,
        };
        if turn.abs() > SAME_FACE {
            ends.push(end);
            return rim;
        }
        // where the far side of the layer meets the plane of the open face, seen from the rim
        let rise = open.dot(over);
        let far = -side.sign() * depth * turn / rise;
        // elsewhere the layer goes on through the open face, and a Boolean ends it there
        if rise * side.sign() <= 0.0 {
            return Rim {
                length: far.max(0.0) + STRIP_LAP * cell,
                part: WallPart::Through {
                    from,
                    out: open * -side.sign(),
                },
                ..rim
            };
        }
        let end = ends.push(WallEnd {
            out: open * side.sign(),
            counts: EndCounts::Leaning((turn / rise).abs()),
            past_from: self.goes_past(kept, h, RimEnd::Start),
            past_to: self.goes_past(kept, h, RimEnd::Finish),
            ..end
        });
        Rim {
            length: if far > 1e-9 * depth {
                far + STRIP_LAP * cell
            } else {
                0.0
            },
            part: WallPart::Stopped(end),
            ..rim
        }
    }

    /// Whether the plane that ends the layer at a rim goes on past an end of the rim
    ///
    /// It does unless the kept face spreads out there, to the other side of the line along the rim
    fn goes_past(&self, kept: &Table<Triangle, bool>, rim: Side, at: RimEnd) -> bool {
        let mut angle = 0.0;
        let mut k = rim;
        loop {
            angle += self.corner_angle(at, k);
            let next = at.next(k);
            let other = self.pair()[next];
            if !kept[other.triangle()] {
                return true;
            }
            if !self.is_smooth(next) {
                return angle <= PI + 1e-6;
            }
            k = other;
            if k.triangle() == rim.triangle() {
                return true;
            }
        }
    }

    /// Adds the ends for the triangles around a point of a rim that touch the open face only there,
    /// and face another way than the one at the rim. Long triangles between two curves that differ
    /// do so
    ///
    /// Where the rim goes on smoothly the ends reach as far as others. At a corner of it they count
    /// only right above the point, as the plane of the open face can cross the layer farther away
    fn ends_at_point(
        &self,
        kept: &Table<Triangle, bool>,
        rim: Side,
        end: RimEnd,
        side: ReachSide,
        ends: &mut Table<EndId, WallEnd>,
    ) {
        let at = match end {
            RimEnd::Start => self.corner(rim),
            RimEnd::Finish => self.corner(rim.after()),
        };
        let (first, open) = (self.unit_normal(rim), self.unit_normal(self.pair()[rim]));
        let out = open * side.sign();
        let mut angle = 0.0;
        let mut faces: Vec<V3> = Vec::new();
        let mut k = rim;
        let next_rim = loop {
            angle += self.corner_angle(end, k);
            // the rest lies on the other side of the rim
            if angle > PAST_STRAIGHT {
                break None;
            }
            let last = end.next(k);
            k = self.pair()[last];
            if !kept[k.triangle()] {
                break Some(last);
            }
            if k.triangle() == rim.triangle() {
                break None;
            }
            let face = self.unit_normal(k);
            if face.dot(open).abs() > SAME_FACE || face.dot(first) > SAME_FACE {
                continue;
            }
            let corners = self.triangle(k.triangle());
            if corners.iter().all(|&c| (c - at).dot(out) <= SPECK) {
                faces.push(face);
            }
        };
        let goes_on =
            next_rim.is_some_and(|other| self.along(rim).dot(self.along(other)) > SAME_FACE);
        for face in faces {
            let turn = face.dot(open).abs();
            ends.push(WallEnd {
                from: at,
                to: at,
                face,
                out,
                counts: if goes_on {
                    EndCounts::Leaning(turn / (1.0 - turn * turn).sqrt())
                } else {
                    EndCounts::OnSide
                },
                past_from: true,
                past_to: true,
            });
        }
    }
}

impl Pieces {
    /// Adds a strip of two triangles beyond each rim that needs one. Strips beside each other share
    /// their corners. Returns how far the longest one goes
    fn add_strips(&mut self, rims: &[Rim], side: ReachSide) -> f64 {
        let mut longest: f64 = 0.0;
        let mut at: HashMap<PointId, Vec<usize>> = HashMap::new();
        for (i, r) in rims.iter().enumerate() {
            for v in r.ends() {
                at.entry(v).or_default().push(i);
            }
        }
        // the corner that two strips share beyond a point of the rim
        let mut shared: HashMap<PointId, PointId> = HashMap::new();
        for (i, r) in rims.iter().enumerate() {
            if r.length == 0.0 {
                continue;
            }
            let mut ends = [(r.from, None); 2];
            for (k, [v, back]) in [[r.from, r.to], [r.to, r.from]].into_iter().enumerate() {
                let other = match at[&v][..] {
                    [a, b] => Some(&rims[if a == i { b } else { a }]),
                    _ => None,
                };
                let beyond = other.map_or_else(|| r.alone(), |o| r.beyond(o));
                longest = longest.max(beyond.way.len());
                // a layer has a round over an edge that stands out on its side, unless it ends
                // square to the other face
                let out = self.points[v] - self.points[back];
                let is_round = |o: &&Rim| {
                    beyond.is_edge
                        && !matches!(o.part, WallPart::Face)
                        && side.sign() * o.face.dot(out) > 0.0
                };
                let edge = other.filter(is_round).map(|o| StripEdge {
                    side: 1 + k,
                    rim: 1 - k,
                    other: o.face,
                });
                let far = match shared.get(&v) {
                    Some(&known) if beyond.is_shared => known,
                    _ => {
                        let far = self.points.push(self.points[v] + beyond.way);
                        if beyond.is_shared {
                            shared.insert(v, far);
                        }
                        far
                    }
                };
                ends[k] = (far, edge);
            }
            let [(low, low_edge), (high, high_edge)] = ends;
            for (corners, edge) in [
                ([r.to, r.from, low], low_edge),
                ([r.to, low, high], high_edge),
            ] {
                self.facets.push(WallFacet {
                    corners,
                    part: r.part,
                    edge,
                });
            }
        }
        longest
    }
}
