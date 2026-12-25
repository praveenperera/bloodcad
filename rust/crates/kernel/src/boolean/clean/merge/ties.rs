//! The formulas of `rust/proofs/geometry/solids`, compared with the edits that they are about
//!
//! The edits here come in any order and at any place, also where no repair would make them

use super::{Slide, Workshop};
use crate::affine::Affine;
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::primitive::{RoundOptions, cylinder};
use crate::solid::Draft;
use crate::solid::Solid;
use crate::test_support::stood;
use crate::tolerance::LEVEL;
use crate::vector::v3;
use crate::{Look, Operation};

/// Random numbers that depend on nothing but the seed
struct Dice(u64);

impl Dice {
    fn pick(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        usize::try_from((z ^ z >> 31) % n as u64).unwrap()
    }
}

/// The lists of a surface as the proofs have them
#[derive(Clone, Debug, PartialEq)]
struct Lists {
    corners: Table<Side, PointId>,
    pair: Table<Side, Side>,
    gone: Table<Triangle, bool>,
}

impl Lists {
    fn of(w: &Workshop<'_>) -> Self {
        Self {
            corners: w.corners.clone(),
            pair: w.pair.clone(),
            gone: w.gone.clone(),
        }
    }

    /// `link`
    fn link(&mut self, a: Side, b: Side) {
        self.pair[a] = b;
        self.pair[b] = a;
    }

    fn lives(&self, h: Side) -> bool {
        !self.gone[h.triangle()]
    }

    /// `Closed`
    fn is_closed(&self) -> bool {
        self.pair
            .numbered()
            .filter(|&(h, _)| self.lives(h))
            .all(|(h, &g)| {
                self.lives(g)
                    && self.pair[g] == h
                    && g != h
                    && self.corners[g] == self.corners[h.after()]
                    && self.corners[g.after()] == self.corners[h]
            })
    }

    /// `one_fan_each`
    fn has_one_fan_each(&self, points: usize) -> bool {
        let mut fans: Table<PointId, usize> = Table::filled(points, 0);
        let mut is_done: Table<Side, bool> = Table::filled(self.pair.len(), false);
        for h in self.corners.ids().filter(|&h| self.lives(h)) {
            if is_done[h] {
                continue;
            }
            fans[self.corners[h]] += 1;
            let mut k = h;
            loop {
                is_done[k] = true;
                k = self.pair[k].after();
                if k == h {
                    break;
                }
            }
        }
        fans.iter().all(|&n| n <= 1)
    }

    /// `swap_closed`
    fn swapped(mut self, h: Side) -> Self {
        let g = self.pair[h];
        let [h1, h2] = [h.after(), h.after().after()];
        let [g1, g2] = [g.after(), g.after().after()];
        let [far, tip] = [self.corners[g2], self.corners[h2]];
        let [ad, bc] = [self.pair[g1], self.pair[h1]];
        self.corners[h1] = far;
        self.corners[g1] = tip;
        self.link(h, ad);
        self.link(g, bc);
        self.link(h1, g1);
        self
    }

    /// `moved_closed` with the goal at the end of `a`, and then `edge_closed`
    ///
    /// Nothing where the two triangles share more than `a`, which the proof leaves out
    fn without_edge(mut self, a: Side) -> Option<Self> {
        let x = self.pair[a];
        let goal = self.corners[a.after()];
        let mut k = a;
        loop {
            self.corners[k] = goal;
            k = self.pair[k].after();
            if k == a {
                break;
            }
        }
        for t in [a, x].map(Side::triangle) {
            self.gone[t] = true;
        }
        let ends = [a.after(), a.before(), x.after(), x.before()].map(|h| self.pair[h]);
        if ends.iter().any(|&h| !self.lives(h)) {
            return None;
        }
        self.link(ends[0], ends[1]);
        self.link(ends[2], ends[3]);
        Some(self)
    }
}

