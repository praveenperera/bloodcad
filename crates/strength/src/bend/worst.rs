//! The places that a load asks the most of, and how sure the numbers there are

use std::collections::HashMap;

use feruscad_kernel::{V3, in_parallel};

use crate::answer::Weakness;
use crate::bend::miss::{Glued, Miss, glued, misses};
use crate::bend::rise::{EVENS, EVENS_ACROSS, Reach};
use crate::bend::section::Sections;
use crate::bend::stage::{Setup, Stage};
use crate::bend::stiff::{Elastic, Stress};
use crate::bend::stress::{
    Evened, Field, LONGEST, Near, SHORTEST, Spot, between, between_any, mix, slope, together,
};

/// What a stress asks of a print
#[derive(Clone, Copy, Debug)]
pub(crate) enum Asks {
    /// The plastic itself, in any direction
    Lines,
    /// To pull layers off each other that are stacked along this way
    Layers(V3),
    /// The same if nobody knows how the part lies, so it is the worst of all ways to print
    LayersInAnyWay,
    /// To pull the lines of a wall off each other, which run along the outline of each layer
    Walls {
        /// The way along which the layers are stacked
        up: V3,
    },
}

impl Asks {
    /// The distance from a sharp edge over which the material evens out what is asked of it, in mm
    fn evens(self) -> f64 {
        match self {
            Self::Lines | Self::Walls { .. } => EVENS,
            Self::Layers(_) | Self::LayersInAnyWay => EVENS_ACROSS,
        }
    }

    /// Across which way the lines of a wall lie side by side at a place whose way into the material this
    /// is. Nothing where no wall is
    fn across_walls(up: V3, way: Option<V3>) -> Option<V3> {
        let flat = way.map(|way| way - up * way.dot(up));
        flat.filter(|flat| flat.len() > 0.3).map(V3::unit)
    }

    fn is_at(self, spot: &Spot) -> bool {
        match self {
            Self::Walls { up } => Self::across_walls(up, spot.way).is_some(),
            _ => true,
        }
    }

    /// How much is asked. `way` leads into the material from the surface
    pub(crate) fn of(self, s: Stress, way: Option<V3>) -> f64 {
        match self {
            Self::Lines => together(s),
            Self::Layers(up) => between(s, up),
            Self::LayersInAnyWay => between_any(s),
            Self::Walls { up } => Self::across_walls(up, way).map_or(0.0, |flat| between(s, flat)),
        }
    }

    /// What gives where it is too much
    fn what(self) -> Weakness {
        match self {
            Self::Lines => Weakness::Plastic,
            Self::Layers(_) | Self::LayersInAnyWay => Weakness::Layers,
            Self::Walls { .. } => Weakness::Walls,
        }
    }
}

/// How many places at most get a check of their own
const CHECKED: usize = 48;

/// So many of the places with the most pull and bending have their sections looked at
const SECTIONS: usize = 5;

/// How many places are looked at together for the most pull and bending along a line, and how often. The
/// surface at a sharp corner is asked much and its line little, so there are some more
const LOOKED: usize = 64;
const LOOKS: usize = 4;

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

/// The places that are asked the most by one measure
#[derive(Clone, Copy, Debug)]
pub(crate) struct Worst {
    /// Where the pull and the bending along a line are the most
    pub(crate) line: Asked,
    /// The place of which the balance of forces asks the most, without any peak
    pub(crate) least: Asked,
    /// Where the surface may take the most, with the rise at an inner rounding or corner
    pub(crate) peak: Asked,
    /// Whether that is on a sharp inner edge
    pub(crate) is_edge: bool,
    /// The most that any place may be asked, with that rise
    pub(crate) most: f64,
}

