//! The registry through which functions of the SDK become typed functions of the language
//!
//! The types of a call are read off the Rust function, so the two cannot disagree

use std::rc::Rc;

use feruscad::{
    Axis, BoreEnd, BoreStep, BoundMethod, Bounds3, Direction, DrawnWidth, DroppedPiece, EdgeShape,
    FastenerKind, Fault, FaultCode, FeatureKind, FewerTriangles, FileUnit, FilledHole, Fit, Follow,
    FrameBodies, GearHand, GearMesh, GivesWay, GripPrint, Gripped, Halves, Hand, Head, HoleEnd,
    HoleFit, Inlaid, InnerFacing, InnerSurface, Lapped, LatticeSurface, Legibility, LineEnds,
    MainBox, MeshFaults, MetricSize, Move, NemaFrame, NotProvenReason, OpenEnds, OutlineShape,
    PictureChannel, Plane, Point2, Point3, PrintEffect, PrintedFace, Printer, Projected,
    ReliefPrint, RepairReport, Repaired, RoundLetters, RoundRoom, ScaleSource, ShaftFlat, Skin,
    Solid, SpringEnds, StackEvidence, StackReport, StackShare, Summary, Surface, SurfaceSpot,
    TextAlign, TextRoom, TexturePrint, Textured, ThinParts, ToleranceOrigin, ToothPlane,
    ToothStress, TrainStress, Undercut, WallSide, WallWay, Walled, WholeSkin,
};
use feruscad_units::{
    Angle, Area, Density, Force, Length, Mass, Pressure, Time, Torque, Typed, Volume,
};

use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::hint::{hint_of, place_text, without_noise};
use crate::kinds::{AnyCode, Code, Element, Elements, Kind, KindId, Shared, Text, Variant};
use crate::lexer::MOST_INT;
use crate::machine::{Cause, Flow, GrowingList, Machine, Raised, Real, Wanted, halt};
use crate::place::{Place, alone, record};
use crate::sdk::{CutGrip, LaidTexture};
use crate::source::Span;
use crate::types::{Choice, Record, Type};

/// A Rust type that calls give
pub trait Given: Sized + 'static {
    /// What holds it while a model runs
    type Held: Kind;

    /// Its type in the language
    fn ty() -> Type;

    /// To what a model holds. What can grow without an end is paid for on the way
    fn to_held(self, machine: &mut Machine, span: Span) -> Flow<Self::Held>;
}

/// A Rust type that calls also take
pub trait Value: Given {
    /// From what a model holds. What can be long is paid for on the way
    fn from_held(held: Self::Held, machine: &mut Machine, span: Span) -> Flow<Self>;
}

/// What a function gives back: a value, or a `Result` of one
pub trait Outcome: 'static {
    /// What holds it
    type Held: Kind;

    /// Its type in the language
    fn ty() -> Type;

    /// To what a model holds
    fn held(self, machine: &mut Machine, span: Span) -> Flow<Self::Held>;
}

impl<T: Given> Outcome for T {
    type Held = T::Held;

    fn ty() -> Type {
        T::ty()
    }

    fn held(self, machine: &mut Machine, span: Span) -> Flow<T::Held> {
        self.to_held(machine, span)
    }
}

impl<T: Given> Outcome for Result<T, Fault> {
    type Held = Variant;

    fn ty() -> Type {
        T::ty().result()
    }

    fn held(self, machine: &mut Machine, span: Span) -> Flow<Variant> {
        match self {
            Ok(value) => Ok(Variant::of(Variant::OK, value.held(machine, span)?)),
            // a model cannot catch that its budget is used up
            Err(fault) if fault.code == FaultCode::OverBudget => {
                halt(raised_problem(&Raised::new(Cause::Step(fault), span)))
            }
            Err(fault) => Raised::new(Cause::Step(fault), span).into_value(
                Wanted::of(&T::ty()),
                machine,
                span,
            ),
        }
    }
}

/// A value, or a problem that ends the run at the call, as a place outside of a list does
pub struct OrEnd<T>(pub Result<T, Diagnostic>);

impl<T: Given> Outcome for OrEnd<T> {
    type Held = T::Held;

    fn ty() -> Type {
        T::ty()
    }

    fn held(self, machine: &mut Machine, span: Span) -> Flow<T::Held> {
        match self.0 {
            Ok(value) => value.held(machine, span),
            Err(problem) => halt(Diagnostic { span, ..problem }),
        }
    }
}

/// A fault as a problem at its call
pub fn raised_problem(raised: &Raised) -> Diagnostic {
    let mut problem = match raised.cause() {
        Cause::Own(reason) => Diagnostic::new(ErrorCode::Refused, raised.span, reason.letters()),
        Cause::Step(fault) => {
            let mut problem = Diagnostic::new(
                ErrorCode::Geometry,
                raised.span,
                without_noise(&raised.cause().to_string()),
            );
            problem.details.push(("code", fault.code.as_str().into()));
            let found = fault.measured.map(|found| found.to_string());
            let expected = fault.required.map(|required| required.to_string());
            let short = |text: &Option<String>| text.as_deref().map(without_noise);
            // two values that differ by noise alone have to look different
            let is_close = short(&found) == short(&expected);
            [problem.found, problem.expected] = if is_close {
                [found, expected]
            } else {
                [short(&found), short(&expected)]
            };
            let place = fault.place.map(place_text);
            problem.details.extend(place.map(|place| ("near", place)));
            problem.hint = hint_of(fault);
            problem
        }
    };
    for (function, call) in raised.calls.iter() {
        problem = problem.note(*call, format!("in `{function}`, called here"));
    }
    problem
}

macro_rules! typed {
    ($($ty:ident)*) => {$(
        impl Given for $ty {
            type Held = Real;
            fn ty() -> Type { Type::Quantity(<$ty as Typed>::DIMENSION) }
            fn to_held(self, _: &mut Machine, span: Span) -> Flow<Real> { Real::new(self.stored(), span) }
        }

        impl Value for $ty {
            fn from_held(held: Real, _: &mut Machine, _: Span) -> Flow<Self> { Ok(Self::from_stored(held.get())) }
        }
    )*};
}

typed! { Length Area Volume Angle Mass Time Force Pressure Density Torque }

macro_rules! as_it_is {
    ($($held:ty => $ty:expr;)*) => {$(
        impl Given for $held {
            type Held = $held;
            fn ty() -> Type { $ty }
            fn to_held(self, _: &mut Machine, _: Span) -> Flow<$held> { Ok(self) }
        }

        impl Value for $held {
            fn from_held(held: $held, _: &mut Machine, _: Span) -> Flow<Self> { Ok(held) }
        }
    )*};
}

as_it_is! {
    i64 => Type::Whole;
    bool => Type::Truth;
    () => Type::Nothing;
}

/// A plain number of the SDK
impl Given for f64 {
    type Held = Real;

    fn ty() -> Type {
        Type::NUMBER
    }

    fn to_held(self, _: &mut Machine, span: Span) -> Flow<Real> {
        Real::new(self, span)
    }
}

