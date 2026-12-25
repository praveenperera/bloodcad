//! Parts beside each other and on their way: `gap`, `free` and `stopped`

use std::mem::take;

use super::asked::{Limit, Move, Movement, Pair, Subject, Travel};
use super::found::{Finding, Found, Verdict};
use super::meet::{Apart, Meeting, Moved};
use super::model::{Member, Model};
use super::shape::upward;
use super::steps::{Drift, Flow, MOST_TURN, Pace, Reach, Rings, Room, SHORT, TOO_MANY};
use crate::mesh::Triangle;
use crate::place::Place;
use crate::point::{Bounds, Point};
use crate::text::{brief, spot};

/// Parts that are farther apart than this do not matter to a movement, in mm
const FAR: f64 = 3.0;

/// How many pairs of faces a line compares only to tell how close parts come
const MOST_FOR_A_NUMBER: u64 = 3_000_000;

/// How closely it is told where a part is stopped, in mm of movement
const SHARP: f64 = 0.0005;

/// Parts that are closer than this touch, in mm. Nobody asks how much closer they come
const TOUCH: f64 = 0.001;

/// A solid that takes part. `before` is where `when` puts it
#[derive(Clone)]
struct Rider<'a> {
    name: &'a str,
    number: usize,
    member: &'a Member,
    before: Place,
    travel: Option<Travel>,
}

impl Rider<'_> {
    fn place(&self, share: f64) -> Place {
        self.travel
            .map_or(self.before, |v| self.before.then(v.place(share)))
    }

    fn flow(&self, share: f64) -> Flow {
        self.travel.map_or(Flow::STILL, |v| Flow::of(&v, share))
    }

    /// The most mm that any place of it moves
    fn way(&self) -> f64 {
        let Some(v) = self.travel else { return 0.0 };
        let own = self.member.solid.bounds();
        // `when` may have put it farther out
        v.longest(own.join(Bounds::around(&own.corners().map(|p| self.before.point(p)))))
    }

    fn faces(&self) -> Vec<Triangle> {
        let skins = self.member.health.skins.as_ref();
        skins.map_or_else(Vec::new, |s| s.faces(&self.member.solid.mesh))
    }
}

/// What a turn of one of two solids proves about them, however far it goes
struct Turning {
    /// They tell which of their faces cannot come close
    rings: (Rings, Rings),
    /// The largest gap that they are known to keep
    kept: Option<f64>,
}

/// Two solids that are looked at again and again while they move. `a` has fewer triangles than `b`
struct Couple<'a> {
    a: &'a Rider<'a>,
    b: &'a Rider<'a>,
    moved: Moved<'a>,
    /// A triangle of each closed surface
    ours: Vec<Triangle>,
    theirs: Vec<Triangle>,
    /// Only when one of them turns and the other one stands still
    turning: Option<Turning>,
}

impl<'a> Couple<'a> {
    fn new(a: &'a Rider<'a>, b: &'a Rider<'a>) -> Self {
        let count = |r: &Rider| r.member.solid.mesh.count();
        let (a, b) = if count(a) > count(b) { (b, a) } else { (a, b) };
        Self {
            moved: Moved::new(&a.member.solid.tree),
            ours: a.faces(),
            theirs: b.faces(),
            a,
            b,
            turning: None,
        }
    }

    /// Finds what never comes closer than `least`, however far the turn goes
    fn with_rings(mut self, least: f64) -> Self {
        let turn = match (&self.a.travel, &self.b.travel) {
            (Some(v), None) | (None, Some(v)) if v.degrees != 0.0 && v.slide.len() <= 0.0 => v,
            _ => return self,
        };
        let (one, two) = (&self.a.member.solid.tree, &self.b.member.solid.tree);
        let (ours, theirs) = (
            Rings::of(one, &self.a.before, turn),
            Rings::of(two, &self.b.before, turn),
        );
        let may_meet = ours.may_meet(one, &theirs, two, Room::of(least).gap);
        self.turning = Some(Turning {
            rings: (ours, theirs),
            kept: (!may_meet).then_some(least),
        });
        self
    }

