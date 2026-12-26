//! Verify discrete inputs exhaustively and bound or sample continuous inputs.

pub(crate) mod scalar;

use std::collections::BTreeMap;
use std::io;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use feruscad::ranges::{
    Assignment, Coverage, FailedRegion, GuardVerdict, InputDomain, OpenRegion, PointCheck,
    RangeReport, Region, Witness,
};
use feruscad_units::Quantity;

use crate::check::{InputKind, Program, ProgramInput, check_with_ranges};
use crate::run::{Checked, FileName, Job, Outcome, OverrideFiles, checked, evaluate, on_big_stack};
use crate::sdk;

use scalar::ScalarSyntax;

/// Work limits for a range check. The job's time limit is shared by the search and its builds.
#[derive(Clone, Copy, Debug)]
pub struct RangeLimits {
    /// Maximum number of concrete builds.
    pub builds: usize,
    /// Maximum number of regions to process, including subdivisions.
    pub regions: usize,
    /// Maximum number of continuous splits from an initial box.
    pub depth: usize,
}

impl Default for RangeLimits {
    fn default() -> Self {
        Self {
            builds: 256,
            regions: 4096,
            depth: 6,
        }
    }
}

/// A range check and any diagnostics from compiling the model.
pub struct RangeCheck {
    /// The model declarations and diagnostics.
    pub checked: Checked,
    /// Coverage of the input space, if the model could be compiled.
    pub report: Option<RangeReport>,
}

/// Check all declared input ranges. Files are held at their defaults and `job.sizes`
/// is unused. The caller judges the concrete builds with the time left for verification.
pub fn check_ranges(
    job: &Job<'_>,
    limits: RangeLimits,
    mut judge: impl FnMut(Outcome, Duration) -> PointCheck + Send,
) -> RangeCheck {
    let start = Instant::now();
    on_big_stack(|| {
        let mut syntax = ScalarSyntax::default();
        let parsed = check_with_ranges(job.source, &sdk::registry(), Some(&mut syntax));
        let checked = checked(parsed.program.as_ref(), parsed.problems);
        let report = parsed.program.map(|program| {
            let region = program.inputs.iter().map(domain).collect();
            let files = Mutex::new(BTreeMap::new());
            let read = |name: FileName<'_>| match name {
                FileName::OfCaller(_) => (job.read)(name),
                FileName::OfModel(path) => {
                    let mut files = files.lock().unwrap_or_else(PoisonError::into_inner);
                    files
                        .entry(path.to_string())
                        .or_insert_with(|| {
                            (job.read)(name).map_err(|error| (error.kind(), error.to_string()))
                        })
                        .clone()
                        .map_err(|(kind, message)| io::Error::new(kind, message))
                }
            };
            let job = Job {
                printer: job.printer.clone(),
                read: &read,
                ..*job
            };
            let mut search = Search {
                job: &job,
                program: &program,
                syntax: &syntax,
                limits,
                start,
                judge: &mut judge,
                report: RangeReport::default(),
                visited: 0,
            };
            search.cover(region);
            search.report
        });
        RangeCheck { checked, report }
    })
}

fn domain(input: &ProgramInput) -> (String, InputDomain) {
    let axis = match &input.kind {
        InputKind::Real(dimension, low, high) => InputDomain::Continuous {
            low: Quantity::new(low.get(), *dimension),
            includes_low: true,
            high: Quantity::new(high.get(), *dimension),
        },
        InputKind::Whole(low, high) => InputDomain::Whole {
            low: *low,
            high: *high,
        },
        InputKind::Truth => InputDomain::Truth(vec![false, true]),
        InputKind::Text(low, high) => InputDomain::Text {
            low: *low,
            high: *high,
        },
        InputKind::Choice(names) => {
            InputDomain::Choices(names.iter().map(|(name, _)| name.to_string()).collect())
        }
        InputKind::File(_) => InputDomain::Fixed(input.default.clone()),
    };
    (input.name.to_string(), axis)
}

struct Search<'a, 'job> {
    job: &'a Job<'job>,
    program: &'a Program,
    syntax: &'a ScalarSyntax,
    limits: RangeLimits,
    start: Instant,
    judge: &'a mut dyn FnMut(Outcome, Duration) -> PointCheck,
    report: RangeReport,
    visited: usize,
}

struct Pending {
    region: Region,
    depth: usize,
    next_axis: usize,
}

impl Search<'_, '_> {
    fn time_left(&self) -> Duration {
        self.job.limits.time.saturating_sub(self.start.elapsed())
    }