impl Value for f64 {
    fn from_held(held: Real, _: &mut Machine, _: Span) -> Flow<Self> {
        Ok(held.get())
    }
}

/// Letters of the SDK
impl Given for String {
    type Held = Text;

    fn ty() -> Type {
        Type::Text
    }

    fn to_held(self, machine: &mut Machine, span: Span) -> Flow<Text> {
        Text::new(machine, &self, span)
    }
}

/// A name that the SDK has a fixed list of
impl Given for &'static str {
    type Held = Text;

    fn ty() -> Type {
        Type::Text
    }

    fn to_held(self, machine: &mut Machine, span: Span) -> Flow<Text> {
        Text::new(machine, self, span)
    }
}

/// Why a stack is not proven, in words
impl Given for NotProvenReason {
    type Held = Text;

    fn ty() -> Type {
        Type::Text
    }

    fn to_held(self, machine: &mut Machine, span: Span) -> Flow<Text> {
        Text::new(machine, &self.to_string(), span)
    }
}

impl Value for String {
    fn from_held(held: Text, machine: &mut Machine, span: Span) -> Flow<Self> {
        held.read(machine, span).map(Self::from)
    }
}

macro_rules! points {
    ($($ty:ident [$($axis:ident)*] $count:literal;)*) => {$(
        impl Given for $ty {
            type Held = [Real; $count];
            fn ty() -> Type { Type::$ty }
            fn to_held(self, _: &mut Machine, span: Span) -> Flow<[Real; $count]> { Ok([$(Real::new(self.$axis.stored(), span)?),*]) }
        }

        impl Value for $ty {
            fn from_held([$($axis),*]: [Real; $count], _: &mut Machine, _: Span) -> Flow<Self> { Ok(Self::new($(Length::from_stored($axis.get())),*)) }
        }
    )*};
}

points! { Point2 [x y] 2; Point3 [x y z] 3; }

/// What went wrong, as a model tells faults apart
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhichFault {
    /// A step of the SDK gave nothing
    Step(FaultCode),
    /// The model refused something by itself
    Refused,
}

/// A choice of cases without fields
fn plain(name: &str, cases: impl IntoIterator<Item = String>) -> Rc<Choice> {
    let cases = cases
        .into_iter()
        .map(|case| Rc::new(Record::new(case.into(), Vec::new())));
    Rc::new(Choice {
        name: name.into(),
        cases: cases.collect(),
    })
}

/// The value of a case without fields
fn bare(tag: usize) -> Variant {
    Variant {
        tag,
        fields: Default::default(),
    }
}

// the codes come first in the order of the SDK, whose list is written with the codes themselves, and `Refused` is last
impl Given for WhichFault {
    type Held = Variant;

    fn ty() -> Type {
        thread_local! {
            static CHOICE: Rc<Choice> = {
                let steps = FaultCode::ALL.iter().map(|code| format!("{code:?}"));
                plain("FaultCode", steps.chain(["Refused".to_string()]))
            };
        }
        Type::Enum(CHOICE.with(Rc::clone))
    }

    fn to_held(self, _: &mut Machine, _: Span) -> Flow<Variant> {
        Ok(bare(match self {
            Self::Step(code) => {
                let place = FaultCode::ALL.iter().position(|own| *own == code);
                place.expect("the list of the SDK has all codes")
            }
            Self::Refused => FaultCode::ALL.len(),
        }))
    }
}

impl Value for WhichFault {
    fn from_held(held: Variant, _: &mut Machine, _: Span) -> Flow<Self> {
        let code = FaultCode::ALL.get(held.tag);
        Ok(code.map_or(Self::Refused, |code| Self::Step(*code)))
    }
}

// a plain enum of Rust is an enum of the language with the same cases, so a model can match on it. The match over the
// cases does not compile while one is missing here
macro_rules! closed {
    ($($ty:ident [$($case:ident),*];)*) => {$(
        impl Given for $ty {
            type Held = Variant;

            fn ty() -> Type {
                // one declaration for each run, as equal types are the same declaration
                thread_local! {
                    static CHOICE: Rc<Choice> = plain(stringify!($ty), [$(stringify!($case).to_string()),*]);
                }
                Type::Enum(CHOICE.with(Rc::clone))
            }

            fn to_held(self, _: &mut Machine, _: Span) -> Flow<Variant> {
                let case = match self {
                    $(Self::$case => stringify!($case),)*
                };
                let tag = [$(stringify!($case)),*].iter().position(|own| *own == case);
                Ok(bare(tag.expect("the list has all cases")))
            }
        }

        impl Value for $ty {
            fn from_held(held: Variant, _: &mut Machine, _: Span) -> Flow<Self> {
                Ok([$(Self::$case),*][held.tag])
            }
        }
    )*};
}

closed! {
    FileUnit [Micron, Millimeter, Centimeter, Inch, Foot, Meter];
    ScaleSource [File, Caller, Assumed];
    PictureChannel [Gray, Brightness, Red, Green, Blue];
    OpenEnds [None, Low, High, Both];
    BoreEnd [Level, Sloped, Uneven];
    LatticeSurface [Gyroid, SchwarzP, Diamond];
    ThinParts [Refuse, LeaveOut];
    InnerFacing [Outward, Unclear];
    LineEnds [Open, Ring];
    WallSide [Front, Back, Middle];
    FrameBodies [One, Several];
    GearHand [Right, Left];
    Hand [Right, Left];
    SpringEnds [Open, OpenGround, Closed, ClosedGround];
    ToothPlane [Normal, Transverse];
    GivesWay [RingTips, InnerFeet];
    Undercut [Refused, Allowed];
    PrintedFace [Up, Upright];
    Fit [Press, Snug, Sliding, Loose];
    PrintEffect [Outline, Layers, Hole, FirstLayer];
    BoundMethod [IntervalSum, TriangleInequality, SeparatingPlane];
    TextAlign [Left, Center, Right];
    RoundLetters [AsDrawn, Level];
    MetricSize [M2, M2_5, M3, M4, M5, M6, M8, M10];
    HoleFit [Fine, Medium, Coarse];
    FastenerKind [SocketHeadCap, ButtonHead, Countersunk, HexBolt];
    NemaFrame [Nema14, Nema17, Nema23];
}

/// An answer of the SDK that a model can look into, with a text for each of its parts
pub trait Open: Given {
    /// The name and the text of each case or field, in the order of its type
    const PARTS: &'static [(&'static str, &'static str)];
}

/// A field of a record: its type, and what gives its value
fn field<T: Given>(value: T, machine: &mut Machine, span: Span) -> Flow<(Type, AnyCode)> {
    let held = value.to_held(machine, span)?;
    Ok((T::ty(), Kind::any(Code::constant(held))))
}

/// A record that holds values in the order of its fields
macro_rules! record_of {
    ($machine:ident, $span:ident, $($value:expr),*) => {{
        let fields = vec![$(field($value, $machine, $span)?),*];
        record(fields).expect("each value has the kind of its type").run($machine)?
    }};
}

