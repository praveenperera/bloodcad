//! Clearance certificates for continuous rigid motion of faceted parts.
//!
//! The verifier uses only the claim's vertices and tracks and the supplied planes. It does
//! not call a geometry query or a search. See the motion certificates guide for the claim.

mod interval;
mod search;

use interval::I;

/// The motion of one part per unit of the drive.
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Track {
    /// No motion.
    Still,
    /// Translation along the given vector, in mm per unit of the drive.
    Slide {
        /// Direction vector as stored by the model.
        direction: [f64; 3],
        /// Signed travel per unit of the drive.
        ratio: f64,
    },
    /// Rotation about a fixed axis.
    Turn {
        /// Any point on the axis, in mm.
        through: [f64; 3],
        /// Axis direction, normalized in the real-number claim.
        direction: [f64; 3],
        /// Signed degrees per unit of the drive.
        ratio: f64,
    },
}

/// The placement at drive zero and the track of one rigid part.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// The name in the motion.
    pub name: String,
    /// All facet vertices in mm. The proof separates their entire convex hull.
    pub vertices: Vec<[f64; 3]>,
    /// Where the part goes.
    pub track: Track,
}

/// A clearance claim over a closed drive range.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    /// Start and end in drive units. Either travel direction is valid.
    pub range: [f64; 2],
    /// Required distance in mm. Zero requires strict separation.
    pub gap: f64,
    /// All participating parts, in model order.
    pub parts: Vec<Part>,
}

/// A plane and conservative bounds checked over one closed subinterval.
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    /// Endpoints in ascending drive order.
    pub range: [f64; 2],
    /// The first part projects below the second along this normal.
    pub normal: [f64; 3],
    /// Lower bound on the projected separation at the midpoint, in mm times normal length.
    pub separation: f64,
    /// Upper bound on the loss in projected separation, in the same units.
    pub loss: f64,
}

/// Evidence for every unordered part pair, in lexicographic index order.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    /// The two indices into the claim's parts.
    pub parts: [usize; 2],
    /// Upper bounds in mm on both rotation radii. Zero for a slide or stationary part.
    pub radii: [f64; 2],
    /// Contiguous subintervals in ascending drive order.
    pub spans: Vec<Span>,
}

/// A self-contained motion claim and its evidence.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Certificate {
    /// The geometry, motion and gap to which the proof applies.
    pub claim: Claim,
    /// One proof per unordered pair.
    pub pairs: Vec<Pair>,
}

/// Limits on certificate search. These do not change what the verifier accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// Maximum number of subintervals examined across all pairs.
    pub max_intervals: usize,
    /// Maximum bisection depth per pair.
    pub max_depth: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_intervals: 4096,
            max_depth: 24,
        }
    }
}

/// Why a motion or a claim is outside the certified subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsupported {
    /// A part has more than one move or follows a sampled path.
    Track,
    /// The motion allows contact, joining or a press fit.
    Contact,
    /// A part has a substituted bent shape.
    Bent,
    /// The requirement concerns rest or climb.
    Claim,
    /// Too few parts, or input outside the verifier's numeric domain.
    Input,
}

impl std::fmt::Display for Unsupported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Track => "a part has compound moves or a sampled path",
            Self::Contact => "contact, joining and press fits are outside clearance certification",
            Self::Bent => "a part uses a substituted bent shape",
            Self::Claim => "rest and climb are outside clearance certification",
            Self::Input => "the motion has too few parts or is outside the numeric limits",
        })
    }
}

/// Why clearance was not established for a supported motion.
#[derive(Clone, Debug, PartialEq)]
pub enum NotClear {
    /// At this drive value the geometry engine found contact, overlap or insufficient gap.
    /// This is a diagnostic from the search, not a verified disproof.
    Sample {
        /// The part names.
        parts: [String; 2],
        /// The drive value.
        at: f64,
        /// A measured gap in mm, or none where separation could not be measured.
        gap: Option<f64>,
    },
    /// Search effort, time or arithmetic resolution ran out before proving coverage.
    Exhausted,
}

