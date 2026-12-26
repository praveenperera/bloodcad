//! Which overhangs print without help

use super::places::{OverhangPlace, largest_first};
use super::reach::{HELD_BELOW, HangingPlace, Line, Patch, Rails, halves};
use super::{LayerHeight, OverhangAngle, from_above};
use crate::bounds::Bounds;
use crate::curve::by_place;
use crate::error::{ShapeError, ShapeErrorKind::BadSize};
use crate::solid::Solid;
use crate::trig::sin_cos_degrees;
use crate::vector::{V2, V3, v2};

/// A ledge of any length prints if it reaches no farther than this from the wall below it, in mm.
/// One line of a 0.4 mm nozzle sticks to the one beside it, and a wall may lean out by half a line
/// more
const LEDGE: f64 = 0.6;
/// A short ledge may reach this far, in mm, as its outer line is held where it turns back
const SHORT_LEDGE: f64 = 1.0;
/// The longest of those, in mm
const SHORT: f64 = 10.0;
/// The widest hole that lies on its side and prints with a round top, in mm. It is one of 8 mm with
/// room for a fit
const ROUND_HOLE: f64 = 8.5;
/// The two ends of a bridge are level up to this, in mm, which is about one layer
const LEVEL_ENDS: f64 = 0.2;
/// Pieces of a face are looked at down to this size, in mm
const PIECE: f64 = 1.0;
/// Places are taken this share of the way from a corner of a piece to its middle, so that none lies
/// on an edge
const INWARD: f64 = 0.05;
/// Bridges are looked for in this many directions around, and straight across from as many of the
/// walls that hold most
const BRIDGE_WAYS: u8 = 12;
/// Walls whose directions differ by less than this, as a sine, count as one
const ACROSS_ALIKE: f64 = 0.01;

/// How far a printer bridges between two walls of one height without help
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct LongestBridge(f64);

impl LongestBridge {
    /// What most printers do, which is 20 mm
    pub const USUAL: Self = Self(20.0);

    /// Fails with `BadSize` unless the length is from 0 to 1000 mm
    pub fn new(mm: f64) -> Result<Self, ShapeError> {
        if (0.0..=1000.0).contains(&mm) {
            Ok(Self(mm))
        } else {
            Err(BadSize.into())
        }
    }

    /// In mm
    pub fn mm(self) -> f64 {
        self.0
    }
}

/// The longest bridges in mm that need no help
#[derive(Clone, Copy)]
struct Alone {
    /// Between two ends of one height
    level: f64,
    /// Where an end is lower than the middle
    arch: f64,
}

/// An edge around a place
#[derive(Clone, Copy)]
struct Rim {
    line: Line,
    holds: bool,
}

/// The edges around a place, for each way that a bridge may go in strips along that way
struct Spans {
    edges: Vec<Rim>,
    ways: Vec<Strips>,
}

/// The edges that reach into each strip, which are [`PIECE`] wide from `low` on
struct Strips {
    way: V2,
    low: f64,
    near: Vec<Vec<usize>>,
}

impl Strips {
    fn number(&self, across: f64) -> usize {
        (((across - self.low) / PIECE).max(0.0) as usize).min(self.near.len() - 1)
    }

    /// `None` without any edges
    fn along(way: V2, edges: &[Rim]) -> Option<Self> {
        let across = |e: &Rim| e.line.map(|p| way.cross(from_above(p)));
        let (low, high) = edges
            .iter()
            .flat_map(across)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
                (low.min(x), high.max(x))
            });
        if low > high {
            return None;
        }
        let mut out = Self {
            way,
            low,
            near: vec![Vec::new(); ((high - low) / PIECE) as usize + 1],
        };
        for (i, e) in edges.iter().enumerate() {
            let [a, b] = across(e);
            for n in out.number(a.min(b))..=out.number(a.max(b)) {
                out.near[n].push(i);
            }
        }
        Some(out)
    }
}

/// The directions to look along
///
/// The shortest way between two walls is straight across, so one that is a little off would find a
/// bridge near the limit too long, depending on how the part is turned
fn bridge_ways(held: &[Line]) -> Vec<V2> {
    let around = (0..BRIDGE_WAYS).map(|k| {
        let (sin, cos) = sin_cos_degrees(180.0 * f64::from(k) / f64::from(BRIDGE_WAYS));
        v2(cos, sin)
    });
    let mut lines: Vec<V2> = held
        .iter()
        .map(|&[from, to]| from_above(to) - from_above(from))
        .collect();
    lines.sort_by(|a, b| by_place(&b.len(), &a.len()));
    let mut straight: Vec<V2> = Vec::new();
    for l in lines {
        if straight.len() == usize::from(BRIDGE_WAYS) || l.len() == 0.0 {
            break;
        }
        let way = v2(-l.y, l.x) * (1.0 / l.len());
        if !straight.iter().any(|w| w.cross(way).abs() < ACROSS_ALIKE) {
            straight.push(way);
        }
    }
    around.chain(straight).collect()
}