// the shape of a case in Rust serves to take it apart, so a field that the SDK adds does not compile until it is here
macro_rules! open_enums {
    ($($ty:ident { $($doc:literal $case:ident($($field:ident: $held:ty),*) [$($shape:tt)*];)* })*) => {$(
        impl Given for $ty {
            type Held = Variant;

            fn ty() -> Type {
                thread_local! {
                    static CHOICE: Rc<Choice> = Rc::new(Choice {
                        name: stringify!($ty).into(),
                        cases: vec![$(Rc::new(Record::new(stringify!($case).into(), vec![$((stringify!($field).into(), <$held as Given>::ty())),*]))),*],
                    });
                }
                Type::Enum(CHOICE.with(Rc::clone))
            }

            fn to_held(self, machine: &mut Machine, span: Span) -> Flow<Variant> {
                let (case, fields) = match self {
                    $($($shape)* => (stringify!($case), record_of!(machine, span, $($field),*)),)*
                };
                let tag = Self::PARTS.iter().position(|(own, _)| *own == case);
                Ok(Variant { tag: tag.expect("the list has all cases"), fields })
            }
        }

        impl Open for $ty {
            const PARTS: &'static [(&'static str, &'static str)] = &[$((stringify!($case), $doc)),*];
        }
    )*};
}

