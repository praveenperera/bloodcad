//! A second half that leans to every side and turns around itself, as on a ball
//!
//! How near a place of one half gets to a place of the other one depends on four numbers alone: how
//! far both are from the middle of the ball, and their angles to the stem as it stands upright. The
//! rest is done by some lean and some turn of the stem. So nothing here looks at one lean after the
//! other

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::f64::consts::PI;

use super::JointTravel;
use crate::affine::Affine;
use crate::ball::facet_gap2;
use crate::budget;
use crate::error::ShapeError;
use crate::motion::PartMove;
use crate::placement::Placement;
use crate::plane::{Axis, Direction};
use crate::solid::Solid;
use crate::trig::{atan2, cos, hypot, sin};
use crate::vector::{ORIGIN, V3, v3};

/// Rounding moves a length by less than this, in mm, and an angle by less than this in radians
const ROUNDING: f64 = 1e-9;

/// A half that meets the other one comes at most this much nearer than what is told, in mm
const EXACT: f64 = 0.001;

/// So many pairs of places are compared and pieces cut at most, which takes some seconds
const MOST_WORK: usize = 4_000_000;

/// A second half on a ball, which leans to every side and turns around itself at the same time
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointSwing {
    /// Where the second half is in the first when its stem stands upright, along z
    pub place: Placement,
    /// The middle of the ball in the first half
    pub middle: V3,
    /// How far the stem leans to each side, in degrees
    pub most: f64,
}

/// One place of a second half that swings, in degrees
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JointLean {
    /// How far the stem leans
    pub lean: f64,
    /// To which side it leans, from x over y
    pub toward: f64,
    /// How far the half has turned around its own stem, from x over y
    pub turned: f64,
}

impl JointSwing {
    /// Where the second half is in the first
    pub fn at(&self, at: JointLean) -> Placement {
        Placement::of_rigid(self.place.map().then(self.leant(at)))
    }

    /// Takes the second half there from where its stem stands upright
    fn leant(&self, at: JointLean) -> Affine {
        let spun = Affine::turn(at.turned, self.stem());
        spun.then(Affine::turn(at.lean, self.across(at.toward)))
    }

    /// One of the swings, to look at: from one side over the middle to the other side, which is
    /// `toward` degrees from x. It is not all that the joint does
    pub fn toward(&self, toward: f64) -> JointTravel {
        JointTravel {
            place: self.place,
            from: -self.most,
            to: self.most,
            moves: vec![PartMove::Turn {
                around: self.across(toward),
                ratio: 1.0,
            }],
        }
    }

    fn stem(&self) -> Axis {
        Axis {
            through: self.middle,
            direction: Direction::Z,
        }
    }

    /// The axis of a swing to a side
    fn across(&self, toward: f64) -> Axis {
        let direction = Affine::turn_z(toward).vector(Direction::Y.vector());
        Axis {
            through: self.middle,
            // a turned direction has a length
            direction: Direction::new(direction).unwrap_or(Direction::Y),
        }
    }

    /// Where the halves are nearer than `least` in any lean and any turn, if they are, and the
    /// nearest that they get
    ///
    /// Both halves have to be in one piece, and apart while the stem is upright. A half that is
    /// inside of the other one has nothing near its surface
    pub(super) fn nearest_below(
        &self,
        first: &Solid,
        second: &Solid,
        least: f64,
    ) -> Result<SwingGap, ShapeError> {
        let second = second.moved(self.place.map())?;
        let mut sides = [first, &second].map(|s| Side::of(s, self.middle));
        let most = self.most * PI / 180.0;
        let mut open = BinaryHeap::new();
        open.push(Pair::of(&sides, [0, 0], most));
        let mut best: Option<Touch> = None;
        let mut work = 0;
        while work < MOST_WORK {
            // the pairs come from the nearest one on, so what is left is no nearer
            let Some(pair) = open.pop() else { break };
            let limit = best.map_or(least, |b| b.gap - EXACT);
            if pair.gap >= limit {
                break;
            }
            let near = Touch::between(pair.nodes, &sides, most);
            if near.gap < best.map_or(least, |b| b.gap) {
                best = Some(near);
            }
            // the one that is seen under more places is parted
            let [a, b] = [0, 1].map(|i| sides[i].nodes[pair.nodes[i]].room.size());
            let i = usize::from(b > a);
            let (kids, cut) = sides[i].kids(pair.nodes[i]);
            work += 1 + cut;
            budget::step(8 * (1 + cut))?;
            for kid in kids {
                let mut nodes = pair.nodes;
                nodes[i] = kid;
                let next = Pair::of(&sides, nodes, most);
                if next.gap < limit {
                    open.push(next);
                }
            }
        }
        let left = open.pop();
        Ok(match (best, left) {
            (Some(touch), _) if work >= MOST_WORK => {
                // others may be nearer, so what is told is at least right for this lean
                let mut near = self.told(touch);
                let leant = second.moved(self.leant(near.at))?;
                near.gap = first.gap_to(&leant)?.unwrap_or(0.0).min(near.gap);
                SwingGap::Below(near)
            }
            (Some(touch), _) => SwingGap::Below(self.told(touch)),
            (None, Some(pair)) if pair.gap < least => {
                let touch = Touch::between(pair.nodes, &sides, most);
                SwingGap::Unknown(self.told(touch).at)
            }
            (None, _) => SwingGap::Clear,
        })
    }

