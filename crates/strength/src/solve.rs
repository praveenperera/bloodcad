//! From a question to its answer

use std::sync::Arc;

use feruscad_kernel::V3;
use feruscad_units::Length;

use crate::answer::{Answer, Numbers, Weakest, Weakness};
use crate::bend::{
    Asks, Bent, Effort, Elastic, HOLLOW, Mistakes, Patch, Rises, Setup, Shell, Skin, Surface,
    Trouble, Turn, bend, thinnest,
};
use crate::decide::{Coverage, Finding, Findings, LimitRange, Range, Safety, Standing};
use crate::gap::{Beyond, Gap, Need};
use crate::limit::{Limit, Stiffness};
use crate::question::{Ask, Lasts, Place, Question, Stacked};

/// How much thinner a bar gets when it is pulled longer, as a share. Printed plastics have 0.3 to
/// 0.4, and what stress a load makes hardly depends on it
const THINNER: f64 = 0.35;

/// A place that somebody named may lie so far off the surface, in mm
const OFF: f64 = 0.05;

/// Up to this angle, in radians, a turned piece still carries like one that is not turned. Its
/// cosine is 0.97
const TURNS: f64 = 0.25;

/// Under this share of the load at which it would jump aside, a part stays
const STAYS: f64 = 1.0 / 3.0;

/// Printed lines that lie side by side in the thinnest wall that counts
const LINES: f64 = 2.0;

/// The usual work for an answer: some seconds
const EFFORT: Effort = Effort { nodes: 20_000 };

/// How hard the loads are, for how they are in the solver
#[derive(Clone, Copy, Debug)]
struct Scale {
    /// The force, as a number of times that in the solver
    force: Range,
    /// The force over the stiffness, in 1/MPa
    soft: Range,
}

impl Scale {
    fn of(q: &Question, stiffness: &Stiffness, bent: &Bent) -> Option<Self> {
        let (least, most) = (stiffness.least(), stiffness.most());
        match q.ask() {
            Ask::Carries(_) => Some(Self {
                force: Range::new(1.0, 1.0)?,
                // without a most, nobody knows how little it may bend
                soft: Range::new(most.map_or(0.0, |most| 1.0 / most), 1.0 / least)?,
            }),
            Ask::Opens { by, .. } => {
                // the part is as stiff as it is, so the way that it is bent asks for a force
                let by = by.get().in_mm();
                let soft = Range::new(by / bent.work.high(), by / bent.work.low())?;
                Some(Self {
                    force: Range::new(soft.low() * least, soft.high() * most?)?,
                    soft,
                })
            }
        }
    }
}

fn times(a: Range, b: Range) -> Option<Range> {
    Range::new(a.low() * b.low(), a.high() * b.high())
}

/// What the numbers say about the question
struct Judged {
    coverage: Coverage,
    lines: Finding,
    bonds: Finding,
    moves: Option<Finding>,
    weakest: Option<Weakest>,
    /// Where layers are pulled apart the most, if that is on a sharp inner edge
    edge_across: Option<V3>,
    far: Option<Range>,
    takes: Option<f64>,
    beyond: Vec<Beyond>,
    /// It bends too far even as stiff as coarse cells make it, so finer ones do not change that
    stays_outside: bool,
    /// No range crosses its limit, and finer cells are not needed to tell whether it bends too far
    is_clear: bool,
}

/// Everything that the profile knows for a question
struct Known<'a> {
    lines: Option<&'a Limit>,
    bonds: Option<&'a Limit>,
    stiffness: Option<&'a Stiffness>,
}

