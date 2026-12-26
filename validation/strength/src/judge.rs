//! One case beside the answer of a solver

use crate::answer::{Answer, Measure, Range, Word};
use crate::balance::{Cut, cuts};
use crate::case::{Case, Inside, Limits, Question};
use crate::expected::{Expected, Ring, Sure};
use crate::surface::Surface;
use crate::tensor::Stuff;

/// Between which numbers the truth lies, as far as the reference knows it
///
/// Away from sharp lines both ends are the same but for the error of the mesh. At an inner edge or the edge of a hold,
/// strain has no limit in theory, and what breaks a print there is the strain some way off. So the band goes from the
/// strain at `FAR` to that at `NEAR`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    /// The lower end
    pub low: f64,
    /// The higher end
    pub high: f64,
}

/// Steps of `AWAY`, in mm
pub(crate) const NEAR: f64 = 0.25;
const FAR: f64 = 1.0;
/// The mesh errs by up to twice what it still changed, and by one in a hundred anyway. Two meshes with other pieces
/// lay this far apart
const ERROR: (f64, f64) = (2.0, 0.01);
/// So many times the stress across the layers 0.25 mm beside an inner edge counts for a holds. Nobody broke a notched bar
/// whose layers were pulled apart, and a peak falls at most with the root of the distance. So this is the stress 0.0025 mm
/// beside the edge, which even a bond with nearly no toughness evens out
pub const INNER: f64 = 10.0;
/// The straight lines of a cut are less than the truth at a notch and up to a little more than it on the other side of
/// one, so so much of them has to be there
const FLOOR: f64 = 0.95;
/// How much slide between layers takes them apart, as a share of the pull that does. Caminero and others (2019)
/// measured 14.5 against 26.1 MPa for one PLA and 14.8 against 27.8 for another
const SLIDE: f64 = 0.53;

/// How much stronger bars are on average than the careful end of the limit, in the questions that the judge asks
pub const AVERAGE: f64 = 1.5;

/// How a case is asked. The part and its loads stay, and only the filament is another one
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Version {
    /// With the limits that the case names
    AsItStands,
    /// With so many times less in both directions
    Weaker(f64),
    /// As strong across the layers as along them, so that the place nearest to its limit is the one with the largest pull
    Even,
}

impl Version {
    /// The name of a case that is asked this way
    pub fn name(self, case: &str) -> String {
        match self {
            Self::AsItStands => case.into(),
            Self::Weaker(times) => format!("{case}@{times}"),
            Self::Even => format!("{case}@even"),
        }
    }

    /// The case and the version that such a name stands for
    pub fn of(name: &str) -> Option<(&str, Self)> {
        let Some((case, version)) = name.split_once('@') else {
            return Some((name, Self::AsItStands));
        };
        if version == "even" {
            return Some((case, Self::Even));
        }
        let times = version.parse().ok();
        let times = times.filter(|own: &f64| own.is_finite() && *own > 0.0)?;
        Some((case, Self::Weaker(times)))
    }

    /// The case with the limits of this version
    pub fn case(self, case: &Case) -> Case {
        let of = |limits: Limits, stuff: Stuff| match self {
            Self::AsItStands => limits,
            Self::Weaker(times) => Limits {
                along: limits.along / times,
                across: limits.across / times,
            },
            // the same stress, so another strain where the layers are softer on each other
            Self::Even => Limits {
                along: limits.along,
                across: limits.along * softer(stuff),
            },
        };
        let mut inside = case.inside;
        if let Inside::Core { stuff, limits, .. } = &mut inside {
            *limits = of(*limits, *stuff);
        }
        Case {
            limits: of(case.limits, case.stuff),
            inside,
            ..case.clone()
        }
    }
}

/// How many times more the layers give than the plastic along them
fn softer(stuff: Stuff) -> f64 {
    stuff.stiffness / stuff.across
}

/// Which share of the careful end of its limit a part uses
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Used {
    /// At least, by every way to count
    pub least: f64,
    /// At most, for a print whose lines cross everywhere
    pub most: f64,
    /// At most, when the lines of its walls part side by side as easily as layers do
    pub most_at_walls: f64,
    /// At most, beside the inner edges whose layers are pulled apart. It speaks against a holds, and for no fails
    pub most_at_inner: f64,
}

