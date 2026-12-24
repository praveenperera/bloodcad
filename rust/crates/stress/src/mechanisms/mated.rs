//! Parts whose places are known before their mates are, so that every mate can hold

use std::f64::consts::PI;

use bloodcad_kernel::trig::{atan2, hypot, sin_cos};
use bloodcad_kernel::{
    Affine, Assembly, Axis, Direction, MateFailure, MatePair, MateRule, MateSolution, Mates,
    Placement, Plane, V3, v3,
};

use super::MechanismVerdict;
use crate::dice::Dice;
use crate::digest::Hash;

/// The names of the parts, with the fixed one first
const NAMES: [&str; 7] = ["base", "a", "b", "c", "d", "e", "f"];

/// How far a mate may be off in mm and radians, a little more than what the engine allows itself
const EXACT: f64 = 2e-6;

struct RunMate {
    stays: usize,
    moves: usize,
    rule: MateRule,
}

/// Mates between parts, of which the first one is fixed
pub(super) struct MateRun {
    /// Where each part starts
    starts: Vec<Affine>,
    mates: Vec<RunMate>,
}

fn direction(d: &mut Dice) -> Direction {
    Direction::new(d.shift(1.0)).expect("three random numbers are not all zero")
}

/// A rule that holds where part `a` and part `b` are, with all of its geometry in random places
fn rule_between(d: &mut Dice, a: Affine, b: Affine) -> MateRule {
    let kind = d.pick(11);
    let (p, q) = (d.shift(30.0), d.shift(30.0));
    let (n, m) = (direction(d), direction(d));
    let (gap, room, along) = (
        d.between(-20.0, 20.0),
        d.between(0.5, 20.0),
        d.between(-9.0, 9.0),
    );
    let is_flipped = d.one_in(2);
    let normal = n.vector();
    // the other point moved into the plane through the first
    let level = q - normal * normal.dot(q - p);
    let aside = p + (level - p).unit() * room + normal * along;
    let [to_a, to_b] = [a, b].map(back);
    let plane = |to: Affine, at: V3, normal: V3| {
        let normal = Direction::new(to.vector(normal)).expect("a turned normal has a length");
        Plane::facing(to.point(at), normal).expect("all points are near")
    };
    let line = |to: Affine, at: V3| Axis {
        through: to.point(at),
        direction: Direction::new(to.vector(normal)).expect("a turned axis has a length"),
    };
    let touching = MateRule::Coincident;
    let distant = |pair, gap| MateRule::Distance { pair, gap };
    match kind {
        0 => touching(MatePair::PointPoint {
            stays: to_a.point(p),
            moves: to_b.point(p),
        }),
        1 => distant(
            MatePair::PointPoint {
                stays: to_a.point(p),
                moves: to_b.point(p + normal * room),
            },
            room,
        ),
        2 => touching(MatePair::PlanePlane {
            stays: plane(to_a, p, normal),
            moves: plane(to_b, level, if is_flipped { -normal } else { normal }),
        }),
        3 => distant(
            MatePair::PlanePlane {
                stays: plane(to_a, p, normal),
                moves: plane(to_b, level + normal * gap, normal),
            },
            gap,
        ),
        4 => distant(
            MatePair::PlanePoint {
                stays: plane(to_a, p, normal),
                moves: to_b.point(level + normal * gap),
            },
            gap,
        ),
        5 => distant(
            MatePair::PointPlane {
                stays: to_a.point(level + normal * gap),
                moves: plane(to_b, p, normal),
            },
            gap,
        ),
        6 => MateRule::Concentric {
            stays: line(to_a, p),
            moves: line(to_b, p + normal * along),
        },
        7 => distant(
            MatePair::AxisAxis {
                stays: line(to_a, p),
                moves: line(to_b, aside),
            },
            room,
        ),
        8 => distant(
            MatePair::AxisPoint {
                stays: line(to_a, p),
                moves: to_b.point(aside),
            },
            room,
        ),
        9 => distant(
            MatePair::PointAxis {
                stays: to_a.point(aside),
                moves: line(to_b, p),
            },
            room,
        ),
        _ => {
            let other = m.vector();
            let apart = atan2(normal.cross(other).len(), normal.dot(other));
            MateRule::Angle {
                stays: plane(to_a, p, normal),
                moves: plane(to_b, q, other),
                degrees: apart * 180.0 / PI,
            }
        }
    }
}

fn back(at: Affine) -> Affine {
    Placement::try_from(at)
        .expect("a turn and a move")
        .inverse()
        .map()
}