    /// Both at one moment, looked at from the larger one
    fn meeting(&mut self, share: f64, limit: f64) -> Meeting {
        let still = self.b.place(share);
        self.moved.move_to(self.a.place(share).then(still.back()));
        match self
            .moved
            .meets(&self.b.member.solid.tree, &self.ours, &self.theirs, limit)
        {
            Meeting::Clear => Meeting::Clear,
            Meeting::Close(x) => Meeting::Close(Apart {
                at: still.point(x.at),
                ..x
            }),
            Meeting::Unsure(x) => Meeting::Unsure(Apart {
                at: still.point(x.at),
                ..x
            }),
            Meeting::Overlap(p) => Meeting::Overlap(still.point(p)),
        }
    }

    /// How far both can go on from a share of the way, up to `until`, before somebody has to look. Either they stay `least`
    /// apart until then, or they are too close to tell and move by one stride
    fn glide(&mut self, share: f64, least: f64, pace: &mut Pace, until: f64) -> f64 {
        let kept = self.turning.as_ref().and_then(|t| t.kept);
        if kept.is_some_and(|kept| kept >= least) {
            return until;
        }
        let rings = self.turning.as_ref().map(|t| &t.rings);
        let mut gone = 0.0;
        loop {
            let (one, two) = (self.a.flow(share + gone), self.b.flow(share + gone));
            let back = self.b.place(share + gone).back();
            self.moved.move_to(self.a.place(share + gone).then(back));
            let turn = one.spin.len().max(two.spin.len());
            let left = until - gone;
            let most = if turn > 0.0 {
                left.min(MOST_TURN / turn)
            } else {
                left
            };
            let reach = Reach {
                least,
                stride: pace.stride,
                until: most,
            };
            let next = self.moved.steady(
                &self.b.member.solid.tree,
                rings,
                &Drift::new(one, two, &back),
                reach,
            );
            pace.add(take(&mut self.moved.work));
            pace.pass(share + gone, next.passed);
            gone += next.time;
            if next.passed > 0.0 || gone >= until * (1.0 - 1e-9) {
                return gone.min(until);
            }
        }
    }

    /// The share of the way at which to look next, when nothing can happen before the two have come `room` closer. It is
    /// not beyond `until`
    fn next(&mut self, share: f64, room: f64, least: f64, until: f64, pace: &mut Pace) -> f64 {
        let next = room / (self.a.way() + self.b.way());
        let left = until - share;
        let next = if next < left {
            next.max(self.glide(share, least, pace, left))
        } else {
            left
        };
        pace.add(take(&mut self.moved.work));
        if next < left { share + next } else { until }
    }

    /// Until when the two come no closer than nine tenths of `far`, or the next place to look for it
    ///
    /// This finds the number to tell and decides nothing. `work` is what it took so far for the whole line, and when that is
    /// too much, places are looked at an eighth of a step from each other
    fn keeps(&mut self, share: f64, far: f64, step: f64, work: &mut u64) -> f64 {
        let coarse = (self.a.way() + self.b.way()) * step / 8.0;
        let fine = 0.2 * far;
        let mut pace = Pace {
            stride: if *work < MOST_FOR_A_NUMBER {
                fine
            } else {
                fine.max(coarse)
            },
            ..Pace::START
        };
        let until = (share + step).min(1.0);
        let next = self.next(share, 0.1 * far, 0.9 * far, until, &mut pace);
        *work += pace.work;
        next
    }
}

/// Everything that takes part in a movement: who moves, and which pairs could meet
struct Ride<'a> {
    riders: Vec<Rider<'a>>,
    pairs: Vec<(usize, usize)>,
}

impl Ride<'_> {
    /// Two that share material before anything moves, as the question that is asked of parts at rest finds it
    ///
    /// That one counts far smaller balls than a movement does, and it also takes an edge that goes through a face as one. So
    /// it tells of a little that parts are pressed into each other, and it would tell of more that a look had missed
    fn pressed(&self, model: &Model) -> Option<String> {
        let (a, b) = self
            .pairs
            .iter()
            .map(|&(i, j)| (&self.riders[i], &self.riders[j]))
            .find(|(a, b)| model.is_pressed(a, b))?;
        Some(pressed(a.name, b.name))
    }
}