    fn told(&self, t: Touch) -> SwingNear {
        let degrees = |angle: f64| angle * 180.0 / PI;
        let most = self.most * PI / 180.0;
        let side = |p: V3| atan2(p.y, p.x);
        let [one, two] = t.places.map(Polar::of);
        let here = side(t.places[0]);
        // the place of the second half comes to the side of the other one, and leans to it
        let lean = (one.angle - two.angle).abs().min(most);
        let away = if one.angle < two.angle { PI } else { 0.0 };
        let there = if one.angle < two.angle {
            two.angle - lean
        } else {
            two.angle + lean
        };
        let up = v3(0.0, 0.0, 1.0);
        let out = v3(cos(here), sin(here), 0.0);
        let met = (out * sin(there) + up * cos(there)) * two.far;
        SwingNear {
            // nothing tells apart what meets from what is as near as that
            gap: if t.gap <= EXACT { 0.0 } else { t.gap },
            place: self.middle + (t.places[0] + met) * 0.5,
            at: JointLean {
                lean: degrees(lean),
                toward: degrees(here + away),
                turned: degrees(here - side(t.places[1])),
            },
        }
    }
}

/// What is known about the least gap of two halves
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum SwingGap {
    /// It is never below the limit
    Clear,
    /// It is below the limit, and the least is here
    Below(SwingNear),
    /// The halves stay so near to the limit here that nothing is proven
    Unknown(JointLean),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SwingNear {
    /// In mm, 0 if they meet
    pub(super) gap: f64,
    /// The middle between them, in the first half
    pub(super) place: V3,
    pub(super) at: JointLean,
}

/// A place as seen from the middle of the ball
#[derive(Clone, Copy)]
struct Polar {
    far: f64,
    /// From the upright stem, in radians
    angle: f64,
}

impl Polar {
    fn of(p: V3) -> Self {
        Self {
            far: p.len(),
            angle: atan2(hypot(p.x, p.y), p.z),
        }
    }
}

/// How near two places get that are seen under this angle once the stem leans the best way
fn gap_of(a: Polar, b: Polar, most: f64) -> f64 {
    let between = ((a.angle - b.angle).abs() - most).max(0.0);
    let along = a.far - b.far;
    // this way of the law of cosines loses no digits where both are near each other
    let half = sin(between / 2.0);
    (along * along + 4.0 * a.far * b.far * half * half).sqrt()
}

/// Two places, and how near they get
#[derive(Clone, Copy)]
struct Touch {
    gap: f64,
    /// From the middle of the ball, with the stem upright
    places: [V3; 2],
}

impl Touch {
    /// The nearest of some places of both
    fn between(nodes: [usize; 2], sides: &[Side; 2], most: f64) -> Self {
        let [ours, others] = [0, 1].map(|i| sides[i].nodes[nodes[i]].places());
        let mut best = Self {
            gap: f64::INFINITY,
            places: [ORIGIN; 2],
        };
        for p in ours {
            for q in others {
                let gap = gap_of(Polar::of(p), Polar::of(q), most);
                if gap < best.gap {
                    best = Self {
                        gap,
                        places: [p, q],
                    };
                }
            }
        }
        best
    }
}

/// Two parts of the surfaces, with a gap that they never get below. The nearest comes first, and the
/// smallest of those that may touch, as that one soon tells
struct Pair {
    gap: f64,
    size: f64,
    nodes: [usize; 2],
}

impl Pair {
    fn of(sides: &[Side; 2], nodes: [usize; 2], most: f64) -> Self {
        let [a, b] = [0, 1].map(|i| sides[i].nodes[nodes[i]].room);
        Self {
            gap: a.gap_to(b, most),
            size: a.size().max(b.size()),
            nodes,
        }
    }
}

impl PartialEq for Pair {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Pair {}

impl PartialOrd for Pair {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Pair {
    fn cmp(&self, other: &Self) -> Ordering {
        let gaps = other.gap.total_cmp(&self.gap);
        let sizes = other.size.total_cmp(&self.size);
        gaps.then(sizes).then_with(|| other.nodes.cmp(&self.nodes))
    }
}

/// Between which distances and angles some places lie
#[derive(Clone, Copy)]
struct Room {
    far: [f64; 2],
    angle: [f64; 2],
}

impl Room {
    /// Of all places of a triangle
    fn of(t: [V3; 3]) -> Self {
        let nearest = facet_gap2(ORIGIN, t).sqrt();
        let farthest = t.iter().map(|p| p.len()).fold(0.0, f64::max);
        let [low, high] = ends(t.map(|p| p.z));
        let [_, wide] = ends(t.map(|p| hypot(p.x, p.y)));
        let narrow = (from_axis(t) - ROUNDING).max(0.0);
        // the angle gets smaller on the way up, and on the way to the axis above the middle
        let top = if high >= 0.0 { narrow } else { wide };
        let bottom = if low >= 0.0 { wide } else { narrow };
        let is_around = low <= 0.0 && high >= 0.0 && narrow == 0.0;
        let angle = if is_around {
            [0.0, PI]
        } else {
            [
                (atan2(top, high) - ROUNDING).max(0.0),
                (atan2(bottom, low) + ROUNDING).min(PI),
            ]
        };
        Self {
            far: [(nearest - ROUNDING).max(0.0), farthest + ROUNDING],
            angle,
        }
    }

    fn join(self, other: Self) -> Self {
        let join = |a: [f64; 2], b: [f64; 2]| [a[0].min(b[0]), a[1].max(b[1])];
        Self {
            far: join(self.far, other.far),
            angle: join(self.angle, other.angle),
        }
    }

    /// How far it goes outward and around the middle, in mm
    fn sizes(self) -> [f64; 2] {
        [
            self.far[1] - self.far[0],
            (self.angle[1] - self.angle[0]) * self.far[1],
        ]
    }

    fn size(self) -> f64 {
        let [out, around] = self.sizes();
        out.max(around)
    }

    /// From where to where it goes outward, or around in radians
    fn along(self, way: usize) -> [f64; 2] {
        [self.far, self.angle][way]
    }

    fn middle(self, way: usize) -> f64 {
        let [low, high] = self.along(way);
        (low + high) / 2.0
    }

    fn long(self, way: usize) -> f64 {
        let [low, high] = self.along(way);
        high - low
    }

    /// No place in here gets nearer than that to one in the other room
    fn gap_to(self, other: Self, most: f64) -> f64 {
        let apart = (self.angle[0] - other.angle[1]).max(other.angle[0] - self.angle[1]);
        let between = (apart - most).max(0.0);
        let (along, half) = (cos(between), sin(between / 2.0));
        // two straight lines from the middle, whose nearest places have an end among them
        let from_end = |far: f64, [low, high]: [f64; 2]| {
            let near = (far * along).clamp(low, high);
            let by = far - near;
            (by * by + 4.0 * far * near * half * half).sqrt()
        };
        let ours = self.far.map(|far| from_end(far, other.far));
        let others = other.far.map(|far| from_end(far, self.far));
        let gap = ours.into_iter().chain(others).fold(f64::INFINITY, f64::min);
        (gap - ROUNDING).max(0.0)
    }
}

fn ends(of: [f64; 3]) -> [f64; 2] {
    of.iter()
        .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], &x| {
            [low.min(x), high.max(x)]
        })
}

/// How near a triangle comes to the z axis
fn from_axis(t: [V3; 3]) -> f64 {
    let flat = t.map(|p| v3(p.x, p.y, 0.0));
    let sides = [0, 1, 2].map(|i| (flat[i], flat[(i + 1) % 3]));
    let turns = sides.map(|(a, b)| a.x * b.y - a.y * b.x);
    if turns.iter().all(|&x| x > 0.0) || turns.iter().all(|&x| x < 0.0) {
        return 0.0;
    }
    let to_side = |(a, b): (V3, V3)| {
        let way = b - a;
        let long2 = way.dot(way);
        let share = if long2 > 0.0 {
            (-a.dot(way) / long2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (a + way * share).len()
    };
    sides.into_iter().map(to_side).fold(f64::INFINITY, f64::min)
}

/// A piece of a triangle
#[derive(Clone, Copy)]
struct Piece {
    corners: [V3; 3],
    room: Room,
}

impl Piece {
    fn of(corners: [V3; 3]) -> Self {
        Self {
            corners,
            room: Room::of(corners),
        }
    }

    /// Two halves, cut through the side that goes the farthest that way
    fn halves(self, way: usize) -> [Self; 2] {
        let change = |i: usize| {
            let [p, q] = [i, (i + 1) % 3].map(|i| self.corners[i]);
            // a side that goes around the stem hardly changes, however long it is
            Room::of([p, q, q]).long(way)
        };
        let longest = (0..3).max_by(|&i, &j| change(i).total_cmp(&change(j)));
        let i = longest.unwrap_or(0);
        let [a, b, c] = [i, (i + 1) % 3, (i + 2) % 3].map(|i| self.corners[i]);
        let half = (a + b) * 0.5;
        [Self::of([a, half, c]), Self::of([half, b, c])]
    }
}

/// Some pieces of a surface. They are parted only where that is needed
struct Node {
    pieces: Vec<Piece>,
    room: Room,
    kids: Option<Vec<usize>>,
}

impl Node {
    fn of(pieces: Vec<Piece>) -> Self {
        let rooms = pieces.iter().map(|p| p.room);
        let nothing = Room {
            far: [f64::INFINITY, f64::NEG_INFINITY],
            angle: [f64::INFINITY, f64::NEG_INFINITY],
        };
        Self {
            room: rooms.fold(nothing, Room::join),
            pieces,
            kids: None,
        }
    }

    /// The corners of one of its pieces
    fn places(&self) -> [V3; 3] {
        self.pieces[0].corners
    }
}

/// The surface of a half as seen from the middle of the ball
struct Side {
    nodes: Vec<Node>,
}

impl Side {
    fn of(s: &Solid, middle: V3) -> Self {
        let pieces = s.places().map(|t| Piece::of(t.map(|p| p - middle)));
        Self {
            nodes: vec![Node::of(pieces.collect())],
        }
    }

    /// The parts of a node, each of which is smaller than all of it, and how many pieces had to be
    /// looked at for that
    fn kids(&mut self, at: usize) -> (Vec<usize>, usize) {
        let node = &mut self.nodes[at];
        if let Some(kids) = &node.kids {
            return (kids.clone(), 0);
        }
        let [out, around] = node.room.sizes();
        let way = usize::from(around > out);
        let long = node.room.long(way);
        let middle = node.room.middle(way);
        let mut parts = [Vec::new(), Vec::new()];
        let mut add = |p: Piece| parts[usize::from(p.room.middle(way) > middle)].push(p);
        // the pieces stay in their parts, and nobody asks for them here again but for one
        let pieces = std::mem::take(&mut node.pieces);
        node.pieces.push(pieces[0]);
        let count = pieces.len();
        for p in pieces {
            // without such long ones, both parts get some
            if p.room.long(way) > long / 2.0 {
                p.halves(way).into_iter().for_each(&mut add);
            } else {
                add(p);
            }
        }
        let kids: Vec<usize> = parts
            .into_iter()
            .filter(|p| !p.is_empty())
            .map(|pieces| {
                self.nodes.push(Node::of(pieces));
                self.nodes.len() - 1
            })
            .collect();
        self.nodes[at].kids = Some(kids.clone());
        (kids, count)
    }
}
