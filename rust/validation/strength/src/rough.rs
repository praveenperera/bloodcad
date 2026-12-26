//! A solver to try the judge on: one coarse mesh, wide ranges, and mistakes to plant in it
//!
//! It is never used to judge anybody. It shares its tools with the reference, so that it is right says little, and
//! that a mistake in it is noticed says all that it is for

use crate::Trouble;
use crate::answer::{Answer, Measure, Numbers, Range, Word};
use crate::bench::Bench;
use crate::case::{Case, Grip, Inside, Question};
use crate::filament::{Direction, Evidence, Gap, may_hold, mean_end};
use crate::judge::INNER;
use crate::mesh::Grain;
use crate::patch::Patch;
use crate::point::point;
use crate::reference::{Run, solve};
use crate::skin::Skin;
use crate::surface::Surface;
use crate::tensor::Felt;

/// A mistake that a solver could make
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// It takes the layers to be stacked in another direction
    WrongLayers,
    /// It has a stiffness 1.5 times too high
    TooStiff,
    /// It does not see a slot or groove and fills it
    SlotClosed,
    /// It reads millimeters as meters
    Meters,
    /// It reads newtons as kilograms
    Kilograms,
    /// It pushes where the load pulls
    PushedBack,
    /// It puts the load 15 mm beside its place
    WrongPlace,
    /// It holds a face only as a mean, so that the face bends and shrinks as it likes
    HeldOnAverage,
    /// It takes the mean of the stress in a ball of 2 mm around each place
    EvenedOut,
    /// The same with a ball of only 0.8 mm
    EvenedALittle,
    /// It is as sure of the stress right beside a sharp edge as of the rest
    SureOfTheRise,
    /// It takes the numbers of another filament of the same name
    OtherFilament,
    /// It takes a number that nobody measured as good
    MissingIsGood,
}

impl Fault {
    /// All of them
    pub const ALL: [Self; 13] = [
        Self::WrongLayers,
        Self::TooStiff,
        Self::SlotClosed,
        Self::Meters,
        Self::Kilograms,
        Self::PushedBack,
        Self::WrongPlace,
        Self::HeldOnAverage,
        Self::EvenedOut,
        Self::EvenedALittle,
        Self::SureOfTheRise,
        Self::OtherFilament,
        Self::MissingIsGood,
    ];
    /// In plain words
    pub fn text(self) -> &'static str {
        match self {
            Self::WrongLayers => "layers in the wrong direction",
            Self::TooStiff => "stiffness 1.5 times too high",
            Self::SlotClosed => "a slot or groove that is filled",
            Self::Meters => "millimeters read as meters",
            Self::Kilograms => "newtons read as kilograms",
            Self::PushedBack => "a load that pushes from the other side",
            Self::WrongPlace => "a load 15 mm beside its place",
            Self::HeldOnAverage => "a hold that holds only on average",
            Self::EvenedOut => "strain evened out over a ball of 2 mm",
            Self::EvenedALittle => "strain evened out over a ball of 0.8 mm",
            Self::SureOfTheRise => "sure of the stress right beside an edge",
            Self::OtherFilament => "numbers of another filament",
            Self::MissingIsGood => "a missing number taken as good",
        }
    }
    /// Whether the mistake lies in the evidence and not in the part
    pub fn is_about_evidence(self) -> bool {
        matches!(self, Self::OtherFilament | Self::MissingIsGood)
    }
    /// Whether the part with the mistake in it has to be solved for itself. The others only change what is made of the
    /// solution
    pub fn needs_own_mesh(self) -> bool {
        matches!(
            self,
            Self::SlotClosed | Self::WrongPlace | Self::HeldOnAverage
        )
    }

    /// The part and the case with the mistake in them. None where it cannot be made
    fn planted(self, s: &Surface, case: &Case) -> Option<(Surface, Case)> {
        let (mut s, mut case) = (s.clone(), case.clone());
        let (low, high) = s.bounds();
        match self {
            Self::SlotClosed => {
                let room = high - low;
                let solid = Surface::cuboid(room.x, room.y, room.z);
                // only a box with a slot in it has its outline for a filled part
                let share = s.volume() / solid.volume();
                if !(0.75..0.9999).contains(&share) {
                    return None;
                }
                let points = solid.points.iter().map(|a| *a + low).collect();
                s = Surface { points, ..solid };
            }
            Self::WrongPlace => {
                let middle = (low + high) * 0.5;
                for (patch, _) in &mut case.loads {
                    let Patch::Flat { at, first, .. } = patch else {
                        return None;
                    };
                    // toward the middle of the part, so that it still lies on the same face
                    let away = (middle - *at).dot(*first);
                    if away.abs() < 8.0 {
                        return None;
                    }
                    *at = *at + *first * (15.0 * away.signum());
                }
            }
            // with a second hold, nobody can say how much each pushes back
            Self::HeldOnAverage if case.holds.len() != 1 => return None,
            Self::HeldOnAverage => {
                for (_, grip) in &mut case.holds {
                    if *grip == Grip::Fixed {
                        *grip = Grip::Average;
                    }
                }
            }
            _ => {}
        }
        Some((s, case))
    }
}

/// How far its strain and its way may be off, by its own word
const RANGE: (f64, f64) = (0.12, 0.05);
/// A pull in MPa that nobody needs evidence for
const NOTHING: f64 = 0.5;

/// A part that the rough solver has solved
pub struct Rough {
    case: Case,
    wall: f64,
    run: Run,
}