/// The next edge on one side of a spot
#[derive(Clone, Copy)]
struct NextEdge {
    away: f64,
    holds: bool,
    height: f64,
}

impl NextEdge {
    const NONE: Self = Self {
        away: f64::INFINITY,
        holds: false,
        height: 0.0,
    };
}

impl Spans {
    fn new(place: &HangingPlace) -> Self {
        let rims = |lines: &[Line], holds| -> Vec<Rim> {
            lines.iter().map(|&line| Rim { line, holds }).collect()
        };
        let edges = [rims(&place.held, true), rims(&place.free, false)].concat();
        let ways = bridge_ways(&place.held)
            .into_iter()
            .filter_map(|way| Strips::along(way, &edges))
            .collect();
        Self { edges, ways }
    }

    /// Whether a spot lies on a bridge, which goes from one wall to another without a gap
    fn carry(&self, p: V3, alone: Alone) -> bool {
        self.ways.iter().any(|strips| {
            let [ahead, behind] = self.next_edges(strips, p);
            if !ahead.holds || !behind.holds || ahead.height.max(behind.height) > p.z + HELD_BELOW {
                return false;
            }
            let longest = if p.z - ahead.height.min(behind.height) <= LEVEL_ENDS {
                alone.level
            } else {
                alone.arch
            };
            ahead.away + behind.away <= longest
        })
    }

    /// The next edge ahead of a spot and the one behind it, along the way of the strips
    fn next_edges(&self, strips: &Strips, p: V3) -> [NextEdge; 2] {
        let way = strips.way;
        let across = way.cross(from_above(p));
        let (mut ahead, mut behind) = (NextEdge::NONE, NextEdge::NONE);
        for &i in &strips.near[strips.number(across)] {
            let Rim {
                line: [a, b],
                holds,
            } = self.edges[i];
            let (from, to) = (way.cross(from_above(a)), way.cross(from_above(b)));
            if (from > across) == (to > across) {
                continue;
            }
            let at = a + (b - a) * ((across - from) / (to - from));
            let far = way.dot(from_above(at) - from_above(p));
            let (side, away) = if far >= 0.0 {
                (&mut ahead, far)
            } else {
                (&mut behind, -far)
            };
            if away < side.away {
                *side = NextEdge {
                    away,
                    holds,
                    height: at.z,
                };
            }
        }
        [ahead, behind]
    }
}

impl HangingPlace {
    /// Whether each spot is close to a wall or on a bridge that needs no help
    fn prints_alone(&self, alone: Alone) -> bool {
        let mut rails = Rails::new(&self.held);
        let spans = Spans::new(self);
        // the spots that reach out farther than any ledge may
        let mut far: Option<Bounds> = None;
        for &face in &self.faces {
            let mut open = vec![face];
            while let Some(q) = open.pop() {
                let Patch {
                    middle,
                    size,
                    lowest,
                } = Patch::of(q);
                let away = rails.nearest(middle, lowest + HELD_BELOW);
                if away.is_some_and(|away| away + size <= LEDGE) {
                    continue;
                }
                if size > PIECE {
                    open.extend(halves(q));
                    continue;
                }
                for corner in [q[0], q[1], q[2], middle] {
                    let p = corner + (middle - corner) * INWARD;
                    let away = rails.nearest(p, p.z + HELD_BELOW).unwrap_or(f64::INFINITY);
                    if away <= LEDGE || spans.carry(p, alone) {
                        continue;
                    }
                    if away > SHORT_LEDGE {
                        return false;
                    }
                    let all = far.map_or(Bounds::point(p), |b| b.with(p));
                    if all.size().len() > SHORT {
                        return false;
                    }
                    far = Some(all);
                }
            }
        }
        true
    }
}

impl Solid {
    /// The places that need help to print, such as a support, the largest first. Empty when all
    /// that [`overhang`](Self::overhang) counts prints without
    ///
    /// A nozzle of 0.4 mm prints these on its own: a ledge that reaches 0.6 mm out from the wall
    /// below it, or 1 mm where that is no longer than 10 mm, as in engraved letters; a level bridge
    /// up to the `longest` one that both ends hold; and the top of a round hole on its side up to 8 mm wide.
    /// Everything else counts, and so does each place that nothing holds, however small. The angle
    /// and the layer are as for [`overhang_reach`](Self::overhang_reach)
    pub fn overhang_in_need(
        &self,
        angle: OverhangAngle,
        layer: Option<LayerHeight>,
        longest: LongestBridge,
    ) -> Vec<OverhangPlace> {
        let alone = Alone {
            level: longest.mm(),
            arch: ROUND_HOLE * sin_cos_degrees(angle.degrees()).0,
        };
        let in_need = self
            .hanging_places(angle, layer)
            .iter()
            .filter(|p| !p.prints_alone(alone))
            .map(|p| OverhangPlace {
                area: p.area,
                bounds: Bounds::of(p.faces.as_flattened()),
            })
            .collect();
        largest_first(in_need)
    }
}
