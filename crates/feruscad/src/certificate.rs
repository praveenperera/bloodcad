//! Proofs about the gaps and contacts of a finished object that another program can check again
//!
//! Nothing here runs unless somebody asks for a certificate. The search may take any shortcut, as it
//! has no say in what is certified: each claim is proven again from the text of the certificate and
//! the bytes of the files, by `feruscad-check`, which shares no code with this. Only what passes there
//! becomes a [`Certificate`]

mod format;
mod hull;
mod search;
mod shape;
mod way_out;

use std::fmt;
use std::sync::Arc;

use feruscad_check::{self as check, ClaimVerdict, Limits, PartFiles};
use feruscad_kernel::{V3, in_parallel, outside_budget};
use feruscad_units::{Clearance, Length};

use self::format::Entry;
use self::search::{Counter, Found, Proof, search};
use self::shape::Shape;
use crate::fault::{Fault, FaultCode, Result};
use crate::item::PartItem;
use crate::name::Name;
use crate::piece::{AssemblyPiece, Piece, PieceSet};
use crate::point::Point3;
use crate::print::Pose;
use crate::printer::Printer;
use crate::report::{Report, Subject};
use crate::require::{FitRule, PartFit};
use crate::text::point_text;
use crate::verify::{Refused, Verified};

/// How deep parts may be in each other and still only touch, in mm, as in the check for overlaps
const DEEPEST: f64 = 0.001;

/// What a certificate can say about two parts where they go in the finished object
///
/// Parts have the names of the files, so a piece of a split part is one of its own
#[derive(Clone, Debug, PartialEq)]
pub enum Claim {
    /// The two are nowhere closer than the gap
    Clearance {
        /// The first part of the fit
        first: Name,
        /// The other one
        second: Name,
        /// How the second part is moved before the gap is measured
        second_moved: Point3,
        /// The least gap that the fit allows
        min_gap: Clearance,
    },
    /// The two share no material, or are at most 0.001 mm deep in each other, as parts are that rest
    /// on each other: moving the second part by no more than that sets it free
    NoOverlap {
        /// One part
        first: Name,
        /// The other one
        second: Name,
    },
    /// The same, and somewhere the two are no farther from each other than the gap
    Contact {
        /// The part that rests
        first: Name,
        /// The one below it
        second: Name,
        /// The most that may be between them at their closest place
        max_gap: Length,
    },
}

impl Claim {
    /// The part that the claim names first
    pub fn first(&self) -> &Name {
        match self {
            Self::Clearance { first, .. }
            | Self::NoOverlap { first, .. }
            | Self::Contact { first, .. } => first,
        }
    }

    /// The other part, which is the one that moves in a witness
    pub fn second(&self) -> &Name {
        match self {
            Self::Clearance { second, .. }
            | Self::NoOverlap { second, .. }
            | Self::Contact { second, .. } => second,
        }
    }
}

impl fmt::Display for Claim {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Clearance {
                first,
                second,
                second_moved,
                min_gap,
            } => {
                write!(f, "{first} and {second} are at least {min_gap} apart")?;
                if *second_moved == Point3::ORIGIN {
                    return Ok(());
                }
                let by = point_text((*second_moved).into());
                write!(f, ", with {second} moved by {by}")
            }
            Self::NoOverlap { first, second } => {
                write!(
                    f,
                    "{first} and {second} share no material deeper than {DEEPEST}mm"
                )
            }
            Self::Contact {
                first,
                second,
                max_gap,
            } => write!(
                f,
                "{first} and {second} touch: at most {max_gap} apart, and no deeper than {DEEPEST}mm in each other"
            ),
        }
    }
}

/// A claim with a proof that `feruscad-check` has accepted. Nothing else makes one
#[derive(Clone, Debug, PartialEq)]
pub struct Certificate {
    claim: Claim,
    proof: Proof,
}

impl Certificate {
    /// What is certified
    pub fn claim(&self) -> &Claim {
        &self.claim
    }