/// Surfaces with corners of many sides, holes and cavities
fn solid(d: &mut Dice) -> Solid {
    let at = |d: &mut Dice| v3(d.pick(4) as f64, d.pick(4) as f64, d.pick(4) as f64);
    let mut s = stood(4.0, 4.0, 4.0, at(d));
    for _ in 0..1 + d.pick(5) {
        let tool = if d.pick(4) == 0 {
            let by = Affine::shift(at(d));
            cylinder(1.5, 3.0, RoundOptions::default())
                .and_then(|s| s.moved(by))
                .unwrap()
        } else {
            stood(1.0 + d.pick(3) as f64, 2.0, 2.0, at(d))
        };
        let op = [Operation::Union, Operation::Cut][d.pick(2)];
        s = s.combine(&tool, op, Look::All).unwrap_or(s);
    }
    s
}

fn workshop<'a>(s: Solid, stiff: &'a Table<crate::faces::FaceNumber, bool>) -> Workshop<'a> {
    let Draft {
        points,
        weaving,
        mut faces,
    } = Draft::from(s);
    let count = weaving.corners.len() / 3;
    Workshop {
        loose: Table::filled(points.len(), false),
        strayed: Table::filled(count, 0.0),
        held_back: false,
        points,
        corners: weaving.corners,
        pair: weaving.pair,
        face: faces.take_numbers(),
        gone: Table::filled(count, false),
        awake: Table::filled(count, false),
        changed: Table::filled(count, false),
        beside: Table::filled(count, false),
        witness: Side::new(0),
        smudged: false,
        // every edge is a speck, so that all doubled ones come apart
        speck: 1e9,
        level: LEVEL,
        stiff,
    }
}

#[derive(Debug, Default)]
struct Done {
    swapped: usize,
    closed: usize,
    crushed: usize,
    parted: usize,
}

/// Changes a surface until little is left of it
fn edited(seed: u64, done: &mut Done) {
    let mut d = Dice(seed);
    let stiff = Table::new();
    let s = solid(&mut d);
    let steps = s.triangle_count();
    let mut w = workshop(s, &stiff);
    for _ in 0..steps {
        let living: Vec<Side> = (w.corners.ids())
            .filter(|h| !w.gone[h.triangle()])
            .collect();
        if living.is_empty() {
            return;
        }
        let h = living[d.pick(living.len())];
        let before = Lists::of(&w);
        match d.pick(3) {
            0 => {
                let faces = [h, w.pair[h]].map(|k| w.face[k.triangle()]);
                if w.pair[h].triangle() != h.triangle() && w.swap_edge(h, faces) {
                    assert_eq!(Lists::of(&w), before.swapped(h), "{seed} {h:?}");
                    done.swapped += 1;
                }
            }
            1 if w.pair[h].triangle() != h.triangle() => {
                let fan = w.fan(h);
                if w.keeps_open(h, &fan).unwrap() {
                    w.close_edge(h, &fan, Slide::InPlane).unwrap();
                    if let Some(proven) = before.without_edge(h) {
                        assert_eq!(Lists::of(&w), proven, "{seed} {h:?}");
                        done.closed += 1;
                    }
                }
            }
            _ if w.pair[h].triangle() != h.triangle() => {
                let fan = w.fan(h);
                w.close_edge(h, &fan, Slide::Speck).unwrap();
                done.crushed += 1;
                // doubled edges came apart, which changes more than the edge that went away
                let is_plain = before
                    .without_edge(h)
                    .is_some_and(|plain| plain == Lists::of(&w));
                done.parted += usize::from(!is_plain);
            }
            _ => {}
        }
        let after = Lists::of(&w);
        assert!(after.is_closed(), "{seed} {h:?} is open");
        assert!(
            after.has_one_fan_each(w.points.len()),
            "{seed} {h:?}: a point has more than one fan"
        );
    }
}

#[test]
fn edits_are_those_of_the_proofs_and_keep_the_surface_closed() {
    let mut done = Done::default();
    for seed in 0..400 {
        edited(seed, &mut done);
    }
    assert!(
        done.swapped > 5_000 && done.closed > 2_000 && done.crushed > 5_000 && done.parted > 200,
        "{done:?}"
    );
}