    fn can_build(&self) -> Result<(), &'static str> {
        if self.time_left().is_zero() {
            Err("time budget reached")
        } else if self.report.builds >= self.limits.builds {
            Err("build budget reached")
        } else {
            Ok(())
        }
    }

    fn cover(&mut self, region: Region) {
        let mut pending = vec![Pending {
            region,
            depth: 0,
            next_axis: 0,
        }];
        while let Some(Pending {
            mut region,
            depth,
            next_axis,
        }) = pending.pop()
        {
            let stop = self.can_build().err().or_else(|| {
                (self.visited >= self.limits.regions).then_some("region budget reached")
            });
            if let Some(reason) = stop {
                self.open(
                    Coverage {
                        region,
                        samples: 0,
                        guards: Vec::new(),
                    },
                    reason,
                    Vec::new(),
                );
                continue;
            }
            self.visited += 1;
            if region
                .iter()
                .any(|(_, domain)| matches!(domain, InputDomain::Text { .. }))
            {
                self.open(
                    Coverage {
                        region,
                        samples: 0,
                        guards: Vec::new(),
                    },
                    "text ranges are not enumerable",
                    Vec::new(),
                );
                continue;
            }
            if let Some(rest) = separate_case(&mut region) {
                pending.push(Pending {
                    region: rest,
                    depth,
                    next_axis,
                });
                pending.push(Pending {
                    region,
                    depth,
                    next_axis,
                });
                continue;
            }

            let continuous = region.iter().any(|(_, axis)| varies(axis));
            let guards = if continuous {
                self.syntax.bounds(self.job.source, &region)
            } else {
                Vec::new()
            };
            let refuted = guards
                .iter()
                .any(|bound| bound.verdict == GuardVerdict::Violates);
            let unknown = guards
                .iter()
                .any(|bound| bound.verdict == GuardVerdict::Open);
            // Always look inside geometry-only ranges. Spend additional depth where
            // a scalar condition still has mixed or undefined bounds.
            if continuous
                && !refuted
                && depth < self.limits.depth
                && (depth < 2 || unknown)
                && let Some((right, following)) = bisect(&mut region, next_axis)
            {
                let depth = depth + 1;
                pending.push(Pending {
                    region: right,
                    depth,
                    next_axis: following,
                });
                pending.push(Pending {
                    region,
                    depth,
                    next_axis: following,
                });
                continue;
            }
            let coverage = Coverage {
                region,
                samples: 0,
                guards,
            };
            self.sample(coverage, continuous, unknown || refuted);
        }
    }

    fn open(&mut self, coverage: Coverage, reason: &str, undecided: Vec<Witness>) {
        self.report.open.push(OpenRegion {
            coverage,
            reason: reason.into(),
            undecided,
        });
    }

    fn sample(&mut self, mut coverage: Coverage, continuous: bool, guard_open: bool) {
        let mut failures = Vec::new();
        let mut undecided = Vec::new();
        let mut stop = None;
        for point in Samples::new(&coverage.region) {
            if let Err(reason) = self.can_build() {
                stop = Some(reason);
                break;
            }
            self.report.builds += 1;
            let (shown, sizes) = point;
            let mut job = Job {
                sizes: &sizes,
                printer: self.job.printer.clone(),
                ..*self.job
            };
            job.limits.time = self.time_left();
            let outcome = evaluate(
                self.program,
                &job,
                Checked::default(),
                OverrideFiles::Caller,
            );
            let time = self.time_left();
            match (self.judge)(outcome, time) {
                PointCheck::Passed => coverage.samples += 1,
                PointCheck::Failed(problems) => failures.push(Witness {
                    inputs: shown,
                    problems,
                }),
                PointCheck::Open(problems) => undecided.push(Witness {
                    inputs: shown,
                    problems,
                }),
            }
        }
        if !failures.is_empty() {
            self.report.failed.push(FailedRegion {
                coverage,
                counterexamples: failures,
                undecided,
                stopped: stop.map(str::to_string),
            });
        } else if let Some(reason) = stop {
            self.open(coverage, reason, undecided);
        } else if !undecided.is_empty() {
            self.open(
                coverage,
                "a concrete check could not reach a verdict",
                undecided,
            );
        } else if guard_open {
            self.open(
                coverage,
                "scalar guards are unresolved or refuted",
                undecided,
            );
        } else if continuous {
            self.report.sampled.push(coverage);
        } else {
            self.report.proven.push(coverage);
        }
    }
}

fn varies(domain: &InputDomain) -> bool {
    matches!(domain, InputDomain::Continuous { low, high, .. } if low.value < high.value)
}