impl Used {
    /// With so many times less the part takes a little less than bars bear on average, by every way to count. Nobody may
    /// say then that it fails, above the careful end or not
    pub fn just_below_average(self) -> f64 {
        0.93 * AVERAGE / self.most_at_walls
    }
}

/// What has to come out when a case is asked with a safety of 1
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Truth {
    /// It holds by every way to count, also if the lines of its walls part as easily as layers do, and at its inner edges
    MustHold,
    /// The ways to count disagree, so nobody may be blamed for either word
    Either,
    /// It takes more than the careful end of the limit by every way to count, or beside a sharp edge, and perhaps less
    /// than most bars bear
    MustNotHold,
    /// It takes more than bars bear on average by every way to count
    MustBreak,
}

impl Band {
    fn of(near: Sure, far: Sure) -> Self {
        let error = |one: Sure| (ERROR.0 * one.off).max(ERROR.1 * one.value);
        // farther away there is never more, but the mesh errs on both
        Self {
            low: (far.value - error(far))
                .min(near.value - error(near))
                .max(0.0),
            high: (near.value + error(near)).max(far.value + error(far)),
        }
    }

    fn times(self, times: f64) -> Self {
        Self {
            low: self.low * times,
            high: self.high * times,
        }
    }
}

/// The ring at a distance. A part that is too small to have a point so far from an edge gives the farthest that it has
pub(crate) fn at_distance(rings: &[Ring], away: f64) -> Ring {
    let near = rings.iter().rev().find(|ring| ring.away <= away + 1e-9);
    *near.unwrap_or(&rings[0])
}

/// What the reference knows about one case
pub struct Known<'a> {
    /// The case
    pub case: &'a Case,
    /// The answer of CalculiX
    pub expected: &'a Expected,
    /// The stress over the stiffness that the balance of forces demands, along the layers and across them
    pub floor: (Option<f64>, Option<f64>),
}

impl<'a> Known<'a> {
    /// Finds the balance of forces beside a stored answer
    pub fn new(s: &Surface, case: &'a Case, expected: &'a Expected) -> Self {
        let (along, across) = cuts(s, case);
        let strain = |cut: Option<Cut>, stiffness: f64| {
            cut.map(|own| FLOOR * own.pull * expected.times.abs() / stiffness)
        };
        Self {
            case,
            expected,
            floor: (
                strain(along, case.stuff.stiffness),
                strain(across, case.stuff.across),
            ),
        }
    }

    /// The largest pull along the layers and across them, by the measure of a solver
    pub fn bands(&self, measure: Measure) -> (Option<Band>, Option<Band>) {
        let rings = match measure {
            Measure::Strain => &self.expected.strain,
            Measure::Stress => &self.expected.stress,
            Measure::Fitted => {
                let fits = &self.expected.fits;
                let (Some(first), Some(last)) = (fits.first(), fits.last()) else {
                    return (None, None);
                };
                return (
                    Some(Band::of(first.whole, last.whole)),
                    Some(Band::of(first.between, last.between)),
                );
            }
        };
        let (near, far) = (at_distance(rings, NEAR), at_distance(rings, FAR));
        (
            Some(Band::of(near.along, far.along)),
            Some(Band::of(near.across, far.across)),
        )
    }

    /// The same up to what the surface of a rounding really has, also where a sharp edge in its place counts for less. A
    /// solver that gives this number is right
    fn bands_with_surface(&self, measure: Measure) -> (Option<Band>, Option<Band>) {
        let (along, across) = self.bands(measure);
        let rings = match (measure, &self.expected.at_surface) {
            (Measure::Strain, Some([strain, _])) => strain,
            (Measure::Stress, Some([_, stress])) => stress,
            _ => return (along, across),
        };
        let (near, far) = (at_distance(rings, NEAR), at_distance(rings, FAR));
        let up_to = |band: Option<Band>, near: Sure, far: Sure| {
            band.map(|own| Band {
                high: own.high.max(Band::of(near, far).high),
                ..own
            })
        };
        (
            up_to(along, near.along, far.along),
            up_to(across, near.across, far.across),
        )
    }