fn pressed(a: &str, b: &str) -> String {
    format!(
        "{a} and {b} share material already before anything moves. It is less than a movement counts, but nothing is told \
         about parts that are in each other"
    )
}

/// The share of the way between two looks at most, where parts are close to each other
fn step_of(way: &[Move]) -> f64 {
    let looks = way.iter().fold(40.0_f64, |n, v| {
        n.max(v.travel.degrees.abs() / 6.0)
            .max(v.travel.slide.len() / 0.25)
    });
    1.0 / looks.min(240.0)
}

/// How far a movement goes, which is in degrees when its first part turns
fn long(way: &[Move]) -> (f64, &'static str) {
    way.first().map_or((0.0, "mm"), |v| {
        if v.travel.degrees == 0.0 {
            (v.travel.slide.len(), "mm")
        } else {
            (v.travel.degrees.abs(), "degrees")
        }
    })
}

/// How far a movement is, in the words of its line
fn told_share(way: &[Move], share: f64) -> String {
    let (long, unit) = long(way);
    format!("{} {unit}", brief(long * share))
}

fn told_way(way: &[Move]) -> String {
    let told = |w: &Move| {
        let v = w.travel;
        let turn = if v.degrees == 0.0 {
            String::new()
        } else {
            format!(" turn {}", brief(v.degrees))
        };
        let slide = if v.slide.len() > 0.0 {
            format!(" slide {}", spot(v.slide))
        } else {
            String::new()
        };
        format!("{}{turn}{slide}", w.part.name())
    };
    way.iter().map(told).collect::<Vec<_>>().join(", ")
}

impl Model {
    /// A body that two of these moves would move, as one that has a name of its own and the part that it is in
    pub(super) fn moved_twice(&self, moves: &[Move]) -> Option<String> {
        let mut by: Vec<Option<&Subject>> = vec![None; self.solids.len()];
        for v in moves {
            for i in self.parts_of(&v.part) {
                if let Some(other) = by[i].replace(&v.part) {
                    return Some(format!(
                        "`{}` and `{}` have a body in common, so it would move twice",
                        v.part.name(),
                        other.name()
                    ));
                }
            }
        }
        None
    }

    /// The place that `when` gives to each solid
    fn places(&self, when: &[Move]) -> Vec<Place> {
        let mut out = vec![Place::AS_IT_IS; self.solids.len()];
        for w in when {
            for i in self.parts_of(&w.part) {
                out[i] = w.travel.place(1.0);
            }
        }
        out
    }

    /// The solids of a part the way movements see it: without the bodies that have names of their own
    fn parts_of(&self, about: &Subject) -> Vec<usize> {
        let mut out = Vec::new();
        for n in &about.names {
            let mut own: Vec<usize> = self
                .units
                .iter()
                .filter(|u| u.name == *n)
                .flat_map(|u| &u.solids)
                .copied()
                .collect();
            // a body that `parts.json` or a 3MF file names is no unit of its own
            if own.is_empty() {
                own = self.names.get(n).cloned().unwrap_or_default();
            }
            for i in own {
                if !out.contains(&i) {
                    out.push(i);
                }
            }
        }
        out
    }

