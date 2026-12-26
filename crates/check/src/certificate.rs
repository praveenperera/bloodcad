//! Proves the claims of a certificate again, with nothing but the files and the witnesses in it
//!
//! Whoever wrote the certificate had to search for its planes, balls and places. Here nothing is
//! searched for. Each witness is put into the few comparisons that make it a proof, on every triangle
//! of both parts, and with bounds for all that the machine rounds. What cannot be proven that way is
//! rejected, also when it may be true

mod format;
mod interval;
mod placed;
mod separation;

use std::fmt;
use std::path::Path;

use rayon::prelude::*;
use rustc_hash::FxHashSet;

use crate::point::Point;
use crate::read::{Limits, PartList, PartsError, ReadError, bytes, digest, listed_bytes};
use crate::text::plain;
use format::{
    Ball, Certified, Closer, Entry, NoContact, OnTriangle, RawCertificate, RawKind, RawPart,
    Refuted, Touch,
};
use interval::{Interval, Spot};
use placed::{Placed, is_plain, place_of};
use separation::Start;

/// What the format is called in the file
const FORMAT: &str = "feruscad-certificate";

/// The only version there is
const VERSION: u64 = 1;

/// The deepest that parts may be in each other and still count as touching, in mm. A certificate
/// cannot ask for more, or one without any worth would pass
const DEEPEST: f64 = 0.001;

/// Why nothing can be said about a certificate
#[derive(Debug, thiserror::Error)]
pub enum CertificateError {
    /// A file of the folder or the certificate cannot be read
    #[error(transparent)]
    Read(#[from] ReadError),
    /// Not the fields of a certificate
    #[error("the certificate cannot be read: {0}")]
    Unfit(String),
    /// Another format, version or unit
    #[error("this is not a version {VERSION} certificate in mm")]
    Format,
    /// A place that bends the part
    #[error("{0} has a transform that is not a plain move and turn")]
    Transform(String),
    /// A surface with a hole in it
    #[error("{0} is not closed, so nothing is inside or outside of it")]
    Open(String),
    /// A part without a mesh
    #[error("{0} has no mesh")]
    NoBodies(String),
}

/// Which of the two parts of a claim something is about
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The one that the claim names first
    First,
    /// The other one, which moves
    Second,
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::First => "first",
            Self::Second => "second",
        })
    }
}

/// Why a witness does not prove its claim
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Flaw {
    /// A name that no part has, or the same one twice
    #[error("{0:?} is not another part of the certificate")]
    NoPart(String),
    /// A limit that no claim of this kind can have
    #[error("it asks for {0}, which proves nothing")]
    Worthless(String),
    /// A normal or a way of another length than 1
    #[error("a normal or a way is not 1 long")]
    NotUnit,
    /// The place of a plane is no number
    #[error("a plane has no place")]
    NoPlane,
    /// A corner that is not surely on its side of a plane
    #[error("a corner of the {0} part is not surely on its side of a plane")]
    Beyond(Side),
    /// A gap that is not surely as wide as claimed
    #[error("the gap along a plane is not surely as wide as claimed")]
    Narrow,
    /// The part runs back through a plane on its way
    #[error("the way out runs back through a plane")]
    WayBack,
    /// A triangle that no cell has
    #[error("triangle {1} of the {0} part is left out")]
    LeftOut(Side, usize),
    /// A triangle that is listed again
    #[error("triangle {1} of the {0} part is listed twice")]
    Repeated(Side, usize),
    /// A number that no triangle has
    #[error("the {0} part has no triangle {1}")]
    NoTriangle(Side, usize),
    /// A cut that leaves one half empty
    #[error("a cut at {0} is not inside of its cell")]
    BadCut(usize),
    /// Cells without a plane
    #[error("{0} cells have no plane")]
    CellsLeft(usize),
    /// Steps after the last cell
    #[error("there are steps after the last cell")]
    StepsLeft,
    /// The planes of this witness would visit too many triangle corners
    #[error("the separation witness visits too many triangle corners")]
    TooManyCorners,
    /// The move that frees the part is longer than the claimed depth
    #[error("the part is not surely free after so short a move")]
    TooDeep,
    /// Weights that give no place on a triangle
    #[error("the weights of a place are not those of one on a triangle")]
    BadWeights,
    /// The two places prove nothing about the claimed gap
    #[error("the two places do not prove it")]
    TooFar,
    /// The ball proves nothing about the claimed depth
    #[error("the ball is too small to prove it")]
    SmallBall,
    /// The ball is not surely inside
    #[error("the ball is not surely inside of the {0} part")]
    NotInside(Side),
}