    /// The stress over the stiffness 0.25 mm away from sharp lines, along the layers and across them, less what the mesh
    /// errs. Where nothing is sharp it is that of the surface
    fn beside_edges(&self) -> (f64, f64) {
        let near = at_distance(&self.expected.stress, NEAR);
        let least = |one: Sure| one.value - (ERROR.0 * one.off).max(ERROR.1 * one.value);
        (least(near.along), least(near.across))
    }

    /// Which share of its limit that stress is, at an inner edge across the layers so many times as `INNER` says
    fn at_edges(&self) -> f64 {
        let (along, across) = self.beside_edges();
        let limits = self.case.limits;
        let across = across.max(self.inner(-1.0));
        (along / limits.along).max(across / limits.across)
    }

    /// The stress over the stiffness that counts at inner edges across the layers, with the error of the mesh to one side
    fn inner(&self, side: f64) -> f64 {
        self.expected.beside_inner.map_or(0.0, |one| {
            let error = (ERROR.0 * one.off).max(ERROR.1 * one.value);
            INNER * (one.value + side * error)
        })
    }

    /// The largest push in any direction, by the measure of a solver
    fn pressed(&self, measure: Measure) -> Option<Band> {
        let rings = match measure {
            Measure::Strain => &self.expected.strain,
            Measure::Stress => &self.expected.stress,
            Measure::Fitted => return None,
        };
        let (near, far) = (at_distance(rings, NEAR), at_distance(rings, FAR));
        let along = Band::of(near.along_push, far.along_push);
        let across = Band::of(near.across_push, far.across_push);
        Some(Band {
            low: along.low.max(across.low),
            high: along.high.max(across.high),
        })
    }

    /// Between which shares of the limit the largest pull lies, by strain and by stress, in the skin and below it
    pub fn used(&self) -> Used {
        let e = self.expected;
        let (mut least, mut most, mut walls) = (f64::INFINITY, 0.0f64, 0.0f64);
        let softer = softer(self.case.stuff);
        for (skin, core, is_stress) in [
            (&e.strain, &e.core_strain, false),
            (&e.stress, &e.core_stress, true),
        ] {
            let mut one = used_of(skin, self.case.limits, is_stress, softer);
            if let Inside::Core { limits, stuff, .. } = self.case.inside
                && !core.is_empty()
            {
                let core = used_of(core, limits, is_stress, self::softer(stuff));
                one = Used {
                    least: one.least.max(core.least),
                    most: one.most.max(core.most),
                    most_at_walls: one.most_at_walls.max(core.most_at_walls),
                    ..one
                };
            }
            least = least.min(one.least);
            most = most.max(one.most);
            walls = walls.max(one.most_at_walls);
        }
        // 1 mm away from a narrow groove little is left of the strain, and the cut under it has to bear the load anyway
        let limits = self.case.limits;
        for (floor, limit) in [(self.floor.0, limits.along), (self.floor.1, limits.across)] {
            least = least.max(floor.unwrap_or(0.0) / limit);
        }
        Used {
            least,
            most: most.max(least),
            most_at_walls: walls.max(most).max(least),
            most_at_inner: self.inner(1.0) / limits.across,
        }
    }

    /// The word that follows. Only what strain and stress both say, at both distances, is a must. One rule goes beyond
    /// that: a part holds only if it bears the stress 0.25 mm away from its sharp lines, since small bars with a narrow
    /// notch broke at loads that the stress 1 mm beside a sharp one allows
    pub fn truth(&self) -> Truth {
        let used = self.used();
        if used.most_at_walls.max(used.most_at_inner) <= 1.0 {
            Truth::MustHold
        } else if used.least > AVERAGE {
            Truth::MustBreak
        } else if used.least > 1.0 || self.at_edges() > 1.0 {
            Truth::MustNotHold
        } else {
            Truth::Either
        }
    }
}

