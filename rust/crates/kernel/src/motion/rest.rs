//! What loose parts do when the finished object stands in one way
//!
//! Parts are modeled with gaps, and gravity closes them. A rod that hangs on its pin may then hit
//! what it clears in the model

use std::collections::{BTreeMap, BTreeSet};

use super::drop::{Hanging, SUNK, Touchdown, frame_with};
use super::pair::PartNumber;
use super::play::SKIN;
use super::search::{Facets, Near};
use super::skin::Skin;
use super::support::{Drop, View};
use super::{Approach, Contact, LEAST_DEEP, Motion, MotionError, PartTrack, skin_depth};
use crate::affine::Affine;
use crate::placement::Placement;
use crate::plane::Direction;
use crate::vector::{ORIGIN, V3, v3};

/// How many positions of the drive are looked at to find how deep each part goes
const LOOKS: u32 = 72;

/// How often a part that is lifted or falls between two of these positions gives another one
const TRIES: u32 = 24;

/// The least room that the proof gives each part, in mm
const LEAST_ROOM: f64 = 0.002;

/// How far a part moves at most against one that it may touch before the next look at the two, in
/// mm. These looks find most of what lifts a part, and the proof finds all that is narrower
const STRIDE: f64 = 0.2;

/// A contact shows only a little later, when the parts would go into each other, and so does a hole.
/// These shares of the range after it are looked at too
const AFTER: [f64; 5] = [0.0, 1e-6, 1e-5, 1e-4, 1e-3];

/// Two ways down that differ by less are the same, in mm
const SAME: f64 = 1e-12;

/// Two depths that are sums of several ways are the same when they differ by less, in mm
pub(super) const SAME_DEPTH: f64 = 1e-9;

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
pub(super) struct Depth {
    /// Infinite for a part with nothing under it
    pub(super) sinks: f64,
    onto: Option<usize>,
    place: V3,
    /// How many parts are under it
    hops: u32,
}

/// How far each part can fall onto each other one, in rows of one part each
type Falls = Vec<Option<Touchdown>>;

/// Everything that one position of the drive says
#[derive(Clone)]
pub(super) struct Look {
    share: f64,
    pub(super) falls: Falls,
    depths: Vec<Depth>,
}

/// Two parts that meet, when, and where that is
#[derive(Clone, Copy)]
struct Hit {
    parts: [usize; 2],
    share: f64,
    place: V3,
}

