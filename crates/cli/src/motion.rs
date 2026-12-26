//! Results of the opt-in continuous motion check.

use std::fmt::Write as _;

use feruscad::MotionCertification;
use feruscad::motion_certificate::{Certificate, NotClear, Outcome, Track};
use feruscad_kernel::Limit;
use feruscad_lang::json::Json;

pub struct Certifications(pub Result<Vec<MotionCertification>, Limit>);

impl Certifications {
    pub fn holds(&self) -> bool {
        self.0.as_ref().is_ok_and(|results| {
            results
                .iter()
                .all(|result| matches!(result.outcome, Outcome::Holds(_)))
        })
    }

    pub fn text(&self, out: &mut String) {
        match &self.0 {
            Err(limit) => {
                let _ = writeln!(out, "motion not_clear: {limit}");
            }
            Ok(results) if results.is_empty() => {
                let _ = writeln!(out, "motion: no motion requirements");
            }
            Ok(results) => {
                for result in results {
                    let (status, reason) = description(&result.outcome);
                    let _ = writeln!(
                        out,
                        "motion {status} for {}: {reason}",
                        result.parts.join(", ")
                    );
                }
            }
        }
    }

    pub fn json(&self) -> Json {
        match &self.0 {
            Ok(results) => Json::List(results.iter().map(result_json).collect()),
            Err(limit) => Json::List(vec![Json::Object(vec![
                ("parts", Json::List(Vec::new())),
                ("gap_mm", Json::Null),
                ("status", "not_clear".into()),
                ("reason", limit.to_string().into()),
            ])]),
        }
    }
}

fn description(outcome: &Outcome) -> (&'static str, String) {
    match outcome {
        Outcome::Holds(c) => {
            let count: usize = c.pairs.iter().map(|p| p.spans.len()).sum();
            (
                "certified",
                format!("{} pairs over {count} subintervals", c.pairs.len()),
            )
        }
        Outcome::Unsupported(why) => ("unsupported", why.to_string()),
        Outcome::NotClear(NotClear::Exhausted) => (
            "not_clear",
            "the search ended before it proved full coverage".into(),
        ),
        Outcome::NotClear(NotClear::Sample {
            parts: [a, b],
            at,
            gap,
        }) => {
            let measured = gap.map_or_else(
                || "the gap could not be measured".into(),
                |gap| format!("the measured gap is {gap} mm"),
            );
            (
                "not_clear",
                format!("{a} and {b} at drive value {at}: {measured}"),
            )
        }
    }
}

fn result_json(result: &MotionCertification) -> Json {
    let (status, reason) = description(&result.outcome);
    let mut fields = vec![
        (
            "parts",
            Json::List(result.parts.iter().map(|p| p.as_str().into()).collect()),
        ),
        (
            "gap_mm",
            result.gap.map_or(Json::Null, |g| Json::Number(g.in_mm())),
        ),
        ("status", status.into()),
        ("reason", reason.into()),
    ];
    if let Outcome::Holds(certificate) = &result.outcome {
        fields.push(("certificate", certificate_json(certificate)));
    }
    Json::Object(fields)
}

fn numbers(array: impl IntoIterator<Item = f64>) -> Json {
    Json::List(array.into_iter().map(Json::Number).collect())
}

fn track_json(track: Track) -> Json {
    let fields = match track {
        Track::Still => vec![("kind", "still".into())],
        Track::Slide { direction, ratio } => vec![
            ("kind", "slide".into()),
            ("direction", numbers(direction)),
            ("ratio", Json::Number(ratio)),
        ],
        Track::Turn {
            through,
            direction,
            ratio,
        } => vec![
            ("kind", "turn".into()),
            ("through", numbers(through)),
            ("direction", numbers(direction)),
            ("ratio", Json::Number(ratio)),
        ],
    };
    Json::Object(fields)
}

fn certificate_json(c: &Certificate) -> Json {
    let parts = c.claim.parts.iter().map(|p| {
        Json::Object(vec![
            ("name", p.name.as_str().into()),
            (
                "vertices",
                Json::List(p.vertices.iter().copied().map(numbers).collect()),
            ),
            ("track", track_json(p.track)),
        ])
    });
    let pairs = c.pairs.iter().map(|pair| {
        let spans = pair.spans.iter().map(|s| {
            Json::Object(vec![
                ("range", numbers(s.range)),
                ("normal", numbers(s.normal)),
                ("separation", Json::Number(s.separation)),
                ("loss", Json::Number(s.loss)),
            ])
        });
        Json::Object(vec![
            (
                "parts",
                Json::List(pair.parts.into_iter().map(Json::from).collect()),
            ),
            ("radii", numbers(pair.radii)),
            ("spans", Json::List(spans.collect())),
        ])
    });
    Json::Object(vec![
        (
            "claim",
            Json::Object(vec![
                ("range", numbers(c.claim.range)),
                ("gap", Json::Number(c.claim.gap)),
                ("parts", Json::List(parts.collect())),
            ]),
        ),
        ("pairs", Json::List(pairs.collect())),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_limit_json_keeps_the_result_fields() {
        let result = Certifications(Err(Limit::Time)).json();
        assert_eq!(
            result,
            Json::List(vec![Json::Object(vec![
                ("parts", Json::List(Vec::new())),
                ("gap_mm", Json::Null),
                ("status", "not_clear".into()),
                ("reason", "the time of the budget is over".into()),
            ])])
        );
    }
}