/// Outcome of the opt-in search.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// The independent verifier accepted the certificate.
    Holds(Certificate),
    /// No clearance certificate was established.
    NotClear(NotClear),
    /// The request is outside this certificate format.
    Unsupported(Unsupported),
}

/// Verifies a certificate against the exact numbers in its embedded claim.
///
/// The caller compares that claim with the intended parts, tracks, range and clearance.
/// Each part is interpreted as the convex hull of the listed vertices. This function does
/// not judge mesh provenance, topology or agreement with another model.
pub fn verify(certificate: &Certificate) -> bool {
    verify_with(certificate, || true)
}

fn verify_with(certificate: &Certificate, keep_going: impl Fn() -> bool) -> bool {
    let claim = &certificate.claim;
    let Some(prepared) = prepare(claim) else {
        return false;
    };
    let [start, end] = ordered(claim.range);
    let mut proofs = certificate.pairs.iter();
    for indices in pairs(claim.parts.len()) {
        let Some(proof) = proofs.next() else {
            return false;
        };
        let parts = indices.map(|i| &prepared[i]);
        if proof.parts != indices || proof.radii != parts.map(|p| p.radius) {
            return false;
        }
        let mut next = start;
        for span in &proof.spans {
            let [lo, hi] = span.range;
            if !keep_going() || lo != next || !(hi > lo && hi <= end) {
                return false;
            }
            let poses = parts.map(|p| p.pose(lo.midpoint(hi)));
            let Some(bounds) = bounds(parts, poses, span.range, span.normal) else {
                return false;
            };
            if span.separation != bounds.separation
                || span.loss != bounds.loss
                || !bounds.proves(claim.gap)
            {
                return false;
            }
            next = hi;
        }
        if next != end {
            return false;
        }
    }
    proofs.next().is_none()
}

fn ordered([a, b]: [f64; 2]) -> [f64; 2] {
    [a.min(b), a.max(b)]
}

fn pairs(count: usize) -> impl Iterator<Item = [usize; 2]> {
    (0..count).flat_map(move |i| (i + 1..count).map(move |j| [i, j]))
}

const LIMIT: f64 = 1e6;
type Vector = [I; 3];

fn vector(v: [f64; 3]) -> Vector {
    v.map(I::of)
}

fn add(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| a[i] + b[i])
}

fn sub(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| a[i] - b[i])
}

fn scale(a: Vector, by: I) -> Vector {
    a.map(|x| x * by)
}

fn dot([a, b, c]: Vector, [x, y, z]: Vector) -> I {
    a * x + b * y + c * z
}

fn cross([a, b, c]: Vector, [x, y, z]: Vector) -> Vector {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}

fn direction(v: [f64; 3]) -> bool {
    v.iter().all(|x| x.abs() <= 1.0) && v.iter().any(|x| x.abs() >= 0.5)
}

struct Prepared<'a> {
    part: &'a Part,
    velocity: Vector,
    axis: Vector,
    radius: f64,
    angular_speed: I,
}

