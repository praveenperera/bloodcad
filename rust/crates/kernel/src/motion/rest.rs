//! What loose parts do when the finished object stands in one way
//!
//! Parts are modeled with gaps, and gravity closes them. A rod that hangs on its pin may then hit
//! what it clears in the model

use std::collections::BTreeMap;

use super::drop::{Hanging, SUNK, Touchdown, frame_with};
use super::pair::PartNumber;
use super::search::Facets;
use super::{Contact, Motion, MotionError, PartTrack};
use crate::affine::Affine;
use crate::placement::Placement;
use crate::plane::Direction;
use crate::vector::{ORIGIN, V3, v3};

/// How many positions of the drive are looked at to find how deep each part goes
const LOOKS: u32 = 72;

/// How often a part that is lifted between two of these positions gives another one
const TRIES: u32 = 24;

/// The least room that the proof gives each part, in mm
const LEAST_ROOM: f64 = 0.002;

/// How far a part moves at most against one that it may touch before the next look at the two, in
/// mm. Printed parts have nothing as narrow as that
const STRIDE: f64 = 0.2;

/// A contact shows only a little later, when the parts would go into each other. These shares of
/// the range after it are looked at too
const AFTER: [f64; 4] = [0.0, 1e-6, 1e-4, 1e-3];

/// Two ways down that differ by less are the same, in mm
const SAME: f64 = 1e-12;

/// What a loose part does in a finished object that stands in one way
#[derive(Clone, Debug, PartialEq)]
pub struct PartRest {
    /// Its name
    pub name: String,
    /// How far it goes down from where it is modeled, in mm, at the deepest
    pub sinks: f64,
    /// The part that it rests on then
    pub onto: String,
    /// How much higher something lifts it than at the deepest, in mm
    pub climbs: f64,
    /// Where the drive is when it is highest
    pub value: f64,
    /// What it rests on there
    pub over: String,
    /// Where the two touch then, with both as deep as they go
    pub place: V3,
}

/// How deep a part is, and what holds it there. Held parts have nothing under them
#[derive(Clone, Copy, Debug)]
struct Depth {
    /// Infinite for a part with nothing under it
    sinks: f64,
    onto: Option<usize>,
    place: V3,
    /// How many parts are under it
    hops: u32,
}

/// How far each part can fall onto each other one, in rows of one part each
type Falls = Vec<Option<Touchdown>>;

/// Everything that one position of the drive says
#[derive(Clone)]
struct Look {
    share: f64,
    falls: Falls,
    depths: Vec<Depth>,
}

/// Two parts that meet, and when
#[derive(Clone, Copy)]
struct Hit {
    parts: [usize; 2],
    share: f64,
}

/// Parts that stand one way up
struct Resting<'a> {
    motion: &'a Motion,
    facets: &'a [Facets],
    hanging: Vec<Hanging<'a>>,
    /// Turns the way up to z
    up: Affine,
    held: Vec<bool>,
    /// Parts with the same number are one
    bodies: Vec<usize>,
    /// Those that never move
    still: Vec<bool>,
    /// The first look, which knows all about parts that never move
    known: Option<Look>,
}

impl PartTrack {
    fn is_still(&self) -> bool {
        match self {
            Self::Moves(moves) => moves.iter().all(|m| m.ratio() == 0.0),
            Self::Path(path) => path.keys.iter().all(|k| k.place == path.keys[0].place),
        }
    }
}