    fn riders<'a>(
        &'a self,
        name: &'a str,
        solids: &[usize],
        places: &[Place],
        travel: Option<Travel>,
    ) -> Vec<Rider<'a>> {
        let rider = |&i: &usize| Rider {
            name,
            number: i,
            member: &self.solids[i],
            before: places[i],
            travel,
        };
        solids.iter().map(rider).collect()
    }

    /// Whether two share material before anything moves, by the test for parts at rest
    fn is_pressed(&self, a: &Rider, b: &Rider) -> bool {
        let ask = || {
            let place = a.before.then(b.before.back());
            a.member.solid.clashes(place, &b.member.solid, 0.0)
        };
        if a.before == Place::AS_IT_IS && b.before == Place::AS_IT_IS {
            self.pressed.of(a.number, b.number, ask)
        } else {
            ask()
        }
    }

    pub(super) fn gap(&self, pair: &Pair, room: Limit, when: &[Move]) -> Found {
        let places = self.places(when);
        let pairs: Vec<[(String, Vec<usize>); 2]> = match pair {
            Pair::Of(a, b) => vec![[a, b].map(|s| (s.name(), self.parts_of(s)))],
            Pair::All => {
                let own: Vec<(String, Vec<usize>)> = self
                    .units
                    .iter()
                    .map(|u| {
                        (
                            u.name.clone(),
                            self.parts_of(&Subject {
                                names: vec![u.name.clone()],
                            }),
                        )
                    })
                    .collect();
                (0..own.len())
                    .flat_map(|i| (i + 1..own.len()).map(move |j| (i, j)))
                    .map(|(i, j)| [own[i].clone(), own[j].clone()])
                    .collect()
            }
        };
        // among many pairs only those that are too close matter
        let limit = if matches!(pair, Pair::All) {
            room.top() + 1.0
        } else {
            f64::INFINITY
        };
        let (mut bad, mut doubt) = (Vec::new(), None);
        let mut closest: Option<(f64, String)> = None;
        for [a, b] in &pairs {
            let name = format!("{} and {}", a.0, b.0);
            let (mut least, mut shared): (Option<Apart>, Option<Point>) = (None, None);
            for p in &self.riders(&a.0, &a.1, &places, None) {
                for q in &self.riders(&b.0, &b.1, &places, None) {
                    let until = least.map_or(limit, |x| x.far + 1e-9);
                    match Couple::new(p, q).meeting(0.0, until) {
                        Meeting::Clear => {}
                        Meeting::Close(x) => least = Some(x),
                        Meeting::Unsure(x) => {
                            least = Some(x);
                            doubt.get_or_insert(format!("{name}: {TOO_MANY}"));
                        }
                        Meeting::Overlap(at) => shared = Some(at),
                    }
                    if doubt.is_none() && shared.is_none() && self.is_pressed(p, q) {
                        doubt = Some(pressed(&a.0, &b.0));
                    }
                }
            }
            if let Some(at) = shared {
                bad.push(format!("{name} overlap at {}", spot(at)));
                continue;
            }
            let Some(x) = least else {
                if !room.holds(limit) {
                    bad.push(format!("{name} are more than {} mm apart", brief(limit)));
                }
                continue;
            };
            let said = format!("{name} are {} mm apart at {}", brief(x.far), spot(x.at));
            if !room.holds(x.far) {
                bad.push(said);
            } else if closest.as_ref().is_none_or(|(far, _)| x.far < *far) {
                closest = Some((x.far, said));
            }
        }
        let mut bad = bad.into_iter();
        match (bad.next(), doubt, closest) {
            (Some(said), _, _) => Found {
                verdict: Verdict::Fails,
                said,
                notes: bad.collect(),
            },
            (None, Some(said), _) => Found {
                verdict: Verdict::Untold,
                said,
                notes: Vec::new(),
            },
            (None, None, Some((_, said))) => Found::right(said),
            (None, None, None) => {
                Found::right(format!("all are more than {} mm apart", brief(limit)))
            }
        }
    }

    fn ride<'a>(
        &'a self,
        way: &'a [Move],
        names: &'a [String],
        movement: &'a Movement,
        places: &[Place],
    ) -> Ride<'a> {
        let mut riders: Vec<Rider> = Vec::new();
        let mut groups = Vec::new();
        for (v, name) in way.iter().zip(names) {
            let from = riders.len();
            riders.extend(self.riders(name, &self.parts_of(&v.part), places, Some(v.travel)));
            groups.push(from..riders.len());
        }
        let still = riders.len();
        let mut is_moving = vec![false; self.solids.len()];
        for r in &riders {
            is_moving[r.number] = true;
        }
        let others: Vec<(&str, Vec<usize>)> = if movement.against.is_empty() {
            self.units
                .iter()
                .map(|u| (u.name.as_str(), u.solids.clone()))
                .collect()
        } else {
            let own = |n: &'a String| {
                (
                    n.as_str(),
                    self.parts_of(&Subject {
                        names: vec![n.clone()],
                    }),
                )
            };
            movement.against.iter().map(own).collect()
        };
        for (name, mut solids) in others {
            solids.retain(|&i| !is_moving[i]);
            riders.extend(self.riders(name, &solids, places, None));
        }
        let mut pairs = Vec::new();
        for (g, group) in groups.iter().enumerate() {
            for i in group.clone() {
                pairs.extend((still..riders.len()).map(|j| (i, j)));
                // parts that move may also run into each other
                if movement.against.is_empty() {
                    pairs.extend(groups[g + 1..].iter().cloned().flatten().map(|j| (i, j)));
                }
            }
        }
        Ride { riders, pairs }
    }

    /// Whether nothing comes closer than `least` on one way
    pub(super) fn free(
        &self,
        way: &[Move],
        least: f64,
        movement: &Movement,
        mut pace: Pace,
    ) -> Finding {
        let names: Vec<String> = way.iter().map(|v| v.part.name()).collect();
        let ride = self.ride(way, &names, movement, &self.places(&movement.when));
        let step = step_of(way);
        let mut work = 0;
        let mut closest: Option<(f64, String)> = None;
        // those that begin closest come first, since the others then have less to beat
        let mut order: Vec<(f64, usize, usize)> = ride
            .pairs
            .iter()
            .map(|&(i, j)| {
                let far = match Couple::new(&ride.riders[i], &ride.riders[j]).meeting(0.0, FAR) {
                    Meeting::Clear => FAR,
                    Meeting::Close(x) | Meeting::Unsure(x) => x.far,
                    Meeting::Overlap(_) => 0.0,
                };
                (far, i, j)
            })
            .collect();
        order.sort_by(|a, b| upward(a.0, b.0));
        for (_, i, j) in order {
            let (a, b) = (&ride.riders[i], &ride.riders[j]);
            let wrong = |how: String, share: f64, at: Point| {
                let (way, share, at) = (told_way(way), told_share(way, share), spot(at));
                Finding::Wrong(format!("{way}: {how} after {share}, at {at}"))
            };
            let mut couple = Couple::new(a, b).with_rings(least);
            let mut share = 0.0;
            loop {
                // only what is clearly closer than all before can change the answer
                let limit = closest.as_ref().map_or(FAR.max(2.0 * least), |(far, _)| {
                    (0.99 * far).max(least).max(1e-3)
                });
                let meeting = couple.meeting(share, limit);
                if let Meeting::Unsure(_) = meeting {
                    pace.lose(share);
                }
                let room = match meeting {
                    Meeting::Clear => limit,
                    Meeting::Close(x) | Meeting::Unsure(x) => {
                        if x.far < least - SHORT {
                            let how =
                                format!("{} and {} are {} mm apart", a.name, b.name, brief(x.far));
                            return wrong(how, share, x.at);
                        }
                        if closest.as_ref().is_none_or(|(far, _)| x.far < *far) {
                            let (far, share) = (brief(x.far), told_share(way, share));
                            let said = format!(
                                "{} and {} come as close as {far} mm after {share}",
                                a.name, b.name
                            );
                            closest = Some((x.far, said));
                        }
                        x.far
                    }
                    Meeting::Overlap(p) => {
                        return wrong(format!("{} runs into {}", a.name, b.name), share, p);
                    }
                };
                if share >= 1.0 {
                    break;
                }
                // nothing is closer than a touch
                let far = closest.as_ref().map_or(FAR, |(far, _)| *far);
                let until = if far > least.max(TOUCH) {
                    couple.keeps(share, far, step, &mut work)
                } else {
                    1.0
                };
                share = couple.next(share, room - least, least, until, &mut pace);
            }
        }
        let said = closest.map_or_else(
            || "nothing comes closer than 3 mm".to_owned(),
            |(_, said)| said,
        );
        match pace.doubt(1.0).or_else(|| ride.pressed(self)) {
            None => Finding::Right(said),
            Some(doubt) => Finding::Untold(format!("{}: {said}. {doubt}", told_way(way))),
        }
    }

    /// The first place at which something stops a part, as the share of the way and in words, or what overlaps before
    /// anything moves. `first` is one that is known, and nothing after it is looked at
    fn first_contact(
        &self,
        way: &[Move],
        ride: &Ride,
        mut first: Option<(f64, String)>,
        pace: &mut Pace,
    ) -> Result<Option<(f64, String)>, String> {
        for &(i, j) in &ride.pairs {
            let (a, b) = (&ride.riders[i], &ride.riders[j]);
            let mut couple = Couple::new(a, b).with_rings(0.0);
            let (mut share, mut before) = (0.0, 0.0);
            while first.as_ref().is_none_or(|(hit, _)| share <= *hit) {
                let room = match couple.meeting(share, FAR) {
                    Meeting::Clear => FAR,
                    Meeting::Close(x) => x.far,
                    Meeting::Unsure(x) => {
                        pace.lose(share);
                        x.far
                    }
                    Meeting::Overlap(p) if share == 0.0 => {
                        return Err(format!(
                            "{}: {} and {} overlap before anything moves, at {}",
                            told_way(way),
                            a.name,
                            b.name,
                            spot(p)
                        ));
                    }
                    Meeting::Overlap(p) => {
                        let (mut free, mut hit, mut at) = (before, share, p);
                        let long = a.way() + b.way();
                        while (hit - free) * long > SHARP {
                            let middle = (free + hit) / 2.0;
                            match couple.meeting(middle, 1e-3) {
                                Meeting::Overlap(q) => (hit, at) = (middle, q),
                                Meeting::Unsure(_) => {
                                    pace.lose(middle);
                                    free = middle;
                                }
                                Meeting::Close(_) | Meeting::Clear => free = middle,
                            }
                        }
                        if first.as_ref().is_none_or(|(sooner, _)| hit < *sooner) {
                            let (told, share, at) = (told_way(way), told_share(way, hit), spot(at));
                            let said = format!(
                                "{told}: {} runs into {} after {share}, at {at}",
                                a.name, b.name
                            );
                            first = Some((hit, said));
                        }
                        break;
                    }
                };
                // nobody needs to know what comes after the place where another part stops it already
                let until = first.as_ref().map_or(1.0, |(hit, _)| *hit);
                if share >= until {
                    break;
                }
                before = share;
                share = couple.next(share, room, 0.0, until, pace);
            }
        }
        Ok(first)
    }

    /// Whether something stops one way, and where
    pub(super) fn stopped(
        &self,
        way: &[Move],
        after: Option<Limit>,
        movement: &Movement,
        mut pace: Pace,
    ) -> Finding {
        let names: Vec<String> = way.iter().map(|v| v.part.name()).collect();
        let ride = self.ride(way, &names, movement, &self.places(&movement.when));
        let start = Pace { ..pace };
        let mut first = match self.first_contact(way, &ride, None, &mut pace) {
            Ok(first) => first,
            Err(overlap) => return Finding::Wrong(overlap),
        };
        // much of the work may have gone into what comes after this place, so all before it is looked at once more
        if let Some((hit, _)) = &first
            && pace.doubt(*hit).is_some()
        {
            pace = start;
            first = match self.first_contact(way, &ride, first, &mut pace) {
                Ok(first) => first,
                Err(overlap) => return Finding::Wrong(overlap),
            };
        }
        let doubt = pace.doubt(first.as_ref().map_or(1.0, |(hit, _)| *hit));
        let Some((share, said)) = first else {
            let said = format!("{}: nothing stops it", told_way(way));
            return match doubt {
                None => Finding::Wrong(said),
                Some(doubt) => Finding::Untold(format!("{said}. {doubt}")),
            };
        };
        let far = share * long(way).0;
        match (after, doubt) {
            // something may stop it sooner, which is no better where this is too soon already
            (Some(after), Some(doubt)) if !after.is_above(far) => {
                Finding::Untold(format!("{said}. {doubt}"))
            }
            (after, _) if after.is_none_or(|a| a.holds(far)) => match ride.pressed(self) {
                None => Finding::Right(said),
                Some(doubt) => Finding::Untold(format!("{said}. {doubt}")),
            },
            _ => Finding::Wrong(said),
        }
    }
}