/// What came out of one lattice
pub(crate) struct Judged {
    pub(crate) worst: Vec<Worst>,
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
        held: &setup.held,
        shell: setup.shell,
        corners,
    };
    let spots = field.spots();
    let chunks: Vec<&[Spot]> = spots.chunks(128).collect();
    let has_line: Vec<bool> = in_parallel(&chunks, |chunk| {
        chunk
            .iter()
            .map(|s| field.has_line(s, LONGEST))
            .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .collect();
    let sections = Sections::new(setup, stage);
    let mut helps = vec![0.0; miss.sizes.len()];
    let mut worst = Vec::new();
    for &asks in measures {
        let (found, along) = candidates(&field, &spots, &has_line, &miss.sizes, e, asks);
        let checks = Checks {
            stage,
            miss: &miss,
            glued: &glued,
            e,
            asks,
        };
        let (checked, most) = checks.of(&found);
        // a cell helps as far as it narrows the places that may be the worst
        let weigh = |c: &Checked| feruscad_trig::pow(c.top() / most.max(f64::MIN_POSITIVE), 4.0);
        let sum: f64 = checked.iter().map(weigh).sum();
        for c in &checked {
            let all: f64 = c.each.iter().sum();
            let much = weigh(c) / (sum * all + f64::MIN_POSITIVE);
            for (to, x) in helps.iter_mut().zip(&c.each) {
                *to += much * x;
            }
        }
        let mut lines: Vec<&Checked> = checked.iter().filter(|c| c.is_whole).collect();
        lines.sort_by(|a, b| b.asked.much.total_cmp(&a.asked.much));
        let line = lines.first().copied();
        let mut apart: Vec<&Checked> = Vec::new();
        for c in lines {
            let is_apart = |o: &&Checked| o.asked.at.distance_to(c.asked.at) > c.long;
            if apart.len() < SECTIONS && apart.iter().all(is_apart) {
                apart.push(c);
            }
        }
        let apart: Vec<(&Spot, Stress, f64)> =
            apart.iter().map(|c| (&c.spot, c.stress, c.long)).collect();
        let (much, at) = sections.least(&apart, asks);
        let peak = checked.iter().max_by(|a, b| a.top().total_cmp(&b.top()));
        let none = Asked {
            at: V3::default(),
            what: asks.what(),
            much: 0.0,
            off: 0.0,
        };
        worst.push(Worst {
            line: Asked {
                much: line.map_or(along, |c| c.asked.much.max(along)),
                ..line.map_or(none, |c| c.asked)
            },
            least: Asked { much, at, ..none },
            peak: peak.map_or(none, |c| c.asked),
            is_edge: peak.is_some_and(|c| field.near.rises.is_edge(c.spot.rise, asks.evens())),
            most,
        });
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
    spot: Spot,
    stress: Stress,
    /// How far off by the material around it alone
    local: f64,
    long: f64,
    /// How many times as much the surface may take
    times: f64,
    /// Its line is as long as the balance of forces needs
    is_whole: bool,
    /// What each bit adds to how far off it may be
    each: Vec<f64>,
}

impl Checked {
    /// The most that the place may be asked
    fn top(&self) -> f64 {
        (self.asked.much + self.asked.off) * self.times
    }
}

struct Checks<'a> {
    stage: &'a Stage,
    miss: &'a Miss,
    glued: &'a [Glued],
    e: Elastic,
    asks: Asks,
}

/// A place that may be the worst
struct Candidate {
    spot: Spot,
    evened: Evened,
    /// How far off the material around it alone may put its stress
    local: f64,
    /// How many times as much the surface may take
    times: f64,
    /// Its line is as long as the balance of forces needs
    is_whole: bool,
    /// Finer cells there would tell more of the surface
    wants_finer: bool,
}

impl Checks<'_> {
    /// Checks places until none of the others may be asked more. Gives them, and the most that any
    /// place may be asked
    fn of(&self, found: &[Candidate]) -> (Vec<Checked>, f64) {
        let mut checked: Vec<Checked> = Vec::new();
        let much = |f: &Candidate| self.asks.of(f.evened.stress, f.spot.way);
        // what one check says of the places close to it, by how far off each one is on its own
        let bound = |f: &Candidate, checked: &[Checked]| {
            let near = checked.iter().filter(|c| {
                c.asked.at.distance_to(f.evened.at) < 0.5 * c.long && c.long < 1.5 * f.evened.long
            });
            let share = near.map(|c| c.asked.off / c.local.max(f64::MIN_POSITIVE));
            let share = share.reduce(f64::max).unwrap_or(1.0).min(1.0);
            (much(f) + f.local * share) * f.times
        };
        let mut left: Vec<&Candidate> = found.iter().collect();
        loop {
            let top = checked.iter().map(Checked::top).fold(0.0, f64::max);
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
                let is_apart =
                    |g: &&Candidate| g.evened.at.distance_to(f.evened.at) > 0.5 * f.evened.long;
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
        for f in places {
            let way = slope(|s| self.asks.of(s, f.spot.way), f.evened.stress);
            duals.extend(stage.pull_of(e, &f.evened.weights, way));
        }
        stage.factor.solve(&mut duals, places.len());
        let moves: Vec<(&[f64], &&Candidate)> =
            duals.chunks(stage.load.len()).zip(places).collect();
        in_parallel(&moves, |(moves, f)| {
            let dual = misses(stage, self.glued, e, &stage.stress(moves, e), false);
            let both = self.miss.sizes.iter().zip(&dual.sizes);
            let mut each: Vec<f64> = both.map(|(a, b)| a * b).collect();
            let sum: f64 = each.iter().sum();
            // what the misses of all cells share is a part of it that adds up. The rest goes up and
            // down from cell to cell, so it adds up by its squares
            let shared = self.miss.with(&dual, stage, self.glued, e).abs();
            let rest = each.iter().map(|x| x * x).sum::<f64>().sqrt();
            let much = self.asks.of(f.evened.stress, f.spot.way);
            if f.wants_finer {
                // what the rise adds gets less with a shorter line, which needs finer cells
                let all: f64 = f.evened.weights.iter().map(|w| w.2.abs()).sum();
                for &(bit, _, weight) in &f.evened.weights {
                    each[bit as usize] += (f.times - 1.0) * much * weight.abs() / all;
                }
            }
            Checked {
                spot: f.spot,
                stress: f.evened.stress,
                asked: Asked {
                    at: f.evened.at,
                    what: self.asks.what(),
                    much,
                    off: (shared + RESTS * rest).min(sum),
                },
                local: f.local,
                long: f.evened.long,
                times: f.times,
                is_whole: f.is_whole,
                each,
            }
        })
    }
}

/// A line as short as this share of the radius tells most of the rise at a rounding, and a shorter one
/// asks for too fine cells
const OF_ROUND: f64 = 0.4;

/// The line of a place, and a shorter one at an inner rounding if that tells more of its surface
fn lines_of(field: &Field, s: &Spot, miss: &[f64], e: Elastic, asks: Asks) -> Vec<Candidate> {
    let of = |most: f64| {
        let evened = field.evened(s, most)?;
        Some(Candidate {
            spot: *s,
            local: field.local(&evened, miss, e),
            times: field.near.rises.times(s.rise, evened.reach(), asks.evens()),
            is_whole: true,
            wants_finer: false,
            evened,
        })
    };
    let Some(mut whole) = of(LONGEST) else {
        return Vec::new();
    };
    let Some(radius) = field
        .near
        .rises
        .radius(s.rise, whole.evened.reach(), asks.evens())
    else {
        return vec![whole];
    };
    let least = (OF_ROUND * radius).max(SHORTEST);
    let size = field.size_at(s);
    let most = least.max(1.5 * size);
    let top = |c: &Candidate| (asks.of(c.evened.stress, s.way) + c.local) * c.times;
    if most < 0.7 * whole.evened.long
        && let Some(short) = of(most)
        && top(&short) < top(&whole)
    {
        whole.times = 1.0;
        let short = Candidate {
            is_whole: false,
            wants_finer: most > 1.2 * least,
            ..short
        };
        return vec![whole, short];
    }
    whole.wants_finer = whole.evened.long > 1.2 * least;
    vec![whole]
}

/// Places that may be the worst, and the most pull and bending along a line anywhere. That can be at
/// another place, as a rise at a corner counts for more
fn candidates(
    field: &Field,
    spots: &[Spot],
    has_line: &[bool],
    miss: &[f64],
    e: Elastic,
    asks: Asks,
) -> (Vec<Candidate>, f64) {
    // a pull of 1 stores this much. The least piece of material that counts is that of a short line
    let (pull, least) = (2.0 * e.shear + e.swell, 0.05);
    let raw = |s: &Spot| {
        let bit = s.bit as usize;
        let volume = field.bits.all[bit].volume.max(least);
        let off = miss[bit] * (pull / volume).sqrt();
        let own = mix(&field.corners[bit], s.shares);
        // a bending is as large at the other end, and the other way around
        let own = if s.is_far { own.map(|x| -x) } else { own };
        let plain = asks.of(own, s.way) + off;
        (
            plain * field.near.rises.times(s.rise, Reach::LONGEST, asks.evens()),
            plain,
        )
    };
    // of valid places close to each other that face the same way, keep both the highest peak and
    // the highest plain stress so short-ray or high-rise spots cannot hide valid load-bearing ones
    let mut peak_places: HashMap<[i32; 5], (f64, usize)> = HashMap::new();
    let mut plain_places: HashMap<[i32; 5], (f64, usize)> = HashMap::new();
    for (n, s) in spots
        .iter()
        .enumerate()
        .filter(|&(n, s)| has_line[n] && asks.is_at(s))
    {
        let (much, plain) = raw(s);
        let key = |x: f64| (x / 0.5).floor() as i32;
        let way = s.way.map_or(0, |o| {
            let all = [o.x, o.y, o.z];
            let long = (0..3).max_by(|&a, &b| all[a].abs().total_cmp(&all[b].abs()));
            let long = long.unwrap_or_default();
            1 + 2 * long as i32 + i32::from(all[long] > 0.0)
        });
        let bucket = [
            key(s.at.x),
            key(s.at.y),
            key(s.at.z),
            way,
            i32::from(s.is_far),
        ];
        let peak = peak_places.entry(bucket).or_insert((much, n));
        if much > peak.0 {
            *peak = (much, n);
        }
        let plain_own = plain_places.entry(bucket).or_insert((plain, n));
        if plain > plain_own.0 {
            *plain_own = (plain, n);
        }
    }
    let mut order: Vec<(f64, usize, usize)> = peak_places
        .into_iter()
        .map(|(bucket, (much, peak_n))| (much, peak_n, plain_places[&bucket].1))
        .collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut found: Vec<Candidate> = Vec::new();
    let mut best: f64 = 0.0;
    for part in order.chunks(LOOKED) {
        if part[0].0 < 0.8 * best {
            break;
        }
        let part: Vec<(Spot, Option<Spot>)> = part
            .iter()
            .map(|&(_, peak_n, plain_n)| {
                let fallback = (plain_n != peak_n).then(|| spots[plain_n]);
                (spots[peak_n], fallback)
            })
            .collect();
        let part: Vec<&[(Spot, Option<Spot>)]> = part.chunks(8).collect();
        let each = in_parallel(&part, |part| {
            let of = |&(s, fallback): &(Spot, Option<Spot>)| {
                let own = lines_of(field, &s, miss, e, asks);
                if !own.is_empty() {
                    return own;
                }
                fallback.map_or_else(Vec::new, |fb| lines_of(field, &fb, miss, e, asks))
            };
            part.iter().flat_map(of).collect::<Vec<_>>()
        });
        found.extend(each.into_iter().flatten());
        best = found
            .iter()
            .map(|f| asks.of(f.evened.stress, f.spot.way) * f.times)
            .fold(0.0, f64::max);
    }
    let whole = found.iter().filter(|f| f.is_whole);
    let much = |f: &Candidate| asks.of(f.evened.stress, f.spot.way);
    let mut along = whole.map(much).fold(0.0, f64::max);
    let mut plain_order: Vec<(f64, usize)> = plain_places.into_values().collect();
    plain_order.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    for part in plain_order.chunks(LOOKED).take(LOOKS) {
        if part[0].0 < along {
            break;
        }
        let each = in_parallel(part, |&(_, n)| {
            let evened = field.evened(&spots[n], LONGEST);
            evened.map_or(0.0, |e| asks.of(e.stress, spots[n].way))
        });
        along = each.into_iter().fold(along, f64::max);
    }
    (found, along)
}

#[cfg(test)]
mod tests {
    use feruscad_kernel::{BoxPosition, block, v3};

    use super::*;
    use crate::bend::cut::Bits;
    use crate::bend::lattice::Lattice;
    use crate::bend::rise::Rise;
    use crate::bend::skin::{Skin, Turn};

    /// A short-ray high-rise spot (depth < SHORTEST) in the same 0.5 mm bucket must not displace
    /// a valid load-bearing spot, and plain-stress peaks stay available for the secondary along loop
    #[test]
    fn short_ray_or_high_rise_spots_do_not_hide_valid_spots_in_the_same_bucket() {
        let base = block(v3(20.0, 10.0, 4.0), BoxPosition::Center(v3(10.0, 5.0, 2.0))).unwrap();
        // side slot leaves a 0.15 mm thin lip on top for x > 5.0 right beside the 4.0 mm wall
        let slot = block(
            v3(16.0, 12.0, 0.25),
            BoxPosition::Center(v3(13.0, 5.0, 3.725)),
        )
        .unwrap();
        let part = base.cut(&slot).unwrap();
        let skin = Skin::new(&part, Turn::number(0));
        let near = Near::new(&skin);
        let rises = &near.rises;
        let sharp = (0..skin.triangles.len() as u32)
            .flat_map(|t| (0..3u8).map(move |s| rises.at(t, s)))
            .find(|&r| rises.is_edge(r, EVENS_ACROSS))
            .expect("slot corner sharp edge");
        let lattice = Lattice::new(&skin, 4.0);
        let bits = Bits::new(&skin, &lattice, false).unwrap();
        let corners = vec![[[10.0, 0.0, 0.0, 0.0, 0.0, 0.0]; 4]; bits.all.len()];
        let field = Field {
            lattice: &lattice,
            bits: &bits,
            near: &near,
            held: &[],
            shell: None,
            corners,
        };
        let miss = vec![0.0; bits.all.len()];
        let e = Elastic::new(0.35);
        let top_in = skin.turn.there(v3(0.0, 0.0, -1.0));
        let all_spots = field.spots();
        // pick a valid top-face spot just left of x = 5.0 (4.0 mm deep)
        let valid = all_spots
            .into_iter()
            .find(|s| {
                let back = skin.turn.back(s.at);
                s.way.is_some_and(|w| w.dot(top_in) > 0.99)
                    && !s.is_far
                    && back.z > 3.99
                    && (4.7..4.99).contains(&back.x)
                    && field.has_line(s, LONGEST)
                    && field.evened(s, LONGEST).is_some()
            })
            .expect("valid top-face spot beside the lip");
        // place a sharp-edge spot in the exact same 0.5 mm bucket and same inward direction, but
        // over the 0.15 mm lip (depth < SHORTEST = 0.4 mm)
        let back = skin.turn.back(valid.at);
        let short_at = skin.turn.there(v3(5.05, back.y, 4.0));
        assert!(valid.at.distance_to(short_at) < 0.4, "not in nearby bucket");
        let short_spot = Spot {
            at: short_at,
            way: valid.way,
            rise: sharp,
            ..valid
        };
        assert!(!field.has_line(&short_spot, LONGEST));
        let spots = vec![short_spot, valid];
        let has_line: Vec<bool> = spots.iter().map(|s| field.has_line(s, LONGEST)).collect();
        let (found, along) = candidates(&field, &spots, &has_line, &miss, e, Asks::LayersInAnyWay);
        assert!(
            !found.is_empty(),
            "valid spot was dropped behind short-ray spot"
        );
        assert!(along > 9.0, "along stress lost: {along}");

        // also check that a lower-plain, higher-rise valid spot in the same bucket does not hide a
        // higher-plain spot from the secondary `along` loop
        let mut varied = vec![[[10.0, 0.0, 0.0, 0.0, 0.0, 0.0]; 4]; bits.all.len()];
        let other_bit = (0..bits.all.len())
            .find(|&b| b != valid.bit as usize)
            .expect("second bit");
        varied[other_bit] = [[3.0, 0.0, 0.0, 0.0, 0.0, 0.0]; 4];
        let field2 = Field {
            corners: varied,
            ..field
        };
        let high_rise = Spot {
            bit: other_bit as u32,
            rise: sharp,
            ..valid
        };
        let plain_spot = Spot {
            rise: Rise::NONE,
            ..valid
        };
        let spots2 = vec![high_rise, plain_spot];
        let has_line2 = vec![true, true];
        let (_, along2) = candidates(&field2, &spots2, &has_line2, &miss, e, Asks::LayersInAnyWay);
        assert!(
            along2 > 9.0,
            "higher-plain spot lost to high-rise spot: {along2}"
        );
    }
}