fn prepare(claim: &Claim) -> Option<Vec<Prepared<'_>>> {
    let [a, b] = claim.range;
    if a.abs() > LIMIT
        || b.abs() > LIMIT
        || !a.is_finite()
        || !b.is_finite()
        || a == b
        || !(0.0..=LIMIT).contains(&claim.gap)
        || claim.parts.len() < 2
    {
        return None;
    }
    let in_reach = |p: [f64; 3]| p.into_iter().all(|x| x.abs() <= LIMIT);
    let mut names = std::collections::BTreeSet::new();
    claim
        .parts
        .iter()
        .map(|part| {
            if !names.insert(&part.name)
                || part.vertices.is_empty()
                || !part.vertices.iter().copied().all(in_reach)
            {
                return None;
            }
            let mut prepared = Prepared {
                part,
                velocity: [I::ZERO; 3],
                axis: [I::ZERO; 3],
                radius: 0.0,
                angular_speed: I::ZERO,
            };
            match part.track {
                Track::Still => {}
                Track::Slide {
                    direction: d,
                    ratio,
                } if direction(d) && ratio.abs() <= LIMIT => {
                    prepared.velocity = scale(vector(d), I::of(ratio));
                }
                Track::Turn {
                    through,
                    direction: d,
                    ratio,
                } if in_reach(through) && direction(d) && ratio.abs() <= LIMIT => {
                    let d = vector(d);
                    let length = I::norm(d);
                    prepared.axis = d.map(|x| x / length);
                    prepared.radius = part
                        .vertices
                        .iter()
                        .map(|&p| {
                            let off = sub(vector(p), vector(through));
                            I::norm(cross(prepared.axis, off)).1
                        })
                        .fold(0.0, f64::max);
                    prepared.angular_speed = I::of(ratio.abs()).radians();
                }
                _ => return None,
            }
            Some(prepared)
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Pose {
    Still,
    Slide(Vector),
    Turn {
        through: Vector,
        axis: Vector,
        sin: I,
        cos: I,
    },
}

impl Prepared<'_> {
    fn pose(&self, at: f64) -> Pose {
        match self.part.track {
            Track::Still => Pose::Still,
            Track::Slide { .. } => Pose::Slide(scale(self.velocity, I::of(at))),
            Track::Turn { through, ratio, .. } => {
                let degrees = I::of(at) * I::of(ratio);
                let quadrant = ((at * ratio) / 90.0).round();
                let (sin, cos) = degrees.sin_cos(quadrant);
                Pose::Turn {
                    through: vector(through),
                    axis: self.axis,
                    sin,
                    cos,
                }
            }
        }
    }
}

impl Pose {
    fn point(self, p: [f64; 3]) -> Vector {
        let p = vector(p);
        match self {
            Self::Still => p,
            Self::Slide(by) => add(p, by),
            Self::Turn {
                through,
                axis,
                sin,
                cos,
            } => {
                let off = sub(p, through);
                // Rodrigues' rotation of the offset from the axis.
                let along = scale(axis, dot(axis, off) * (I::ONE - cos));
                add(
                    through,
                    add(along, add(scale(off, cos), scale(cross(axis, off), sin))),
                )
            }
        }
    }
}

struct Bounds {
    separation: f64,
    loss: f64,
    normal_length: I,
}

impl Bounds {
    fn proves(&self, gap: f64) -> bool {
        let left = I::of(self.separation) - I::of(self.loss);
        left.0 > 0.0 && left.0 >= (I::of(gap) * self.normal_length).1
    }
}

fn bounds(
    [a, b]: [&Prepared<'_>; 2],
    [pose_a, pose_b]: [Pose; 2],
    [lo, hi]: [f64; 2],
    normal: [f64; 3],
) -> Option<Bounds> {
    if !direction(normal) {
        return None;
    }
    let n = vector(normal);
    let normal_length = I::norm(n);
    let top = a
        .part
        .vertices
        .iter()
        .map(|&p| dot(n, pose_a.point(p)).1)
        .fold(f64::NEG_INFINITY, f64::max);
    let bottom = b
        .part
        .vertices
        .iter()
        .map(|&p| dot(n, pose_b.point(p)).0)
        .fold(f64::INFINITY, f64::min);
    let separation = (I::of(bottom) - I::of(top)).0;
    let mid = I::of(lo.midpoint(hi));
    let half = (mid - I::of(lo)).1.max((I::of(hi) - mid).1);
    // Translation can only change this projection by its projected relative velocity.
    let slide = dot(n, sub(b.velocity, a.velocity)).abs();
    // Every vertex and every convex combination stays within the maximal radius.
    let spin = I::of(a.radius) * a.angular_speed + I::of(b.radius) * b.angular_speed;
    let loss = ((slide + spin * normal_length) * I::of(half)).1;
    (separation.is_finite() && loss.is_finite()).then_some(Bounds {
        separation,
        loss,
        normal_length,
    })
}