impl Known<'_> {
    /// Whether the profile has the stiffness needed to scale the question into forces and stresses
    fn can_scale(&self, q: &Question) -> bool {
        let Some(stiffness) = self.stiffness else {
            return false;
        };
        !matches!(q.ask(), Ask::Opens { .. }) || stiffness.most().is_some()
    }

    fn judge(&self, q: &Question, bent: Option<&Bent>) -> Judged {
        let limit = |l: Option<&Limit>| l.map(Limit::range);
        let limits = [limit(self.lines), limit(self.bonds)];
        let unknown = |l: Option<LimitRange>| match l {
            Some(_) => Finding::NoRange,
            None => Finding::NoLimit,
        };
        let mut out = Judged {
            coverage: Coverage::Unclear,
            lines: unknown(limits[0]),
            bonds: unknown(limits[1]),
            moves: q.most_move().map(|_| Finding::NoRange),
            weakest: None,
            edge_across: None,
            far: None,
            takes: None,
            beyond: Vec::new(),
            stays_outside: false,
            is_clear: false,
        };
        // without the stiffness that scales the question, nobody knows how hard the part is loaded
        if !self.can_scale(q) {
            out.lines = Finding::NoLimit;
            out.bonds = Finding::NoLimit;
            out.moves = Some(Finding::NoLimit);
            return out;
        }
        let stiffness = self.stiffness.expect("checked by can_scale");
        let is_long = matches!(q.service().lasts, Lasts::For(_));
        if is_long && q.most_move().is_some() {
            out.moves = Some(Finding::NoLimit);
        }
        let Some(bent) = bent else { return out };
        let Some(scale) = Scale::of(q, stiffness, bent) else {
            return out;
        };
        let safety = q.safety().times();
        // a part that is opened goes no further than it is opened
        let more = match q.ask() {
            Ask::Carries(_) => safety,
            Ask::Opens { .. } => 1.0,
        };
        out.far = times(bent.moves, scale.soft);
        let turned = bent.turns.high() * scale.soft.high() * more;
        let aside = bent.stays_at.high() * scale.soft.high() * more;
        out.coverage = Coverage::Within;
        let stays_turned = bent.turns.low() * scale.soft.high() * more > TURNS;
        let stays_buckling = bent.stays_at.low() * scale.soft.high() * more > STAYS;
        out.stays_outside = stays_turned || stays_buckling;
        if turned > TURNS {
            out.coverage = Coverage::Outside;
            out.beyond.push(Beyond::LargeBend {
                turns: turned.to_degrees(),
                most: TURNS.to_degrees(),
            });
        }
        if aside > STAYS {
            out.coverage = Coverage::Outside;
            let times = more / aside;
            out.beyond.push(Beyond::Buckling { times });
        }
        // a push that brings the part nearer to jumping aside also bends it more
        let more_bent = 1.0 / (1.0 - aside.min(STAYS));
        let mut breaks = false;
        // a limit that may be nothing is used without end, so no other place is the weakest one
        let mut is_endless = false;
        let mut used: f64 = (turned / TURNS).max(aside / STAYS) / more;
        let mut found = [None; 2];
        for peak in &bent.peaks {
            let k = usize::from(peak.what != Weakness::Plastic);
            let Some(limit) = limits[k] else {
                used = f64::INFINITY;
                continue;
            };
            if peak.what == Weakness::Layers && peak.is_edge {
                out.edge_across = Some(peak.at);
            }
            let stress = times(peak.range, scale.force)
                .and_then(|r| Range::new(r.low(), r.high() * more_bent));
            let finding = stress.map_or(Finding::NoRange, |stress| {
                Finding::Stands(Standing::of(stress, q.safety(), limit))
            });
            // layers and walls have the same limit
            found[k] = Some(found[k].map_or(finding, |other: Finding| other.and(finding)));
            let Some(stress) = stress else { continue };
            let share = safety / limit.careful();
            // more load also brings the part nearer to jumping aside
            let plain = stress.high() / more_bent;
            used = used.max(plain / limit.careful() + aside / more);
            let uses = Range::new(stress.low() * share, stress.high() * share);
            is_endless |= uses.is_none() || limit.is_nothing();
            // what breaks for sure tells more than what may be asked more
            let is_above = finding == Finding::Stands(Standing::Above);
            if let Some(uses) = uses
                && out
                    .weakest
                    .is_none_or(|w| (breaks, w.uses.high()) < (is_above, uses.high()))
            {
                breaks = is_above;
                out.weakest = Some(Weakest {
                    at: if is_above { peak.carries } else { peak.at },
                    what: peak.what,
                    stress,
                    uses,
                });
            }
        }
        out.weakest = out.weakest.filter(|_| breaks || !is_endless);
        out.lines = found[0].unwrap_or(out.lines);
        out.bonds = found[1].unwrap_or(out.bonds);
        if let (Some(most), Some(far), false) = (q.most_move(), out.far, is_long) {
            let most = most.get().in_mm();
            used = used.max(far.high() / most / safety);
            out.moves = LimitRange::new(most, most)
                .zip(Safety::new(1.0))
                .map(|(limit, once)| Finding::Stands(Standing::of(far, once, limit)));
        }
        let is = |f: Finding| f != Finding::Stands(Standing::Crosses) && f != Finding::NoRange;
        let is_bend_clear = turned <= TURNS || stays_turned;
        let is_stay_clear = aside <= STAYS || stays_buckling;
        out.is_clear = is(out.lines)
            && is(out.bonds)
            && out.moves.is_none_or(is)
            && is_bend_clear
            && is_stay_clear;
        // numbers of bars that carry nothing still tell what breaks
        let carries = |l: Option<&Limit>| l.is_none_or(Limit::carries);
        let is_known = stiffness.carries() && carries(self.lines) && carries(self.bonds);
        if !is_known {
            out.lines = out.lines.at_best_not_clear();
            out.bonds = out.bonds.at_best_not_clear();
            out.moves = out.moves.map(Finding::at_best_not_clear);
            return out;
        }
        if let Ask::Carries(loads) = q.ask()
            && let [load] = &loads[..]
        {
            let takes = load.force.get().in_newtons() / (used * safety);
            out.takes = (takes.is_finite() && takes > 0.0).then_some(takes);
        }
        out
    }
}