/// What a certificate says about one claim, after a look at its witness
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaimVerdict {
    /// The claim holds, and the witness proves it
    Certified,
    /// The claim does not hold, and the witness proves that
    Refuted,
    /// Nothing is claimed, for the reason that the certificate gives
    Unsupported(String),
    /// The witness proves neither. The claim may be true or not
    Rejected(Flaw),
}

/// One claim of a certificate
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JudgedClaim {
    /// The claim in words
    pub claim: String,
    /// The parts that it is about
    pub parts: Vec<String>,
    /// What was found out about it
    pub verdict: ClaimVerdict,
}

impl fmt::Display for JudgedClaim {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let claim = &self.claim;
        match &self.verdict {
            ClaimVerdict::Certified => write!(f, "certified: {claim}"),
            ClaimVerdict::Refuted => write!(f, "refuted: {claim}"),
            ClaimVerdict::Unsupported(why) => write!(f, "unsupported: {claim}. {why}"),
            ClaimVerdict::Rejected(flaw) => write!(f, "rejected: {claim}. {flaw}"),
        }
    }
}

/// What was found out about a certificate
#[derive(Clone, Debug, Default)]
pub struct CertificateReport {
    /// Every claim in the order of the certificate
    pub claims: Vec<JudgedClaim>,
    /// What is wrong with the certificate as a whole, such as a mesh that is another one now
    pub faults: Vec<String>,
}

impl CertificateReport {
    /// Whether every claim is certified, for these files, with no pair of parts left out
    pub fn is_certified(&self) -> bool {
        let is_certified = |c: &JudgedClaim| c.verdict == ClaimVerdict::Certified;
        self.faults.is_empty() && self.claims.iter().all(is_certified)
    }

    /// How many claims are certified, refuted, unsupported and rejected
    pub fn counts(&self) -> [usize; 4] {
        let mut out = [0; 4];
        for claim in &self.claims {
            out[match claim.verdict {
                ClaimVerdict::Certified => 0,
                ClaimVerdict::Refuted => 1,
                ClaimVerdict::Unsupported(_) => 2,
                ClaimVerdict::Rejected(_) => 3,
            }] += 1;
        }
        out
    }
}

/// The files of one part, and where it goes in the finished object
#[derive(Clone, Debug)]
pub struct PartFiles {
    /// Its name
    pub id: String,
    /// Twelve numbers: where the x, y and z directions go, and the move
    pub assembly_transform: [f64; 12],
    /// The name of each body with the bytes of its binary STL file
    pub bodies: Vec<(String, Vec<u8>)>,
}

/// Proves a certificate again for a folder with a `parts.json`
///
/// An error means that a file cannot be read or holds no solid, and nothing is known then
pub fn check_certificate(
    folder: &Path,
    certificate: &Path,
    limits: &Limits,
) -> Result<CertificateReport, CertificateError> {
    let certificate = Certificate::parse(&bytes(certificate, limits)?)?;
    let list = PartList::read(folder, limits)?;
    if !list.is_known() {
        return Err(ReadError::from(PartsError::Format).into());
    }
    if list.parts.is_empty() {
        return Err(ReadError::from(PartsError::Empty).into());
    }
    let mut parts = Vec::new();
    for part in &list.parts {
        let files = part
            .files()
            .ok_or_else(|| ReadError::from(PartsError::NoBodies(part.id.clone())))?;
        let mut bodies = Vec::new();
        for body in files.all() {
            let data = listed_bytes(folder, &body.mesh, limits)?;
            if digest(&data) != body.sha256 {
                return Err(ReadError::from(PartsError::Changed(body.mesh.clone())).into());
            }
            bodies.push((body.id.clone(), data));
        }
        let transform = part.assembly_transform.as_slice().try_into();
        parts.push(PartFiles {
            id: part.id.clone(),
            assembly_transform: transform
                .map_err(|_| CertificateError::Transform(part.id.clone()))?,
            bodies,
        });
    }
    certificate.judge(&parts, limits)
}

