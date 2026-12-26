//! The text of a certificate file. `docs/certificates.md` says what each field means
//!
//! `feruscad-check` has its own reader and shares no type with this, so a slip here is a field that
//! it does not know

use serde::Serialize;

use feruscad_kernel::V3;

use super::search::{Counter, OnTriangle, Proof, SharedBall, Touch};
use super::way_out::{Plane, Separation, Step};
use super::{Claim, DEEPEST, Filed};
use crate::fault::{Fault, FaultCode, Result};

/// The version that `feruscad-check` reads
const VERSION: u64 = 1;

/// One line of the list of claims
#[derive(Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub(super) enum Entry {
    Certified(Body<Certified>),
    Refuted(Body<Refuted>),
    Unsupported {
        about: String,
        parts: Vec<String>,
        reason: &'static str,
        text: String,
    },
}

/// The claim, and behind it what proves or refutes it
#[derive(Serialize)]
pub(super) struct Body<W> {
    #[serde(flatten)]
    claim: RawClaim,
    #[serde(flatten)]
    witness: W,
}

#[derive(Serialize)]
#[serde(tag = "claim", rename_all = "snake_case")]
enum RawClaim {
    Clearance {
        first: String,
        second: String,
        second_moved_mm: [f64; 3],
        min_gap_mm: f64,
    },
    NoOverlap {
        first: String,
        second: String,
        max_depth_mm: f64,
    },
    Contact {
        first: String,
        second: String,
        max_gap_mm: f64,
        max_depth_mm: f64,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum Certified {
    Clearance {
        separation: RawSeparation,
    },
    NoOverlap {
        freed_by_mm: f64,
        separation: RawSeparation,
    },
    Contact {
        freed_by_mm: f64,
        separation: RawSeparation,
        touch: RawTouch,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum Refuted {
    /// A ball alone is enough where only a shared one can refute the claim
    Ball {
        witness: RawBall,
    },
    Any {
        witness: RawCounter,
    },
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum RawCounter {
    Near { touch: RawTouch },
    Shared { ball: RawBall },
    Apart { separation: RawSeparation },
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum RawSeparation {
    Plane {
        normal: [f64; 3],
        offset_mm: f64,
    },
    Pieces {
        way: [f64; 3],
        first_order: Vec<usize>,
        second_order: Vec<usize>,
        steps: Vec<RawStep>,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum RawStep {
    SplitFirst(usize),
    SplitSecond(usize),
    Plane { normal: [f64; 3], offset_mm: f64 },
}

#[derive(Serialize)]
pub(super) struct RawTouch {
    first: RawOnTriangle,
    second: RawOnTriangle,
}

#[derive(Serialize)]
struct RawOnTriangle {
    triangle: usize,
    weights: [f64; 3],
}

#[derive(Serialize)]
pub(super) struct RawBall {
    center_mm: [f64; 3],
    radius_mm: f64,
}

#[derive(Serialize)]
struct RawPart<'a> {
    id: &'a str,
    assembly_transform: [f64; 12],
    bodies: Vec<RawBody<'a>>,
}

#[derive(Serialize)]
struct RawBody<'a> {
    id: &'a str,
    sha256: String,
}

fn numbers(v: V3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

impl From<&Claim> for RawClaim {
    fn from(claim: &Claim) -> Self {
        let (first, second) = (claim.first().to_string(), claim.second().to_string());
        match claim {
            Claim::Clearance {
                second_moved,
                min_gap,
                ..
            } => Self::Clearance {
                first,
                second,
                second_moved_mm: numbers((*second_moved).into()),
                min_gap_mm: min_gap.gap().in_mm(),
            },
            Claim::NoOverlap { .. } => Self::NoOverlap {
                first,
                second,
                max_depth_mm: DEEPEST,
            },
            Claim::Contact { max_gap, .. } => Self::Contact {
                first,
                second,
                max_gap_mm: max_gap.in_mm(),
                max_depth_mm: DEEPEST,
            },
        }
    }
}

impl From<&Separation> for RawSeparation {
    fn from(own: &Separation) -> Self {
        match own {
            Separation::Plane(Plane { normal, offset }) => Self::Plane {
                normal: numbers(*normal),
                offset_mm: *offset,
            },
            Separation::Pieces {
                way,
                first_order,
                second_order,
                steps,
            } => Self::Pieces {
                way: numbers(*way),
                first_order: first_order.clone(),
                second_order: second_order.clone(),
                steps: steps.iter().map(RawStep::from).collect(),
            },
        }
    }
}

impl From<&Step> for RawStep {
    fn from(step: &Step) -> Self {
        match *step {
            Step::SplitFirst(at) => Self::SplitFirst(at),
            Step::SplitSecond(at) => Self::SplitSecond(at),
            Step::Plane(Plane { normal, offset }) => Self::Plane {
                normal: numbers(normal),
                offset_mm: offset,
            },
        }
    }
}

impl From<&Touch> for RawTouch {
    fn from(own: &Touch) -> Self {
        let place = |own: &OnTriangle| RawOnTriangle {
            triangle: own.triangle,
            weights: own.weights,
        };
        Self {
            first: place(&own.first),
            second: place(&own.second),
        }
    }
}

impl From<&SharedBall> for RawBall {
    fn from(own: &SharedBall) -> Self {
        Self {
            center_mm: numbers(own.center),
            radius_mm: own.radius,
        }
    }
}

impl Entry {
    pub(super) fn certified(claim: &Claim, proof: &Proof) -> Self {
        let witness = match proof {
            Proof::Clearance { separation } => Certified::Clearance {
                separation: separation.into(),
            },
            Proof::NoOverlap(free) => Certified::NoOverlap {
                freed_by_mm: free.by,
                separation: (&free.separation).into(),
            },
            Proof::Contact { free, touch } => Certified::Contact {
                freed_by_mm: free.by,
                separation: (&free.separation).into(),
                touch: touch.into(),
            },
        };
        Self::Certified(Body {
            claim: claim.into(),
            witness,
        })
    }

    pub(super) fn refuted(claim: &Claim, counter: &Counter) -> Self {
        let witness = match (claim, counter) {
            (Claim::NoOverlap { .. }, Counter::Shared(ball)) => Refuted::Ball {
                witness: ball.into(),
            },
            (_, Counter::Shared(ball)) => Refuted::Any {
                witness: RawCounter::Shared { ball: ball.into() },
            },
            (_, Counter::Near(touch)) => Refuted::Any {
                witness: RawCounter::Near {
                    touch: touch.into(),
                },
            },
            (_, Counter::Apart(separation)) => Refuted::Any {
                witness: RawCounter::Apart {
                    separation: separation.into(),
                },
            },
        };
        Self::Refuted(Body {
            claim: claim.into(),
            witness,
        })
    }
}

/// The whole file, with one line for each part and each claim, so that two of them can be compared
pub(super) fn text(parts: &[Filed], entries: &[Entry]) -> Result<String> {
    let parts: Vec<String> = parts
        .iter()
        .map(|p| {
            line(&RawPart {
                id: &p.files.id,
                assembly_transform: p.files.assembly_transform,
                bodies: p
                    .files
                    .bodies
                    .iter()
                    .map(|(id, data)| RawBody {
                        id,
                        sha256: crate::print::hash(data),
                    })
                    .collect(),
            })
        })
        .collect::<Result<_>>()?;
    let claims: Vec<String> = entries.iter().map(line).collect::<Result<_>>()?;
    let list = |lines: &[String]| {
        if lines.is_empty() {
            "[]".to_string()
        } else {
            format!("[\n    {}\n  ]", lines.join(",\n    "))
        }
    };
    Ok(format!(
        "{{\n  \"format\": \"feruscad-certificate\",\n  \"version\": {VERSION},\n  \"unit\": \"mm\",\n  \"parts\": {},\n  \"claims\": {}\n}}\n",
        list(&parts),
        list(&claims)
    ))
}

fn line<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value).map_err(|e| {
        let reason = format!("it has no text: {e}");
        Fault::new(FaultCode::BadFile, "certificate", reason)
    })
}