/// Why nothing can be computed
enum Stop {
    /// The model does not cover it
    Beyond(Beyond),
    /// No range came out
    NoRange,
}

impl Question {
    /// Answers the question
    ///
    /// This bends the part in the computer in finer and finer cells, until the answer is clear or
    /// some seconds are over. The latter is `NotClear`
    pub fn answer(&self) -> Answer {
        self.answer_with(EFFORT, Mistakes::default())
    }

    pub(crate) fn answer_with(&self, effort: Effort, mistakes: Mistakes) -> Answer {
        let service = self.service();
        let lines = self
            .profile()
            .strength_in_layers(self.print().lines, service);
        let bonds = self.profile().strength_across_layers(service);
        let stiffness = self.profile().stiffness(self.print().lines, service);
        let known = Known {
            lines: lines.as_ref().ok(),
            bonds: bonds.as_ref().ok(),
            stiffness: stiffness.as_ref().ok(),
        };
        let mut numbers = Numbers::default();
        let bent = if !known.can_scale(self) {
            None
        } else {
            match self.bent(&known, effort, mistakes) {
                Ok(bent) => bent,
                Err(Stop::NoRange) => None,
                Err(Stop::Beyond(beyond)) => {
                    numbers.gaps.push(Gap::Model(beyond));
                    None
                }
            }
        };
        let judged = known.judge(self, bent.as_ref());
        let is_outside = !numbers.gaps.is_empty();
        numbers
            .gaps
            .extend(judged.beyond.into_iter().map(Gap::Model));
        numbers
            .limits
            .extend([&lines, &bonds].into_iter().flatten().cloned());
        for gap in [&lines, &bonds].into_iter().flatten().flat_map(Limit::gaps) {
            numbers.add_gap(gap.clone());
        }
        if let Ok(stiffness) = &stiffness {
            for gap in stiffness.gaps() {
                numbers.add_gap(gap.clone());
            }
            if matches!(self.ask(), Ask::Opens { .. }) && stiffness.most().is_none() {
                numbers.add_gap(Gap::Evidence {
                    need: Need::StiffestPossible,
                    unfit: Vec::new(),
                });
            }
            numbers.stiffness = Some(stiffness.clone());
        }
        let missing = [lines.err(), bonds.err(), stiffness.err()];
        for gap in missing.into_iter().flatten() {
            numbers.add_gap(gap);
        }
        if self.most_move().is_some() && matches!(service.lasts, Lasts::For(_)) {
            numbers.gaps.push(Gap::Evidence {
                need: Need::StiffnessAfter(service.lasts),
                unfit: Vec::new(),
            });
        }
        numbers.weakest = judged.weakest;
        numbers.edge_across = judged.edge_across;
        numbers.moves = judged.far;
        numbers.takes = judged.takes;
        let findings = Findings {
            coverage: if is_outside {
                Coverage::Outside
            } else {
                judged.coverage
            },
            lines: judged.lines,
            bonds: judged.bonds,
            moves: judged.moves,
        };
        Answer::new(self, findings, numbers)
    }