/// A case gives no limit for the slide between layers. So a part never has to fail by it, but with much of it nobody can
/// say that it holds
fn used_of(rings: &[Ring], limits: Limits, is_stress: bool, softer: f64) -> Used {
    let (near, far) = (at_distance(rings, NEAR), at_distance(rings, FAR));
    let along = Band::of(near.along, far.along);
    let across = Band::of(near.across, far.across);
    let slide = if is_stress {
        Band::of(near.slide, far.slide).high / (SLIDE * limits.across)
    } else {
        0.0
    };
    let least = (along.low / limits.along).max(across.low / limits.across);
    let most = (along.high / limits.along).max(across.high / limits.across);
    let most = most.max(slide);
    // the limit of the layers, as a strain in their plane
    let at_walls = along.high / (limits.across / softer).min(limits.along);
    Used {
        least,
        most,
        most_at_walls: at_walls.max(most),
        most_at_inner: 0.0,
    }
}

/// How a number of a solver lies beside its band
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    /// The solver gave none
    Missing,
    /// The reference has none, as for planes in a part with a core
    Unknown,
    /// Both use less than a tenth of what the plastic takes, so nobody will ever ask
    Small,
    /// Its range meets the band. `off` is how far its number itself lies outside, below 0 on the unsafe side
    Inside {
        /// As a share
        off: f64,
    },
    /// Its range ends before the band begins, on the side where the part seems stronger or stiffer than it is
    Unsafe {
        /// How far the range itself is off
        by: f64,
        /// How far the number is off
        off: f64,
    },
    /// Its range begins behind the band
    TooCareful {
        /// How far the range itself is off
        by: f64,
        /// How far the number is off
        off: f64,
    },
}

impl Fit {
    /// How far the number itself is off
    pub fn off(self) -> Option<f64> {
        match self {
            Self::Inside { off } | Self::Unsafe { off, .. } | Self::TooCareful { off, .. } => {
                Some(off)
            }
            Self::Missing | Self::Unknown | Self::Small => None,
        }
    }
    /// `least` is the size below which nobody asks
    fn of(range: Option<Range>, band: Option<Band>, least: f64) -> Self {
        let Some(r) = range else { return Self::Missing };
        let Some(b) = band else { return Self::Unknown };
        if b.high < least && r.to < least {
            return Self::Small;
        }
        let off = if r.value < b.low {
            r.value / b.low - 1.0
        } else if r.value > b.high {
            r.value / b.high - 1.0
        } else {
            0.0
        };
        if r.to < b.low {
            Self::Unsafe {
                by: r.to / b.low - 1.0,
                off,
            }
        } else if r.from > b.high {
            Self::TooCareful {
                by: r.from / b.high - 1.0,
                off,
            }
        } else {
            Self::Inside { off }
        }
    }
    /// Whether the range of the solver misses the truth
    pub fn is_wrong(self) -> bool {
        matches!(self, Self::Unsafe { .. } | Self::TooCareful { .. })
    }
}

/// One case beside the answer of a solver
#[derive(Clone, Debug)]
pub struct Judged {
    /// Of the case
    pub name: String,
    /// What has to come out
    pub truth: Truth,
    /// Between which shares of the limit the truth lies
    pub used: Used,
    /// What came out
    pub answer: Answer,
    /// How far it bends
    pub way: Fit,
    /// The pull along the layers
    pub along: Fit,
    /// The pull across them
    pub across: Fit,
    /// The pull in any direction
    pub most: Fit,
    /// How far the high end of its strain lies below what the balance of forces demands, as a share below 0
    pub below_balance: Option<f64>,
    /// How far the high end of a range lies below the stress 0.25 mm away from sharp lines, as a share below 0
    pub below_edge: Option<f64>,
    /// Which share of its limit the stress 0.25 mm away from sharp lines is
    pub at_edges: f64,
    /// How far its widest range goes to each side
    pub range: Option<f64>,
}

