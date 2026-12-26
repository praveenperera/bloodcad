//! The file with proofs that a caller asks for beside the checks

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use feruscad::{Budget, CertificateOutcome, Certificates, Fault, FaultCode};
use feruscad_lang::Limits;
use feruscad_lang::json::Json;

use crate::file::{destination, put};
use crate::model::Judged;
use crate::show::{fault_json, in_ms};

/// What came of the certificate of one build
pub enum Certified {
    NotAsked,
    /// Nothing could be certified, for this reason
    None(&'static str),
    Made(Made),
    /// The search or the file failed
    Failed(Fault),
}

/// A certificate with the file that it goes into
pub struct Made {
    path: PathBuf,
    certificates: Certificates,
    time: Duration,
}

impl Certified {
    /// Searches for the proofs, and writes nothing yet
    pub fn of(judged: &Judged, path: Option<&Path>, limits: &Limits) -> Self {
        let Some(path) = path else {
            return Self::NotAsked;
        };
        let start = Instant::now();
        let budget = Budget::new().time(limits.time).triangles(limits.triangles);
        let found = match judged {
            Judged::Verified(own) => budget.run(|| own.certificates()),
            Judged::Refused(own) => budget.run(|| own.certificates()),
            Judged::Misnamed(_) => return Self::None("an exception names no requirement"),
            Judged::NoDesign | Judged::ModelRefuses(_) | Judged::RuledOut => {
                return Self::None("the model gives no design");
            }
            Judged::Stopped(_) => return Self::None("the checks came to no end"),
        };
        match found {
            Ok(certificates) => Self::Made(Made {
                path: path.into(),
                certificates,
                time: start.elapsed(),
            }),
            Err(fault) => Self::Failed(fault),
        }
    }

    /// Starts the search only if the certificate has a path of its own
    pub fn beside(
        path: &Path,
        paths: impl Iterator<Item = PathBuf>,
        search: impl FnOnce() -> Self,
    ) -> Self {
        let check = || -> std::io::Result<()> {
            let target = destination(path)?;
            for path in paths {
                if target
                    .as_os_str()
                    .eq_ignore_ascii_case(destination(&path)?.as_os_str())
                {
                    return Err(std::io::Error::other(format!(
                        "the export already writes {}",
                        path.display()
                    )));
                }
            }
            Ok(())
        };
        match check() {
            Ok(()) => search(),
            Err(error) => {
                let what = format!("certificate {}", path.display());
                Self::Failed(
                    Fault::new(FaultCode::File, what, error.to_string())
                        .hint("choose a separate JSON file for the certificate"),
                )
            }
        }
    }

    /// Writes the file, if there is something to write
    pub fn written(self) -> Self {
        let Self::Made(made) = self else {
            return self;
        };
        match put(&made.path, made.certificates.text().as_bytes()) {
            Ok(()) => Self::Made(made),
            Err(error) => {
                let what = format!("certificate {}", made.path.display());
                let fault = Fault::new(FaultCode::File, what, error.to_string());
                Self::Failed(fault.hint("name a file in a folder that is there"))
            }
        }
    }

    /// Whether nothing went wrong with it. What the claims came to is another matter
    pub fn is_good(&self) -> bool {
        !matches!(self, Self::Failed(_))
    }

    /// How many claims there are of each outcome, and why the others are not certified
    pub fn text(&self, out: &mut String) {
        match self {
            // a fault is told as any other one
            Self::NotAsked | Self::Failed(_) => {}
            Self::None(why) => {
                let _ = writeln!(out, "note no certificate was written, as {why}");
            }
            Self::Made(own) => {
                let open = own.certificates.outcomes().iter();
                for outcome in open.filter(|o| !matches!(o, CertificateOutcome::Certified(_))) {
                    let _ = writeln!(out, "{outcome}");
                }
                let tally = own.certificates.tally();
                let _ = writeln!(
                    out,
                    "wrote {}: {} certified, {} refuted, {} unsupported",
                    own.path.display(),
                    tally.certified,
                    tally.refuted,
                    tally.unsupported
                );
            }
        }
    }

    pub fn json(&self) -> Json {
        match self {
            Self::NotAsked | Self::None(_) => Json::Null,
            Self::Failed(fault) => Json::Object(vec![("problem", fault_json(fault))]),
            Self::Made(own) => {
                let tally = own.certificates.tally();
                let claims = own.certificates.outcomes().iter().map(claim_json);
                Json::Object(vec![
                    ("file", own.path.display().to_string().into()),
                    ("certified", tally.certified.into()),
                    ("refuted", tally.refuted.into()),
                    ("unsupported", tally.unsupported.into()),
                    ("claims", Json::List(claims.collect())),
                    ("certify_ms", in_ms(own.time)),
                ])
            }
        }
    }
}

fn claim_json(outcome: &CertificateOutcome) -> Json {
    let (word, reason) = match outcome {
        CertificateOutcome::Certified(_) => ("certified", None),
        CertificateOutcome::Refuted(_) => ("refuted", None),
        CertificateOutcome::Unsupported(own) => ("unsupported", Some(own.reason.as_str())),
    };
    Json::Object(vec![
        ("outcome", word.into()),
        ("reason", Json::text_or_null(reason)),
        ("text", outcome.to_string().into()),
    ])
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::Certified;

    #[test]
    fn a_collision_stops_the_search_before_it_starts() {
        let path = Path::new("out/parts.json");
        let result = Certified::beside(path, [path.to_owned()].into_iter(), || {
            panic!("started a certificate search for the manifest path")
        });
        assert!(matches!(result, Certified::Failed(fault) if fault.reason.contains("parts.json")));
    }
}