    /// How the part bends, over all ways that its filling may count. Nothing if that is not clear
    fn bent(
        &self,
        known: &Known,
        effort: Effort,
        mistakes: Mistakes,
    ) -> Result<Option<Bent>, Stop> {
        let filled = self.print().filled;
        // walls that carry everything, and walls that the filling helps as much as it can
        let fillings: &[f64] = if filled < 1.0 {
            &[HOLLOW, filled]
        } else {
            &[1.0]
        };
        let is_clear = |b: &Bent| {
            let judged = known.judge(self, Some(b));
            judged.is_clear || judged.stays_outside
        };
        let holds = |b: &Bent| {
            let judged = known.judge(self, Some(b));
            let below = Finding::Stands(Standing::Below);
            judged.coverage == Coverage::Within
                && judged.lines == below
                && judged.bonds == below
                && judged.moves.is_none_or(|m| m == below)
        };
        // surface bends depend only on the part geometry, not on lattice turn or filling, and are
        // computed only after thin-wall rejection on the first turn
        let mut rises: Option<Arc<Rises>> = None;
        let mut all: Option<Bent> = None;
        // nobody hears that a part holds before cells that lie in another way say the same
        let mut confirmed = 0;
        for number in 0..Turn::COUNT {
            let mut each = Vec::with_capacity(fillings.len());
            for (fill_idx, &filling) in fillings.iter().enumerate() {
                let setup = self.setup(Turn::number(number), filling, mistakes)?;
                let surface = Surface::new(&setup.skin);
                if number == 0 && fill_idx == 0 {
                    self.check_walls(&surface)?;
                }
                let shared = rises.get_or_insert_with(|| Arc::new(Rises::new(&setup.skin)));
                let near = surface.with_rises(Arc::clone(shared));
                let one = match bend(&setup, &near, &self.measures(&setup.skin), effort, is_clear) {
                    Ok(Some(bent)) => Some(bent),
                    Ok(None) | Err(Trouble::Unsettled) => return Err(Stop::NoRange),
                    Err(Trouble::TooClose) => None,
                    Err(Trouble::Loose) => return Err(Stop::Beyond(Beyond::Loose)),
                    Err(Trouble::NothingThere) => return Err(Stop::Beyond(Beyond::NothingThere)),
                };
                each.push(one);
            }
            let Some(each) = each.into_iter().collect::<Option<Vec<Bent>>>() else {
                continue;
            };
            all = each.into_iter().chain(all).reduce(|a, b| a.hull(&b));
            confirmed += 1;
            if confirmed == 2 || !all.as_ref().is_some_and(holds) {
                return Ok(all);
            }
        }
        Err(Stop::NoRange)
    }

    fn check_walls(&self, surface: &Surface) -> Result<(), Stop> {
        let least = LINES * self.print().line_width.get().in_mm();
        // a wall of just two lines counts
        match thinnest(surface, least * (1.0 - 1e-3)) {
            Some((wall, at)) => Err(Stop::Beyond(Beyond::ThinWall {
                wall: Length::mm(wall),
                least: Length::mm(least),
                at: surface.skin.turn.back(at),
            })),
            None => Ok(()),
        }
    }

    fn measures(&self, skin: &Skin) -> Vec<Asks> {
        let print = self.print();
        let mut all = vec![Asks::Lines];
        match print.stacked {
            Stacked::Along(way) => {
                let up = skin.turn.there(way.vector());
                all.push(Asks::Layers(up));
                if print.walls > 0 {
                    all.push(Asks::Walls { up });
                }
            }
            Stacked::Unknown => all.push(Asks::LayersInAnyWay),
        }
        all
    }

    fn setup(&self, turn: Turn, filling: f64, mistakes: Mistakes) -> Result<Setup, Stop> {
        let skin = Skin::new(self.part(), turn);
        let patch = |place: &Place| {
            let (patch, off) = Patch::new(self.part(), &skin, *place);
            if off > OFF {
                return Err(Stop::Beyond(Beyond::OffSurface {
                    at: place.at(),
                    off: Length::mm(off),
                }));
            }
            Ok(patch)
        };
        let patches = |places: &[Place]| places.iter().map(patch).collect::<Result<Vec<_>, _>>();
        let mut loads = Vec::new();
        match self.ask() {
            Ask::Carries(all) => {
                for load in all {
                    let force = load.toward.vector() * load.force.get().in_newtons();
                    loads.push((turn.there(force), patches(&load.on)?));
                }
            }
            Ask::Opens {
                toward,
                at,
                against,
                ..
            } => {
                // a force of 1 N, which is scaled to the way that it bends the part
                let way = turn.there(toward.vector());
                loads.push((way, vec![patch(at)?]));
                if let Some(against) = against {
                    loads.push((-way, vec![patch(against)?]));
                }
            }
        }
        let print = self.print();
        let shell = (print.filled < 1.0).then(|| Shell {
            up: match print.stacked {
                Stacked::Along(way) => Some(turn.there(way.vector())),
                Stacked::Unknown => None,
            },
            walls: f64::from(print.walls) * print.line_width.get().in_mm(),
            lids: print.lids.get().in_mm(),
        });
        // no wall is thinner than this, so a cube of it is as thick as any wall
        let thinnest = LINES * print.line_width.get().in_mm();
        Ok(Setup {
            held: patches(&self.supports().held)?,
            against: patches(&self.supports().against)?,
            loads,
            elastic: Elastic::new(THINNER),
            shell,
            filling,
            piece: thinnest * thinnest * thinnest,
            mistakes,
            skin,
        })
    }
}