impl MateRun {
    /// Random places for some parts, and others where they start
    fn poses(d: &mut Dice, parts: usize) -> (Vec<Affine>, Vec<Affine>) {
        let mut one = |i| {
            let hidden = d.place(40.0);
            let start = d.place(40.0);
            // the base stays where it starts, and some parts start without a place of their own
            let start = match (i, d.pick(3)) {
                (0, _) => hidden,
                (_, 0) => Affine::IDENTITY,
                _ => start,
            };
            (hidden, start)
        };
        (0..parts).map(&mut one).unzip()
    }

    /// Each part has one to three mates with parts before it
    pub(super) fn chain(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let parts = 2 + d.row(5);
        let (hidden, starts) = Self::poses(&mut d, parts);
        let mut mates = Vec::new();
        for moves in 1..parts {
            for _ in 0..1 + d.pick(3) {
                let stays = d.row(moves);
                let rule = rule_between(&mut d, hidden[stays], hidden[moves]);
                mates.push(RunMate { stays, moves, rule });
            }
        }
        Self { starts, mates }
    }

    /// Any part can move against any other
    pub(super) fn ring(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let parts = 3 + d.row(3);
        let (hidden, starts) = Self::poses(&mut d, parts);
        let count = parts + d.row(4);
        let mates = (0..count).map(|_| {
            let moves = 1 + d.row(parts - 1);
            let other = d.row(parts - 1);
            let stays = if other >= moves { other + 1 } else { other };
            let rule = rule_between(&mut d, hidden[stays], hidden[moves]);
            RunMate { stays, moves, rule }
        });
        Self {
            mates: mates.collect(),
            starts,
        }
    }

    /// A linkage of four bars that can close
    pub(super) fn linkage(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let scale = d.tiny(-1.0, 1.0);
        let [crank, rocker, apart] = [(); 3].map(|()| scale * d.between(5.0, 100.0));
        let [(s1, c1), (s2, c2)] = [(); 2].map(|()| sin_cos(d.between(0.0, 2.0 * PI)));
        // the rod is as long as two free angles need it
        let rod = hypot(apart + rocker * c2 - crank * c1, rocker * s2 - crank * s1);
        let pin = |x: f64| Axis {
            through: v3(x, 0.0, 0.0),
            direction: Direction::Z,
        };
        let mate = |stays, moves, on: f64, at: f64| RunMate {
            stays,
            moves,
            rule: MateRule::Concentric {
                stays: pin(on),
                moves: pin(at),
            },
        };
        Self {
            starts: vec![Affine::IDENTITY; 4],
            mates: vec![
                mate(0, 1, 0.0, 0.0),
                mate(1, 2, crank, 0.0),
                mate(2, 3, rod, rocker),
                mate(0, 3, apart, 0.0),
            ],
        }
    }

    /// A chain with one more mate for a part in another place
    pub(super) fn torn(seed: u64) -> Self {
        let mut run = Self::chain(seed);
        let mut d = Dice::new(seed ^ 0xffff);
        let moves = 1 + d.row(run.starts.len() - 1);
        let (one, other) = (d.place(40.0), d.place(40.0));
        let rule = rule_between(&mut d, one, other);
        run.mates.push(RunMate {
            stays: d.row(moves),
            moves,
            rule,
        });
        run
    }

    fn mates(&self) -> Mates {
        let mut tree = Assembly::new("all").expect("a good name");
        for (name, &at) in NAMES.iter().zip(&self.starts) {
            let part = Assembly::new(name).expect("a good name");
            let at = Placement::try_from(at).expect("a turn and a move");
            let part = part.with_placement(at);
            tree = tree.with_child(part).expect("every name is new");
        }
        let start = tree.mates().fix(NAMES[0]).expect("the base is there");
        self.mates.iter().fold(start, |mates, m| {
            mates
                .mate(NAMES[m.stays], NAMES[m.moves], m.rule)
                .expect("the mate makes sense")
        })
    }

    pub(super) fn digest(&self) -> String {
        match self.mates().solve() {
            Err(MateFailure::Conflict { stays, moves, miss }) => {
                format!("Conflict {stays} {moves} {}", miss.to_bits())
            }
            Err(MateFailure::Unanchored { nodes }) => format!("Unanchored {}", nodes.join(" ")),
            Err(e) => format!("{e:?}"),
            Ok(s) => {
                let mut h = Hash::new();
                for name in &NAMES[..self.starts.len()] {
                    let at = s.pose(name).expect("every part has a place");
                    for x in at.numbers() {
                        h.add((x + 0.0).to_bits());
                    }
                    h.add(s.freedom_of(name).expect("every part has a place") as u64);
                }
                format!("{}:{}", s.freedom(), h.value())
            }
        }
    }