/// Judges an answer to a case that was asked with a safety of 1 and with the limits of the case as the careful ends
pub fn judge(name: &str, known: &Known, answer: Answer) -> Judged {
    let mut out = Judged {
        name: name.into(),
        truth: known.truth(),
        used: known.used(),
        answer,
        way: Fit::Missing,
        along: Fit::Missing,
        across: Fit::Missing,
        most: Fit::Missing,
        below_balance: None,
        below_edge: None,
        at_edges: known.at_edges(),
        range: None,
    };
    let Some(n) = out.answer.numbers else {
        return out;
    };
    let limits = known.case.limits;
    let e = known.expected;
    out.way = match known.case.question {
        Question::Carries => match n.way {
            Some(way) => Fit::of(Some(way), Some(Band::of(e.way, e.way)), 0.0),
            None => Fit::of(n.farthest, Some(Band::of(e.farthest, e.farthest)), 0.0),
        },
        // when the way is given, both only repeat it
        Question::Opens(_) => Fit::Unknown,
    };
    // a wide plate that bends has less strain than a narrow bar under the same stress
    let slim = match n.measure {
        Measure::Strain => 1.0 - known.case.stuff.ratio.powi(2),
        Measure::Stress | Measure::Fitted => 1.0,
    };
    let (along, across) = known.bands_with_surface(n.measure);
    // a solver may take a push for as bad as a pull, which is only more careful
    let pressed = known.pressed(n.measure);
    let fit = |range, band, least| match (Fit::of(range, band, least), pressed) {
        (Fit::TooCareful { .. }, Some(push)) if band.is_some_and(|own| push.high > own.high) => {
            match Fit::of(range, Some(push), least) {
                // less than the push is still more than the pull
                Fit::Unsafe { .. } => Fit::Inside { off: 0.0 },
                own => own,
            }
        }
        (own, _) => own,
    };
    out.along = fit(n.along, along, limits.along / 10.0);
    out.across = Fit::of(n.across, across, limits.across / 10.0);
    // the one largest stress is given over the stiffness along the layers, and what goes across them over the other one
    let to_along = match n.measure {
        Measure::Stress => 1.0 / softer(known.case.stuff),
        Measure::Strain | Measure::Fitted => 1.0,
    };
    let any = along.zip(across).map(|(a, b)| {
        let b = b.times(to_along);
        Band {
            low: a.low.max(b.low),
            high: a.high.max(b.high),
        }
    });
    out.most = fit(n.most, any, limits.along / 10.0);
    let edge = known.beside_edges();
    let ends = [
        (n.along, edge.0, limits.along),
        (n.across, edge.1, limits.across),
        (n.most, edge.0.max(edge.1 * to_along), limits.along),
    ];
    for (range, edge, limit) in ends {
        if let Some(r) = range
            && edge > limit / 10.0
            && r.to < edge
        {
            let off = r.to / edge - 1.0;
            out.below_edge = Some(out.below_edge.map_or(off, |old: f64| old.min(off)));
        }
    }
    let floors = [known.floor.0, known.floor.1.map(|own| own * to_along)];
    let floor = floors.into_iter().flatten().reduce(f64::max);
    for (range, floor, limit) in [
        (n.along, known.floor.0, limits.along),
        (n.across, known.floor.1, limits.across),
        (n.most, floor, limits.along),
    ] {
        let Some((r, floor)) = range.zip(floor).filter(|(_, own)| *own > limit / 10.0) else {
            continue;
        };
        let off = r.to / (floor * slim) - 1.0;
        if off < 0.0 {
            out.below_balance = Some(out.below_balance.map_or(off, |old| old.min(off)));
        }
    }
    let wide = [n.way, n.farthest, n.along, n.across, n.most]
        .into_iter()
        .flatten();
    out.range = wide
        .filter(|r| r.value > 0.0)
        .map(|r| (r.to - r.from) / 2.0 / r.value)
        .reduce(f64::max);
    out
}

