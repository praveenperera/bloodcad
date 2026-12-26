//! Lids with ribs in boxes with ribs, all turned somehow. How far one goes to each side is measured
//! again from the sides of the boxes that they are made of, with nothing of the engine. How far a lid
//! falls until it rests on its box is measured in the same way

use feruscad::{
    Answer, Basis, Clearance, Design, Direction, Exceptions, Limits, Move, Part, PartFit, Point3,
    Printer, RestOptions, Sides, Solid, Subject, Verdict, degrees, mm,
};
use feruscad_kernel::{Affine, V3, v3};
use feruscad_stress::dice::Dice;
use rayon::prelude::*;

/// A part stops when a ball of this radius fits into what it shares with the other one, in mm
const BALL: f64 = 0.01;

/// How far a gap may be off, in mm. Half of it is lost when it is rounded to 0.001 mm
const ERROR: f64 = 2e-3;

/// How much farther a part may go into a corner than to where the ball fits, as a share of that way
const CORNER: f64 = 0.2;

/// Angles around x, y and z, and then a move
#[derive(Clone, Copy, Debug)]
struct Place {
    turns: [f64; 3],
    to: V3,
}

impl Place {
    fn upright(to: V3) -> Self {
        Self {
            turns: [0.0; 3],
            to,
        }
    }

    fn map(self) -> Affine {
        let [x, y, z] = self.turns;
        let turn = Affine::turn_x(x).then(Affine::turn_y(y));
        turn.then(Affine::turn_z(z)).then(Affine::shift(self.to))
    }

    fn put(self, s: &Solid) -> feruscad::Result<Solid> {
        let [x, y, z] = self.turns.map(degrees);
        let turn = Move::turn(x, Direction::X).then(Move::turn(y, Direction::Y));
        s.moved(turn.then(Move::turn(z, Direction::Z)).then(point(self.to)))
    }
}

fn point(p: V3) -> Point3 {
    Point3::new(mm(p.x), mm(p.y), mm(p.z))
}

/// A box with its middle at a place
#[derive(Clone, Copy, Debug)]
struct Brick {
    size: V3,
    at: Place,
}

impl Brick {
    fn solid(self) -> feruscad::Result<Solid> {
        let V3 { x, y, z } = self.size;
        let made = Solid::block(mm(x), mm(y), mm(z), Point3::ORIGIN)?;
        self.at.put(&made)
    }
}

/// A brick in the finished object: its middle, and half of each edge
#[derive(Clone, Copy, Debug)]
struct Block {
    middle: V3,
    halves: [V3; 3],
}

impl Block {
    fn of(brick: Brick, whole: Affine) -> Self {
        let map = brick.at.map().then(whole);
        let V3 { x, y, z } = brick.size;
        Self {
            middle: map.origin,
            halves: [map.x * (x / 2.0), map.y * (y / 2.0), map.z * (z / 2.0)],
        }
    }

    fn moved(self, by: V3) -> Self {
        Self {
            middle: self.middle + by,
            ..self
        }
    }

    /// Half of its width along a direction
    fn reach(&self, way: V3) -> f64 {
        self.halves.iter().map(|h| h.dot(way).abs()).sum()
    }

    /// The six planes that bound it: where they face, and how far out they are
    fn planes(&self) -> impl Iterator<Item = (V3, f64)> {
        self.halves.into_iter().flat_map(|h| {
            [1.0, -1.0].map(|sign| {
                let out = h.unit() * sign;
                (out, self.middle.dot(out) + h.len())
            })
        })
    }
}