open_enums! {
    Follow {
        "it turns, counterclockwise as seen from the tip of the axis. `ratio` counts its turns for each turn of the first part, and below zero it turns the other way" Turn(around: Axis, ratio: f64) [Follow::Turn { around, ratio }];
        "it slides by so much for each whole turn of the first part" Slide(along: Direction, per_turn: Length) [Follow::Slide { along, per_turn }];
    }
    Surface {
        "a plane that faces away from the material" Flat(plane: Plane) [Surface::Flat(plane)];
        "a round wall. `hollow` means that the material lies around it, as in a hole"
            Cylinder(axis: Axis, radius: Length, hollow: bool) [Surface::Cylinder { axis, radius, hollow }];
        "the axis starts at the tip and runs into the cone. The angle is between the axis and the side"
            Cone(axis: Axis, half_angle: Angle, hollow: bool) [Surface::Cone { axis, half_angle, hollow }];
        "all points at one distance from the center"
            Sphere(center: Point3, radius: Length, hollow: bool) [Surface::Sphere { center, radius, hollow }];
        "a tube around a circle, with the radius of its middle line and that of the tube"
            Torus(axis: Axis, ring: Length, tube: Length, hollow: bool) [Surface::Torus { axis, ring, tube, hollow }];
        "a curve that is turned around an axis, such as the side of a vase" Turned(axis: Axis) [Surface::Turned { axis }];
        "any other shape" Free() [Surface::Free];
    }
    StackEvidence {
        "no combination of the tolerances gives a length outside of these two" Proven(worst_min: Length, worst_max: Length, method: BoundMethod) [StackEvidence::Proven { worst_min, worst_max, method, .. }];
        "the least and the most of the combinations that were tried. Others may give less or more"
            Sampled(observed_min: Length, observed_max: Length, corners_checked: usize, random_samples: usize, rss_sigma: Length, rss_3sigma: Length)
            [StackEvidence::Sampled { observed_min, observed_max, corners_checked, random_samples, rss_sigma, rss_3sigma, .. }];
        "nothing is known" NotProven(reason: NotProvenReason) [StackEvidence::NotProven { reason, .. }];
    }
    ToleranceOrigin {
        "the model gives it" Design() [ToleranceOrigin::Design];
        "somebody measured this value of the printer" Measured(setting: &'static str) [ToleranceOrigin::Measured { setting }];
        "nobody has measured this value of the printer, so it is a default" Default(setting: &'static str) [ToleranceOrigin::Default { setting }];
    }
    WallWay {
        "from the faces of the part, like all exact steps" Exact() [WallWay::Exact];
        "on a grid of cells of this size. No place on a new face is farther off than `error`. `left_out` says how far narrow parts that are missing reach, or zero"
            Grid(cell: Length, error: Length, left_out: Length) [WallWay::Grid { cell, error, left_out }];
    }
    RoundRoom {
        "all of what was asked for" Enough() [RoundRoom::Enough];
        "only up to this radius, and a place on the edge that stops it" Limited(radius: Length, at: Point3) [RoundRoom::Limited { radius, at }];
    }
    EdgeShape {
        "on one line" Straight(along: Direction) [EdgeShape::Straight { along }];
        "part of a circle, or a whole one"
            Round(center: Point3, axis: Direction, radius: Length, whole: bool) [EdgeShape::Round { center, axis, radius, whole }];
        "any other curve" Curved() [EdgeShape::Curved];
    }
    FeatureKind {
        "a round hole. `depth` runs from the mouth to the floor without its tip, or to the other side"
            Hole(radius: Length, depth: Length, mouth: HoleEnd, floor: HoleEnd) [FeatureKind::Hole { radius, depth, mouth, floor }];
        "a hole with two half circles as ends. `length` is all of it, and an `open` one leaves the part on one side"
            Slot(width: Length, length: Length, depth: Length, through: bool, open: bool) [FeatureKind::Slot { width, length, depth, through, open }];
        "another hole with upright walls" Pocket(shape: OutlineShape, depth: Length, through: bool) [FeatureKind::Pocket { shape, depth, through }];
        "a round pin, or a part that is round itself" Boss(radius: Length, height: Length) [FeatureKind::Boss { radius, height }];
        "another block with upright walls on a flat face" Post(shape: OutlineShape, height: Length) [FeatureKind::Post { shape, height }];
        "a rounded edge. An `inner` one fills a corner between two walls"
            Round(radius: Length, inner: bool, length: Length) [FeatureKind::Round { radius, inner, length }];
        "an edge that was cut off, `width` across. An `inner` one fills a corner"
            Chamfer(width: Length, inner: bool, length: Length) [FeatureKind::Chamfer { width, inner, length }];
        "the side of a cone from the radius `from` at its place to the other one"
            Cone(from: Length, to: Length, height: Length, around: Angle, hollow: bool) [FeatureKind::Cone { from, to, height, around, hollow }];
        "a ball or a part of one" Ball(radius: Length, hollow: bool) [FeatureKind::Ball { radius, hollow }];
        "a ring or a bent pipe, with the radius of its middle line and that of the tube"
            Ring(ring: Length, tube: Length, hollow: bool) [FeatureKind::Ring { ring, tube, hollow }];
        "a part of a cylinder that is neither a hole nor a rounded edge"
            Arc(radius: Length, angle: Angle, height: Length, hollow: bool) [FeatureKind::Arc { radius, angle, height, hollow }];
    }
    HoleEnd {
        "it opens there" Open() [HoleEnd::Open];
        "a flat step for the head of a cap screw" Counterbore(radius: Length, depth: Length) [HoleEnd::Counterbore { radius, depth }];
        "a cone for a flat head screw, with the radius at its mouth and its full angle"
            Countersink(radius: Length, angle: Angle) [HoleEnd::Countersink { radius, angle }];
        "a flat floor" Flat() [HoleEnd::Flat];
        "the tip that a drill leaves, with its full angle" Pointed(angle: Angle) [HoleEnd::Pointed { angle }];
        "a floor like the inside of a ball" Ball() [HoleEnd::Ball];
        "a step into a narrower hole on the same axis. It is `open` when a drill could leave through that one"
            Narrower(radius: Length, open: bool) [HoleEnd::Narrower { radius, open }];
        "closed by something else, such as a slope" Closed() [HoleEnd::Closed];
    }
    OutlineShape {
        "equal sides at equal angles, with the size from flat to flat" Regular(sides: usize, across: Length) [OutlineShape::Regular { sides, across }];
        "`width` is the shorter side" Rectangle(width: Length, length: Length) [OutlineShape::Rectangle { width, length }];
        "anything else with so many flat sides, and the box along its longest side"
            Other(sides: usize, width: Length, length: Length) [OutlineShape::Other { sides, width, length }];
    }
}

macro_rules! open_structs {
    ($($ty:ident { $($doc:literal $field:ident: $held:ty = $value:expr;)* })*) => {$(
        impl Given for $ty {
            type Held = crate::kinds::Record;

            fn ty() -> Type {
                thread_local! {
                    static RECORD: Rc<Record> = Rc::new(Record::new(stringify!($ty).into(), vec![$((stringify!($field).into(), <$held as Given>::ty())),*]));
                }
                Type::Struct(RECORD.with(Rc::clone))
            }

            fn to_held(self, machine: &mut Machine, span: Span) -> Flow<crate::kinds::Record> {
                $(let $field: $held = ($value)(&self);)*
                Ok(record_of!(machine, span, $($field),*))
            }
        }

        impl Open for $ty {
            const PARTS: &'static [(&'static str, &'static str)] = &[$((stringify!($field), $doc)),*];
        }
    )*};
}

open_structs! {
    Head {
        "the widest circle around it, to the sharp edge of a cone or the corners of a bolt" diameter: Length = |own: &Self| own.diameter;
        "how high it is. A countersunk screw has it inside of its length" height: Length = |own: &Self| own.height;
        "the size of the tool, across the flats of the socket or of the hexagon of a bolt" across_flats: Length = |own: &Self| own.across_flats;
        "the least size across the corners of a bolt" across_corners: Option<Length> = |own: &Self| own.across_corners;
        "the least depth of the hexagon socket" socket_depth: Option<Length> = |own: &Self| own.socket_depth;
    }
    StackReport {
        "the name of the stack" name: String = |own: &Self| own.name().to_string();
        "it is proven that no combination breaks a limit. Combinations that were only tried never make it true" holds: bool = |own: &Self| own.verdict().is_proven();
        "what that rests on" evidence: StackEvidence = |own: &Self| own.evidence();
        "the length as modeled" nominal: Option<Length> = |own: &Self| own.nominal();
        "no combination gives less. `None` if nothing is proven" worst_min: Option<Length> = |own: &Self| own.bound().map(|b| b.min);
        "no combination gives more. `None` if nothing is proven" worst_max: Option<Length> = |own: &Self| own.bound().map(|b| b.max);
        "three standard deviations, an estimate that proves nothing" rss_3sigma: Option<Length> = |own: &Self| own.statistics().map(|s| s.three_sigma);
        "what each tolerance adds" contributors: List<StackShare> = |own: &Self| List(own.shares().to_vec());
        "all of it in words, as a report has it" told: String = |own: &Self| own.to_string();
    }
    StackShare {
        "the name of the tolerance" name: String = |own: &Self| own.name.to_string();
        "the part that it is about" part: Option<String> = |own: &Self| own.part.as_ref().map(ToString::to_string);
        "the tolerance in words" tolerance: String = |own: &Self| own.tolerance.clone();
        "where its number comes from" origin: ToleranceOrigin = |own: &Self| own.origin;
        "the most that it takes from the length, zero or below" least: Length = |own: &Self| own.least;
        "the most that it adds" most: Length = |own: &Self| own.most;
        "its part of the whole worst range, from 0 to 1" share: f64 = |own: &Self| own.share;
        "its part of the variance, from 0 to 1" variance_share: f64 = |own: &Self| own.variance_share;
    }
    GearMesh {
        "where the second gear goes while the first stays, with a tooth in a space" place: Move = |own: &Self| own.place;
        "between both axes" center_distance: Length = |own: &Self| own.center_distance;
        "how many teeth touch on average. From 1.2 on the gears run evenly" contact: f64 = |own: &Self| own.contact;
        "how close the gears come to each other over a whole turn. Facets take up to 0.02 mm of it" gap: Length = |own: &Self| own.gap;
        "how far the second gear turns for one turn of the first. Below zero it turns the other way" ratio: f64 = |own: &Self| own.ratio;
    }
    ToothStress {
        "the stress at the foot of a tooth, as if one straight tooth took the whole load" bending: Pressure = |own: &Self| own.bending;
        "how much of it comes from the hollow at the foot, as a factor" concentration: f64 = |own: &Self| own.concentration;
    }
    TrainStress {
        "the gear in the middle" sun: ToothStress = |own: &Self| own.sun;
        "each planet" planet: ToothStress = |own: &Self| own.planet;
        "the ring" ring: ToothStress = |own: &Self| own.ring;
        "the gears have shifts, which the formula leaves out" ignores_shift: bool = |own: &Self| own.ignores_shift;
    }
    Lapped {
        "the piece behind the cut, with the tongue" back: Solid = |own: &Self| own.back.clone();
        "the piece in front of the cut, with the room for the tongue" front: Solid = |own: &Self| own.front.clone();
    }
    Walled {
        "the part" solid: Solid = |own: &Self| own.solid.clone();
        "how it was made, and how exact it is" way: WallWay = |own: &Self| own.way;
    }
    MeshFaults {
        "edges with a triangle on one side only, as around a hole" open_edges: usize = |own: &Self| own.open_edges;
        "edges with three or more triangles" crowded_edges: usize = |own: &Self| own.crowded_edges;
        "edges whose two triangles face opposite ways" turned_edges: usize = |own: &Self| own.turned_edges;
        "triangles that use a point twice" collapsed: usize = |own: &Self| own.collapsed;
    }
    Repaired {
        "the part, as sound as any other solid" solid: Solid = |own: &Self| own.solid.clone();
        "what was changed. Look at its `holes` and `dropped` before you go on" report: RepairReport = |own: &Self| own.report.clone();
    }
    RepairReport {
        "all of it in words, a line for each change" told: String = |own: &Self| own.to_string();
        "the mesh already was a sound solid" unchanged: bool = |own: &Self| own.is_unchanged();
        "how many points moved onto another one" welded: usize = |own: &Self| own.welded;
        "the farthest that one of them moved" farthest_move: Length = |own: &Self| own.farthest_move;
        "how many triangles came twice or had no area" removed: usize = |own: &Self| own.removed;
        "how many edges were cut in two at a point of the other side" split_edges: usize = |own: &Self| own.split_edges;
        "how many triangles were turned over" flipped: usize = |own: &Self| own.flipped;
        "the area of the face that `cut_at` left" cut: Option<Area> = |own: &Self| own.cut;
        "the holes that were closed. What stood on a missing face leaves no trace" holes: List<FilledHole> = |own: &Self| List(own.holes.clone());
        "the pieces that were left out" dropped: List<DroppedPiece> = |own: &Self| List(own.dropped.clone());
        "how many bodies ran into others and became one with them" joined: usize = |own: &Self| own.joined;
        "surfaces inside of the material that are filled, or that may be a hollow" inner: List<InnerSurface> = |own: &Self| List(own.inner.clone());
        "how much of the volume is a guess, for all holes, flaps and inner surfaces together" volume_doubt: Volume = |own: &Self| own.volume_doubt;
    }
    InnerSurface {
        "its middle" center: Point3 = |own: &Self| own.center;
        "what it encloses" volume: Volume = |own: &Self| own.volume;
        "whether it is a body, which is filled, or nothing tells" facing: InnerFacing = |own: &Self| own.facing;
    }
    Halves {
        "what lies on the side that the plane faces. `None` without material" front: Option<Solid> = |own: &Self| own.front.clone();
        "what lies on the other side" back: Option<Solid> = |own: &Self| own.back.clone();
    }
    FilledHole {
        "its middle" center: Point3 = |own: &Self| own.center;
        "the diagonal of the box around it" width: Length = |own: &Self| own.width;
        "the area of the cover" area: Area = |own: &Self| own.area;
        "how much the volume differs between the covers that fit, as an estimate" volume_doubt: Volume = |own: &Self| own.volume_doubt;
    }
    DroppedPiece {
        "its middle" center: Point3 = |own: &Self| own.center;
        "what it encloses, or could enclose if it is open" volume: Volume = |own: &Self| own.volume;
        "how many triangles it had" triangles: usize = |own: &Self| own.triangles;
    }
    FewerTriangles {
        "the new solid. Checks know how far its faces may be off" solid: Solid = |own: &Self| own.solid.clone();
        "how many triangles are gone" removed: usize = |own: &Self| own.removed;
        "no point of the new surface is farther than this from the old one, and the other way around" farthest: Length = |own: &Self| own.farthest;
    }
    SurfaceSpot {
        "the place" at: Point3 = |own: &Self| own.at;
        "the direction away from the front" front: Direction = |own: &Self| own.front;
    }
    Inlaid {
        "the part without the room for the inlay" body: Solid = |own: &Self| own.body.clone();
        "what fills the room, or all of it but the gap" inlay: Solid = |own: &Self| own.inlay.clone();
    }
    ReliefPrint {
        "at least two layers on a face that looks up, or half a line on an upright one" depth_shows: bool = |own: &Self| own.depth_shows;
        "what hangs in the air on an upright face sticks out by at most two lines" ledges_hold: bool = |own: &Self| own.ledges_hold;
    }
    GripPrint {
        "from the crests to the bottoms of the grooves, after a round line has rounded both" depth_left: Length = |own: &Self| own.depth_left;
        "how far the steepest flank leans out over the layers below it, from upright" overhang: Angle = |own: &Self| own.overhang;
        "at least half of the depth and 0.2 mm are left, and `overhang` is at most 45 degrees" holds: bool = |own: &Self| own.holds;
    }
    TexturePrint {
        "from the lowest to the highest point, after a round line has rounded them" depth_left: Length = |own: &Self| own.depth_left;
        "how much of the ups and downs is left, from 0 to 1" detail_left: f64 = |own: &Self| own.detail_left;
        "`depth_left` has at least two layers on a face that looks up, or half a line on an upright one" depth_shows: bool = |own: &Self| own.depth_shows;
        "how far the steepest flank leans out, from upright. Zero on a face that looks up" overhang: Angle = |own: &Self| own.overhang;
        "the depth shows, at least half of the detail is left, and `overhang` is at most 45 degrees" holds: bool = |own: &Self| own.holds;
    }
    DrawnWidth {
        "the diameter of the circle that fits between the edges" width: Length = |own: &Self| own.width;
        "its center" at: Point2 = |own: &Self| own.at;
    }
    Legibility {
        "every stroke is wide enough, and letters and parts of letters stay whole" strokes_hold: bool = |own: &Self| own.strokes_hold;
        "holes and gaps stay open" gaps_hold: bool = |own: &Self| own.gaps_hold;
        "the narrowest place of a stroke, as the drawing has it" thinnest_stroke: DrawnWidth = |own: &Self| own.thinnest_stroke;
        "the narrowest gap between areas, between parts of one area or in a hole" narrowest_gap: Option<DrawnWidth> = |own: &Self| own.narrowest_gap;
        "the hole that fills up first" smallest_opening: Option<DrawnWidth> = |own: &Self| own.smallest_opening;
    }
    Summary {
        "separate bodies" bodies: usize = |own: &Self| own.bodies;
        "separate surfaces, with those around cavities" surfaces: usize = |own: &Self| own.surfaces;
        "faces" faces: usize = |own: &Self| own.faces;
        "edges between faces" edges: usize = |own: &Self| own.edges;
        "corners where edges end" corners: usize = |own: &Self| own.corners;
        "triangles" triangles: usize = |own: &Self| own.triangles;
        "the smallest box around it" bounds: Bounds3 = |own: &Self| own.bounds;
    }
    TextRoom {
        "the widest line, with the free space around its letters" width: Length = |own: &Self| own.width;
        "from the top of the first line to the bottom of the last" height: Length = |own: &Self| own.height;
        "from the first baseline up to the top of the first line" above: Length = |own: &Self| own.above;
        "from the last baseline down to the bottom of the last line, above zero" below: Length = |own: &Self| own.below;
    }
    BoreStep {
        "the radius where it starts" from: Length = |own: &Self| own.from;
        "the radius where it ends, another one only on a cone" to: Length = |own: &Self| own.to;
        "how long it is along the axis" length: Length = |own: &Self| own.length;
    }
    ShaftFlat {
        "how far it is from the axis" off: Length = |own: &Self| own.off;
        "the way that it looks" toward: Direction = |own: &Self| own.toward;
        "where it starts along the axis" from: Length = |own: &Self| own.along[0];
        "where it ends along the axis" to: Length = |own: &Self| own.along[1];
        "how wide it is across the shaft" width: Length = |own: &Self| own.width;
        "whether it reaches from one round side to the other" whole: bool = |own: &Self| own.whole;
    }
    Projected {
        "the part with the drawing" solid: Solid = |own: &Self| own.solid.clone();
        "how many times as long a line gets where the surface leans the most" longest_stretch: f64 = |own: &Self| own.longest_stretch;
        "the least height or depth, measured square to the surface" least_depth: Length = |own: &Self| own.least_depth;
    }
    MainBox {
        "its middle" center: Point3 = |own: &Self| own.center;
        "the way along its longest side" along: Direction = |own: &Self| own.axes[0];
        "the way along its middle side" across: Direction = |own: &Self| own.axes[1];
        "the way along its shortest side" up: Direction = |own: &Self| own.axes[2];
        "its longest side" length: Length = |own: &Self| own.size[0];
        "its middle side" width: Length = |own: &Self| own.size[1];
        "its shortest side" height: Length = |own: &Self| own.size[2];
    }
    Gripped {
        "the part with the grooves" solid: Solid = |own: &Self| own.solid.clone();
        "how many grooves go around, in each direction" grooves: usize = |own: &Self| own.grooves;
        "from one groove to the next at the place, so that whole ones fit" pitch: Length = |own: &Self| own.pitch;
        "the same where the band is narrowest" narrowest_pitch: Length = |own: &Self| own.narrowest_pitch;
        "the same where it is widest" widest_pitch: Length = |own: &Self| own.widest_pitch;
        "how far the crests lie below the old surface" crest: Length = |own: &Self| own.crest;
        "how far the grooves lean" lean: Angle = |own: &Self| own.lean;
        "how far the steepest flank leans out when the part stands upright" overhang: Angle = |own: &Self| own.overhang;
        "what a `nozzle` reads when it judges the grip" cut: CutGrip = |own: &Self| CutGrip(own.clone());
    }
    WholeSkin {
        "a skin with its place in the middle between both ends" skin: Skin = |own: &Self| own.skin.clone();
        "from end to end along the surface, or once around where the face closes" length: Length = |own: &Self| own.length;
    }
    Textured {
        "the part with the texture" solid: Solid = |own: &Self| own.solid.clone();
        "width and height of the cells at the place" cell: Point2 = |own: &Self| own.cell;
        "the same of the smallest cells" least_cell: Point2 = |own: &Self| own.least_cell;
        "the same of the largest cells" largest_cell: Point2 = |own: &Self| own.largest_cell;
        "how many triangles the textured face has" triangles: usize = |own: &Self| own.triangles;
        "how far the map stays off the surface where it comes closest" margin: Length = |own: &Self| own.margin;
        "how far the steepest cell leans out when the part stands upright" overhang: Angle = |own: &Self| own.overhang;
        "what a `nozzle` reads when it judges the texture" laid: LaidTexture = |own: &Self| LaidTexture(own.clone());
    }
}

// a step that takes such an answer back reads the whole of it from one field, which no model can make
macro_rules! read_back {
    ($($ty:ident from $whole:ident;)*) => {$(
        impl Value for $ty {
            fn from_held(held: crate::kinds::Record, machine: &mut Machine, span: Span) -> Flow<Self> {
                let whole = Place::only(<<$whole as Opaque>::Kept as Kind>::ID).read(&held)?;
                <$whole as Opaque>::take(whole, machine, span).map(|own| own.0)
            }
        }
    )*};
}

read_back! {
    Gripped from CutGrip;
    Textured from LaidTexture;
}

/// A count of the SDK
impl Given for usize {
    type Held = i64;

    fn ty() -> Type {
        Type::Whole
    }

    fn to_held(self, _: &mut Machine, _: Span) -> Flow<i64> {
        // the SDK gives its largest number for a count without an end, and a model can still add to the largest one here
        Ok(i64::try_from(self).unwrap_or(MOST_INT).min(MOST_INT))
    }
}

/// Two answers of one call
impl<A: Given, B: Given> Given for (A, B) {
    type Held = crate::kinds::Record;

    fn ty() -> Type {
        Type::Tuple([A::ty(), B::ty()].into())
    }

    fn to_held(self, machine: &mut Machine, span: Span) -> Flow<Self::Held> {
        Ok(record_of!(machine, span, self.0, self.1))
    }
}

/// An opaque value of the SDK, which does not grow by itself. What does is made by an [`Outcome`] of its own that pays for it
pub trait Opaque: Sized + 'static {
    /// What holds it while a model runs, whose copies take no memory
    type Kept: Kind;

    /// To what a model holds
    fn keep(self) -> Self::Kept;

    /// From what a model holds
    fn take(kept: Self::Kept, machine: &mut Machine, span: Span) -> Flow<Self>;
}

impl<T: Opaque> Given for T {
    type Held = T::Kept;

    fn ty() -> Type {
        Type::Geometry(<T::Kept as Kind>::ID)
    }

    fn to_held(self, _: &mut Machine, _: Span) -> Flow<T::Kept> {
        Ok(self.keep())
    }
}

impl<T: Opaque> Value for T {
    fn from_held(held: T::Kept, machine: &mut Machine, span: Span) -> Flow<Self> {
        T::take(held, machine, span)
    }
}

/// Any number of values
pub struct List<T>(pub Vec<T>);

impl<T: Given> Given for List<T>
where
    T::Held: Element,
    Elements<T::Held>: Kind,
{
    type Held = Elements<T::Held>;

    fn ty() -> Type {
        T::ty().list()
    }

    fn to_held(self, machine: &mut Machine, span: Span) -> Flow<Self::Held> {
        let mut all = GrowingList::default();
        for value in self.0 {
            let value = value.to_held(machine, span)?;
            all.push(machine, value, span)?;
        }
        Ok(all.done())
    }
}

impl<T: Value> Value for List<T>
where
    T::Held: Element,
    Elements<T::Held>: Kind,
{
    fn from_held(held: Self::Held, machine: &mut Machine, span: Span) -> Flow<Self> {
        let all = held.read(machine, span)?.iter().cloned();
        let all: Flow<Vec<T>> = all.map(|one| T::from_held(one, machine, span)).collect();
        all.map(Self)
    }
}

/// Lists in a list. The language holds each of them in a record of its own
pub struct Lists<T>(pub Vec<List<T>>);

impl<T: Given> Given for Lists<T>
where
    T::Held: Element,
    Elements<T::Held>: Kind,
{
    type Held = Elements<crate::kinds::Record>;

    fn ty() -> Type {
        <List<T> as Given>::ty().list()
    }

    fn to_held(self, machine: &mut Machine, span: Span) -> Flow<Self::Held> {
        let mut all = GrowingList::default();
        for list in self.0 {
            let list = alone(list.to_held(machine, span)?);
            all.push(machine, list, span)?;
        }
        Ok(all.done())
    }
}

impl<T: Value> Value for Lists<T>
where
    T::Held: Element,
    Elements<T::Held>: Kind,
{
    fn from_held(held: Self::Held, machine: &mut Machine, span: Span) -> Flow<Self> {
        let place = Place::only(<Elements<T::Held>>::ID);
        let all = held.read(machine, span)?.iter();
        let all: Vec<Elements<T::Held>> = all.map(|list| place.read(list)).collect::<Flow<_>>()?;
        let all = all
            .into_iter()
            .map(|list| <List<T>>::from_held(list, machine, span));
        all.collect::<Flow<_>>().map(Self)
    }
}

/// A value that may be missing. A parameter of this type may be left out
impl<T: Given> Given for Option<T> {
    type Held = Variant;

    fn ty() -> Type {
        T::ty().option()
    }

    fn to_held(self, machine: &mut Machine, span: Span) -> Flow<Variant> {
        Ok(match self {
            Some(value) => Variant::some(value.to_held(machine, span)?),
            None => Variant::none(),
        })
    }
}

impl<T: Value> Value for Option<T> {
    fn from_held(held: Variant, machine: &mut Machine, span: Span) -> Flow<Self> {
        if held.tag == Variant::NONE {
            return Ok(None);
        }
        T::from_held(held.only()?, machine, span).map(Some)
    }
}

/// A parameter of a call
#[derive(Clone, Debug)]
pub struct Parameter {
    /// Its name
    pub name: Rc<str>,
    /// Its type. An `Option` may be left out
    pub ty: Type,
    /// Whether a call has to write the name, even where the type alone would do
    pub name_needed: bool,
}

/// Turns the codes of the arguments into the code of the call. It gives none if a code has another kind than its parameter, which
/// the checker has ruled out before
pub type Make = Rc<dyn Fn(Vec<AnyCode>, Span) -> Option<AnyCode>>;

/// A function of the SDK as the checker sees it
#[derive(Clone)]
pub struct Function {
    /// Its name
    pub name: &'static str,
    /// One sentence for a reader
    pub doc: &'static str,
    /// In the order of the call. The first one is the value before the dot in `x.f()`
    pub parameters: Vec<Parameter>,
    /// The type of its value
    pub result: Type,
    /// Whether values without names go by their order, as nobody could take them for each other
    pub in_order: bool,
    /// Whether it gets the printer of the run besides
    pub takes_printer: bool,
    /// Makes the code of a call
    pub make: Make,
}

impl Function {
    /// As a model would write it, for messages and lists
    pub fn signature(&self) -> String {
        format!(
            "{}({}) -> {}",
            self.name,
            self.parameters_text(),
            self.result
        )
    }

    /// The names and types of its parameters
    pub fn parameters_text(&self) -> String {
        let parameters = self.parameters.iter();
        let parameters: Vec<String> = parameters
            .map(|own| format!("{}: {}", own.name, own.ty))
            .collect();
        parameters.join(", ")
    }
}

/// The printer of the run
pub fn caller_printer(span: Span) -> Code<Shared<Printer>> {
    Code::new(move |machine| match &machine.printer {
        Some(printer) => Ok(printer.clone()),
        // the checker refuses this where a value has to be known without a run
        None => halt(Diagnostic::new(
            ErrorCode::Internal,
            span,
            "there is no printer here",
        )),
    })
}

/// A Rust function that takes and gives values of the language
pub trait Callable<Taken, const COUNT: usize>: 'static {
    /// The types that it takes
    fn takes() -> [Type; COUNT];

    /// The type that it gives
    fn gives() -> Type;

    /// The code of a call
    fn make(self) -> Make;
}