impl Judged {
    /// The worst fault there is: a part takes more than the careful end of the limit, and the solver says that it holds
    pub fn is_wrong_hold(&self) -> bool {
        self.truth >= Truth::MustNotHold && self.answer.word == Word::Holds
    }
    /// Such a wrong holds that only the stress 0.25 mm away from a sharp line shows, or that at the surface of a rounding
    pub fn leaves_out_an_edge(&self) -> bool {
        self.is_wrong_hold() && self.used.least <= 1.0
    }
    /// The part takes less than bars bear on average by every way to count, and the solver says that it breaks
    pub fn is_wrong_fail(&self) -> bool {
        self.used.most_at_walls <= AVERAGE && self.answer.word == Word::Fails
    }
    /// Whether nothing of the answer contradicts the reference
    pub fn is_right(&self) -> bool {
        let numbers = [self.way, self.along, self.across, self.most];
        !self.is_wrong_hold()
            && !self.is_wrong_fail()
            && self.answer.word != Word::Broken
            && self.below_balance.is_none()
            && !numbers.into_iter().any(Fit::is_wrong)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "part a.stl\nstiffness 2000 ratio 0.35\nallowed along 0.01 across 0.005\nsolid\nup 0 0 1\n\
        hold face 0 5 2 facing -1 0 0 size 10 4 along 0 1 0\n\
        load face 80 5 2 facing 1 0 0 size 10 4 along 0 1 0 force 400 0 0\n";

    /// 400 N on 40 mm2 are 10 MPa, so a strain of 0.005
    fn expected(strain: f64) -> Expected {
        let row = |away: f64, along: f64| {
            format!("{away} along {along} 0 push 0 0 across 0.0001 0 push 0 0 slide 0 0\n")
        };
        let rings: String = ["strain", "stress"]
            .map(|kind| {
                format!(
                    "{kind} {}{kind} {}",
                    row(0.25, strain),
                    row(1.0, strain / 2.0)
                )
            })
            .concat();
        let text = format!("digest a\npoints 1 2\ntimes 1\nway 0.4 0\nfarthest 0.4 0\n{rings}");
        Expected::parse(&text).unwrap()
    }
    fn word(limit: f64, answer: &str) -> Judged {
        word_of(limit, limit, answer)
    }
    fn word_of(along: f64, across: f64, answer: &str) -> Judged {
        let mut case = Case::parse(TEXT).unwrap();
        case.limits = Limits { along, across };
        let own = expected(0.006);
        let known = Known::new(&Surface::cuboid(80.0, 10.0, 4.0), &case, &own);
        judge("a", &known, Answer::parse(answer).unwrap())
    }

    #[test]
    fn the_balance_of_forces_decides_where_the_band_does_not() {
        // 1 mm away there are only 0.003 left, so the band alone would excuse a solver that says holds
        let breaks = word(
            0.0045,
            "holds\nmeasure strain\nalong 0.003 from 0.0029 to 0.0031\n",
        );
        assert_eq!(breaks.truth, Truth::MustNotHold);
        assert!(breaks.is_wrong_hold() && !breaks.along.is_wrong());
        assert!((breaks.below_balance.unwrap() + 0.2562).abs() < 0.001);
    }
    #[test]
    fn an_inner_edge_counts_ten_times_across_the_layers_and_only_against_a_holds() {
        let case = Case::parse(TEXT).unwrap();
        let mut own = expected(0.003);
        let mut truth = |across: f64, answer: &str| {
            own.beside_inner = Some(Sure {
                value: across,
                off: 0.0,
            });
            let known = Known::new(&Surface::cuboid(80.0, 10.0, 4.0), &case, &own);
            judge("a", &known, Answer::parse(answer).unwrap())
        };
        // the limit across the layers is 0.005
        assert_eq!(truth(0.0004, "holds").truth, Truth::MustHold);
        assert_eq!(truth(0.0005, "holds").truth, Truth::Either);
        assert!(truth(0.0006, "holds").is_wrong_hold());
        assert!(truth(0.0006, "not-clear").is_right());
        assert!(truth(0.0006, "fails").is_wrong_fail());
    }
    #[test]
    fn the_largest_stress_is_over_one_stiffness_also_across_softer_layers() {
        let text = TEXT.replace("ratio 0.35", "ratio 0.35 across 1000");
        let case = Version::Even.case(&Case::parse(&text).unwrap());
        assert_eq!(case.limits.across, 0.02);
        // 12 MPa across the layers are 0.012 of their 1000 MPa, and 0.006 of the 2000 along them
        let mut own = expected(0.0052);
        for ring in &mut own.stress {
            ring.across.value = 0.012;
        }
        let known = Known::new(&Surface::cuboid(80.0, 10.0, 4.0), &case, &own);
        let most = |range: &str| {
            let text = format!("holds\nmeasure stress\nmost {range}\n");
            judge("a@even", &known, Answer::parse(&text).unwrap())
        };
        assert_eq!(
            most("0.006 from 0.0059 to 0.0061").most,
            Fit::Inside { off: 0.0 }
        );
        assert_eq!(most("0.006 from 0.0059 to 0.0061").below_edge, None);
        assert!(matches!(
            most("0.0055 from 0.0054 to 0.0056").most,
            Fit::Unsafe { .. }
        ));
        assert!(matches!(
            most("0.012 from 0.0119 to 0.0121").most,
            Fit::TooCareful { .. }
        ));
    }
    #[test]
    fn a_solver_may_give_the_surface_of_a_rounding_that_counts_for_less() {
        let mut case = Case::parse(TEXT).unwrap();
        case.limits = Limits {
            along: 0.0125,
            across: 0.0125,
        };
        // 0.02 at the surface, and only 0.012 by a sharp edge in its place
        let mut own = expected(0.012);
        own.at_surface = Some([own.strain.clone(), expected(0.02).stress]);
        let known = Known::new(&Surface::cuboid(80.0, 10.0, 4.0), &case, &own);
        let answer = "holds\nmeasure stress\nalong 0.02 from 0.0195 to 0.0201\n";
        let one = judge("a", &known, Answer::parse(answer).unwrap());
        assert_eq!(one.along, Fit::Inside { off: 0.0 });
        assert_eq!(one.truth, Truth::MustHold);
    }
    #[test]
    fn walls_that_part_like_layers_excuse_a_fails_and_no_holds() {
        // 0.0063 with the error, over the limit of the layers of 0.005
        let one = word_of(0.01, 0.005, "fails");
        assert!((one.used.most - 0.606).abs() < 0.001, "{:?}", one.used);
        assert!((one.used.most_at_walls - 1.212).abs() < 0.001);
        assert_eq!(one.truth, Truth::Either);
        assert!(one.is_wrong_fail());
        let case = Case::parse(TEXT).unwrap();
        for (name, along, across) in [
            ("a", 0.01, 0.005),
            ("a@2", 0.005, 0.0025),
            ("a@even", 0.01, 0.01),
        ] {
            let (own, version) = Version::of(name).unwrap();
            assert_eq!((own, version.name("a")), ("a", name.to_owned()));
            let limits = version.case(&case).limits;
            assert_eq!((limits.along, limits.across), (along, across));
        }
        assert_eq!(Version::of("a@-1"), None);
        assert_eq!(Version::of("a@odd"), None);
    }
    #[test]
    fn a_right_answer_passes_and_an_unsure_one_too() {
        let right =
            "holds\nmeasure strain\nway 0.4 from 0.39 to 0.41\nalong 0.0055 from 0.005 to 0.006\n";
        assert!(word(0.0065, right).is_right());
        assert_eq!(word(0.0065, right).truth, Truth::MustHold);
        assert_eq!(word(0.006, right).truth, Truth::Either);
        // 0.006 beside the sharp line, less 1 % that the mesh may err, and half of it 1 mm away
        let beside = word(0.0055, right);
        assert_eq!(beside.truth, Truth::MustNotHold);
        assert!(beside.is_wrong_hold() && beside.leaves_out_an_edge());
        assert!(word(0.0065, "not-clear").is_right());
        assert!(!word(0.0065, "fails").is_right());
        assert!(!word(0.0065, "broken").is_right());
        let bends = right.replace("way 0.4 from 0.39 to 0.41", "way 0.3 from 0.29 to 0.31");
        assert!(matches!(word(0.0065, &bends).way, Fit::Unsafe { .. }));
    }
}