/// When a block that slides this way starts to share a volume with another one that stands still, and
/// when it ends. Two boxes are apart just when a plane along two of their edges fits between them
fn meets(goes: &Block, stands: &Block, way: V3) -> Option<[f64; 2]> {
    let mut axes: Vec<V3> = goes.halves.iter().chain(&stands.halves).copied().collect();
    for a in goes.halves {
        axes.extend(stands.halves.map(|b| a.cross(b)));
    }
    let [mut from, mut to] = [f64::NEG_INFINITY, f64::INFINITY];
    for axis in axes {
        // edges that run along each other have no such plane, and the faces beside them tell the same
        if axis.len() < 1e-9 {
            continue;
        }
        let axis = axis.unit();
        let room = goes.reach(axis) + stands.reach(axis);
        let ahead = (stands.middle - goes.middle).dot(axis);
        let speed = way.dot(axis);
        if speed.abs() < 1e-12 {
            if ahead.abs() >= room {
                return None;
            }
            continue;
        }
        let ends = [(ahead - room) / speed, (ahead + room) / speed];
        from = from.max(ends[0].min(ends[1]));
        to = to.min(ends[0].max(ends[1]));
    }
    (from < to && to > 0.0).then_some([from, to])
}

/// The radius of the largest ball in what two blocks share, below zero when they share nothing: the
/// best of all balls that touch four of the twelve planes
fn ball(a: &Block, b: &Block) -> f64 {
    let planes: Vec<(V3, f64)> = a.planes().chain(b.planes()).collect();
    let mut best = f64::NEG_INFINITY;
    let n = planes.len();
    for i in 0..n {
        for j in i + 1..n {
            for k in j + 1..n {
                for l in k + 1..n {
                    let four = [planes[i], planes[j], planes[k], planes[l]];
                    let Some((middle, radius)) = touching(four) else {
                        continue;
                    };
                    let is_inside =
                        |(out, far): &(V3, f64)| middle.dot(*out) + radius <= far + 1e-9;
                    if radius > best && planes.iter().all(is_inside) {
                        best = radius;
                    }
                }
            }
        }
    }
    best
}

/// The ball that touches four planes from inside
fn touching(planes: [(V3, f64); 4]) -> Option<(V3, f64)> {
    let mut rows = planes.map(|(n, far)| [n.x, n.y, n.z, 1.0, far]);
    for column in 0..4 {
        let size = |row: &[f64; 5]| row[column].abs();
        let best = (column..4).max_by(|&a, &b| size(&rows[a]).total_cmp(&size(&rows[b])))?;
        rows.swap(column, best);
        let lead = rows[column];
        if lead[column].abs() < 1e-9 {
            return None;
        }
        for (i, row) in rows.iter_mut().enumerate() {
            if i != column {
                let share = row[column] / lead[column];
                (0..5).for_each(|c| row[c] -= share * lead[c]);
            }
        }
    }
    let [x, y, z, radius] = [0, 1, 2, 3].map(|i| rows[i][4] / rows[i][i]);
    Some((v3(x, y, z), radius))
}

/// How a block goes into another one
#[derive(Clone, Copy, Debug)]
struct Meeting {
    /// The first touch, or 0 when they share something from the start
    from: f64,
    /// When a ball as large as the one that stops a part fits into both, if it ever does
    stops: Option<f64>,
    /// The largest ball at the first touch, and on the whole way
    at_first: f64,
    deepest: f64,
    /// Whether the ball grows evenly from the first touch until it stops the part. It does not where
    /// a flat side glides along an edge before it goes in
    is_even: bool,
}

impl Meeting {
    fn of(goes: &Block, stands: &Block, way: V3) -> Option<Self> {
        let [from, to] = meets(goes, stands, way)?;
        let from = from.max(0.0);
        let radius = |t: f64| ball(&goes.moved(way * t), stands);
        // two boxes share more and more until they share the most, and then less and less
        let [mut low, mut high] = [from, to];
        for _ in 0..40 {
            let third = (high - low) / 3.0;
            if radius(low + third) < radius(high - third) {
                low += third;
            } else {
                high -= third;
            }
        }
        let deepest = radius(low);
        let stops = (deepest > BALL).then(|| {
            if radius(from) >= BALL {
                return from;
            }
            let [mut before, mut after] = [from, low];
            while after - before > 1e-6 {
                let half = (before + after) / 2.0;
                if radius(half) < BALL {
                    before = half;
                } else {
                    after = half;
                }
            }
            after
        });
        let halfway = stops.map(|stop| radius((from + stop) / 2.0));
        Some(Self {
            from,
            stops,
            at_first: radius(from),
            deepest,
            is_even: halfway.is_some_and(|r| r > 0.49 * BALL && r < 0.51 * BALL),
        })
    }
}