#[cfg(test)]
#[expect(clippy::disallowed_methods, reason = "a test needs no last bit")]
mod tests {
    use super::super::asked::{Measure, Question};
    use super::super::reader::read_facts;
    use super::*;
    use crate::facts::steps::PROMISED;
    use crate::point::axis;
    use crate::test_support::brick;
    use crate::test_support::dents::{Deep, wrong};

    /// The answer to a line when only so many pairs of faces may be compared
    fn asked(model: &Model, line: &str, most: u64) -> Finding {
        let asked = read_facts(line, &model.parts, &model.bodies).expect("the line can be read");
        let pace = Pace {
            most,
            ..Pace::START
        };
        match &asked[0].question {
            Question::Measure(Measure::Free { movement, least }) => {
                model.free(&movement.ways[0], *least, movement, pace)
            }
            Question::Measure(Measure::Stopped { movement, after }) => {
                model.stopped(&movement.ways[0], *after, movement, pace)
            }
            _ => panic!("`{line}` moves nothing"),
        }
    }

    /// A post with so many sides around the z axis
    fn post(sides: usize, radius: f64, low: f64, high: f64) -> Vec<[Point; 3]> {
        let at = |k: usize, z: f64| {
            let (sin, cos) = (k as f64 * 2.0 * std::f64::consts::PI / sides as f64).sin_cos();
            Point::new(radius * cos, radius * sin, z)
        };
        let (floor, top) = (Point::new(0.0, 0.0, low), Point::new(0.0, 0.0, high));
        (0..sides)
            .flat_map(|k| {
                let [a, b, c, d] = [at(k, low), at(k + 1, low), at(k + 1, high), at(k, high)];
                [[a, b, c], [a, c, d], [floor, b, a], [top, d, c]]
            })
            .collect()
    }