/// A certificate as its file has it. Nothing in it is proven yet
#[derive(Clone, Debug)]
pub struct Certificate(RawCertificate);

impl Certificate {
    /// Reads the text of a certificate
    pub fn parse(data: &[u8]) -> Result<Self, CertificateError> {
        let unfit = |e: serde_json::Error| CertificateError::Unfit(e.to_string());
        // a later version may have other fields, so its version comes first
        let kind: RawKind = serde_json::from_slice(data).map_err(unfit)?;
        if kind.format != FORMAT || kind.version != VERSION || kind.unit != "mm" {
            return Err(CertificateError::Format);
        }
        Ok(Self(serde_json::from_slice(data).map_err(unfit)?))
    }

    /// Proves all of it again for these parts
    pub fn judge(
        &self,
        parts: &[PartFiles],
        limits: &Limits,
    ) -> Result<CertificateReport, CertificateError> {
        let mut left = *limits;
        let placed = parts.iter().map(|part| Placed::new(part, &mut left));
        let parts: Vec<Placed> = placed.collect::<Result<_, _>>()?;
        let mut faults = self.differences(&parts);
        if !faults.is_empty() {
            // claims about other files say nothing about these
            return Ok(CertificateReport {
                claims: Vec::new(),
                faults,
            });
        }
        let claims: Vec<JudgedClaim> = self
            .0
            .claims
            .par_iter()
            .map(|c| c.judge(&parts, limits.triangles))
            .collect();
        faults.extend(without_claim(&parts, &self.0.claims));
        Ok(CertificateReport { claims, faults })
    }

    /// What tells the parts of the certificate from those that are there
    fn differences(&self, parts: &[Placed]) -> Vec<String> {
        let mut out = Vec::new();
        for (at, own) in self.0.parts.iter().enumerate() {
            let id = &own.id;
            if self.0.parts[..at].iter().any(|p| p.id == *id) {
                out.push(format!("the certificate lists {id} twice"));
            }
            match parts.iter().find(|p| p.id == *id) {
                None => out.push(format!(
                    "the certificate has a part {id}, which is not there"
                )),
                Some(part) => out.extend(own.differences(part)),
            }
        }
        for (at, part) in parts.iter().enumerate() {
            if parts[..at].iter().any(|p| p.id == part.id) {
                out.push(format!("there are two parts {}", part.id));
            }
            if !self.0.parts.iter().any(|p| p.id == part.id) {
                out.push(format!(
                    "the certificate does not know the part {}",
                    part.id
                ));
            }
        }
        out
    }
}

impl RawPart {
    fn differences(&self, part: &Placed) -> Vec<String> {
        let id = &self.id;
        let mut out = Vec::new();
        if self.assembly_transform != part.transform {
            out.push(format!("the certificate is about another place of {id}"));
        }
        let is_same = self.bodies.len() == part.bodies.len()
            && self
                .bodies
                .iter()
                .zip(&part.bodies)
                .all(|(own, body)| own.id == body.id && own.sha256 == body.sha256);
        if !is_same {
            out.push(format!("the certificate is about another mesh of {id}"));
        }
        out
    }
}