/// The two ways across an axis: the first at a right angle to the world axis that it leans away from
/// the most
fn across(axis: V3) -> [V3; 2] {
    let far = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
    let share = |a: &V3| a.dot(axis).abs();
    let far = far.into_iter().min_by(|a, b| share(a).total_cmp(&share(b)));
    let x = far.expect("there are three").cross(axis).unit();
    [x, axis.cross(x)]
}

struct Case {
    tray: Vec<Brick>,
    lid: Vec<Brick>,
    whole: Place,
    pull: V3,
    around: bool,
    axis: V3,
    wanted: f64,
}

/// What came of one case
#[derive(Default)]
struct Told {
    refused: usize,
    /// Sides of lids that are in the tray from the start
    shared: usize,
    /// Sides where the two meet, those that pass, and those where they never do
    met: usize,
    /// Those where nothing shallow comes before the stop, and those of them that are told exactly
    even: usize,
    exact: usize,
    passed: usize,
    free: usize,
}

impl Case {
    fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let (w, b, h) = (
            d.between(6.0, 40.0),
            d.between(6.0, 40.0),
            d.between(3.0, 15.0),
        );
        let upright = |size: V3, to: V3| Brick {
            size,
            at: Place::upright(to),
        };
        let gap = d.tiny(-1.3, 0.3);
        // the room is w x b mm, and starts at z = 0
        let mut tray = vec![upright(v3(w + 4.0, b + 4.0, 2.0), v3(0.0, 0.0, -1.0))];
        let walls = [1.0, -1.0].map(|s| {
            let along_x = upright(
                v3(w + 4.0, 2.0, h + 1.0),
                v3(0.0, s * (b / 2.0 + 1.0), h / 2.0 - 0.5),
            );
            let along_y = upright(
                v3(2.0, b + 4.0, h + 1.0),
                v3(s * (w / 2.0 + 1.0), 0.0, h / 2.0 - 0.5),
            );
            [along_x, along_y]
        });
        // one wall may be missing, so that the lid comes free there
        let missing = if d.one_in(3) { d.row(4) } else { 4 };
        let walls = walls.into_iter().flatten().enumerate();
        tray.extend(walls.filter(|(i, _)| *i != missing).map(|(_, wall)| wall));
        for _ in 0..d.pick(3) {
            let s = d.sign();
            let at = d.between(-0.4, 0.4) * b;
            let high = d.between(0.3, 0.9) * h;
            let deep = d.between(0.2, 0.9) * gap;
            // it leans, so that its edges and corners come first
            tray.push(Brick {
                size: v3(1.0 + 2.0 * deep, d.between(0.3, 2.0), high),
                at: Place {
                    turns: [d.between(-3.0, 3.0), 0.0, d.between(-3.0, 3.0)],
                    to: v3(s * (w / 2.0 + 0.5), at, high / 2.0 - 0.2),
                },
            });
        }
        let lift = d.between(0.05, 1.0);
        let shift = v3(d.between(-0.4, 0.4) * gap, d.between(-0.4, 0.4) * gap, 0.0);
        let turn = if d.one_in(2) {
            0.0
        } else {
            d.between(-0.3, 0.3) * gap
        };
        let mut lid = vec![Brick {
            size: v3(w - 2.0 * gap, b - 2.0 * gap, h),
            at: Place {
                turns: [0.0, 0.0, turn],
                to: v3(shift.x, shift.y, h / 2.0),
            },
        }];
        for _ in 0..d.pick(3) {
            let s = d.sign();
            let at = d.between(-0.4, 0.4) * w;
            let thin = d.between(0.3, 2.0);
            let deep = d.between(0.1, 0.5) * gap;
            lid.push(Brick {
                size: v3(thin, 1.0 + 2.0 * deep, d.between(0.3, 0.9) * h),
                at: Place {
                    turns: [0.0, d.between(-5.0, 5.0), d.between(-3.0, 3.0)],
                    to: v3(at, s * (b / 2.0 - gap - 0.5) + shift.y, h / 2.0),
                },
            });
        }
        let whole = if d.one_in(3) {
            Place::upright(v3(0.0, 0.0, 0.0))
        } else {
            let mut angle = || d.between(0.0, 360.0);
            Place {
                turns: [angle(), angle(), angle()],
                to: d.shift(50.0),
            }
        };
        let map = whole.map();
        let axis = match d.pick(3) {
            0 => map.vector(v3(1.0, 0.0, 0.0)),
            1 => map.vector(v3(0.0, 0.0, 1.0)),
            _ => d.turn().vector(v3(1.0, 0.0, 0.0)),
        };
        Self {
            tray,
            lid,
            whole,
            pull: map.vector(v3(0.0, 0.0, lift)),
            around: d.one_in(2),
            axis: axis.unit(),
            wanted: gap.max(0.021) * d.between(0.9, 1.3),
        }
    }

    fn part(&self, name: &str, bricks: &[Brick]) -> feruscad::Result<Part> {
        let solids: feruscad::Result<Vec<Solid>> = bricks.iter().map(|b| b.solid()).collect();
        Part::new(name, &self.whole.put(&Solid::join_all(&solids?)?)?)
    }

    /// The answer for a lid that falls along the axis from where it was pulled to
    fn rest(&self) -> feruscad::Result<Option<Answer>> {
        let tray = self.part("tray", &self.tray)?;
        let lid = self.part("lid", &self.lid)?;
        let lid = lid.with_place(Move::shift(point(self.pull)))?;
        let options = RestOptions {
            down: Direction::toward(point(self.axis))?,
            within: mm(self.wanted),
        };
        let fit = PartFit::rests_on_with(&lid, &tray, options)?;
        let printer = Printer::unmeasured();
        let design = Design::new(&printer, vec![tray, lid], vec![fit], vec![])?;
        let answers = match design.verify(&Exceptions::none()) {
            Ok(verified) => verified.report().answers.clone(),
            Err(refused) => refused.report.answers,
        };
        Ok(answers.into_iter().find(|a| a.subject == Subject::RestsOn))
    }

    /// The boxes of the tray and of the lid, which is pulled off, in the finished object
    fn blocks(&self) -> [Vec<Block>; 2] {
        let map = self.whole.map();
        let tray = self.tray.iter().map(|&b| Block::of(b, map));
        let lid = self.lid.iter().map(|&b| Block::of(b, map).moved(self.pull));
        [tray.collect(), lid.collect()]
    }

    fn judge_rest(&self) -> Told {
        let mut told = Told::default();
        let Ok(Some(answer)) = self.rest() else {
            told.refused += 1;
            return told;
        };
        let [tray, lid] = self.blocks();
        let Way {
            is_shared,
            first,
            sure,
        } = Way::of(&lid, &tray, self.axis);
        if answer.verdict == Verdict::NotClear {
            assert_eq!(answer.measured, None, "{answer}");
            told.refused += 1;
            return told;
        }
        let is_good = answer.verdict.is_holds();
        if is_shared {
            // a depth close to the one that stops a part may count as either, as the ball is looked
            // for in some places only, and no two parts may share so much anyway
            if sure.is_some_and(|m| m.at_first > 1.5 * BALL) {
                assert_eq!(answer.measured.map(|q| q.value), Some(0.0), "{answer}");
            }
            told.shared += 1;
            return told;
        }
        let Some(gone) = answer.measured.map(|q| q.value) else {
            assert!(sure.is_none() && !is_good, "{answer} but {sure:?}");
            told.free += 1;
            return told;
        };
        let from = first.unwrap_or_else(|| panic!("{answer} but nothing is there"));
        assert!(gone >= from - ERROR, "{answer} but {from}");
        if let Some(meeting) = sure {
            let stop = meeting.stops.unwrap_or(f64::INFINITY);
            // in a corner the ball that stops a part is found 17 percent too small, so the part goes
            // a little too far there. That may fail a part that rests, and passes none that falls
            let latest = stop + (stop - meeting.from) * CORNER;
            assert!(gone <= latest + ERROR, "{answer} but {meeting:?}");
        }
        assert_eq!(is_good, gone <= self.wanted, "{answer}");
        told.met += 1;
        told.passed += usize::from(is_good);
        told
    }

    /// The answer for the closest place, and then one for each side
    fn answers(&self) -> feruscad::Result<Vec<Answer>> {
        let tray = self.part("tray", &self.tray)?;
        let lid = self.part("lid", &self.lid)?;
        let axis = Direction::toward(point(self.axis))?;
        let sides = if self.around {
            Sides::Around(axis)
        } else {
            Sides::Along(axis)
        };
        let fit = PartFit::clearance(&tray, &lid, Clearance::new(mm(self.wanted))?)?;
        let fit = fit.pulled(point(self.pull))?.on_sides(sides)?;
        let printer = Printer::unmeasured();
        let design = Design::new(&printer, vec![tray, lid], vec![fit], vec![])?;
        let mut answers = match design.verify(&Exceptions::none()) {
            Ok(verified) => verified.report().answers.to_vec(),
            Err(refused) => refused.report.answers.to_vec(),
        };
        answers.retain(|a| matches!(a.subject, Subject::Clearance | Subject::SideGap));
        Ok(answers)
    }

    fn judge(&self) -> Told {
        let mut told = Told::default();
        let Ok(answers) = self.answers() else {
            told.refused += 1;
            return told;
        };
        let ways = if self.around {
            across(self.axis).to_vec()
        } else {
            vec![self.axis]
        };
        let ways: Vec<V3> = ways.into_iter().flat_map(|way| [way, way * -1.0]).collect();
        let (closest, sides) = answers.split_first().expect("it has the closest place");
        assert_eq!(closest.subject, Subject::Clearance);
        assert_eq!(sides.len(), ways.len());
        let [tray, lid] = self.blocks();
        for (answer, way) in sides.iter().zip(ways) {
            judge_side(closest, answer, &lid, &tray, way, &mut told);
        }
        told
    }
}

