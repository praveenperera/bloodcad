//! A tolerance stack in the report of an export

use feruscad_units::Length;
use serde::Serialize;

use crate::name::Name;
use crate::text::tidy;
use crate::tolerance::{StackEvidence, StackReport, StackShare, ToleranceValue};

/// What is known about a tolerance stack. Its sizes are null where nothing is
#[derive(Serialize)]
pub(super) struct RawStack<'a> {
    name: &'a str,
    evidence: &'static str,
    /// How the worst range was proven
    method: Option<&'static str>,
    /// Why nothing was proven, or nothing more than the worst range
    reason: Option<String>,
    nominal_mm: Option<f64>,
    worst_min_mm: Option<f64>,
    worst_max_mm: Option<f64>,
    estimate: Option<RawEstimate>,
    /// Only where the worst range settles nothing
    samples: Option<RawSamples>,
    contributors: Vec<RawShare<'a>>,
    /// The combination that breaks a limit
    witness: Option<RawWitness<'a>>,
}

#[derive(Serialize)]
struct RawEstimate {
    mean_mm: f64,
    rss_sigma_mm: f64,
    rss_3sigma_mm: f64,
}

#[derive(Serialize)]
struct RawSamples {
    observed_min_mm: f64,
    observed_max_mm: f64,
    corners_checked: usize,
    random_samples: usize,
    /// Those that came to no length
    unclear_samples: usize,
}

#[derive(Serialize)]
struct RawShare<'a> {
    name: &'a str,
    part: Option<&'a str>,
    tolerance: &'a str,
    /// `design`, `measured` or `default`
    origin: &'static str,
    /// The value of the printer that it was made from
    setting: Option<&'static str>,
    least_mm: f64,
    most_mm: f64,
    share: f64,
    variance_share: f64,
}

#[derive(Serialize)]
struct RawWitness<'a> {
    length_mm: f64,
    /// Whether the length is only the most that it can be
    is_at_most: bool,
    values: Vec<RawValue<'a>>,
}

#[derive(Serialize)]
struct RawValue<'a> {
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    size_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shift_mm: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    turn_degrees: Option<f64>,
}

impl<'a> RawStack<'a> {
    pub(super) fn of(own: &'a StackReport) -> Self {
        let mm = |x: Length| tidy(x.in_mm());
        let bound = own.bound();
        Self {
            name: own.name().as_str(),
            evidence: own.evidence().as_str(),
            method: bound.map(|b| b.method.as_str()),
            reason: match own.evidence() {
                StackEvidence::NotProven { reason } => Some(reason.to_string()),
                StackEvidence::Proven { .. } | StackEvidence::Sampled { .. } => None,
            },
            nominal_mm: own.nominal().map(mm),
            worst_min_mm: bound.map(|b| mm(b.min)),
            worst_max_mm: bound.map(|b| mm(b.max)),
            estimate: own.statistics().map(|s| RawEstimate {
                mean_mm: mm(s.mean),
                rss_sigma_mm: mm(s.sigma),
                rss_3sigma_mm: mm(s.three_sigma),
            }),
            samples: own.samples().map(|s| RawSamples {
                observed_min_mm: mm(s.observed_min),
                observed_max_mm: mm(s.observed_max),
                corners_checked: s.corners_checked,
                random_samples: s.random_samples,
                unclear_samples: s.unclear_samples,
            }),
            contributors: own.shares().iter().map(share).collect(),
            witness: own.witness().map(|w| RawWitness {
                length_mm: mm(w.length),
                is_at_most: w.is_at_most,
                values: w.values.iter().map(value).collect(),
            }),
        }
    }
}

fn share(own: &StackShare) -> RawShare<'_> {
    RawShare {
        name: own.name.as_str(),
        part: own.part.as_ref().map(Name::as_str),
        tolerance: &own.tolerance,
        origin: own.origin.as_str(),
        setting: own.origin.setting(),
        least_mm: tidy(own.least.in_mm()),
        most_mm: tidy(own.most.in_mm()),
        share: tidy(own.share),
        variance_share: tidy(own.variance_share),
    }
}

fn value((name, own): &(Name, ToleranceValue)) -> RawValue<'_> {
    let mut raw = RawValue {
        name: name.as_str(),
        size_mm: None,
        shift_mm: None,
        turn_degrees: None,
    };
    match own {
        ToleranceValue::Size(by) => raw.size_mm = Some(tidy(by.in_mm())),
        ToleranceValue::Shift(by) => {
            raw.shift_mm = Some([by.x, by.y, by.z].map(|x| tidy(x.in_mm())));
        }
        ToleranceValue::Turn(by) => raw.turn_degrees = Some(tidy(by.in_degrees())),
    }
    raw
}