/// Every two parts that no claim is about where they are. Leaving them out must not look like a proof
fn without_claim(parts: &[Placed], claims: &[Entry]) -> Vec<String> {
    let mut told: FxHashSet<[&str; 2]> = FxHashSet::default();
    for names in claims.iter().map(Entry::together) {
        for a in &names {
            told.extend(names.iter().map(|&b| [*a, b]));
        }
    }
    let mut out = Vec::new();
    for (i, a) in parts.iter().enumerate() {
        for b in &parts[i + 1..] {
            if !told.contains(&[a.id.as_str(), b.id.as_str()]) {
                out.push(format!("nothing is said about {} and {}", a.id, b.id));
            }
        }
    }
    out
}

/// Two different parts by their names
fn both<'a>(parts: &'a [Placed], first: &str, second: &str) -> Result<[&'a Placed; 2], Flaw> {
    let of = |name: &str| {
        let part = parts.iter().find(|p| p.id == name);
        part.ok_or_else(|| Flaw::NoPart(name.to_owned()))
    };
    let (a, b) = (of(first)?, of(second)?);
    if first == second {
        return Err(Flaw::NoPart(second.to_owned()));
    }
    Ok([a, b])
}

impl Entry {
    /// The parts whose places in the finished object it tells something about. A gap after a move says
    /// nothing about where they are without it
    fn together(&self) -> Vec<&str> {
        match self {
            Self::Certified(Certified::Clearance {
                second_moved_mm, ..
            })
            | Self::Refuted(Refuted::Clearance {
                second_moved_mm, ..
            }) if *second_moved_mm != [0.0; 3] => Vec::new(),
            Self::Certified(own) => own.told().1.into(),
            Self::Refuted(own) => own.told().1.into(),
            Self::Unsupported(own) => own.parts.iter().map(String::as_str).collect(),
        }
    }

    fn judge(&self, parts: &[Placed], triangle_limit: usize) -> JudgedClaim {
        let (claim, names, verdict) = match self {
            Self::Certified(own) => {
                let (claim, names) = own.told();
                (
                    claim,
                    names,
                    own.check(parts, triangle_limit).map(|()| true),
                )
            }
            Self::Refuted(own) => {
                let (claim, names) = own.told();
                (
                    claim,
                    names,
                    own.check(parts, triangle_limit).map(|()| false),
                )
            }
            Self::Unsupported(own) => {
                return JudgedClaim {
                    claim: own.about.clone(),
                    parts: own.parts.clone(),
                    verdict: ClaimVerdict::Unsupported(format!("{} ({})", own.text, own.reason)),
                };
            }
        };
        JudgedClaim {
            claim,
            parts: names.map(str::to_owned).into(),
            verdict: match verdict {
                Ok(true) => ClaimVerdict::Certified,
                Ok(false) => ClaimVerdict::Refuted,
                Err(flaw) => ClaimVerdict::Rejected(flaw),
            },
        }
    }
}

/// The words of a clearance
fn told_gap(first: &str, second: &str, moved: [f64; 3], gap: f64) -> String {
    let moved = if moved == [0.0; 3] {
        String::new()
    } else {
        format!(", with {second} moved by {}", moved.map(plain).join(", "))
    };
    format!(
        "{first} and {second} are at least {} mm apart{moved}",
        plain(gap)
    )
}

fn told_overlap(first: &str, second: &str, depth: f64) -> String {
    format!(
        "{first} and {second} are nowhere more than {} mm deep in each other",
        plain(depth)
    )
}

fn told_contact(first: &str, second: &str, gap: f64, depth: f64) -> String {
    format!(
        "{first} and {second} touch: at most {} mm apart, and at most {} mm deep in each other",
        plain(gap),
        plain(depth)
    )
}

impl Certified {
    fn told(&self) -> (String, [&str; 2]) {
        match self {
            Self::Clearance {
                first,
                second,
                second_moved_mm,
                min_gap_mm,
                ..
            } => (
                told_gap(first, second, *second_moved_mm, *min_gap_mm),
                [first, second],
            ),
            Self::NoOverlap {
                first,
                second,
                max_depth_mm,
                ..
            } => (told_overlap(first, second, *max_depth_mm), [first, second]),
            Self::Contact {
                first,
                second,
                max_gap_mm,
                max_depth_mm,
                ..
            } => (
                told_contact(first, second, *max_gap_mm, *max_depth_mm),
                [first, second],
            ),
        }
    }