/// What a lid meets on its way
struct Way {
    /// Whether they share something before it moves
    is_shared: bool,
    /// The first touch of blocks that get deep enough into each other to count
    first: Option<f64>,
    /// The meeting that stops it first
    sure: Option<Meeting>,
}

impl Way {
    fn of(lid: &[Block], tray: &[Block], way: V3) -> Self {
        let mut starts: Vec<(f64, &Block, &Block)> = lid
            .iter()
            .flat_map(|goes| tray.iter().map(move |stands| (goes, stands)))
            .filter_map(|(goes, stands)| {
                Some((meets(goes, stands, way)?[0].max(0.0), goes, stands))
            })
            .collect();
        starts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut all = Self {
            is_shared: starts.first().is_some_and(|(from, ..)| *from == 0.0),
            first: None,
            sure: None,
        };
        // the slow measure is only needed up to the first that stops the part for sure
        for &(from, goes, stands) in &starts {
            let best = all.sure.and_then(|m| m.stops).unwrap_or(f64::INFINITY);
            if best <= from {
                break;
            }
            let Some(meeting) = Meeting::of(goes, stands, way) else {
                continue;
            };
            // two blocks of one part can share the ball between them, so half of it may count
            if meeting.deepest > BALL / 2.0 {
                all.first = Some(all.first.map_or(from, |f| f.min(from)));
            }
            if meeting.stops.is_some_and(|stop| stop < best) {
                all.sure = Some(meeting);
            }
        }
        all
    }
}