impl Motion {
    /// Lets every part that is not held sink until it rests on another one, and says how far it
    /// goes and how much it climbs
    ///
    /// `up` points away from the ground in the finished object, and `held` names the parts that a
    /// table, a hand or a screw keeps in place. Everything else goes straight down, also through a
    /// chain of parts that rest on each other
    ///
    /// This looks at 73 positions, and then proves for all others too that no part climbs by more
    /// than twice `most` from the deepest place that it had. A part that climbs by more than `most`
    /// in one of the positions is the answer already, and nothing is proven about the others then.
    /// It fails with [`MotionError::Falls`] for a part with nothing under it. `most` is in mm, from
    /// 0.01 to 10
    ///
    /// Parts go straight down only. They do not tilt, roll or shift to the side, as a round part
    /// between the teeth of gears does
    pub fn at_rest(
        &self,
        held: &[&str],
        up: Direction,
        most: f64,
    ) -> Result<Vec<PartRest>, MotionError> {
        let is_size = (0.01..=10.0).contains(&most);
        if !is_size {
            return Err(MotionError::BadSize);
        }
        let held = held
            .iter()
            .map(|name| self.number(name))
            .collect::<Result<Vec<_>, _>>()?;
        let facets = self.facets();
        let mut r = Resting::new(self, &facets, &held, up);
        let mut looks = Vec::new();
        for k in 0..=LOOKS {
            looks.push(r.look(f64::from(k) / f64::from(LOOKS))?);
        }
        for share in r.lifts(&looks)? {
            looks.push(r.look(share)?);
        }
        let mut room = f64::INFINITY;
        // how far apart two parts stood along the way down when they were proven clear
        let mut proven = BTreeMap::new();
        let mut last = Hit {
            parts: [0, 0],
            share: 0.0,
        };
        for _ in 0..TRIES {
            let rests = r.rests(&looks);
            if rests.iter().any(|p| p.climbs > most) {
                return Ok(rests);
            }
            let level = r.settle(&least_falls(&looks), 0.0);
            // how much of the allowed climb the looked at positions leave to the ones between them
            let spare = (0..level.len())
                .filter(|&i| !r.held[i])
                .map(|i| 2.0 * most - (deepest(&looks, i).sinks - level[i].sinks))
                .fold(2.0 * most, f64::min);
            let hops = level.iter().map(|d| d.hops).max().unwrap_or(0);
            room = room.min(spare / f64::from(hops.max(1)));
            if room < LEAST_ROOM {
                break;
            }
            let there = r.settle(&least_falls(&looks), room);
            let Some(hit) = r.first_hit(&there, &mut proven)? else {
                return Ok(rests);
            };
            last = hit;
            for after in AFTER {
                if hit.share + after <= 1.0 {
                    looks.push(r.look(hit.share + after)?);
                }
            }
            let now = r.settle(&least_falls(&looks), 0.0);
            // nothing new, so the parts only had too little room
            if now.iter().zip(&there).all(|(n, t)| n.sinks >= t.sinks) {
                room /= 4.0;
            }
        }
        let [first, second] = last.parts.map(|i| self.parts[i].name.clone());
        Err(MotionError::Unproven {
            first,
            second,
            value: self.value(last.share),
        })
    }

    /// How much too deep in each other two parts may be and still rest on each other
    fn depth(&self, parts: [usize; 2]) -> f64 {
        let parts = parts.map(PartNumber);
        self.bonds
            .iter()
            .filter(|b| b.is_of(parts))
            .fold(SUNK, |most, b| match b.contact {
                Contact::Touch { deep } => most.max(deep),
                Contact::Joined => most,
            })
    }
}

impl<'a> Resting<'a> {
    fn new(motion: &'a Motion, facets: &'a [Facets], held: &[PartNumber], up: Direction) -> Self {
        let mut bodies: Vec<usize> = (0..motion.parts.len()).collect();
        for bond in &motion.bonds {
            if bond.contact == Contact::Joined {
                let [one, two] = bond.parts.map(|i| bodies[i.0]);
                for b in &mut bodies {
                    if *b == one {
                        *b = two;
                    }
                }
            }
        }
        let fixed: Vec<usize> = held.iter().map(|i| bodies[i.0]).collect();
        let parts = motion.parts.iter();
        Self {
            motion,
            facets,
            hanging: parts
                .clone()
                .zip(facets)
                .map(|(p, f)| Hanging::new(&p.solid, &f.tree))
                .collect(),
            up: frame_with(up),
            held: bodies.iter().map(|b| fixed.contains(b)).collect(),
            bodies,
            still: parts.map(|p| p.track.is_still()).collect(),
            known: None,
        }
    }

    fn count(&self) -> usize {
        self.held.len()
    }

