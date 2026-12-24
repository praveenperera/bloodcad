//! The places that a load asks the most of, and how sure the numbers there are

use std::collections::HashMap;

use bloodcad_kernel::{V3, in_parallel};

use crate::answer::Weakness;
use crate::bend::miss::{Glued, Miss, glued, misses};
use crate::bend::stage::{Setup, Stage};
use crate::bend::stiff::{Elastic, Stress};
use crate::bend::stress::{Evened, Field, Near, Spot, between, between_any, mix, slope, together};

/// What is only stuck together in a print
#[derive(Clone, Copy, Debug)]
pub(crate) enum Bonds {
    /// Layers that are stacked along `up`, and the lines that run along the outline of each one
    Along { up: V3, has_walls: bool },
    /// Nobody knows, so it is the worst of all ways to print
    AnyWay,
}

/// What a stress asks of a print
#[derive(Clone, Debug)]
pub(crate) enum Asks {
    /// The plastic itself, in any direction
    Lines,
    /// To pull layers off each other, or the lines of a wall
    Bonds(Bonds),
}

impl Asks {
    /// How much, and what gives. `way` leads into the material from the surface
    pub(crate) fn of(&self, s: Stress, way: Option<V3>) -> (f64, Weakness) {
        match self {
            Self::Lines => (together(s), Weakness::Plastic),
            Self::Bonds(Bonds::AnyWay) => (between_any(s), Weakness::Layers),
            Self::Bonds(Bonds::Along { up, has_walls }) => {
                let layers = between(s, *up);
                // the lines of a wall lie side by side along the way into it
                let flat = way.map(|way| way - *up * way.dot(*up));
                match flat {
                    Some(flat) if *has_walls && flat.len() > 0.3 => {
                        let walls = between(s, flat.unit());
                        if walls > layers {
                            (walls, Weakness::Walls)
                        } else {
                            (layers, Weakness::Layers)
                        }
                    }
                    _ => (layers, Weakness::Layers),
                }
            }
        }
    }
}

/// How many places at most get a check of their own
const CHECKED: usize = 48;

/// How many of them share a solve
const AT_ONCE: usize = 8;

/// How many times the squares of all misses may be off together. In 186 estimates of four parts, each
/// compared with much finer cells, 1.34 was the most
const RESTS: f64 = 2.0;

/// How much a place is asked
#[derive(Clone, Copy, Debug)]
pub(crate) struct Asked {
    /// In the frame of the lattice
    pub(crate) at: V3,
    pub(crate) what: Weakness,
    pub(crate) much: f64,
    /// How far off that may be
    pub(crate) off: f64,
}

/// What came out of one lattice
pub(crate) struct Judged {
    /// For each measure, its worst place, and the most that any place may be asked
    pub(crate) worst: Vec<(Asked, f64)>,
    /// How much a finer cell would help, for each bit. They add up to about 1 for each measure
    pub(crate) helps: Vec<f64>,
    /// The energy that the movement lacks at least, as a share of all
    pub(crate) lacks: f64,
}

/// Finds the worst places for each measure
pub(crate) fn judge(stage: &Stage, near: &Near, setup: &Setup, measures: &[Asks]) -> Judged {
    let e = setup.elastic;
    let corners = stage.stress(&stage.moves, e);
    let glued = glued(stage, setup);
    let miss = misses(stage, &glued, e, &corners, true);
    let field = Field {
        lattice: &stage.lattice,
        bits: &stage.bits,
        near,
        shell: setup.shell,
        corners,
    };
    let spots = field.spots();
    let mut helps = vec![0.0; miss.sizes.len()];
    let mut worst = Vec::new();
    for asks in measures {
        let found = candidates(&field, &spots, &miss.sizes, e, asks);
        let checks = Checks {
            stage,
            miss: &miss,
            glued: &glued,
            e,
            asks,
        };
        let (checked, most) = checks.of(&found);
        // a cell helps as far as it narrows the places that may be the worst
        let weigh = |c: &Checked| bloodcad_trig::pow((c.asked.much + c.asked.off) / most, 4.0);
        let sum: f64 = checked.iter().map(weigh).sum();
        for c in &checked {
            let all: f64 = c.each.iter().sum();
            let much = weigh(c) / (sum * all + f64::MIN_POSITIVE);
            for (to, x) in helps.iter_mut().zip(&c.each) {
                *to += much * x;
            }
        }
        let asked = checked.into_iter().map(|c| c.asked);
        let top = asked.max_by(|a, b| a.much.total_cmp(&b.much));
        let none = Asked {
            at: V3::default(),
            what: Weakness::Plastic,
            much: 0.0,
            off: 0.0,
        };
        worst.push((top.unwrap_or(none), most));
    }
    let own: f64 = miss.sizes.iter().map(|m| m * m).sum();
    for (to, m) in helps.iter_mut().zip(&miss.sizes) {
        *to += 0.3 * m * m / (own + f64::MIN_POSITIVE);
    }
    Judged {
        worst,
        helps,
        lacks: own / stage.work(&stage.moves),
    }
}

/// A place with how far off it is by a load of its own
struct Checked {
    asked: Asked,
    /// How far off by the material around it alone
    local: f64,
    long: f64,
    /// What each bit adds to how far off it may be
    each: Vec<f64>,
}

struct Checks<'a> {
    stage: &'a Stage,
    miss: &'a Miss,
    glued: &'a [Glued],
    e: Elastic,
    asks: &'a Asks,
}

/// Places that may be the worst: the place, how far off the material around it alone may put it, and
/// its stress
type Candidate = (Spot, f64, Evened);