fn judge_side(
    closest: &Answer,
    answer: &Answer,
    lid: &[Block],
    tray: &[Block],
    way: V3,
    told: &mut Told,
) {
    let Way {
        is_shared,
        first,
        sure,
    } = Way::of(lid, tray, way);
    if is_shared {
        // they share something before they move, so there is no gap whatever the sides are
        assert_eq!(closest.verdict, Verdict::Fails(Basis::Bounded), "{closest}");
        told.shared += 1;
        return;
    }
    let gap = answer.measured.map(|q| q.value);
    let Some(Limits::Between(least, most)) = answer.limits else {
        panic!("{answer} has no limits");
    };
    if answer.verdict == Verdict::NotClear {
        assert_eq!(gap, None, "{answer}");
        told.refused += 1;
        return;
    }
    let is_good = answer.verdict.is_holds();
    let Some(gap) = gap else {
        assert!(sure.is_none() && !is_good, "{answer} but {sure:?}");
        told.free += 1;
        return;
    };
    let from = first.unwrap_or_else(|| panic!("{answer} but nothing is there"));
    assert!(gap >= from - ERROR, "{answer} but {from}");
    // whatever a side is told to have, the closest place is no farther than the first touch
    let is_too_close = from < least.value - ERROR;
    assert!(
        !is_too_close || !closest.verdict.is_holds(),
        "{closest} but {from}"
    );
    if let Some(meeting) = sure {
        let stop = meeting.stops.unwrap_or(f64::INFINITY);
        assert!(gap <= stop + ERROR, "{answer} but {meeting:?}");
        // where a side meets another one at a slant, it may be told a little after the first touch
        if meeting.from <= from && meeting.is_even {
            told.even += 1;
            told.exact += usize::from((gap - meeting.from).abs() <= ERROR);
        }
    }
    assert_eq!(
        is_good,
        (least.value..=most.value).contains(&gap),
        "{answer}"
    );
    told.met += 1;
    told.passed += usize::from(is_good);
}