macro_rules! callable {
    ($count:literal $($value:ident $code:ident)*) => {
        impl<F, R: Outcome, $($value: Value),*> Callable<($($value,)*), $count> for F
        where
            F: Fn($($value),*) -> R + 'static,
        {
            fn takes() -> [Type; $count] {
                [$($value::ty()),*]
            }

            fn gives() -> Type {
                R::ty()
            }

            fn make(self) -> Make {
                let call = Rc::new(self);
                Rc::new(move |codes, span| {
                    #[allow(unused_mut, reason = "a call without arguments takes none")]
                    let mut codes = codes.into_iter();
                    $(let $code = <$value::Held as Kind>::known(codes.next()?)?;)*
                    let _ = codes;
                    let call = Rc::clone(&call);
                    Some(Kind::any(Code::new(move |machine| {
                        machine.call(span)?;
                        $(let $code = $value::from_held($code.run(machine)?, machine, span)?;)*
                        call($($code),*).held(machine, span)
                    })))
                })
            }
        }
    };
}

callable! { 0 }
callable! { 1 A a }
callable! { 2 A a B b }
callable! { 3 A a B b C c }
callable! { 4 A a B b C c D d }
callable! { 5 A a B b C c D d E e }
callable! { 6 A a B b C c D d E e G g }
callable! { 7 A a B b C c D d E e G g H h }
callable! { 8 A a B b C c D d E e G g H h I i }
callable! { 9 A a B b C c D d E e G g H h I i J j }
callable! { 10 A a B b C c D d E e G g H h I i J j K k }
callable! { 11 A a B b C c D d E e G g H h I i J j K k L l }
callable! { 12 A a B b C c D d E e G g H h I i J j K k L l M m }
callable! { 14 A a B b C c D d E e G g H h I i J j K k L l M m N n O o }
callable! { 15 A a B b C c D d E e G g H h I i J j K k L l M m N n O o P p }
callable! { 16 A a B b C c D d E e G g H h I i J j K k L l M m N n O o P p Q q }
callable! { 17 A a B b C c D d E e G g H h I i J j K k L l M m N n O o P p Q q S s }
callable! { 18 A a B b C c D d E e G g H h I i J j K k L l M m N n O o P p Q q S s T t }
callable! { 20 A a B b C c D d E e G g H h I i J j K k L l M m N n O o P p Q q S s T t U u V v }