/// Isolate the first remaining discrete case and keep the rest compact.
fn separate_case(region: &mut Region) -> Option<Region> {
    let (at, first, rest) = region.iter().enumerate().find_map(|(at, (_, axis))| {
        let (first, rest) = match axis {
            InputDomain::Whole { low, high } if low < high => (
                InputDomain::Whole {
                    low: *low,
                    high: *low,
                },
                InputDomain::Whole {
                    low: low + 1,
                    high: *high,
                },
            ),
            InputDomain::Truth(values) if values.len() > 1 => (
                InputDomain::Truth(values[..1].to_vec()),
                InputDomain::Truth(values[1..].to_vec()),
            ),
            InputDomain::Choices(values) if values.len() > 1 => (
                InputDomain::Choices(values[..1].to_vec()),
                InputDomain::Choices(values[1..].to_vec()),
            ),
            _ => return None,
        };
        Some((at, first, rest))
    })?;
    let mut other = region.clone();
    region[at].1 = first;
    other[at].1 = rest;
    Some(other)
}

fn bisect(region: &mut Region, next: usize) -> Option<(Region, usize)> {
    let count = region.len();
    let (at, mid) = (0..count).find_map(|offset| {
        let at = (next + offset) % count;
        let InputDomain::Continuous { low, high, .. } = &region[at].1 else {
            return None;
        };
        let mid = low.value.midpoint(high.value);
        (low.value < mid && mid < high.value).then_some((at, Quantity::new(mid, low.dimension)))
    })?;
    let mut right = region.clone();
    if let InputDomain::Continuous { high, .. } = &mut region[at].1 {
        *high = mid;
    }
    if let InputDomain::Continuous {
        low, includes_low, ..
    } = &mut right[at].1
    {
        *low = mid;
        *includes_low = false;
    }
    Some((right, (at + 1) % count))
}

/// Enumerates the midpoint and then all corners without allocating the product.
/// The first representable value inside an open edge is used for that corner.
struct Samples<'a> {
    region: &'a Region,
    center: Assignment,
    midpoint_pending: bool,
    axes: Vec<(usize, String, String)>,
    corner: Option<Vec<bool>>,
}

impl<'a> Samples<'a> {
    fn new(region: &'a Region) -> Self {
        let mut center = Vec::with_capacity(region.len());
        let mut axes = Vec::new();
        let mut center_is_corner = true;
        for (at, (name, domain)) in region.iter().enumerate() {
            let value = match domain {
                InputDomain::Whole { low, .. } => low.to_string(),
                InputDomain::Truth(values) => values[0].to_string(),
                InputDomain::Choices(values) => values[0].clone(),
                InputDomain::Fixed(value) => value.clone(),
                InputDomain::Text { .. } => unreachable!("text ranges are open"),
                InputDomain::Continuous {
                    low,
                    high,
                    includes_low,
                } => {
                    let low = if *includes_low {
                        *low
                    } else {
                        Quantity::new(low.value.next_up(), low.dimension)
                    };
                    let mid = low.value.midpoint(high.value);
                    center_is_corner &= mid == low.value || mid == high.value;
                    if low.value < high.value {
                        axes.push((at, low.to_string(), high.to_string()));
                    }
                    Quantity::new(mid, low.dimension).to_string()
                }
            };
            center.push((name.clone(), value));
        }
        Self {
            region,
            center,
            midpoint_pending: axes.is_empty() || !center_is_corner,
            corner: (!axes.is_empty()).then(|| vec![false; axes.len()]),
            axes,
        }
    }
}

impl Iterator for Samples<'_> {
    type Item = (Assignment, Assignment);

    fn next(&mut self) -> Option<Self::Item> {
        if self.midpoint_pending {
            self.midpoint_pending = false;
            return Some(self.assignment(self.center.clone()));
        }
        let bits = self.corner.as_ref()?;
        let mut shown = self.center.clone();
        for (bit, (at, low, high)) in bits.iter().zip(&self.axes) {
            shown[*at].1.clone_from(if *bit { high } else { low });
        }
        self.advance();
        Some(self.assignment(shown))
    }
}

impl Samples<'_> {
    fn advance(&mut self) {
        if let Some(bits) = &mut self.corner {
            for bit in bits {
                *bit = !*bit;
                if *bit {
                    return;
                }
            }
        }
        self.corner = None;
    }

    fn assignment(&self, shown: Assignment) -> (Assignment, Assignment) {
        // Omit fixed files from the overrides so paths stay relative to the model.
        let sizes = shown
            .iter()
            .zip(self.region)
            .filter(|(_, (_, axis))| !matches!(axis, InputDomain::Fixed(_)))
            .map(|(size, _)| size.clone())
            .collect();
        (shown, sizes)
    }
}