/// What came of so many cases
fn sum(count: u64, judge: impl Fn(&Case) -> Told + Sync + std::panic::RefUnwindSafe) -> Told {
    (0..count)
        .into_par_iter()
        .map(|seed| {
            let case = Case::new(seed);
            std::panic::catch_unwind(|| judge(&case)).unwrap_or_else(|_| panic!("seed {seed}"))
        })
        .reduce(Told::default, |a, b| Told {
            refused: a.refused + b.refused,
            shared: a.shared + b.shared,
            met: a.met + b.met,
            even: a.even + b.even,
            exact: a.exact + b.exact,
            passed: a.passed + b.passed,
            free: a.free + b.free,
        })
}

#[test]
fn a_lid_goes_to_each_side_as_far_as_the_boxes_that_it_is_made_of() {
    let Told {
        refused,
        shared,
        met,
        even,
        exact,
        passed,
        free,
    } = sum(300, Case::judge);
    assert!(
        refused <= 4 && met > 600 && exact > even * 9 / 10 && passed > 70 && free > 70,
        "{refused} refused, {shared} shared, {met} met, {even} even, {exact} exact, {passed} passed, {free} free"
    );
}

#[test]
fn a_lid_falls_as_far_as_the_boxes_that_it_is_made_of() {
    let Told {
        refused,
        shared,
        met,
        passed,
        free,
        ..
    } = sum(300, Case::judge_rest);
    assert!(
        refused <= 4 && met > 130 && passed > 70 && free > 60,
        "{refused} refused, {shared} shared, {met} met, {passed} passed, {free} free"
    );
}