/// Parts that stand one way up
pub(super) struct Resting<'a> {
    pub(super) motion: &'a Motion,
    facets: &'a [Facets],
    pub(super) hanging: Vec<Hanging<'a>>,
    /// Turns the way up to z
    pub(super) up: Affine,
    pub(super) held: Vec<bool>,
    /// Parts with the same number are one
    pub(super) bodies: Vec<usize>,
    /// Those that never move
    pub(super) still: Vec<bool>,
    /// The first look, which knows all about parts that never move
    pub(super) known: Option<Look>,
    /// How the first part of a pair moves as seen from the second
    pub(super) views: BTreeMap<[usize; 2], View>,
    /// Of each part, by the bits of their depth. How far two parts may go into each other tells how
    /// deep they are
    skins: Vec<BTreeMap<u64, Skin<'a>>>,
    /// Two parts that share a skin where nothing holds the one up, and are only proven to pass each
    /// other with some room too
    loose: BTreeSet<[usize; 2]>,
    /// The shares, as bits, at which no part has gone into the side of another one
    checked: BTreeSet<u64>,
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
    /// When no part climbs by more than `most`, that is proven for the whole range: nothing lifts a
    /// part by more than that above the deepest place that it ever had, and something is always
    /// under it, however narrow a hole or a rib is. Two parts that may touch may go into each other
    /// by as much as that allows, and a ball of 0.02 mm otherwise, before they count as lifted. A
    /// part that climbs by more than `most` at a position that was looked at is the answer already,
    /// and nothing is proven about the others then
    ///
    /// It fails with [`MotionError::Falls`] for a part with nothing under it, with
    /// [`MotionError::Collision`] when two parts run into each other from the side, which nothing
    /// lifts them over, and with [`MotionError::CloseClimb`] where the climb is too near to `most` to
    /// tell. `most` is in mm, from 0.01 to 10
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
        for share in r.lifts(&looks) {
            looks.push(r.look(share)?);
        }
        let mut room = f64::INFINITY;
        // how far apart two parts stood along the way down when they were proven clear
        let mut proven = BTreeMap::new();
        // the last two parts that stood in the way of a proof
        let mut last = None;
        for _ in 0..TRIES {
            r.check_lowest(&looks)?;
            let rests = r.rests(&looks);
            if rests.iter().any(|p| p.climbs > most) {
                // parts that run into each other as they are modeled have no place to climb from
                r.check_model()?;
                return Ok(rests);
            }
            let (level, _) = r.settle(&least_falls(&looks), 0.0);
            // how much of the allowed climb the looked at positions leave to the ones between them.
            // Half of it is for places that are higher, and half for ones that are deeper
            let half = (0..level.len())
                .filter(|&i| !r.held[i])
                .map(|i| most - (deepest(&looks, i).sinks - level[i].sinks))
                .fold(most, f64::min)
                / 2.0;
            let hops = level.iter().map(|d| d.hops).max().unwrap_or(0);
            room = room.min(half / f64::from(hops.max(1)));
            let Some(there) = r.raised(&looks, most - half, &mut room) else {
                last = None;
                break;
            };
            let Some(hit) = r.first_hit(&there, &mut proven)? else {
                let low: Vec<f64> = (0..level.len())
                    .map(|i| deepest(&looks, i).sinks + half)
                    .collect();
                let Some(Drop { part, share }) = r.first_drop(&low)? else {
                    return Ok(rests);
                };
                last = Some(([part, level[part].onto.unwrap_or(part)], share));
                if !r.look_after(&mut looks, share)? {
                    break;
                }
                continue;
            };
            last = Some((hit.parts, hit.share));
            r.look_after(&mut looks, hit.share)?;
            let (now, _) = r.settle(&least_falls(&looks), 0.0);
            // nothing new, so the parts only had too little room
            if now.iter().zip(&there).all(|(n, t)| n.sinks >= t.sinks) {
                let may_touch = self.may_touch(hit.parts.map(PartNumber));
                if may_touch && !r.loose.insert(hit.parts) {
                    r.check_side(hit, |p| there[p].sinks)?;
                    break;
                }
                if !may_touch {
                    room /= 4.0;
                }
            }
        }
        // running into each other is a better reason than not knowing
        r.check_model()?;
        let Some((parts, share)) = last else {
            let rests = r.rests(&looks).into_iter();
            let highest = rests.max_by(|a, b| a.climbs.total_cmp(&b.climbs));
            // without a loose part nothing climbs
            return highest.map_or(Ok(Vec::new()), |PartRest { name, value, .. }| {
                Err(MotionError::CloseClimb { name, value })
            });
        };
        let [first, second] = parts.map(|i| self.parts[i].name.clone());
        Err(MotionError::Unproven {
            first,
            second,
            value: self.value(share),
        })
    }

    /// How deep in two parts nothing of both may meet, so that they do not count as in each other
    fn sink_depth(&self, parts: [usize; 2]) -> f64 {
        let deep = self.depth(parts);
        if deep > LEAST_DEEP {
            skin_depth(deep)
        } else {
            SKIN
        }
    }

    /// How much too deep in each other two parts may be and still rest on each other
    pub(super) fn depth(&self, parts: [usize; 2]) -> f64 {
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
            views: BTreeMap::new(),
            skins: vec![BTreeMap::new(); motion.parts.len()],
            loose: BTreeSet::new(),
            checked: BTreeSet::new(),
        }
    }

    pub(super) fn count(&self) -> usize {
        self.held.len()
    }

    /// Moves a part to where it is at a share of the range
    fn put(&mut self, i: usize, share: f64) {
        let pose = self.motion.pose(PartNumber(i), share);
        self.hanging[i].put(pose.then(self.up));
    }

    /// Moves all parts to where they are at a share of the range
    pub(super) fn put_moving(&mut self, share: f64) {
        for i in 0..self.count() {
            if !self.still[i] || self.known.is_none() {
                self.put(i, share);
            }
        }
    }

    fn look(&mut self, share: f64) -> Result<Look, MotionError> {
        let n = self.count();
        self.put_moving(share);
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
        let (depths, _) = self.settle(&falls, 0.0);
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
    fn lifts(&mut self, looks: &[Look]) -> Vec<f64> {
        let n = self.count();
        let least = least_falls(looks);
        let mut out = Vec::new();
        for [i, j] in self.motion.pairs() {
            let parts = [i.0, j.0];
            if !self.may_meet(parts) || !self.motion.may_touch([i, j]) {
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
            // the proof does without them on a way that is far too long
            for share in pair.steps(STRIDE).unwrap_or_default() {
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
        out
    }

    /// How deep everything goes when each part can fall onto each other one by `falls`, with `room`
    /// less for each part that it rests on
    ///
    /// A part goes as far down as the parts under it let it, and these go down too. So its depth is
    /// the shortest way to a held part over all chains, which also holds for parts that lock into
    /// each other and only fall together. False when there is no shortest way, as `room` takes more
    /// from parts that lock into each other than they can go
    pub(super) fn settle(&self, falls: &[Option<Touchdown>], room: f64) -> (Vec<Depth>, bool) {
        let n = self.count();
        let start = |held: &bool| Depth {
            sinks: if *held { 0.0 } else { f64::INFINITY },
            onto: None,
            place: ORIGIN,
            hops: 0,
        };
        let mut depth: Vec<Depth> = self.held.iter().map(start).collect();
        let mut changed = true;
        for _ in 0..=n {
            changed = false;
            for i in 0..n {
                for j in 0..n {
                    let Some(l) = falls[i * n + j] else { continue };
                    let parts = [i, j];
                    let spare = if !self.motion.may_touch(parts.map(PartNumber)) {
                        room
                    } else if self.loose.contains(&[i.min(j), i.max(j)]) {
                        room.min(self.motion.depth(parts))
                    } else {
                        0.0
                    };
                    let sinks = depth[j].sinks + l.fall - spare;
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
        (depth, !changed)
    }

    /// The highest places at which the proof has to find room for every part. All of them are above
    /// the ones that the parts sink to, and none by more than `most` above the deepest place that
    /// it had. Takes less room where that is too much, and gives up below the least one
    fn raised(&self, looks: &[Look], most: f64, room: &mut f64) -> Option<Vec<Depth>> {
        let falls = least_falls(looks);
        let (level, _) = self.settle(&falls, 0.0);
        let left: Vec<f64> = (0..self.count())
            .map(|i| most - (deepest(looks, i).sinks - level[i].sinks))
            .collect();
        while *room >= LEAST_ROOM {
            let (there, is_known) = self.settle(&falls, *room);
            let is_near =
                |i: usize| self.held[i] || level[i].sinks - there[i].sinks <= left[i] + SAME_DEPTH;
            if is_known && (0..self.count()).all(is_near) {
                return Some(there);
            }
            *room /= 2.0;
        }
        None
    }

    /// Looks at a place of the drive and right after it. False when that tells nothing new
    fn look_after(&mut self, looks: &mut Vec<Look>, share: f64) -> Result<bool, MotionError> {
        let n = self.count();
        let known = |looks: &[Look]| {
            let least = least_falls(looks).into_iter().flatten();
            let least: Vec<f64> = least.map(|l| l.fall).collect();
            let deep: Vec<f64> = (0..n).map(|i| deepest(looks, i).sinks).collect();
            (least, deep)
        };
        let before = known(looks);
        for after in AFTER {
            if share + after <= 1.0 {
                looks.push(self.look(share + after)?);
            }
        }
        Ok(known(looks) != before)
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

    /// The first time that two parts meet while each stays as deep as `there` says, or for parts
    /// that may touch, the first time that they go deeper into each other. Remembers in `proven`
    /// which pairs do not
    fn first_hit(
        &mut self,
        there: &[Depth],
        proven: &mut BTreeMap<[usize; 2], f64>,
    ) -> Result<Option<Hit>, MotionError> {
        let sunk = self.sunk(there);
        let mut first = None;
        let mut until = 1.0;
        for [i, j] in sunk.pairs() {
            let parts = [i.0, j.0];
            if !self.may_meet(parts) {
                continue;
            }
            let apart = there[i.0].sinks - there[j.0].sinks;
            if proven.get(&parts) == Some(&apart) {
                continue;
            }
            let pair = sunk.together([i, j], parts.map(|p| &self.facets[p]));
            let met = if sunk.may_touch([i, j]) {
                self.first_sink(&sunk, [i, j], until)?
            } else {
                pair.first_contact(until)?
            };
            if let Some(near) = met {
                until = near.share;
                first = Some(Hit {
                    parts,
                    share: near.share,
                    place: sunk.pose(j, near.share).point(near.place),
                });
            } else if until == 1.0 {
                proven.insert(parts, apart);
            }
        }
        Ok(first)
    }
}

impl<'a> Resting<'a> {
    /// The first time before `until` that two parts of `there` go into each other by more than
    /// their skins. `there` has the same solids as the motion
    fn first_sink(
        &mut self,
        there: &Motion,
        pair: [PartNumber; 2],
        until: f64,
    ) -> Result<Option<Near>, MotionError> {
        self.wrap(pair);
        let parts = pair.map(|p| p.0);
        there
            .together(pair, parts.map(|p| &self.facets[p]))
            .first_sink(self.skins_of(parts), [0.0, until])
    }

    /// Fails when two parts run into each other where they are modeled
    fn check_model(&mut self) -> Result<(), MotionError> {
        let motion: &'a Motion = self.motion;
        for pair in motion.pairs() {
            let parts = pair.map(|p| p.0);
            if !self.may_meet(parts) {
                continue;
            }
            if let Some(near) = self.first_sink(motion, pair, 1.0)? {
                let place = motion.pose(pair[1], near.share).point(near.place);
                let share = near.share;
                let hit = Hit {
                    parts,
                    share,
                    place,
                };
                self.check_side(hit, |_| 0.0)?;
            }
        }
        Ok(())
    }

    /// Fails when a part went into another one where it is the deepest. Nothing lifts it there when
    /// it has gone into the side of the other one
    fn check_lowest(&mut self, looks: &[Look]) -> Result<(), MotionError> {
        let motion: &'a Motion = self.motion;
        let mut shares = BTreeMap::new();
        for i in (0..self.count()).filter(|&i| !self.held[i]) {
            let look = lowest(looks, i);
            shares.insert(look.share.to_bits(), look);
        }
        for look in shares.into_values() {
            if !self.checked.insert(look.share.to_bits()) {
                continue;
            }
            let there = self.sunk(&look.depths);
            for pair in motion.pairs() {
                let parts = pair.map(|p| p.0);
                if !self.may_meet(parts) {
                    continue;
                }
                self.wrap(pair);
                let near = there
                    .together(pair, parts.map(|p| &self.facets[p]))
                    .deep_at(self.skins_of(parts), look.share)?;
                if let Some(near) = near {
                    let place = there.pose(pair[1], near.share).point(near.place);
                    let hit = Hit {
                        parts,
                        share: near.share,
                        place,
                    };
                    self.check_side(hit, |p| look.depths[p].sinks)?;
                }
            }
        }
        Ok(())
    }

    /// Whether the two parts are not one, and not both held
    fn may_meet(&self, [i, j]: [usize; 2]) -> bool {
        !(self.held[i] && self.held[j]) && self.bodies[i] != self.bodies[j]
    }

    /// The motion with each part as deep as it goes
    fn sunk(&self, there: &[Depth]) -> Motion {
        let back = Placement::of_rigid(self.up).inverse().map();
        let mut sunk = self.motion.clone();
        for (part, depth) in sunk.parts.iter_mut().zip(there) {
            part.sunk = back.vector(v3(0.0, 0.0, -depth.sinks));
        }
        sunk
    }

    /// Makes the skins of two parts, if that has not been done
    fn wrap(&mut self, pair: [PartNumber; 2]) {
        let motion: &'a Motion = self.motion;
        let depth = motion.sink_depth(pair.map(|p| p.0));
        for part in pair {
            let solid = &*motion.part(part).solid;
            let made = self.skins[part.0].entry(depth.to_bits());
            made.or_insert_with(|| Skin::of(solid, depth));
        }
    }

    fn skins_of(&mut self, parts: [usize; 2]) -> [&mut Skin<'a>; 2] {
        let depth = self.motion.sink_depth(parts).to_bits();
        let both = self.skins.get_disjoint_mut(parts);
        let both = both.expect("a pair is of two parts");
        both.map(|skins| skins.get_mut(&depth).expect("the parts are wrapped"))
    }

    /// Fails when two parts are in each other by more than one of them can rest on the other, with
    /// each as deep as `sinks` says
    fn check_side(&mut self, hit: Hit, sinks: impl Fn(usize) -> f64) -> Result<(), MotionError> {
        let at = self.up.point(hit.place);
        let [one, two] = hit.parts.map(|p| {
            self.put(p, hit.share);
            let own = at + v3(0.0, 0.0, sinks(p));
            self.hanging[p].span_at(own).map(|z| z - own.z)
        });
        let shared = one[1].min(two[1]) - one[0].max(two[0]);
        if shared <= self.motion.depth(hit.parts) + 2.0 * SKIN {
            return Ok(());
        }
        let [first, second] = hit.parts.map(|i| self.motion.parts[i].name.clone());
        Err(MotionError::Collision(Approach {
            first,
            second,
            gap: 0.0,
            value: self.motion.value(hit.share),
            place: hit.place,
        }))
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

/// The first look where a part is the deepest
fn lowest(looks: &[Look], i: usize) -> &Look {
    looks.iter().skip(1).fold(&looks[0], |low, look| {
        if look.depths[i].sinks > low.depths[i].sinks {
            look
        } else {
            low
        }
    })
}

fn deepest(looks: &[Look], i: usize) -> Depth {
    lowest(looks, i).depths[i]
}