    /// How many planes the proof has. A single one parts the two as a whole, and more of them each
    /// part some triangles of one from some of the other
    pub fn plane_count(&self) -> usize {
        let (Proof::Clearance { separation }
        | Proof::NoOverlap(search::Freed { separation, .. })
        | Proof::Contact {
            free: search::Freed { separation, .. },
            ..
        }) = &self.proof;
        match separation {
            way_out::Separation::Plane(_) => 1,
            way_out::Separation::Pieces { steps, .. } => {
                let planes = steps.iter();
                planes
                    .filter(|s| matches!(s, way_out::Step::Plane(_)))
                    .count()
            }
        }
    }
}

/// Why a claim does not hold, as something that anybody can look at
#[derive(Clone, Debug, PartialEq)]
pub enum PenetrationWitness {
    /// A ball that is inside of both parts, so nothing less than its width frees them
    SharedBall {
        /// Its middle in the finished object
        center: Point3,
        /// Half of its width
        radius: Length,
    },
    /// A place on each part, closer to each other than the claim allows
    TooClose {
        /// On the first part
        first: Point3,
        /// On the second one, where the claim has it
        second: Point3,
    },
    /// The parts are farther from each other than a contact allows
    Apart,
}

/// A claim that does not hold, with a witness against it that `feruscad-check` has accepted
#[derive(Clone, Debug, PartialEq)]
pub struct Refutation {
    claim: Claim,
    counter: Counter,
}

impl Refutation {
    /// What does not hold
    pub fn claim(&self) -> &Claim {
        &self.claim
    }

    /// What shows it
    pub fn witness(&self) -> PenetrationWitness {
        match &self.counter {
            Counter::Shared(ball) => PenetrationWitness::SharedBall {
                center: ball.center.into(),
                radius: Length::mm(ball.radius),
            },
            Counter::Near(touch) => PenetrationWitness::TooClose {
                first: touch.first.at.into(),
                second: touch.second.at.into(),
            },
            Counter::Apart(_) => PenetrationWitness::Apart,
        }
    }
}

/// What nothing is certified about, and why
#[derive(Clone, Debug, PartialEq)]
pub struct Unsupported {
    /// What a claim would have been about
    pub about: Question,
    /// Why there is no answer
    pub reason: UnsupportedReason,
}

/// What a design asks for, and a certificate has no answer to
#[derive(Clone, Debug, PartialEq)]
pub enum Question {
    /// A claim that a certificate could have
    Claim(Claim),
    /// Another check, by the name of its answer in the report
    Check {
        /// As [`Answer::id`](crate::Answer::id) gives it, such as `motion:lid+base`
        id: String,
        /// The parts that it is about
        parts: Vec<Name>,
    },
}

impl Question {
    fn parts(&self) -> Vec<String> {
        match self {
            Self::Claim(claim) => vec![claim.first().to_string(), claim.second().to_string()],
            Self::Check { parts, .. } => parts.iter().map(Name::to_string).collect(),
        }
    }
}

impl fmt::Display for Question {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Claim(claim) => claim.fmt(f),
            Self::Check { id, .. } => f.write_str(id),
        }
    }
}

/// Why nothing is certified. None of these says that a claim is wrong
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum UnsupportedReason {
    /// No straight way was found that takes one part away from the other, as for the links of a
    /// chain or a pin that is caught on both ends
    NoStraightWay,
    /// The proof would have more pieces than a certificate may have
    TooManyPieces,
    /// The gap is so close to its limit that rounding decides
    TooClose,
    /// The parts press on each other, and a certificate has no claim for that
    Pressed,
    /// The fit is about one body of a part that prints in place, and files have no name for it
    BodyOfPart,
    /// The part has no files, so there is nothing that a claim could be about
    NoFiles,
    /// A check of another kind, such as one of parts that move
    OtherCheck,
    /// The time was over, or a step of the search failed
    Stopped(String),
    /// A witness was found, and `feruscad-check` did not accept it
    NotConfirmed(String),
}