    /// Moves a part to where it is at a share of the range
    fn put(&mut self, i: usize, share: f64) {
        let pose = self.motion.pose(PartNumber(i), share);
        self.hanging[i].put(pose.then(self.up));
    }

    fn look(&mut self, share: f64) -> Result<Look, MotionError> {
        let n = self.count();
        for i in 0..n {
            if !self.still[i] || self.known.is_none() {
                self.put(i, share);
            }
        }
        let mut falls = vec![None; n * n];
        for i in (0..n).filter(|&i| !self.held[i]) {
            // no part goes deeper than a held one under it lets it, so what is farther below a
            // loose one does not matter
            let mut limit = f64::INFINITY;
            for is_held in [true, false] {
                for j in 0..n {
                    if self.held[j] != is_held || self.bodies[i] == self.bodies[j] {
                        continue;
                    }
                    let is_still = self.still[i] && self.still[j];
                    let fall = match &self.known {
                        Some(k) if is_still => k.falls[i * n + j],
                        _ => {
                            // what stays the same is kept for all positions, also for those where
                            // nothing held is as near
                            let far = if is_still { f64::INFINITY } else { limit };
                            let sunk = self.motion.depth([i, j]);
                            self.hanging[i].landing(&self.hanging[j], far, sunk)
                        }
                    };
                    falls[i * n + j] = fall;
                    if let Some(l) = fall
                        && is_held
                    {
                        limit = limit.min(l.fall);
                    }
                }
            }
        }
        let depths = self.settle(&falls, 0.0);
        if let Some(i) = depths.iter().position(|d| d.sinks == f64::INFINITY) {
            return Err(MotionError::Falls {
                name: self.motion.parts[i].name.clone(),
                value: self.motion.value(share),
            });
        }
        let look = Look {
            share,
            falls,
            depths,
        };
        if self.known.is_none() {
            self.known = Some(look.clone());
        }
        Ok(look)
    }

    /// Where parts that may touch have the shortest way down to each other, if that is between the
    /// positions of `looks`
    fn lifts(&mut self, looks: &[Look]) -> Result<Vec<f64>, MotionError> {
        let n = self.count();
        let least = least_falls(looks);
        let mut out = Vec::new();
        for [i, j] in self.motion.pairs() {
            let parts = [i.0, j.0];
            if parts.iter().all(|&p| self.held[p])
                || self.bodies[i.0] == self.bodies[j.0]
                || !self.motion.may_touch([i, j])
            {
                continue;
            }
            let pair = self.motion.together([i, j], parts.map(|p| &self.facets[p]));
            if !pair.moves() {
                continue;
            }
            let deep = self.motion.depth(parts);
            // the shortest way of each onto the other one, and where it is
            let mut ways: Vec<(usize, usize, f64, Option<f64>)> = [(i.0, j.0), (j.0, i.0)]
                .into_iter()
                .filter(|w| !self.held[w.0])
                .map(|(a, b)| {
                    let fall = least[a * n + b].map_or(f64::INFINITY, |l| l.fall);
                    (a, b, fall, None)
                })
                .collect();
            let shares = pair.steps(STRIDE).map_err(|share| pair.unproven(share))?;
            for share in shares {
                // nothing is less than no way at all
                if ways.iter().all(|w| w.2 == 0.0) {
                    break;
                }
                for part in parts {
                    if !self.still[part] {
                        self.put(part, share);
                    }
                }
                for (a, b, best, at) in &mut ways {
                    if let Some(l) = self.hanging[*a].landing(&self.hanging[*b], *best, deep) {
                        *best = l.fall;
                        *at = Some(share);
                    }
                }
            }
            out.extend(ways.into_iter().filter_map(|w| w.3));
        }
        Ok(out)
    }