#[cfg(test)]
mod tests {
    //! The two failures of an earlier solver. Each test makes its mistake again on purpose, and
    //! sees that the answer is wrong with it and right without it

    use std::sync::Arc;

    use feruscad_kernel::{BoxPosition, Direction, Solid, V3, block, v3};
    use feruscad_units::{Force, Positive, Pressure};

    use super::*;
    use crate::bend::{held_moves, turns_in_finer_cells};
    use crate::decide::Verdict;
    use crate::evidence::{
        Date, Known as Said, LineWay, Meaning, Measurement, PrintSettings, Property, Pulled,
        Reading, Source, Specimen, Spread, Temperature, Treated, Values, WhoseData,
    };
    use crate::profile::{Profile, ProfileKind};
    use crate::question::{Lines, Load, Print, Service, Supports};

    /// The careful end of both limits, in MPa
    const LIMIT: f64 = 30.0;

    fn plastic() -> Arc<Profile> {
        let settings = PrintSettings {
            filled_percent: Said::Is(100),
            ..PrintSettings::NOT_SAID
        };
        let line = Said::Is(LineWay::Crossed);
        let of = |mpa: f64| Values::Average {
            of: Positive::new(Pressure::mpa(mpa)).unwrap(),
            spread: Said::Is(
                Spread::new(Pressure::mpa(0.0), Said::Is(Meaning::StandardDeviation)).unwrap(),
            ),
            weakest: Said::NotSaid,
        };
        let strong = of(1.5 * LIMIT + 1e-6);
        let all = [
            Property::Strength(Pulled::InLayers(line.clone()), strong.clone()),
            Property::Strength(Pulled::AcrossLayers, strong),
            Property::Stiffness(Pulled::InLayers(line), of(3000.0)),
        ];
        let all = all.map(|property| Measurement {
            property,
            source: Source {
                document: "bars of the test".into(),
                place: "this file".into(),
                revision: Said::NotSaid,
                read: Reading::On(Date::new(2026, 12, 24).unwrap()),
            },
            of: WhoseData::ThisLine {
                variant: Said::NotSaid,
                grade: Said::NotSaid,
                revision: Said::NotSaid,
            },
            specimen: Said::Is(Specimen::Printed(settings.clone())),
            method: Said::NotSaid,
            conditioning: Said::NotSaid,
            treated: Said::Is(Treated::No),
            water: Said::NotSaid,
            temperature: Said::Is(Temperature::ROOM),
            bars: Said::Is(5),
        });
        let kind = ProfileKind::Generic("generic plastic of the test".into());
        Arc::new(Profile::new("test", kind, all.to_vec()).unwrap())
    }

    fn boxed(low: V3, high: V3) -> Solid {
        block(high - low, BoxPosition::Center((low + high) * 0.5)).unwrap()
    }

    fn asked(part: Solid, held: Vec<Place>, on: Place, newtons: f64, mistakes: Mistakes) -> Answer {
        asked_with(part, held, on, newtons, mistakes, 8000)
    }

    fn asked_with(
        part: Solid,
        held: Vec<Place>,
        on: Place,
        newtons: f64,
        mistakes: Mistakes,
        nodes: usize,
    ) -> Answer {
        let load = Load {
            force: Positive::new(Force::newtons(newtons)).unwrap(),
            toward: Direction::Z,
            on: vec![on],
        };
        let print = Print {
            stacked: Stacked::Along(Direction::Z),
            lines: Lines::Crossed,
            walls: 2,
            line_width: Positive::new(Length::mm(0.4)).unwrap(),
            lids: Positive::new(Length::mm(0.8)).unwrap(),
            filled: 1.0,
        };
        let supports = Supports {
            held,
            against: Vec::new(),
        };
        let service = Service::new(Lasts::Moment, Temperature::ROOM);
        let ask = Ask::Carries(vec![load]);
        let once = Safety::new(1.0).unwrap();
        Question::new(&Arc::new(part), ask, supports, service, print, &plastic())
            .unwrap()
            .with_safety(once)
            .answer_with(Effort { nodes }, mistakes)
    }