impl UnsupportedReason {
    /// The name in the file
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NoStraightWay => "no_straight_way",
            Self::TooManyPieces => "too_many_pieces",
            Self::TooClose => "too_close",
            Self::Pressed => "pressed",
            Self::BodyOfPart => "body_of_part",
            Self::NoFiles => "no_files",
            Self::OtherCheck => "other_check",
            Self::Stopped(_) => "stopped",
            Self::NotConfirmed(_) => "not_confirmed",
        }
    }
}

impl fmt::Display for UnsupportedReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoStraightWay => f.write_str(
                "no straight way was found that takes one part away from the other, and only such pairs can be certified",
            ),
            Self::TooManyPieces => {
                f.write_str("the proof would have more pieces than a certificate may have")
            }
            Self::TooClose => {
                f.write_str("it is so close to its limit that rounding decides")
            }
            Self::Pressed => f.write_str("a certificate has no claim for parts that press on each other"),
            Self::BodyOfPart => {
                f.write_str("it is about one body of a part, and a certificate knows whole parts only")
            }
            Self::NoFiles => f.write_str("a part of it cannot be made, so it has no files"),
            Self::OtherCheck => f.write_str("a certificate has no claim for this check"),
            Self::Stopped(why) => write!(f, "the search ended early: {why}"),
            Self::NotConfirmed(why) => {
                write!(f, "feruscad-check did not accept the witness that was found: {why}")
            }
        }
    }
}

/// What came of one claim
///
/// Only the first kind says that something holds. The others cannot be taken for it, as each has a
/// type of its own
#[derive(Clone, Debug, PartialEq)]
pub enum CertificateOutcome {
    /// It holds, and anybody can check the proof
    Certified(Certificate),
    /// It does not hold, and anybody can check the witness
    Refuted(Refutation),
    /// Nobody knows from this certificate. The checks of the report may still tell
    Unsupported(Unsupported),
}

impl fmt::Display for CertificateOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Certified(own) => {
                let count = own.plane_count();
                let planes = if count == 1 { "plane" } else { "planes" };
                write!(f, "certified {}, by {count} {planes}", own.claim)
            }
            Self::Refuted(own) => {
                write!(f, "refuted {}: ", own.claim)?;
                match own.witness() {
                    PenetrationWitness::SharedBall { center, radius } => write!(
                        f,
                        "a ball {:.4} mm wide around {} is inside of both",
                        2.0 * radius.in_mm(),
                        point_text(center.into())
                    ),
                    PenetrationWitness::TooClose { first, second } => write!(
                        f,
                        "they are {:.4} mm apart at {}",
                        first.distance_to(second).in_mm(),
                        point_text(first.into())
                    ),
                    PenetrationWitness::Apart => f.write_str("they are farther apart"),
                }
            }
            Self::Unsupported(own) => {
                write!(f, "unsupported {}: {}", own.about, own.reason)
            }
        }
    }
}

/// How many claims there are of each outcome
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CertificateTally {
    /// Those that hold
    pub certified: usize,
    /// Those that do not
    pub refuted: usize,
    /// Those that nobody knows about
    pub unsupported: usize,
}

/// Everything that is certified about a design, and what is not
///
/// ```
/// use feruscad::{CertificateOutcome, Clearance, Design, Exceptions, Part, PartFit, Point3, Printer};
/// use feruscad::{Solid, mm};
///
/// # fn main() -> feruscad::Result<()> {
/// let block = |x: f64| {
///     let center = Point3::new(mm(x), mm(0.0), mm(5.0));
///     Solid::block(mm(10.0), mm(10.0), mm(10.0), center)
/// };
/// let (left, right) = (Part::new("left", &block(0.0)?)?, Part::new("right", &block(10.4)?)?);
/// let fit = PartFit::clearance(&left, &right, Clearance::new(mm(0.4))?)?;
/// let design = Design::new(&Printer::unmeasured(), vec![left, right], vec![fit], vec![])?;
/// let certificates = design.verify(&Exceptions::none())?.certificates()?;
/// for outcome in certificates.outcomes() {
///     assert!(matches!(outcome, CertificateOutcome::Certified(_)));
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct Certificates {
    outcomes: Vec<CertificateOutcome>,
    text: String,
}

