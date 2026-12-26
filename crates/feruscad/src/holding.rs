//! Whether a part holds a load, as a requirement like any other
//!
//! The words of a question are those of [`strength`](crate::strength). What the design knows already
//! comes from there: the shape, which way is up in the print, and the filament

use feruscad_kernel::{self as kernel, v3};
use feruscad_strength::{
    Answer as Found, Ask, Assumption, Limit, Lines, Load, LoadCase, Place, Print, Safety, Service,
    Stacked, Stiffness, Supports,
};
use feruscad_units::{Force, Length, Positive, Pressure, Volume};

use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::inexact::volume_error;
use crate::part::Part;
use crate::piece::PieceSet;
use crate::place::Direction;
use crate::point::Point3;
use crate::report::{Answer, Basis, Limits, Subject, Verdict};

/// Measurements and gaps for the material used in a strength check
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct StrengthReport {
    /// Product name from the material profile
    pub filament: String,
    /// Changes of recipe or conflicting editions of a data sheet
    pub warnings: Vec<String>,
    /// Measurements with their sources
    pub evidence: Vec<String>,
    /// Missing measurements and limits of the model
    pub gaps: Vec<String>,
    /// Low and high stress estimates at the weakest place in MPa
    pub stress_mpa: Option<[f64; 2]>,
}

/// A place where something touches a part, in the coordinates in which the part is modeled
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch(Place);

impl Touch {
    /// The whole flat or round face at a point
    pub fn face(at: impl Into<Point3>) -> Self {
        Self(Place::Face {
            at: at.into().into(),
        })
    }

    /// The surface around a point, as wide as this, as far as it hangs together there
    pub fn around(at: impl Into<Point3>, wide: Length) -> Result<Self> {
        Ok(Self(Place::Around {
            at: at.into().into(),
            wide: Positive::new(wide)?,
        }))
    }
}

/// How the inside of a part prints. The slicer has to be set to the same
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inside {
    /// Lines around the outline of each layer
    pub walls: u32,
    /// How wide a line is
    pub line_width: Positive<Length>,
    /// How thick the full layers at the top and at the bottom are, each
    pub lids: Positive<Length>,
    /// The share of the rest that is plastic, above 0 and up to 1
    pub filled: f64,
    /// How the lines of full layers run
    pub lines: Lines,
}

/// What a part has to hold, and how it is used and printed
///
/// Nothing here has a default, except for the safety of 2, which every answer shows
#[derive(Clone, Debug, PartialEq)]
pub struct Holding {
    ask: Ask,
    supports: Supports,
    service: Service,
    inside: Inside,
    safety: Safety,
    most_move: Option<Positive<Length>>,
}

/// A complete load case, ready for the actual piece and its material
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StrengthRule {
    case: LoadCase,
    service: Service,
    safety: Safety,
    most_move: Option<Positive<Length>>,
}

impl Digested for StrengthRule {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            case,
            service,
            safety,
            most_move,
        } = self;
        d.pieces(&[case, service, safety, most_move]);
    }
}

impl Holding {
    fn new(ask: Ask, service: Service, inside: Inside) -> Self {
        Self {
            ask,
            supports: Supports::default(),
            service,
            inside,
            safety: Safety::USUAL,
            most_move: None,
        }
    }

    /// A force, spread evenly over the area of its places. 1 kg pulls with 9.81 N
    pub fn load(
        force: Force,
        toward: Direction,
        on: Vec<Touch>,
        service: Service,
        inside: Inside,
    ) -> Result<Self> {
        let none = Self::new(Ask::Carries(Vec::new()), service, inside);
        none.and_load(force, toward, on)
    }

    /// One more force at the same time
    pub fn and_load(mut self, force: Force, toward: Direction, on: Vec<Touch>) -> Result<Self> {
        let Ask::Carries(loads) = &mut self.ask else {
            return Err(refused("a part that is opened takes no load beside that"));
        };
        loads.push(Load {
            force: Positive::new(force)?,
            toward: toward.0,
            on: on.into_iter().map(|t| t.0).collect(),
        });
        Ok(self)
    }

    /// A part that is bent this far, as a clip that snaps in. Without a place that moves the other way
    /// something has to hold it
    pub fn opened(
        by: Length,
        toward: Direction,
        at: Touch,
        against: Option<Touch>,
        service: Service,
        inside: Inside,
    ) -> Result<Self> {
        let ask = Ask::Opens {
            by: Positive::new(by)?,
            toward: toward.0,
            at: at.0,
            against: against.map(|t| t.0),
        };
        Ok(Self::new(ask, service, inside))
    }

    /// The same with a place that does not move at all: what is screwed, glued or clamped
    #[must_use]
    pub fn held(mut self, at: Touch) -> Self {
        self.supports.held.push(at.0);
        self
    }

    /// The same with a place that lies on something stiff, which stops it and never pulls it back
    #[must_use]
    pub fn against(mut self, at: Touch) -> Self {
        self.supports.against.push(at.0);
        self
    }

    /// The same with another safety than 2, which is how many times its load the part has to take
    pub fn with_safety(self, times: f64) -> Result<Self> {
        let safety = Safety::new(times)
            .ok_or_else(|| refused(format!("a safety is a number from 1 on, and not {times}")))?;
        Ok(Self { safety, ..self })
    }

    /// The same with a limit for how far the load may move the part
    pub fn moving_at_most(self, far: Length) -> Result<Self> {
        let most_move = Some(Positive::new(far)?);
        Ok(Self { most_move, ..self })
    }

