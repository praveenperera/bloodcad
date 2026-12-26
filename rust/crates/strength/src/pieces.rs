//! What a question and a profile are made of, one piece after the other, so that a digest can cover them

use feruscad_kernel::{Direction, V3};
use feruscad_units::{Force, Length, Positive, Pressure, Time, Typed};

use crate::decide::Safety;
use crate::evidence::{
    Date, Endured, Known, LineWay, Meaning, Measurement, Outcome, PrintSettings, Property, Pulled,
    Reading, Source, Specimen, Spread, Temperature, Treated, Values, Water, WhoseData,
};
use crate::profile::{Product, Profile, ProfileKind};
use crate::question::{Ask, Lasts, Lines, Load, Place, Service, Supports};
use crate::warning::{EditionsDiffer, OldAndNew, Warning};

/// Takes in pieces one after the other, such as a digest does
pub trait Pieces {
    /// A text, with its length first
    fn text(&mut self, text: &str);
    /// A whole number, such as the length of a list
    fn count(&mut self, n: usize);
    /// Any other number, by its bits
    fn number(&mut self, x: f64);
}

/// A value that names all it is made of
///
/// No two values that differ give the same pieces, and the pieces stay the same when only the code changes.
/// So an implementation takes the value apart without `..`, and gives each case a name of its own
pub trait InPieces {
    /// Names every piece in a fixed order
    fn in_pieces(&self, to: &mut dyn Pieces);
}

/// All of these one after the other
fn all(to: &mut dyn Pieces, values: &[&dyn InPieces]) {
    for value in values {
        value.in_pieces(to);
    }
}

/// A case by its name, and then what it holds
fn case(to: &mut dyn Pieces, name: &str, values: &[&dyn InPieces]) {
    to.text(name);
    all(to, values);
}

impl InPieces for String {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.text(self);
    }
}

impl InPieces for f64 {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.number(*self);
    }
}

impl InPieces for V3 {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        let Self { x, y, z } = self;
        all(to, &[x, y, z]);
    }
}

impl InPieces for Direction {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        self.vector().in_pieces(to);
    }
}

impl InPieces for Length {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.number(self.in_mm());
    }
}

impl InPieces for Force {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.number(self.in_newtons());
    }
}

impl InPieces for Pressure {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.number(self.in_mpa());
    }
}

impl InPieces for Time {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.number(self.in_seconds());
    }
}

impl<Q: Typed + InPieces> InPieces for Positive<Q> {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        self.get().in_pieces(to);
    }
}

impl<T: InPieces> InPieces for Vec<T> {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.count(self.len());
        self.iter().for_each(|value| value.in_pieces(to));
    }
}

impl<T: InPieces> InPieces for Option<T> {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.count(self.iter().len());
        self.iter().for_each(|value| value.in_pieces(to));
    }
}

impl<A: InPieces, B: InPieces> InPieces for (A, B) {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        let (a, b) = self;
        all(to, &[a, b]);
    }
}

impl<T: InPieces> InPieces for Known<T> {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        match self {
            Self::Is(what) => case(to, "is", &[what]),
            Self::NotSaid => to.text("not said"),
        }
    }
}

impl InPieces for Temperature {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.number(self.in_celsius());
    }
}

impl InPieces for Safety {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.number(self.times());
    }
}

impl InPieces for Place {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        match self {
            Self::Around { at, wide } => case(to, "around", &[at, wide]),
            Self::Face { at } => case(to, "face", &[at]),
        }
    }
}

impl InPieces for Load {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        let Self { force, toward, on } = self;
        all(to, &[force, toward, on]);
    }
}

impl InPieces for Ask {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        match self {
            Self::Carries(loads) => case(to, "carries", &[loads]),
            Self::Opens {
                by,
                toward,
                at,
                against,
            } => case(to, "opens", &[by, toward, at, against]),
        }
    }
}

impl InPieces for Supports {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        let Self { held, against } = self;
        all(to, &[held, against]);
    }
}

impl InPieces for Lasts {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        match self {
            Self::Moment => to.text("a moment"),
            Self::For(time) => case(to, "for", &[time]),
        }
    }
}

impl InPieces for Service {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        let Self {
            lasts,
            warmest,
            water,
            treated,
            way,
        } = self;
        all(to, &[lasts, warmest, water, treated, way]);
    }
}

impl InPieces for Lines {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.text(match self {
            Self::Crossed => "crossed",
            Self::OneWay => "one way",
        });
    }
}

impl InPieces for Water {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.text(match self {
            Self::Dry => "dry",
            Self::Damp => "damp",
        });
    }
}

impl InPieces for Treated {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        match self {
            Self::No => to.text("no"),
            Self::Was(how) => case(to, "was", &[how]),
        }
    }
}

impl InPieces for PrintSettings {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        let Self {
            filled_percent,
            nozzle,
            bed,
            speed,
            layer,
            fan,
            walls,
        } = self;
        let filled = filled_percent.said().map(|&percent| f64::from(percent));
        all(to, &[&filled, nozzle, bed, speed, layer, fan, walls]);
    }
}