impl Certificates {
    /// What came of each claim: every two parts first, then the fits, and then what a certificate has
    /// no claim for
    pub fn outcomes(&self) -> &[CertificateOutcome] {
        &self.outcomes
    }

    /// The text of the file that `feruscad-check certificate` takes, beside the folder of an export
    /// of the same design
    pub fn text(&self) -> &str {
        &self.text
    }

    /// How many claims there are of each outcome
    pub fn tally(&self) -> CertificateTally {
        let mut out = CertificateTally::default();
        for outcome in &self.outcomes {
            *match outcome {
                CertificateOutcome::Certified(_) => &mut out.certified,
                CertificateOutcome::Refuted(_) => &mut out.refuted,
                CertificateOutcome::Unsupported(_) => &mut out.unsupported,
            } += 1;
        }
        out
    }
}

/// A piece with the bytes of its files, and their triangles where they go
struct Filed<'a> {
    piece: &'a Piece,
    files: PartFiles,
    shape: Arc<Shape>,
}

impl<'a> Filed<'a> {
    fn new(entry: AssemblyPiece<'a>) -> Result<Self> {
        match entry {
            AssemblyPiece::Printed(piece) => {
                Self::from_bodies(piece, Pose::of(piece.assemble)?, &piece.file_bodies()?)
            }
            AssemblyPiece::Reference(one) => {
                Self::from_bodies(&one.piece, Pose::STILL, one.for_file()?.bodies())
            }
        }
    }

    fn from_bodies(piece: &'a Piece, pose: Pose, made: &[crate::print::Body]) -> Result<Self> {
        let triangles = made.iter().flat_map(|b| b.mesh().places());
        let triangles = triangles.map(|t| t.map(|p| pose.apply(p))).collect();
        let shape = Shape::new(triangles).ok_or_else(|| {
            Fault::new(
                FaultCode::BadMesh,
                format!("part {}", piece.name),
                "it has no triangles",
            )
        })?;
        Ok(Self {
            files: PartFiles {
                id: piece.name.to_string(),
                assembly_transform: pose.numbers(),
                bodies: made
                    .iter()
                    .map(|b| (b.id().to_owned(), b.mesh().to_stl()))
                    .collect(),
            },
            shape: Arc::new(shape),
            piece,
        })
    }
}

/// Something that the design asks for, before anybody looks for an answer
enum Asked {
    Claim(Claim),
    Unsupported(Unsupported),
}

impl Verified {
    /// Looks for a proof that no two parts overlap and that every fit has its gap or its contact
    ///
    /// This takes longer than all checks together for some designs, and changes nothing about them.
    /// The claims are about the triangles in the files, where each part goes in the finished object.
    /// What cannot be proven is [`CertificateOutcome::Unsupported`] and never counts as certified.
    /// A [`Budget`](crate::Budget) around the call ends the search. `docs/certificates.md` has more
    pub fn certificates(&self) -> Result<Certificates> {
        let design = self.design();
        let files = manifest(&self.set)
            .into_iter()
            .collect::<Result<Vec<_>>>()?;
        certify(
            &self.set,
            files,
            design.fits(),
            design.printer(),
            self.report(),
        )
    }
}

impl Refused {
    /// The same for a design that is refused, which has witnesses against what does not hold
    pub fn certificates(&self) -> Result<Certificates> {
        let design = &self.design;
        let set = design.piece_set();
        // a refused design can still give witnesses for the parts that have files
        let files = manifest(&set).into_iter().flatten().collect();
        certify(&set, files, design.fits(), design.printer(), &self.report)
    }
}