    pub(crate) fn bind(self, part: &Part) -> Result<StrengthRule> {
        part.printed("strength")?;
        let Inside {
            walls,
            line_width,
            lids,
            filled,
            lines,
        } = self.inside;
        let print = Print {
            stacked: Stacked::Unknown,
            lines,
            walls,
            line_width,
            lids,
            filled,
        };
        let case = LoadCase::new(self.ask, self.supports, print).map_err(|e| {
            Fault::new(
                FaultCode::BadOptions,
                format!("part {}", part.name()),
                e.to_string(),
            )
        })?;
        Ok(StrengthRule {
            case,
            service: self.service,
            safety: self.safety,
            most_move: self.most_move,
        })
    }
}

impl StrengthRule {
    pub(crate) fn judge(&self, part: &Part, set: &PieceSet) -> Answer {
        let not_covered =
            |text: String| Answer::new(Subject::Strength, Verdict::NotSupported, text);
        if !part.seams().is_empty() {
            return not_covered(
                "it is cut into pieces, and nothing tells what the joints hold".into(),
            );
        }
        let Some(piece) = set
            .printed_pieces()
            .iter()
            .find(|p| p.item.part() == part.name())
        else {
            return Answer::new(
                Subject::Strength,
                Verdict::NotClear,
                "no printed piece is available".into(),
            );
        };
        let [body] = piece.modeled.as_slice() else {
            return not_covered("nobody knows how well its bodies hold on to each other".into());
        };
        let filaments = body.filaments();
        let [filament] = filaments.as_slice() else {
            return not_covered(
                if filaments.is_empty() {
                    "no filament is chosen for it"
                } else {
                    "the model needs one filament throughout the part"
                }
                .into(),
            );
        };
        let Some(profile) = filament.profile() else {
            return not_covered(format!(
                "nothing says what \"{}\" takes. Give the filament a profile with `with_profile`",
                filament.name()
            ));
        };
        // the third row takes the printer's vertical direction back to model coordinates
        let turn = piece.options.print.0;
        let up = kernel::Direction::new(v3(turn.x.z, turn.y.z, turn.z.z));
        let stacked = up.map_or(Stacked::Unknown, Stacked::Along);
        let question = self
            .case
            .clone()
            .with_stacking(stacked)
            .on(&body.solid().0, self.service.clone(), profile)
            .with_safety(self.safety);
        let question = match self.most_move {
            Some(far) => question.moving_at_most(far),
            None => question,
        };
        let mut answer = told(&question.answer());
        // a wall that a grid made thicker than it is would hold on paper alone
        if volume_error(&piece.modeled) > Volume::ZERO && answer.verdict.is_holds() {
            answer.verdict = Verdict::NotClear;
            answer.text += ". A grid or fewer triangles rounded some of its faces, so walls may be \
                            thinner than they were judged";
        }
        answer
    }
}

fn refused(why: impl Into<String>) -> Fault {
    Fault::new(FaultCode::BadOptions, "holding", why)
}

fn told(found: &Found) -> Answer {
    let verdict = match found.verdict() {
        feruscad_strength::Verdict::Holds => Verdict::Holds(Basis::Sampled),
        feruscad_strength::Verdict::Fails => Verdict::Fails(Basis::Sampled),
        feruscad_strength::Verdict::NotClear => Verdict::NotClear,
        feruscad_strength::Verdict::NotSupported => Verdict::NotSupported,
    };
    let mut text = format!("in {}", found.profile());
    let mut out = Answer::new(Subject::Strength, verdict, String::new());
    if let Some(w) = found.weakest() {
        out.measured = Some(Pressure::mpa(w.stress.high()).into());
        // the share that it uses has the safety in it
        if w.uses.high() > 0.0 {
            let most = Pressure::mpa(w.stress.high() / w.uses.high());
            out.limits = Some(Limits::AtMost(most.into()));
        }
        out.place = Some(w.at.into());
        text = format!(
            "{text}, {:.1} to {:.1} MPa at the weakest place, where {} gives first",
            w.stress.low(),
            w.stress.high(),
            w.what
        );
    }
    if let Some(moves) = found.moves() {
        let [least, most] = moves.map(Length::in_mm);
        text += &format!(", and the load moves it by {least:.3} to {most:.3} mm");
    }
    // what a designer can change about it
    let is_edge = |a: &&Assumption| matches!(a, Assumption::EdgeAcrossNotMeasured { .. });
    if !verdict.is_holds()
        && let Some(edge) = found.assumptions().iter().find(is_edge)
    {
        text += &format!(". Note: {edge}");
    }
    let gaps: Vec<String> = found.gaps().iter().map(ToString::to_string).collect();
    for gap in &gaps {
        text += &format!(". {gap}");
    }
    let warnings: Vec<String> = found.warnings().iter().map(ToString::to_string).collect();
    for warning in &warnings {
        text += &format!(". Warning about the filament: {warning}");
    }
    let limits = found.limits().iter().flat_map(Limit::evidence);
    let stiffness = found.stiffness().into_iter().flat_map(Stiffness::evidence);
    let mut evidence = Vec::new();
    for m in limits.chain(stiffness).map(ToString::to_string) {
        if !evidence.contains(&m) {
            evidence.push(m);
        }
    }
    out.assumptions = found
        .assumptions()
        .iter()
        .map(ToString::to_string)
        .collect();
    out.strength = Some(Box::new(StrengthReport {
        filament: found.profile().to_string(),
        evidence,
        warnings,
        gaps,
        stress_mpa: found.weakest().map(|w| [w.stress.low(), w.stress.high()]),
    }));
    out.text = text;
    out
}