    fn check(&self, parts: &[Placed], triangle_limit: usize) -> Result<(), Flaw> {
        match self {
            Self::Clearance {
                first,
                second,
                second_moved_mm,
                min_gap_mm,
                separation,
            } => {
                let [a, b] = both(parts, first, second)?;
                let start = Start {
                    moved: moved(*second_moved_mm)?,
                    freed_by: Interval::ZERO,
                    gap: gap_above_zero(*min_gap_mm)?,
                };
                separation::check(a, b, &start, separation, triangle_limit)
            }
            Self::NoOverlap {
                first,
                second,
                max_depth_mm,
                freed_by_mm,
                separation,
            } => {
                let [a, b] = both(parts, first, second)?;
                separation::check(
                    a,
                    b,
                    &freed(*freed_by_mm, *max_depth_mm)?,
                    separation,
                    triangle_limit,
                )
            }
            Self::Contact {
                first,
                second,
                max_gap_mm,
                max_depth_mm,
                freed_by_mm,
                separation,
                touch,
            } => {
                let [a, b] = both(parts, first, second)?;
                let most = limit(*max_gap_mm, "that gap at most")?;
                let apart = touch.apart(a, b, Spot::ORIGIN)?;
                if !most.square().is_surely_at_least(apart) {
                    return Err(Flaw::TooFar);
                }
                separation::check(
                    a,
                    b,
                    &freed(*freed_by_mm, *max_depth_mm)?,
                    separation,
                    triangle_limit,
                )
            }
        }
    }
}

impl Refuted {
    fn told(&self) -> (String, [&str; 2]) {
        match self {
            Self::Clearance {
                first,
                second,
                second_moved_mm,
                min_gap_mm,
                ..
            } => (
                told_gap(first, second, *second_moved_mm, *min_gap_mm),
                [first, second],
            ),
            Self::NoOverlap {
                first,
                second,
                max_depth_mm,
                ..
            } => (told_overlap(first, second, *max_depth_mm), [first, second]),
            Self::Contact {
                first,
                second,
                max_gap_mm,
                max_depth_mm,
                ..
            } => (
                told_contact(first, second, *max_gap_mm, *max_depth_mm),
                [first, second],
            ),
        }
    }

    fn check(&self, parts: &[Placed], triangle_limit: usize) -> Result<(), Flaw> {
        match self {
            Self::Clearance {
                first,
                second,
                second_moved_mm,
                min_gap_mm,
                witness,
            } => {
                let [a, b] = both(parts, first, second)?;
                let moved = moved(*second_moved_mm)?;
                let gap = gap_above_zero(*min_gap_mm)?;
                match witness {
                    Closer::Near { touch } => {
                        let short = gap.square() - touch.apart(a, b, moved)?;
                        let is_near = short.is_surely_positive();
                        is_near.then_some(()).ok_or(Flaw::TooFar)
                    }
                    Closer::Shared { ball } => ball.check(a, b, moved, Interval::ZERO),
                }
            }
            Self::NoOverlap {
                first,
                second,
                max_depth_mm,
                witness,
            } => {
                let [a, b] = both(parts, first, second)?;
                let depth = limit(*max_depth_mm, "that depth at most")?;
                witness.check(a, b, Spot::ORIGIN, depth)
            }
            Self::Contact {
                first,
                second,
                max_gap_mm,
                max_depth_mm,
                witness,
            } => {
                let [a, b] = both(parts, first, second)?;
                let gap = limit(*max_gap_mm, "that gap at most")?;
                let depth = limit(*max_depth_mm, "that depth at most")?;
                match witness {
                    // every bound there is rounded down, so a gap that passes is wider and not equal
                    NoContact::Apart { separation } => {
                        let start = Start {
                            moved: Spot::ORIGIN,
                            freed_by: Interval::ZERO,
                            gap,
                        };
                        separation::check(a, b, &start, separation, triangle_limit)
                    }
                    NoContact::Shared { ball } => ball.check(a, b, Spot::ORIGIN, depth),
                }
            }
        }
    }
}