fn manifest(set: &PieceSet) -> Vec<Result<Filed<'_>>> {
    in_parallel(&set.assembly().collect::<Vec<_>>(), |entry| {
        Filed::new(*entry)
    })
}

fn certify(
    set: &PieceSet,
    filed: Vec<Filed<'_>>,
    fits: &[PartFit],
    printer: &Printer,
    report: &Report,
) -> Result<Certificates> {
    let fits: Vec<&PartFit> = fits.iter().chain(&set.fits).collect();
    let asked = questions(set, &fits, printer, report);
    let found = in_parallel(&asked, |one| match one {
        Asked::Claim(claim) => {
            let part = |name: &Name| filed.iter().find(|f| f.piece.name == *name);
            match (part(claim.first()), part(claim.second())) {
                (Some(first), Some(second)) => {
                    outcome(claim, search(claim, first, second, ways_off(claim, &fits)))
                }
                _ => without(claim, UnsupportedReason::NoFiles),
            }
        }
        Asked::Unsupported(own) => CertificateOutcome::Unsupported(own.clone()),
    });
    confirmed(&filed, found)
}

/// The ways by which the design takes the second part of a claim off, which are likely ways out
fn ways_off(claim: &Claim, fits: &[&PartFit]) -> Vec<V3> {
    let names = [claim.first(), claim.second()];
    let way = |fit: &&PartFit| {
        let FitRule::Clearance { pull, .. } = fit.rule else {
            return None;
        };
        let sides = fit.sides().map(|side| side.item().name());
        let pull = V3::from(pull);
        if [&sides[0], &sides[1]] == names {
            Some(pull)
        } else {
            ([&sides[1], &sides[0]] == names).then_some(-pull)
        }
    };
    fits.iter().filter_map(way).collect()
}

fn without(claim: &Claim, reason: UnsupportedReason) -> CertificateOutcome {
    CertificateOutcome::Unsupported(Unsupported {
        about: Question::Claim(claim.clone()),
        reason,
    })
}

fn outcome(claim: &Claim, found: Found) -> CertificateOutcome {
    let claim = claim.clone();
    match found {
        Found::For(proof) => CertificateOutcome::Certified(Certificate { claim, proof }),
        Found::Against(counter) => CertificateOutcome::Refuted(Refutation { claim, counter }),
        Found::Nothing(reason) => without(&claim, reason),
    }
}

/// Everything about the finished object that a design asks for: every two parts, each fit, and then
/// the checks that no claim is for
fn questions(set: &PieceSet, fits: &[&PartFit], printer: &Printer, report: &Report) -> Vec<Asked> {
    let is_press =
        |fit: &PartFit| matches!(fit.rule, FitRule::Press { .. } | FitRule::PressBy { .. });
    let pressed: Vec<[&PartItem; 2]> = fits
        .iter()
        .filter(|fit| is_press(fit))
        .map(|fit| fit.sides().map(|side| side.item()))
        .collect();
    let mut out = Vec::new();
    let printed = set.printed_pieces();
    for (i, a) in printed.iter().enumerate() {
        for b in &printed[i + 1..] {
            let pair = [&a.item, &b.item];
            // these may share material, and their fit is in the list below
            if !pressed
                .iter()
                .any(|p| *p == pair || *p == [pair[1], pair[0]])
            {
                out.push(Asked::Claim(Claim::NoOverlap {
                    first: a.name.clone(),
                    second: b.name.clone(),
                }));
            }
        }
    }
    out.extend(fits.iter().map(|fit| of_fit(fit, printer, set)));
    // a fit after a move says nothing about the pair in the finished object
    let all: Vec<_> = set.assembly().collect();
    for (i, entry) in all.iter().enumerate() {
        let AssemblyPiece::Reference(reference) = entry else {
            continue;
        };
        let b = &reference.piece;
        for a in all[..i].iter().map(|entry| entry.piece()) {
            let covered = fits.iter().any(|fit| {
                let sides = fit.sides().map(|side| side.item());
                (sides == [&a.item, &b.item] || sides == [&b.item, &a.item])
                    && !matches!(fit.rule, FitRule::Clearance { pull, .. } if pull != Point3::ORIGIN)
            });
            if !covered {
                out.push(Asked::Unsupported(Unsupported {
                    about: Question::Check {
                        id: format!("overlap:{}+{}", a.name, b.name),
                        parts: vec![a.name.clone(), b.name.clone()],
                    },
                    reason: UnsupportedReason::OtherCheck,
                }));
            }
        }
    }
    let others = report.answers.iter().filter(|a| is_other(a.subject));
    out.extend(others.map(|a| {
        Asked::Unsupported(Unsupported {
            about: Question::Check {
                id: a.id(),
                parts: a.parts.clone(),
            },
            reason: UnsupportedReason::OtherCheck,
        })
    }));
    out
}