impl InPieces for Date {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        // such as 2026-07-04
        to.text(&self.to_string());
    }
}

impl InPieces for Reading {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        match self {
            Self::On(day) => case(to, "on", &[day]),
            Self::NotFound(day) => case(to, "not found", &[day]),
            Self::NotCompared => to.text("not compared"),
        }
    }
}

impl InPieces for Source {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        let Self {
            document,
            place,
            revision,
            read,
        } = self;
        all(to, &[document, place, revision, read]);
    }
}

impl InPieces for Meaning {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.text(match self {
            Self::StandardDeviation => "standard deviation",
            Self::StandardError => "standard error",
            Self::HalfRange => "half of the range",
            Self::Confidence95 => "95 % confidence",
        });
    }
}

impl InPieces for Spread<Pressure> {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        all(to, &[&self.by(), self.means()]);
    }
}

impl InPieces for Values<Pressure> {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        match self {
            Self::Average {
                of,
                spread,
                weakest,
            } => case(to, "average", &[of, spread, weakest]),
            Self::Each(bars) => case(to, "each", &[bars]),
            Self::Unnamed(one) => case(to, "unnamed", &[one]),
        }
    }
}

impl InPieces for LineWay {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.text(match self {
            Self::Along => "along",
            Self::Crossed => "crossed",
            Self::Square => "square",
        });
    }
}

impl InPieces for Pulled {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        match self {
            Self::InLayers(lines) => case(to, "in layers", &[lines]),
            Self::AcrossLayers => to.text("across layers"),
            Self::NotSaid => to.text("not said"),
        }
    }
}

impl InPieces for Specimen {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        match self {
            Self::Printed(settings) => case(to, "printed", &[settings]),
            Self::Molded => to.text("molded"),
            Self::Bulk => to.text("bulk"),
        }
    }
}

impl InPieces for Outcome {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        to.text(match self {
            Self::Held => "held",
            Self::Broke => "broke",
        });
    }
}

impl InPieces for Endured {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        let Self {
            stress,
            time,
            outcome,
        } = self;
        all(to, &[stress, time, outcome]);
    }
}

impl InPieces for Property {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        match self {
            Self::Strength(pulled, values) => case(to, "strength", &[pulled, values]),
            Self::Stiffness(pulled, values) => case(to, "stiffness", &[pulled, values]),
            Self::BendingStrength(pulled, values) => {
                case(to, "bending strength", &[pulled, values]);
            }
            Self::BendingStiffness(pulled, values) => {
                case(to, "bending stiffness", &[pulled, values]);
            }
            Self::Endured(pulled, endured) => case(to, "endured", &[pulled, endured]),
        }
    }
}

impl InPieces for WhoseData {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        match self {
            Self::TheLine { grade, revision } => case(to, "the line", &[grade, revision]),
            Self::ThisLine {
                variant,
                grade,
                revision,
            } => case(to, "this line", &[variant, grade, revision]),
            Self::Another(name) => case(to, "another", &[name]),
        }
    }
}

impl InPieces for Measurement {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        let Self {
            property,
            source,
            of,
            specimen,
            method,
            conditioning,
            treated,
            water,
            temperature,
            bars,
        } = self;
        let bars = bars.said().map(|&bars| f64::from(bars));
        all(
            to,
            &[
                property,
                source,
                of,
                specimen,
                method,
                conditioning,
                treated,
                water,
                temperature,
                &bars,
            ],
        );
    }
}

impl InPieces for Product {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        let Self {
            maker,
            line,
            grade,
            variant,
            sku,
            revision,
        } = self;
        all(to, &[maker, line, grade, variant, sku, revision]);
    }
}

impl InPieces for ProfileKind {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        match self {
            Self::Published(product) => case(to, "published", &[product]),
            Self::Users(product) => case(to, "of the user", &[product]),
            Self::Generic(name) => case(to, "generic", &[name]),
        }
    }
}

impl InPieces for EditionsDiffer {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        let Self { what, now, others } = self;
        all(to, &[what, now, others]);
    }
}

impl InPieces for OldAndNew {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        let Self { pulled, old, new } = self;
        all(to, &[pulled, old, new]);
    }
}

impl InPieces for Warning {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        match self {
            Self::Replaced {
                name,
                by,
                place,
                strengths,
            } => case(to, "replaced", &[name, by, place, strengths]),
            Self::OtherMeltIndex {
                now,
                other,
                edition,
                place,
            } => case(to, "other melt index", &[now, other, edition, place]),
            Self::EditionsDiffer(all) => case(to, "editions differ", &[all]),
        }
    }
}

impl InPieces for Profile {
    fn in_pieces(&self, to: &mut dyn Pieces) {
        let Self {
            id,
            kind,
            measurements,
            takes_water,
            warnings,
        } = self;
        all(to, &[id, kind, measurements, takes_water, warnings]);
    }
}