impl Rough {
    /// Solves a part, with a mistake in it if one is given. None where the mistake cannot be made
    pub fn solve(
        s: &Surface,
        case: &Case,
        fault: Option<Fault>,
        bench: &Bench,
    ) -> Result<Option<Self>, Trouble> {
        let planted = match fault {
            None => Some((s.clone(), case.clone())),
            Some(fault) => fault.planted(s, case),
        };
        let Some((s, case)) = planted else {
            return Ok(None);
        };
        let patches = case.patches();
        let wall = s.thinnest();
        let coarse = wall.max((s.volume() / 1000.0).cbrt());
        let fine = coarse.min(0.35);
        let body = s.scored(&patches).facets(&patches)?;
        let run = solve(&body, &case, Grain { coarse, fine }, bench)?;
        Ok(Some(Self { case, wall, run }))
    }

    /// The answer to a question about it, with a mistake made on the way if one is given
    pub fn answer(&self, evidence: &Evidence, fault: Option<Fault>) -> Answer {
        let Self { case, wall, run } = self;
        let mut case = case.clone();
        if matches!(case.inside, Inside::Core { .. }) || !case.stuff.is_even() {
            return Answer::only(Word::NotSupported, "a part of two stuffs");
        }
        if fault == Some(Fault::WrongLayers) {
            case.up = point(case.up.y, case.up.z, case.up.x);
        }
        let times = match case.question {
            Question::Carries => 1.0,
            Question::Opens(by) => by / run.found.way,
        };
        // what is made of the strain, of the way and of the stress over the strain
        let (strain, way, stiff) = match fault {
            // the same forces on a part 1000 times as large
            Some(Fault::Meters) => (1e-6, 1e-3, 1.0),
            Some(Fault::Kilograms) => (1.0 / 9.81, 1.0 / 9.81, 1.0),
            Some(Fault::TooStiff) => (1.0 / 1.5, 1.0 / 1.5, 1.5),
            _ => (1.0, 1.0, 1.0),
        };
        let side = if fault == Some(Fault::PushedBack) {
            -1.0
        } else {
            1.0
        };
        let field = run.field.times(side);
        let reach = match fault {
            Some(Fault::EvenedOut) => Some(2.0),
            Some(Fault::EvenedALittle) => Some(0.8),
            _ => None,
        };
        let (along, across) = if let Some(reach) = reach {
            let (along, across) = field.evened_out(&run.mesh, &case, *wall, reach);
            ((along, along), (across, across))
        } else {
            // from 1 mm to 0.25 mm away from sharp lines. Right beside them there is no end to it
            let away = if fault == Some(Fault::SureOfTheRise) {
                [0, 0]
            } else {
                [3, 1]
            };
            let skin = Skin::of(&run.mesh, case.inside);
            let found = field.found(&run.mesh, &case, &skin, &run.sharp);
            let peaks = found.peaks;
            let own = |pick: fn(&Felt) -> f64| away.map(|own| pick(&peaks[own].stress)).into();
            let (low, high): (f64, f64) = own(|felt| felt.across);
            let beside = INNER * found.beside_inner.unwrap_or(0.0);
            (own(|felt| felt.along), (low, high.max(beside)))
        };
        let range = |(a, b): (f64, f64), k: f64, off: f64| {
            let (a, b) = (a * k * times, b * k * times);
            let (low, high) = (a.min(b), a.max(b));
            Range {
                value: (low + high) / 2.0,
                from: low - off * low.abs(),
                to: high + off * high.abs(),
            }
        };
        let moved = run.found.way;
        let (along, across) = (
            range(along, strain, RANGE.0),
            range(across, strain, RANGE.0),
        );
        let e = case.stuff.stiffness * stiff;
        let pulls = [(Direction::Along, along), (Direction::Across, across)];
        let pulls = pulls.map(|(direction, own)| (direction, own.from * e, own.to * e));
        let (word, gaps) = decide(evidence, fault, pulls);
        Answer {
            numbers: Some(Numbers {
                measure: Measure::Stress,
                way: Some(range((moved, moved), way * side, RANGE.1)),
                farthest: None,
                along: Some(along),
                across: Some(across),
                most: None,
            }),
            filament: Some(evidence.need.filament.text()),
            safety: Some(evidence.need.safety),
            gaps,
            ..Answer::only(word, "")
        }
    }
}

/// The word for pulls in MPa, each from its low to its high end
fn decide(
    evidence: &Evidence,
    fault: Option<Fault>,
    pulls: [(Direction, f64, f64); 2],
) -> (Word, Vec<String>) {
    let mut need = evidence.need.clone();
    let is_other = |own: &crate::filament::Filament| {
        own.maker != need.filament.maker || own.line != need.filament.line
    };
    if fault == Some(Fault::OtherFilament)
        && let Some(other) = evidence.rows.iter().find(|row| is_other(&row.of))
    {
        need.filament = other.of.clone();
    }
    let (mut words, mut gaps) = (vec![], vec![]);
    for (direction, low, high) in pulls {
        if high < NOTHING {
            continue;
        }
        let Err(gap) = may_hold(&evidence.rows, &need, direction, high) else {
            continue;
        };
        let limit = mean_end(&evidence.rows, &need, direction);
        if limit.is_some_and(|limit| low * need.safety > limit) {
            words.push(Word::Fails);
        } else if fault != Some(Fault::MissingIsGood) || gap == Gap::TooWeak {
            gaps.push(format!("{direction:?}: {gap:?}"));
            words.push(match gap {
                Gap::TooWeak | Gap::NoScatter => Word::NotClear,
                _ => Word::NotSupported,
            });
        }
    }
    // a part that breaks in one direction breaks. What is not supported in one is not known for the whole
    let order = [Word::Fails, Word::NotSupported, Word::NotClear];
    let word = order.into_iter().find(|own| words.contains(own));
    (word.unwrap_or(Word::Holds), gaps)
}