/// Whether a check is about gaps or contacts in the finished object, and no claim is for it. What
/// lies on the bed and what one part is like by itself is another matter
fn is_other(subject: Subject) -> bool {
    matches!(
        subject,
        Subject::BodyGap
            | Subject::SideGap
            | Subject::Slide
            | Subject::Motion
            | Subject::Rest
            | Subject::Play
            | Subject::PlayClearance
            | Subject::AssemblyOrder
    )
}

fn of_fit(fit: &PartFit, printer: &Printer, set: &PieceSet) -> Asked {
    let [first, second] = fit.sides();
    let names = [first, second].map(|side| side.item().name());
    let unsupported = |reason| {
        let detail = fit.detail().map_or(String::new(), |d| format!("/{d}"));
        let id = format!(
            "{}:{}+{}{detail}",
            fit.subject().as_str(),
            names[0],
            names[1]
        );
        Asked::Unsupported(Unsupported {
            about: Question::Check {
                id,
                parts: names.to_vec(),
            },
            reason,
        })
    };
    if [first, second].iter().any(|side| side.inside().is_some()) {
        return unsupported(UnsupportedReason::BodyOfPart);
    }
    let [first, second] = names.clone();
    match fit.rule {
        FitRule::Clearance { pull, .. } => {
            let least = fit
                .limits(printer, fit.bias(printer, set.finished()))
                .and_then(|limits| {
                    let least = limits.map_or(0.0, |limits| limits.least());
                    Ok(Clearance::new(Length::mm(least))?)
                });
            match least {
                Ok(min_gap) => Asked::Claim(Claim::Clearance {
                    first,
                    second,
                    second_moved: pull,
                    min_gap,
                }),
                Err(why) => unsupported(UnsupportedReason::Stopped(why.reason.clone())),
            }
        }
        FitRule::RestsOn(options) => Asked::Claim(Claim::Contact {
            first,
            second,
            // a part that rests is off by rounding, so it is not asked to touch any closer
            max_gap: Length::mm(options.within.in_mm().max(DEEPEST)),
        }),
        FitRule::Press { .. } | FitRule::PressBy { .. } | FitRule::Seats => {
            unsupported(UnsupportedReason::Pressed)
        }
    }
}