    #[test]
    fn what_was_not_looked_at_closely_is_not_told_and_what_was_found_stays_found() {
        // the corners of two posts pass each other with 0.007 mm in common, which is no overlap and which no plane proves.
        // Before anything moves, a flat side of the wheel is there and nothing is shared
        let flat = Place::turn(Point::ORIGIN, axis(2), 3.75, Point::ORIGIN);
        let wheel = post(48, 10.0, 0.0, 5.0)
            .iter()
            .map(|f| f.map(|p| flat.point(p)))
            .collect();
        let mut other = post(48, 10.0, 0.0, 5.0);
        for p in other.iter_mut().flatten() {
            p.x += 19.993;
        }
        let roof = brick([25.0, -1.0, 105.0], [28.0, 1.0, 110.0]).to_vec();
        let model = Model::from_corners(vec![
            ("wheel".to_owned(), wheel),
            ("other".to_owned(), other),
            ("roof".to_owned(), roof),
            // the other post passes the corners of this one when it goes up
            ("upper".to_owned(), post(48, 10.0, 10.0, 15.0)),
        ])
        .expect("each has an area");
        let cases = [
            (
                "free wheel turn 360 around z 0 0 against other",
                "right",
                "untold",
            ),
            (
                "stopped wheel turn 360 around z 0 0 against other",
                "wrong",
                "untold",
            ),
            ("free other slide 0 0 200", "wrong", "wrong"),
            ("stopped other slide 0 0 200", "right", "right"),
            // the roof is hit after 100 mm, and nobody knows whether something else stops it sooner
            ("stopped other slide 0 0 200 after 100", "right", "untold"),
            ("stopped other slide 0 0 200 after 50", "wrong", "untold"),
            ("stopped other slide 0 0 200 after 150", "wrong", "wrong"),
        ];
        for (line, all, few) in cases {
            for (most, wish) in [(u64::MAX, all), (100_000, few)] {
                let found = asked(&model, line, most);
                let is = match &found {
                    Finding::Right(_) => "right",
                    Finding::Wrong(_) => "wrong",
                    Finding::Untold(_) => "untold",
                };
                assert_eq!(is, wish, "{line} with {most}: {found:?}");
            }
        }
    }