    /// How deep everything goes when each part can fall onto each other one by `falls`, with `room`
    /// less for each part that it rests on
    ///
    /// A part goes as far down as the parts under it let it, and these go down too. So its depth is
    /// the shortest way to a held part over all chains, which also holds for parts that lock into
    /// each other and only fall together
    fn settle(&self, falls: &[Option<Touchdown>], room: f64) -> Vec<Depth> {
        let n = self.count();
        let start = |held: &bool| Depth {
            sinks: if *held { 0.0 } else { f64::INFINITY },
            onto: None,
            place: ORIGIN,
            hops: 0,
        };
        let mut depth: Vec<Depth> = self.held.iter().map(start).collect();
        for _ in 0..n {
            let mut changed = false;
            for i in 0..n {
                for j in 0..n {
                    let Some(l) = falls[i * n + j] else { continue };
                    let touch = self.motion.may_touch([i, j].map(PartNumber));
                    let sinks = depth[j].sinks + l.fall - if touch { 0.0 } else { room };
                    // two infinite ways are no reason either
                    let is_shorter = sinks < depth[i].sinks - SAME;
                    if !is_shorter {
                        continue;
                    }
                    changed = true;
                    let next = Depth {
                        sinks,
                        onto: Some(j),
                        place: l.place - v3(0.0, 0.0, depth[j].sinks),
                        hops: depth[j].hops + 1,
                    };
                    for k in 0..n {
                        if self.bodies[k] == self.bodies[i] {
                            depth[k] = next;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
        depth
    }

    fn rests(&self, looks: &[Look]) -> Vec<PartRest> {
        let name = |i: usize| self.motion.parts[i].name.clone();
        let back = Placement::of_rigid(self.up).inverse();
        (0..self.count())
            .filter(|&i| !self.held[i])
            .map(|i| {
                let low = deepest(looks, i);
                let high = looks.iter().skip(1).fold(&looks[0], |high, look| {
                    if look.depths[i].sinks < high.depths[i].sinks {
                        look
                    } else {
                        high
                    }
                });
                let top = high.depths[i];
                PartRest {
                    name: name(i),
                    sinks: low.sinks,
                    onto: name(low.onto.unwrap_or(i)),
                    climbs: low.sinks - top.sinks,
                    value: self.motion.value(high.share),
                    over: name(top.onto.unwrap_or(i)),
                    place: back.point(top.place),
                }
            })
            .collect()
    }

    /// The first time that two parts meet while each stays as deep as `there` says. Remembers in
    /// `proven` which pairs do not
    fn first_hit(
        &self,
        there: &[Depth],
        proven: &mut BTreeMap<[usize; 2], f64>,
    ) -> Result<Option<Hit>, MotionError> {
        let back = Placement::of_rigid(self.up).inverse().map();
        let mut sunk = self.motion.clone();
        for (part, depth) in sunk.parts.iter_mut().zip(there) {
            part.sunk = back.vector(v3(0.0, 0.0, -depth.sinks));
        }
        let mut first = None;
        let mut until = 1.0;
        for [i, j] in sunk.pairs() {
            let parts = [i.0, j.0];
            if parts.iter().all(|&p| self.held[p])
                || self.bodies[i.0] == self.bodies[j.0]
                || sunk.may_touch([i, j])
            {
                continue;
            }
            let apart = there[i.0].sinks - there[j.0].sinks;
            if proven.get(&parts) == Some(&apart) {
                continue;
            }
            let pair = sunk.together([i, j], parts.map(|p| &self.facets[p]));
            if let Some(near) = pair.first_contact(until)? {
                until = near.share;
                first = Some(Hit {
                    parts,
                    share: near.share,
                });
            } else if until == 1.0 {
                proven.insert(parts, apart);
            }
        }
        Ok(first)
    }
}

/// The shortest fall of each part onto each other one
fn least_falls(looks: &[Look]) -> Falls {
    let mut out = looks[0].falls.clone();
    for look in looks {
        for (least, fall) in out.iter_mut().zip(&look.falls) {
            if let Some(l) = fall
                && least.is_none_or(|o| l.fall < o.fall)
            {
                *least = Some(*l);
            }
        }
    }
    out
}

fn deepest(looks: &[Look], i: usize) -> Depth {
    looks.iter().skip(1).fold(looks[0].depths[i], |best, look| {
        if look.depths[i].sinks > best.sinks {
            look.depths[i]
        } else {
            best
        }
    })
}