fn worthless(what: &str, x: f64) -> Flaw {
    Flaw::Worthless(format!("{what} of {} mm", plain(x)))
}

/// A limit of 0 or more
fn limit(x: f64, what: &str) -> Result<Interval, Flaw> {
    if x >= 0.0 && is_plain(x) {
        Ok(Interval::exact(x))
    } else {
        Err(worthless(what, x))
    }
}

/// Contact is no clearance, so a gap of zero is none
fn gap_above_zero(x: f64) -> Result<Interval, Flaw> {
    if x > 0.0 && is_plain(x) {
        Ok(Interval::exact(x))
    } else {
        Err(worthless("a gap", x))
    }
}

fn moved(by: [f64; 3]) -> Result<Spot, Flaw> {
    let by = place_of(by).ok_or_else(|| Flaw::Worthless("a move without numbers".into()))?;
    Ok(Spot::exact(by))
}

/// How the second part starts when it may have to go a little way before it is free
fn freed(by: f64, most: f64) -> Result<Start, Flaw> {
    let depth = limit(most, "a depth")?;
    if most > DEEPEST {
        return Err(worthless("a depth", most));
    }
    // a way is not exactly 1 long
    let by = Interval::exact(by);
    let long = by * Interval::exact(1.0 + 1e-9);
    let is_short = by.low() >= 0.0 && (by == Interval::ZERO || depth.is_surely_at_least(long));
    if !is_short {
        return Err(Flaw::TooDeep);
    }
    Ok(Start {
        moved: Spot::ORIGIN,
        freed_by: by,
        gap: Interval::ZERO,
    })
}

impl Touch {
    /// The square of the distance between both places, with the second part moved
    fn apart(&self, a: &Placed, b: &Placed, moved: Spot) -> Result<Interval, Flaw> {
        let first = self.first.place(a, Side::First)?;
        let second = self.second.place(b, Side::Second)?;
        Ok((second + moved - first).square())
    }
}

impl OnTriangle {
    fn place(&self, part: &Placed, side: Side) -> Result<Spot, Flaw> {
        if self.triangle >= part.count() {
            return Err(Flaw::NoTriangle(side, self.triangle));
        }
        if !self.weights.iter().all(|&w| (0.0..=1.0).contains(&w)) {
            return Err(Flaw::BadWeights);
        }
        let weights = self.weights.map(Interval::exact);
        let all = weights[0] + weights[1] + weights[2];
        let corners = part.corners_of(self.triangle);
        let sum = (0..3).fold(Spot::ORIGIN, |sum, k| sum + corners[k].scaled(weights[k]));
        let part = |x: Interval| x.over(all).ok_or(Flaw::BadWeights);
        Ok(Spot {
            x: part(sum.x)?,
            y: part(sum.y)?,
            z: part(sum.z)?,
        })
    }
}

impl Ball {
    /// Whether the ball is in both parts, and wider than this
    ///
    /// Two balls of one size that are less than their width apart share material. So whoever moves
    /// one of the parts by less than the width does not free it
    fn check(&self, a: &Placed, b: &Placed, moved: Spot, depth: Interval) -> Result<(), Flaw> {
        let middle: Point = place_of(self.center_mm).ok_or(Flaw::SmallBall)?;
        let radius = Interval::exact(self.radius_mm);
        let is_wide = is_plain(self.radius_mm)
            && radius.is_surely_positive()
            && (radius + radius - depth).is_surely_positive();
        if !is_wide {
            return Err(Flaw::SmallBall);
        }
        let middle = Spot::exact(middle);
        for (part, middle, side) in [(a, middle, Side::First), (b, middle - moved, Side::Second)] {
            if !part.holds_ball(middle, radius) {
                return Err(Flaw::NotInside(side));
            }
        }
        Ok(())
    }
}