    /// 0.1 mm wide and 1.8 of 3 mm deep. What is left takes 6 F l / (w t^2)
    #[test]
    fn a_deep_narrow_groove_is_not_glued() {
        let (long, wide, left) = (12.0, 8.0, 1.2);
        let part = boxed(v3(0.0, 0.0, 0.0), v3(20.0, wide, 3.0));
        let part = part
            .cut(&boxed(v3(8.0, -1.0, left), v3(8.1, wide + 1.0, 4.0)))
            .unwrap();
        let formula = LIMIT * wide * left * left / (6.0 * long);
        let of = |share: f64, mistakes| {
            let held = vec![Place::Face {
                at: v3(0.0, 4.0, 0.5),
            }];
            let on = Place::Face {
                at: v3(20.0, 4.0, 1.5),
            };
            asked(part.clone(), held, on, share * formula, mistakes)
        };
        let glued = Mistakes {
            is_glued: true,
            trusts_glued_walls: true,
            trusts_sums: true,
            ..Mistakes::default()
        };
        assert_eq!(of(1.1, glued).verdict(), Verdict::Holds);
        // the balance of forces over a cut through the groove finds that mistake alone
        let trusts_sums = false;
        let glued = Mistakes {
            trusts_sums,
            ..glued
        };
        let caught = of(1.1, glued);
        assert_eq!(caught.verdict(), Verdict::NotClear);
        assert!(caught.weakest().is_none());
        assert_ne!(of(1.1, Mistakes::default()).verdict(), Verdict::Holds);
        let half = of(0.4, Mistakes::default());
        assert_eq!(half.verdict(), Verdict::Holds, "{:?}", half.weakest());
    }

    /// 0.02 mm wide with 0.9 mm left. No cell is so small that it does not glue the end of it
    #[test]
    fn the_end_of_a_hair_thin_slit_is_not_trusted() {
        let (long, wide, left) = (12.0, 6.0, 0.9);
        let part = boxed(v3(0.0, 0.0, 0.0), v3(18.0, wide, 2.3));
        let slot = boxed(v3(6.0, -1.0, left), v3(6.02, wide + 1.0, 3.0));
        let part = part.cut(&slot).unwrap();
        let formula = LIMIT * wide * left * left / (6.0 * long);
        let of = |share: f64, mistakes| {
            let face = |x| Place::Face {
                at: v3(x, wide / 2.0, left / 2.0),
            };
            let held = vec![face(0.0)];
            asked(part.clone(), held, face(18.0), share * formula, mistakes)
        };
        let trusting = Mistakes {
            trusts_glued_walls: true,
            ..Mistakes::default()
        };
        assert_eq!(of(1.02, trusting).verdict(), Verdict::Holds);
        assert_ne!(of(1.02, Mistakes::default()).verdict(), Verdict::Holds);
        let less = of(0.3, Mistakes::default());
        assert_eq!(less.verdict(), Verdict::Holds, "{:?}", less.weakest());
    }