    pub(super) fn judge(&self) -> MechanismVerdict {
        let mut v = MechanismVerdict::default();
        let solution = match self.mates().solve() {
            Ok(s) => s,
            Err(MateFailure::Unanchored { nodes }) => {
                let loose = self.loose();
                // they are named one group after the other
                let mut nodes = nodes;
                nodes.sort_unstable();
                v.check(nodes == loose, || {
                    format!("{nodes:?} are named as loose and {loose:?} are")
                });
                v.refused = Some("no anchor".into());
                return v;
            }
            Err(e @ MateFailure::Conflict { .. }) => {
                v.refused = Some(e.to_string());
                return v;
            }
            Err(e) => {
                v.faults.push(e.to_string());
                return v;
            }
        };
        for (i, m) in self.mates.iter().enumerate() {
            let [a, b] = [m.stays, m.moves].map(|k| place(&solution, k));
            let miss = miss_of(m.rule, a, b);
            v.check(miss <= EXACT, || format!("mate {i} misses by {miss}"));
        }
        let base = place(&solution, 0);
        v.check(base == self.starts[0], || "the base moved".into());
        v
    }

    /// The parts that move and that no row of mates leads to the base or to a part without a mate
    /// that moves it, by walking from there
    fn loose(&self) -> Vec<&'static str> {
        let count = self.starts.len();
        let mut is_held: Vec<bool> = (0..count)
            .map(|k| k == 0 || !self.mates.iter().any(|m| m.moves == k))
            .collect();
        for _ in 0..count {
            for m in &self.mates {
                if is_held[m.stays] || is_held[m.moves] {
                    is_held[m.stays] = true;
                    is_held[m.moves] = true;
                }
            }
        }
        (0..count)
            .filter(|&k| !is_held[k])
            .map(|k| NAMES[k])
            .collect()
    }
}

fn place(s: &MateSolution, k: usize) -> Affine {
    s.pose(NAMES[k]).expect("every part has a place").map()
}

fn angle(a: V3, b: V3) -> f64 {
    atan2(a.cross(b).len(), a.dot(b))
}

/// How far two parts in their places miss a rule, from its meaning and not from what the solver
/// minimizes
fn miss_of(rule: MateRule, a: Affine, b: Affine) -> f64 {
    let flat = |at: Affine, p: Plane| (at.point(p.origin()), at.vector(p.normal().vector()));
    let line = |at: Affine, l: Axis| (at.point(l.through), at.vector(l.direction.vector()));
    let off_line = |p: V3, (on, along): (V3, V3)| (p - on).cross(along).len();
    let (pair, gap) = match rule {
        MateRule::Angle {
            stays,
            moves,
            degrees,
        } => {
            let is = angle(flat(a, stays).1, flat(b, moves).1);
            return (is - degrees * PI / 180.0).abs();
        }
        MateRule::Concentric { stays, moves } => (MatePair::AxisAxis { stays, moves }, 0.0),
        MateRule::Coincident(pair) => (pair, 0.0),
        MateRule::Distance { pair, gap } => (pair, gap),
    };
    match pair {
        MatePair::PlanePlane { stays, moves } => {
            let ((p, n), (q, m)) = (flat(a, stays), flat(b, moves));
            let lean = angle(n, m).min(angle(n, -m));
            lean.max((n.dot(q - p) - gap).abs())
        }
        MatePair::PlanePoint { stays, moves } => {
            let (p, n) = flat(a, stays);
            (n.dot(b.point(moves) - p) - gap).abs()
        }
        MatePair::PointPlane { stays, moves } => {
            let (p, n) = flat(b, moves);
            (n.dot(a.point(stays) - p) - gap).abs()
        }
        MatePair::PointPoint { stays, moves } => {
            ((a.point(stays) - b.point(moves)).len() - gap).abs()
        }
        MatePair::AxisAxis { stays, moves } => {
            let (own, (q, m)) = (line(a, stays), line(b, moves));
            angle(own.1, m).max((off_line(q, own) - gap).abs())
        }
        MatePair::AxisPoint { stays, moves } => {
            (off_line(b.point(moves), line(a, stays)) - gap).abs()
        }
        MatePair::PointAxis { stays, moves } => {
            (off_line(a.point(stays), line(b, moves)) - gap).abs()
        }
    }
}