    /// Parts with a corner of one in line with a corner, an edge or a face of the other one, or 0.000000001 to 0.02 mm beside
    /// it, at the start of a movement and at its end
    #[test]
    fn a_movement_from_or_to_a_place_right_beside_a_corner_is_judged_there() {
        let wrong = wrong(&[Deep::Beside(PROMISED)], |pair, by| {
            let word = |p: Point| format!("{} {} {}", p.x, p.y, p.z);
            let model = |at: Point| {
                let [a, b] = pair.faces(at);
                let parts = vec![("still".to_owned(), a), ("other".to_owned(), b)];
                Model::from_corners(parts).expect("both have an area")
            };
            let is_wrong = |model: &Model, line: &str| {
                let found = asked(model, line, u64::MAX);
                matches!(found, Finding::Wrong(_))
            };
            let here = model(by);
            let is_shared = pair.ball(by) > 0.0;
            let gap = read_facts("gap still other 0 to 1000", &here.parts, &here.bodies)
                .expect("the line can be read");
            let Question::Measure(Measure::Gap {
                pair: two,
                room,
                when,
            }) = &gap[0].question
            else {
                panic!("this is a gap");
            };
            let gap = here.gap(two, *room, when).verdict;
            if !is_shared {
                return gap != Verdict::Holds;
            }
            let away = [0, 1, 2].map(|k| axis(k) * if by.part(k) < 0.0 { -1.0 } else { 1.0 });
            let line = format!("other slide {}", word(away[0] * 20.0));
            let from_here = is_wrong(&here, &format!("free {line}"))
                && is_wrong(&here, &format!("stopped {line}"));
            // it comes from where both share nothing
            let to_here = away.iter().all(|&way| {
                let there = by + way * 60.0;
                let line = format!("free other slide {}", word(by - there));
                pair.ball(there) > 0.0 || is_wrong(&model(there), &line)
            });
            gap == Verdict::Fails && from_here && to_here
        });
        assert!(wrong.is_empty(), "{}: {wrong:?}", wrong.len());
    }