    /// A strip between two held faces, with an even load on top, takes F l / (2 w t^2) at both of
    /// them
    #[test]
    fn a_held_face_takes_what_the_formula_says() {
        let (long, wide, t) = (30.0, 12.0, 3.0);
        let part = boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t));
        let formula = LIMIT * 2.0 * wide * t * t / long;
        let of = |share: f64| {
            let face = |at| Place::Face { at };
            let held = vec![face(v3(0.0, 6.0, 1.5)), face(v3(long, 6.0, 1.5))];
            let on = face(v3(long / 2.0, 6.0, 0.0));
            asked(part.clone(), held, on, share * formula, Mistakes::default())
        };
        // the stress at the ends of its rim is higher, and not proven to break it
        assert_eq!(of(0.55).verdict(), Verdict::Holds);
        let more = of(1.05);
        assert_eq!(more.verdict(), Verdict::NotClear);
        let at = more.weakest().unwrap().at;
        assert!(at.x.min(long - at.x) < 0.5, "{at:?}");
    }

    /// An arm as short as it is thick, held only on average over each cell
    #[test]
    fn a_face_that_moves_is_not_held() {
        let part = boxed(v3(0.0, 0.0, 0.0), v3(8.0, 8.0, 4.0));
        let of = |trusts_held_faces| {
            let face = |x| Place::Face {
                at: v3(x, 4.0, 2.0),
            };
            let mistakes = Mistakes {
                holds_on_average: true,
                trusts_held_faces,
                ..Mistakes::default()
            };
            asked_with(
                part.clone(),
                vec![face(0.0)],
                face(8.0),
                20.0,
                mistakes,
                1000,
            )
        };
        assert_eq!(of(true).verdict(), Verdict::Holds);
        let caught = of(false);
        assert_eq!(caught.verdict(), Verdict::NotClear);
        assert!(caught.weakest().is_none());
    }

    /// A range is a promise, so a longer calculation of the same part ends within that of a shorter one
    #[test]
    fn a_longer_calculation_ends_within_a_shorter_one() {
        let arm = boxed(v3(0.0, 0.0, 0.0), v3(30.0, 8.0, 5.0));
        let grooved = arm
            .cut(&boxed(v3(12.0, -1.0, 2.5), v3(14.0, 9.0, 6.0)))
            .unwrap();
        for part in [arm, grooved] {
            let of = |nodes| {
                let face = |x| Place::Face {
                    at: v3(x, 4.0, 1.0),
                };
                // so much that no lattice is clear, and each one goes as far as it may
                let trusting = Mistakes::default();
                asked_with(
                    part.clone(),
                    vec![face(0.0)],
                    face(30.0),
                    60.0,
                    trusting,
                    nodes,
                )
            };
            let ends = |a: &Answer| {
                let of = a.weakest().unwrap().stress;
                (of.low(), of.high())
            };
            let [short, long] = [of(1500), of(12_000)];
            let ((a, b), (c, d)) = (ends(&short), ends(&long));
            assert!(a <= c && d <= b, "{a} to {b}, {c} to {d}");
        }
    }

    /// A part that is held at one place and pushed at another by 1 N, for a stiffness of 1 MPa
    fn setup(part: &Solid, held: Place, on: Place, toward: V3) -> Setup {
        let skin = Skin::new(part, Turn::number(0));
        let patch = |place| Patch::new(part, &skin, place).0;
        Setup {
            held: vec![patch(held)],
            against: Vec::new(),
            loads: vec![(skin.turn.there(toward), vec![patch(on)])],
            elastic: Elastic::new(THINNER),
            shell: None,
            filling: 1.0,
            piece: 1.0,
            mistakes: Mistakes::default(),
            skin,
        }
    }

    /// Beside the edge of a load, the turn has no end in finer and finer cells. The part does not bend
    /// any farther by that
    #[test]
    fn finer_cells_do_not_make_a_part_turn_more() {
        let part = boxed(v3(0.0, 0.0, 0.0), v3(16.0, 16.0, 8.0));
        let bottom = Place::Face {
            at: v3(8.0, 8.0, 0.0),
        };
        let spot = Place::Around {
            at: v3(8.0, 8.0, 8.0),
            wide: Positive::new(Length::mm(6.0)).unwrap(),
        };
        let setup = setup(&part, bottom, spot, v3(0.0, 0.0, -1.0));
        let turns = turns_in_finer_cells(&setup, [1e-9, 0.7], 2.0, 12_000);
        assert!(turns.len() > 4, "{turns:?}");
        let [cells, pieces] = [0, 1].map(|n| turns[turns.len() - 1][n] / turns[2][n]);
        assert!(cells > 1.3, "{turns:?}");
        assert!((0.95..1.1).contains(&pieces), "{turns:?}");
    }

    /// One side of a slit turns by 6 F l^2 / (w t^3), and the other one nearly not at all
    #[test]
    fn the_turn_of_one_side_of_a_slit_is_not_evened_out_with_the_other() {
        let (long, wide, t) = (16.0, 6.0, 1.0);
        let part = boxed(v3(-6.0, 0.0, 0.0), v3(long, wide, 5.0));
        let slit = boxed(v3(0.0, -1.0, 4.0 - 0.02), v3(long + 1.0, wide + 1.0, 4.0));
        let part = part.cut(&slit).unwrap();
        let face = |x, z| Place::Face {
            at: v3(x, wide / 2.0, z),
        };
        let up = v3(0.0, 0.0, 1.0);
        let setup = setup(&part, face(-6.0, 1.0), face(long, 4.5), up);
        let turns = turns_in_finer_cells(&setup, [1.0], 1.0, 12_000);
        let formula = 6.0 * long * long / (wide * t * t * t);
        let share = turns[turns.len() - 1][0] / formula;
        assert!((0.95..1.15).contains(&share), "{turns:?} of {formula}");
    }

    /// The most that any spot of a held face moves, as a share of the most that the part moves
    #[test]
    fn a_held_face_is_held_at_every_spot() {
        let part = boxed(v3(0.0, 0.0, 0.0), v3(20.0, 8.0, 4.0));
        let of = |holds_on_average| {
            let skin = Skin::new(&part, Turn::number(0));
            let patch = |at| Patch::new(&part, &skin, Place::Face { at }).0;
            let held = patch(v3(0.0, 4.0, 2.0));
            let load = patch(v3(20.0, 4.0, 2.0));
            let setup = Setup {
                held: vec![held],
                against: Vec::new(),
                loads: vec![(skin.turn.there(v3(0.0, 0.0, 1.0)), vec![load])],
                elastic: Elastic::new(THINNER),
                shell: None,
                filling: 1.0,
                piece: 1.0,
                mistakes: Mistakes {
                    holds_on_average,
                    ..Mistakes::default()
                },
                skin,
            };
            held_moves(&setup)
        };
        assert!(of(false) < 0.001, "{}", of(false));
        assert!(of(true) > 0.005, "{}", of(true));
    }

    #[test]
    fn buckling_straddling_the_limit_asks_for_finer_cells_and_outside_does_not_hold() {
        let p = plastic();
        let part = boxed(v3(0.0, 0.0, 0.0), v3(20.0, 6.0, 4.0));
        let load = Load {
            force: Positive::new(Force::newtons(1.0)).unwrap(),
            toward: Direction::X,
            on: vec![Place::Face {
                at: v3(20.0, 3.0, 2.0),
            }],
        };
        let print = Print {
            stacked: Stacked::Along(Direction::Z),
            lines: Lines::Crossed,
            walls: 2,
            line_width: Positive::new(Length::mm(0.4)).unwrap(),
            lids: Positive::new(Length::mm(0.8)).unwrap(),
            filled: 1.0,
        };
        let supports = Supports {
            held: vec![Place::Face {
                at: v3(0.0, 3.0, 2.0),
            }],
            against: Vec::new(),
        };
        let service = Service::new(Lasts::Moment, Temperature::ROOM);
        let q = Question::new(
            &Arc::new(part),
            Ask::Carries(vec![load]),
            supports,
            service,
            print,
            &p,
        )
        .unwrap()
        .with_safety(Safety::new(1.0).unwrap());
        let lines = p.strength_in_layers(Lines::Crossed, q.service()).unwrap();
        let bonds = p.strength_across_layers(q.service()).unwrap();
        let stiffness = p.stiffness(Lines::Crossed, q.service()).unwrap();
        let known = Known {
            lines: Some(&lines),
            bonds: Some(&bonds),
            stiffness: Some(&stiffness),
        };
        // stiffness.least() is 2000 MPa, so STAYS = 1/3 sits at stays_at = 666.7 MPa
        let safe_peak = |what| crate::bend::Peak {
            most: 1.0,
            range: Range::new(0.5, 1.0).unwrap(),
            at: V3::default(),
            carries: V3::default(),
            what,
            is_edge: false,
        };
        let straddling = Bent {
            peaks: vec![safe_peak(Weakness::Plastic), safe_peak(Weakness::Layers)],
            is_told: true,
            moves: Range::new(0.01, 0.02).unwrap(),
            work: Range::new(0.01, 0.02).unwrap(),
            turns: Range::new(0.01, 0.02).unwrap(),
            stays_at: Range::new(500.0, 800.0).unwrap(),
        };
        let j = known.judge(&q, Some(&straddling));
        assert_eq!(j.coverage, Coverage::Outside);
        assert!(!j.is_clear);
        assert!(!j.stays_outside);

        // when even the low end of stays_at exceeds STAYS, it stays outside and is clear
        let buckling = Bent {
            stays_at: Range::new(700.0, 800.0).unwrap(),
            ..straddling
        };
        let j = known.judge(&q, Some(&buckling));
        assert_eq!(j.coverage, Coverage::Outside);
        assert!(j.is_clear);
        assert!(j.stays_outside);
        // below-limit stresses with outside coverage must not trigger turn-1 confirmation
        assert_eq!(j.lines, Finding::Stands(Standing::Below));
        assert_eq!(j.bonds, Finding::Stands(Standing::Below));
    }
}