impl Checks<'_> {
    /// Checks places until none of the others may be asked more. Gives them, and the most that any
    /// place may be asked
    fn of(&self, found: &[Candidate]) -> (Vec<Checked>, f64) {
        let mut checked: Vec<Checked> = Vec::new();
        let much = |f: &Candidate| self.asks.of(f.2.stress, f.0.way).0;
        // what one check says of the places close to it, by how far off each one is on its own
        let bound = |f: &Candidate, checked: &[Checked]| {
            let near = checked.iter().filter(|c| {
                c.asked.at.distance_to(f.2.at) < 0.5 * c.long && c.long < 1.5 * f.2.long
            });
            let share = near.map(|c| c.asked.off / c.local.max(f64::MIN_POSITIVE));
            much(f) + f.1 * share.reduce(f64::max).unwrap_or(1.0).min(1.0)
        };
        let mut left: Vec<&Candidate> = found.iter().collect();
        loop {
            let top = checked.iter().map(|c| c.asked.much + c.asked.off);
            let top = top.fold(0.0, f64::max);
            let mut order: Vec<(f64, &Candidate)> =
                left.iter().map(|f| (bound(f, &checked), *f)).collect();
            order.sort_by(|a, b| b.0.total_cmp(&a.0));
            let most = order.first().map_or(0.0, |o| o.0);
            if most <= top || checked.len() >= CHECKED {
                return (checked, top.max(most));
            }
            // of those that are above, some that lie apart
            let mut next: Vec<&Candidate> = Vec::new();
            for (much, f) in order {
                let is_apart = |g: &&Candidate| g.2.at.distance_to(f.2.at) > 0.5 * f.2.long;
                if much > top && next.len() < AT_ONCE && next.iter().all(is_apart) {
                    next.push(f);
                }
            }
            left.retain(|f| !next.iter().any(|n| std::ptr::eq(*n, *f)));
            checked.extend(self.check(&next));
        }
    }

    fn check(&self, places: &[&Candidate]) -> Vec<Checked> {
        let (stage, e) = (self.stage, self.e);
        let mut duals = Vec::new();
        for (spot, _, evened) in places {
            let way = slope(|s| self.asks.of(s, spot.way).0, evened.stress);
            duals.extend(stage.pull_of(e, &evened.weights, way));
        }
        stage.factor.solve(&mut duals, places.len());
        let moves: Vec<(&[f64], &&Candidate)> =
            duals.chunks(stage.load.len()).zip(places).collect();
        in_parallel(&moves, |(moves, (spot, local, evened))| {
            let dual = misses(stage, self.glued, e, &stage.stress(moves, e), false);
            let both = self.miss.sizes.iter().zip(&dual.sizes);
            let each: Vec<f64> = both.map(|(a, b)| a * b).collect();
            let sum: f64 = each.iter().sum();
            // what the misses of all cells share is a part of it that adds up. The rest goes up and
            // down from cell to cell, so it adds up by its squares
            let shared = self.miss.with(&dual, stage, self.glued, e).abs();
            let rest = each.iter().map(|x| x * x).sum::<f64>().sqrt();
            let (much, what) = self.asks.of(evened.stress, spot.way);
            Checked {
                asked: Asked {
                    at: evened.at,
                    what,
                    much,
                    off: (shared + RESTS * rest).min(sum),
                },
                local: *local,
                long: evened.long,
                each,
            }
        })
    }
}

/// Places that may be the worst
fn candidates(
    field: &Field,
    spots: &[Spot],
    miss: &[f64],
    e: Elastic,
    asks: &Asks,
) -> Vec<Candidate> {
    // a pull of 1 stores this much. The least piece of material that counts is that of a short line
    let (pull, least) = (2.0 * e.shear + e.swell, 0.05);
    let raw = |s: &Spot| {
        let bit = s.bit as usize;
        let volume = field.bits.all[bit].volume.max(least);
        let off = miss[bit] * (pull / volume).sqrt();
        let own = mix(&field.corners[bit], s.shares);
        // a bending is as large at the other end, and the other way around
        let own = if s.is_far { own.map(|x| -x) } else { own };
        asks.of(own, s.way).0 + off
    };
    // of places close to each other that face the same way, the one with the most stress stands
    // for all
    let mut places: HashMap<[i32; 5], (f64, usize)> = HashMap::new();
    for (n, s) in spots.iter().enumerate() {
        let much = raw(s);
        let key = |x: f64| (x / 0.5).floor() as i32;
        let way = s.way.map_or(0, |o| {
            let all = [o.x, o.y, o.z];
            let long = (0..3).max_by(|&a, &b| all[a].abs().total_cmp(&all[b].abs()));
            let long = long.unwrap_or_default();
            1 + 2 * long as i32 + i32::from(all[long] > 0.0)
        });
        let own = places
            .entry([
                key(s.at.x),
                key(s.at.y),
                key(s.at.z),
                way,
                i32::from(s.is_far),
            ])
            .or_insert((much, n));
        if much > own.0 {
            *own = (much, n);
        }
    }
    let mut order: Vec<(f64, usize)> = places.into_values().collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut found: Vec<Candidate> = Vec::new();
    let mut best: f64 = 0.0;
    for part in order.chunks(64) {
        if part[0].0 < 0.8 * best {
            break;
        }
        let part: Vec<Spot> = part.iter().map(|&(_, n)| spots[n]).collect();
        let part: Vec<&[Spot]> = part.chunks(8).collect();
        let each = in_parallel(&part, |part| {
            let of = |s: &Spot| {
                let evened = field.evened(s)?;
                Some((*s, field.local(&evened, miss, e), evened))
            };
            part.iter().filter_map(of).collect::<Vec<_>>()
        });
        found.extend(each.into_iter().flatten());
        best = found
            .iter()
            .map(|f| asks.of(f.2.stress, f.0.way).0)
            .fold(0.0, f64::max);
    }
    found
}