    #[test]
    fn what_comes_after_the_place_where_a_part_is_stopped_is_not_asked() {
        // the wheel screws up into the roof after 5 of 100 mm. The other post, which nothing can tell quickly, is 45 mm on
        let mut other = post(48, 10.0, 50.0, 55.0);
        for p in other.iter_mut().flatten() {
            p.x += 19.993;
        }
        let roof = brick([5.0, -1.0, 10.0], [8.0, 1.0, 12.0]).to_vec();
        let parts = [
            ("wheel".to_owned(), post(48, 10.0, 0.0, 5.0)),
            ("roof".to_owned(), roof),
            ("other".to_owned(), other),
        ];
        let way = "wheel turn 3600 around z 0 0 slide 0 0 100";
        for order in [[0, 1, 2], [0, 2, 1]] {
            let parts = order.map(|i| parts[i].clone()).to_vec();
            let model = Model::from_corners(parts).expect("each has an area");
            let free = asked(&model, &format!("free {way} against other"), 100_000);
            assert!(matches!(free, Finding::Untold(_)), "{free:?}");
            let line = format!("stopped {way} after 180");
            let found = asked(&model, &line, 100_000);
            assert!(matches!(found, Finding::Right(_)), "{order:?}: {found:?}");
        }
    }

    #[test]
    fn joined_names_keep_the_bodies_that_are_no_parts_of_their_own() {
        let part = |name: &str, x: f64| {
            (
                name.to_owned(),
                brick([x, 0.0, 0.0], [x + 10.0, 10.0, 10.0]),
            )
        };
        let mut model = Model::from_corners(vec![part("a", 0.0), part("b", 30.0), part("c", 60.0)])
            .expect("every brick has an area");
        // a file of a kit names bodies that are no units
        model.units.retain(|u| u.name != "a");
        let about = Subject {
            names: ["a", "c", "a"].map(str::to_owned).to_vec(),
        };
        assert_eq!(model.parts_of(&about), [0, 2]);
    }
}