/// Asks `feruscad-check` about every witness, and takes back what it does not accept
///
/// It gets the text that goes into the file and the bytes of the meshes, as somebody else would later
fn confirmed(filed: &[Filed<'_>], mut outcomes: Vec<CertificateOutcome>) -> Result<Certificates> {
    let text = |outcomes: &[CertificateOutcome]| {
        let entries: Vec<Entry> = outcomes.iter().map(entry).collect();
        format::text(filed, &entries)
    };
    let first = text(&outcomes)?;
    let files: Vec<PartFiles> = filed.iter().map(|f| f.files.clone()).collect();
    let judged = outside_budget(|| {
        check::Certificate::parse(first.as_bytes())
            .and_then(|own| own.judge(&files, &Limits::USUAL))
    });
    let mut is_same = true;
    let mut take_back = |own: &mut CertificateOutcome, reason: UnsupportedReason| {
        let claim = match own {
            CertificateOutcome::Certified(own) => &own.claim,
            CertificateOutcome::Refuted(own) => &own.claim,
            CertificateOutcome::Unsupported(_) => return,
        };
        *own = without(claim, reason);
        is_same = false;
    };
    match judged {
        Ok(Ok(report)) if report.faults.is_empty() && report.claims.len() == outcomes.len() => {
            for (own, claim) in outcomes.iter_mut().zip(&report.claims) {
                let is_accepted = match (&*own, &claim.verdict) {
                    (CertificateOutcome::Certified(_), ClaimVerdict::Certified)
                    | (CertificateOutcome::Refuted(_), ClaimVerdict::Refuted)
                    | (CertificateOutcome::Unsupported(_), _) => true,
                    (CertificateOutcome::Certified(_) | CertificateOutcome::Refuted(_), _) => false,
                };
                if !is_accepted {
                    let why = match &claim.verdict {
                        ClaimVerdict::Rejected(flaw) => flaw.to_string(),
                        other => format!("{other:?}"),
                    };
                    take_back(own, UnsupportedReason::NotConfirmed(why));
                }
            }
        }
        Ok(Ok(report)) => {
            let why = report.faults.join("; ");
            for own in &mut outcomes {
                take_back(own, UnsupportedReason::NotConfirmed(why.clone()));
            }
        }
        Ok(Err(why)) => {
            for own in &mut outcomes {
                take_back(own, UnsupportedReason::NotConfirmed(why.to_string()));
            }
        }
        Err(limit) => {
            for own in &mut outcomes {
                take_back(own, UnsupportedReason::Stopped(limit.to_string()));
            }
        }
    }
    let text = if is_same { first } else { text(&outcomes)? };
    Ok(Certificates { outcomes, text })
}

fn entry(outcome: &CertificateOutcome) -> Entry {
    match outcome {
        CertificateOutcome::Certified(own) => Entry::certified(&own.claim, &own.proof),
        CertificateOutcome::Refuted(own) => Entry::refuted(&own.claim, &own.counter),
        CertificateOutcome::Unsupported(own) => Entry::Unsupported {
            about: own.about.to_string(),
            parts: own.about.parts(),
            reason: own.reason.as_str(),
            text: own.reason.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Design, Exceptions, Part, Solid, mm};

    #[test]
    fn faults_in_the_report_take_back_certified_claims() {
        let part = |name, x| {
            let at = Point3::new(mm(x), mm(0.0), mm(5.0));
            let solid = Solid::block(mm(10.0), mm(10.0), mm(10.0), at).unwrap();
            Part::new(name, &solid).unwrap()
        };
        let parts = vec![part("a", 0.0), part("b", 20.0), part("c", 40.0)];
        let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap();
        let verified = design.verify(&Exceptions::none()).unwrap();
        let mut outcomes = verified.certificates().unwrap().outcomes;
        assert_eq!(outcomes.len(), 3);
        assert!(
            outcomes
                .iter()
                .all(|own| matches!(own, CertificateOutcome::Certified(_)))
        );

        // The remaining claim still holds, but the report will fault the missing pairs.
        outcomes.truncate(1);
        let filed: Vec<_> = verified
            .set
            .pieces
            .iter()
            .map(|piece| Filed::new(AssemblyPiece::Printed(piece)).unwrap())
            .collect();
        let certificates = confirmed(&filed, outcomes).unwrap();
        let [CertificateOutcome::Unsupported(own)] = certificates.outcomes() else {
            panic!("{:?}", certificates.outcomes());
        };
        let UnsupportedReason::NotConfirmed(why) = &own.reason else {
            panic!("{}", own.reason);
        };
        assert!(why.contains("nothing is said about"), "{why}");
    }
}
