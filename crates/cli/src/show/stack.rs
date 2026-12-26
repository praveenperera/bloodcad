//! A tolerance stack for a program that reads it, with the fields that `report.json` has

use feruscad::{Length, Name, StackEvidence, StackReport, StackShare, ToleranceValue};
use feruscad_lang::json::Json;

pub fn json(own: &StackReport) -> Json {
    let bound = own.bound();
    let reason = match own.evidence() {
        StackEvidence::NotProven { reason, .. } => Some(reason.to_string()),
        StackEvidence::Proven { .. } | StackEvidence::Sampled { .. } => None,
    };
    Json::Object(vec![
        ("name", own.name().as_str().into()),
        ("evidence", own.evidence().as_str().into()),
        (
            "method",
            Json::text_or_null(bound.map(|own| own.method.as_str())),
        ),
        ("reason", Json::text_or_null(reason)),
        ("nominal_mm", or_null(own.nominal(), mm)),
        ("worst_min_mm", or_null(bound, |own| mm(own.min))),
        ("worst_max_mm", or_null(bound, |own| mm(own.max))),
        (
            "estimate",
            or_null(own.statistics(), |own| {
                Json::Object(vec![
                    ("mean_mm", mm(own.mean)),
                    ("rss_sigma_mm", mm(own.sigma)),
                    ("rss_3sigma_mm", mm(own.three_sigma)),
                ])
            }),
        ),
        (
            "samples",
            or_null(own.samples(), |own| {
                Json::Object(vec![
                    ("observed_min_mm", mm(own.observed_min)),
                    ("observed_max_mm", mm(own.observed_max)),
                    ("corners_checked", own.corners_checked.into()),
                    ("random_samples", own.random_samples.into()),
                    ("unclear_samples", own.unclear_samples.into()),
                ])
            }),
        ),
        (
            "contributors",
            Json::List(own.shares().iter().map(share).collect()),
        ),
        (
            "witness",
            or_null(own.witness(), |own| {
                Json::Object(vec![
                    ("length_mm", mm(own.length)),
                    ("is_at_most", Json::Bool(own.is_at_most)),
                    ("values", Json::List(own.values.iter().map(value).collect())),
                ])
            }),
        ),
    ])
}

fn share(own: &StackShare) -> Json {
    Json::Object(vec![
        ("name", own.name.as_str().into()),
        (
            "part",
            Json::text_or_null(own.part.as_ref().map(Name::as_str)),
        ),
        ("tolerance", own.tolerance.as_str().into()),
        ("origin", own.origin.as_str().into()),
        ("setting", Json::text_or_null(own.origin.setting())),
        ("least_mm", mm(own.least)),
        ("most_mm", mm(own.most)),
        ("share", number(own.share)),
        ("variance_share", number(own.variance_share)),
    ])
}

fn value((name, own): &(Name, ToleranceValue)) -> Json {
    let (field, by) = match own {
        ToleranceValue::Size(by) => ("size_mm", mm(*by)),
        ToleranceValue::Shift(by) => ("shift_mm", Json::List([by.x, by.y, by.z].map(mm).into())),
        ToleranceValue::Turn(by) => ("turn_degrees", number(by.in_degrees())),
    };
    Json::Object(vec![("name", name.as_str().into()), (field, by)])
}

fn or_null<T>(own: Option<T>, json: impl FnOnce(T) -> Json) -> Json {
    own.map_or(Json::Null, json)
}

fn mm(own: Length) -> Json {
    number(own.in_mm())
}

/// Six decimals, without a negative zero, as in `report.json`
fn number(own: f64) -> Json {
    Json::Number((own * 1e6).round() / 1e6 + 0.0)
}
