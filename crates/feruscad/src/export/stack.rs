//! A tolerance stack for a program that reads it, with the fields that `report.json` has

use crate::text::tidy;
use crate::{Length, Name, ReportValue, StackEvidence, StackReport, StackShare, ToleranceValue};

impl<'a> From<&'a StackReport> for ReportValue<'a> {
    fn from(own: &'a StackReport) -> Self {
        let bound = own.bound();
        let reason = match own.evidence() {
            StackEvidence::NotProven { reason, .. } => Some(reason.to_string()),
            StackEvidence::Proven { .. } | StackEvidence::Sampled { .. } => None,
        };
        ReportValue::Object(vec![
            ("name", own.name().as_str().into()),
            ("evidence", own.evidence().as_str().into()),
            (
                "method",
                ReportValue::text_or_null(bound.map(|own| own.method.as_str())),
            ),
            ("reason", ReportValue::text_or_null(reason)),
            ("nominal_mm", or_null(own.nominal(), mm)),
            ("worst_min_mm", or_null(bound, |own| mm(own.min))),
            ("worst_max_mm", or_null(bound, |own| mm(own.max))),
            (
                "estimate",
                or_null(own.statistics(), |own| {
                    ReportValue::Object(vec![
                        ("mean_mm", mm(own.mean)),
                        ("rss_sigma_mm", mm(own.sigma)),
                        ("rss_3sigma_mm", mm(own.three_sigma)),
                    ])
                }),
            ),
            (
                "samples",
                or_null(own.samples(), |own| {
                    ReportValue::Object(vec![
                        ("observed_min_mm", mm(own.observed_min)),
                        ("observed_max_mm", mm(own.observed_max)),
                        ("corners_checked", ReportValue::Count(own.corners_checked)),
                        ("random_samples", ReportValue::Count(own.random_samples)),
                        ("unclear_samples", ReportValue::Count(own.unclear_samples)),
                    ])
                }),
            ),
            (
                "contributors",
                ReportValue::List(own.shares().iter().map(share).collect()),
            ),
            (
                "witness",
                or_null(own.witness(), |own| {
                    ReportValue::Object(vec![
                        ("length_mm", mm(own.length)),
                        ("is_at_most", ReportValue::Bool(own.is_at_most)),
                        (
                            "values",
                            ReportValue::List(own.values.iter().map(value).collect()),
                        ),
                    ])
                }),
            ),
        ])
    }
}

fn share(own: &StackShare) -> ReportValue<'_> {
    ReportValue::Object(vec![
        ("name", own.name.as_str().into()),
        (
            "part",
            ReportValue::text_or_null(own.part.as_ref().map(Name::as_str)),
        ),
        ("tolerance", own.tolerance.as_str().into()),
        ("origin", own.origin.as_str().into()),
        ("setting", ReportValue::text_or_null(own.origin.setting())),
        ("least_mm", mm(own.least)),
        ("most_mm", mm(own.most)),
        ("share", number(own.share)),
        ("variance_share", number(own.variance_share)),
    ])
}

fn value((name, own): &(Name, ToleranceValue)) -> ReportValue<'_> {
    let (field, by) = match own {
        ToleranceValue::Size(by) => ("size_mm", mm(*by)),
        ToleranceValue::Shift(by) => (
            "shift_mm",
            ReportValue::List([by.x, by.y, by.z].map(mm).into()),
        ),
        ToleranceValue::Turn(by) => ("turn_degrees", number(by.in_degrees())),
    };
    ReportValue::Object(vec![("name", name.as_str().into()), (field, by)])
}

fn or_null<'a, T>(own: Option<T>, json: impl FnOnce(T) -> ReportValue<'a>) -> ReportValue<'a> {
    own.map_or(ReportValue::Null, json)
}

fn mm(own: Length) -> ReportValue<'static> {
    number(own.in_mm())
}

/// Six decimals, without a negative zero, as in `report.json`
fn number(own: f64) -> ReportValue<'static> {
    ReportValue::Number(tidy(own))
}