/// Reads a file of an input
pub type ReadFile = Rc<dyn Fn(&[u8]) -> Result<AnyCode, Fault>>;

/// Everything of the SDK that a model can use
#[derive(Default)]
pub struct Registry {
    functions: Vec<Function>,
    constants: Vec<(&'static str, &'static str, Type, AnyCode)>,
    cases: Vec<(Type, Function)>,
    open: Vec<(Type, &'static [(&'static str, &'static str)])>,
    widenings: Vec<(Type, Type, Make)>,
    files: Vec<(Type, ReadFile)>,
    types: Vec<Type>,
}

impl Registry {
    /// Adds a function. A `!` before the name of a parameter means that a call has to write it
    pub fn function<Taken, const COUNT: usize>(
        &mut self,
        name: &'static str,
        doc: &'static str,
        names: [&'static str; COUNT],
        call: impl Callable<Taken, COUNT>,
    ) -> &mut Self {
        let function = entry(name, doc, names, call);
        self.know_all_of(&function);
        self.functions.push(function);
        self
    }

    /// Lets values without names go by their order in the function that was added last
    pub fn in_order(&mut self) -> &mut Self {
        if let Some(last) = self.functions.last_mut() {
            last.in_order = true;
        }
        self
    }

    /// Takes the first parameter away from the function that was added last, and gives it the printer of the run
    pub fn with_printer(&mut self) -> &mut Self {
        if let Some(last) = self.functions.last_mut() {
            debug_assert_eq!(
                last.parameters.first().map(|own| &own.ty),
                Some(&Type::Geometry(KindId::Printer))
            );
            last.parameters.remove(0);
            last.takes_printer = true;
            let make = Rc::clone(&last.make);
            last.make = Rc::new(move |codes, span| {
                make(
                    [Kind::any(caller_printer(span))]
                        .into_iter()
                        .chain(codes)
                        .collect(),
                    span,
                )
            });
        }
        self
    }

    /// Adds a case of a type of the SDK, which is made like a case of an enum
    pub fn case<T: Value, Taken, const COUNT: usize>(
        &mut self,
        name: &'static str,
        doc: &'static str,
        names: [&'static str; COUNT],
        call: impl Callable<Taken, COUNT>,
    ) -> &mut Self {
        let case = entry(name, doc, names, call);
        self.know_all_of(&case);
        self.know(&T::ty());
        self.cases.push((T::ty(), case));
        self
    }

    /// Adds the texts of a type that a model can look into
    pub fn open<T: Open>(&mut self) -> &mut Self {
        self.know(&T::ty());
        self.open.push((T::ty(), T::PARTS));
        self
    }

    fn know_all_of(&mut self, function: &Function) {
        for parameter in &function.parameters {
            self.know(&parameter.ty);
        }
        self.know(&function.result);
    }

    /// Lets a model write the name of a type, and the names of all that it holds
    fn know(&mut self, ty: &Type) {
        match ty {
            Type::List(part) | Type::Option(part) | Type::Result(part) => return self.know(part),
            Type::Tuple(parts) => return parts.iter().for_each(|part| self.know(part)),
            Type::Geometry(_) | Type::Enum(_) | Type::Struct(_) => {}
            _ => return,
        }
        if self.types.contains(ty) {
            return;
        }
        self.types.push(ty.clone());
        let records = match ty {
            Type::Enum(choice) => choice.cases.as_slice(),
            Type::Struct(record) => std::slice::from_ref(record),
            _ => &[],
        };
        for (_, held) in records.iter().flat_map(|record| &record.fields) {
            self.know(held);
        }
    }

    /// The parts of all types that a model can look into, as it would read them, and their texts
    pub fn open_parts(&self) -> impl Iterator<Item = (&Type, &'static str, String, &'static str)> {
        self.open.iter().flat_map(|(ty, parts)| {
            parts.iter().enumerate().map(move |(at, (name, doc))| {
                let text = match ty {
                    Type::Enum(choice) => {
                        let fields = &choice.cases[at].fields;
                        let fields: Vec<String> = fields
                            .iter()
                            .map(|(name, ty)| format!("{name}: {ty}"))
                            .collect();
                        match fields.as_slice() {
                            [] => format!("{ty}.{name}"),
                            fields => format!("{ty}.{name}({})", fields.join(", ")),
                        }
                    }
                    Type::Struct(record) => format!("{ty}.{name}: {}", record.fields[at].1),
                    _ => format!("{ty}.{name}"),
                };
                (ty, *name, text, *doc)
            })
        })
    }

    /// Whether some call takes a type
    pub fn takes(&self, ty: &Type) -> bool {
        let of_cases = self.cases.iter().map(|(_, case)| case);
        self.functions.iter().chain(of_cases).any(|function| {
            function
                .parameters
                .iter()
                .any(|own| own.ty == *ty || own.ty == ty.clone().option())
        })
    }

    /// Adds a value with a name, and one sentence for a reader
    pub fn constant<T: Opaque>(
        &mut self,
        name: &'static str,
        doc: &'static str,
        value: T,
    ) -> &mut Self {
        self.know(&<T as Given>::ty());
        self.constants.push((
            name,
            doc,
            <T as Given>::ty(),
            Kind::any(Code::constant(value.keep())),
        ));
        self
    }

    /// Lets one type stand where another one is needed, which cannot fail
    pub fn widening<T: Value, U: Value>(&mut self, widen: impl Fn(T) -> U + 'static) -> &mut Self {
        self.widenings.push((T::ty(), U::ty(), widen.make()));
        self
    }

    /// Adds a type that an input reads from a file
    pub fn file<T: Opaque>(
        &mut self,
        read: impl Fn(&[u8]) -> Result<T, Fault> + 'static,
    ) -> &mut Self {
        let read =
            move |bytes: &[u8]| read(bytes).map(|value| Kind::any(Code::constant(value.keep())));
        self.know(&<T as Given>::ty());
        self.files.push((<T as Given>::ty(), Rc::new(read)));
        self
    }

    /// All functions with a name. They differ in the type of their first parameter
    pub fn named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Function> {
        self.functions
            .iter()
            .filter(move |function| function.name == name)
    }

    /// All functions
    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    /// The value with a name
    pub fn constant_named(&self, name: &str) -> Option<(&Type, &AnyCode)> {
        self.constants
            .iter()
            .find(|(own, ..)| *own == name)
            .map(|(_, _, ty, code)| (ty, code))
    }

    /// The names of all values with what they are
    pub fn constants(&self) -> impl Iterator<Item = (&'static str, &'static str, &Type)> {
        self.constants
            .iter()
            .map(|(name, doc, ty, _)| (*name, *doc, ty))
    }

    /// All cases with their types
    pub fn cases(&self) -> impl Iterator<Item = &(Type, Function)> {
        self.cases.iter()
    }

    /// The cases of a type, if it has any
    pub fn cases_of<'a>(&'a self, ty: &'a Type) -> impl Iterator<Item = &'a Function> {
        self.cases
            .iter()
            .filter(move |(own, _)| own == ty)
            .map(|(_, case)| case)
    }

    /// How to turn one type into another one
    pub fn widen(&self, from: &Type, to: &Type) -> Option<&Make> {
        self.widenings
            .iter()
            .find(|(own, other, _)| own == from && other == to)
            .map(|(.., make)| make)
    }

    /// How to read a type from a file
    pub fn file_reader(&self, ty: &Type) -> Option<&ReadFile> {
        self.files
            .iter()
            .find(|(own, _)| own == ty)
            .map(|(_, read)| read)
    }

    /// The type of the SDK with a name
    pub fn type_named(&self, name: &str) -> Option<Type> {
        self.types().find(|ty| ty.to_string() == name)
    }

    /// The types of the SDK that some call takes or gives, and those that they hold, each of them once
    pub fn types(&self) -> impl Iterator<Item = Type> {
        self.types.iter().cloned()
    }
}

fn entry<Taken, const COUNT: usize, F: Callable<Taken, COUNT>>(
    name: &'static str,
    doc: &'static str,
    names: [&'static str; COUNT],
    call: F,
) -> Function {
    let parameters = names
        .into_iter()
        .zip(F::takes())
        .map(|(name, ty)| Parameter {
            name: name.trim_start_matches('!').into(),
            ty,
            name_needed: name.starts_with('!'),
        });
    Function {
        name,
        doc,
        parameters: parameters.collect(),
        result: F::gives(),
        in_order: false,
        takes_printer: false,
        make: call.make(),
    }
}
