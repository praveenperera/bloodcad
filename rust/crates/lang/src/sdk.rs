//! Which functions of the SDK a model can call, by which names
//!
//! Nothing here computes a shape or judges one. Where the language is wider than the SDK, such as a gap that can be a class or a
//! length, a small type here holds what the model wrote until a step that can fail takes it

mod assemblies;
mod details;
mod directions;
mod displacement;
mod edges;
mod editing;
mod features;
mod fits;
mod frames;
mod gears;
mod grids;
mod hardware;
mod hulls;
mod imports;
mod inlays;
mod motion;
mod paint;
mod repairs;
mod springs;
mod surfaces;
mod sweeps;
mod textures;
mod tolerance;
mod walls;

use std::rc::Rc;

use feruscad::{
    Angle, Area, Axis, Body, Bounds2, Bounds3, Brim, Clearance, Corner, Density, Design, Direction,
    Dovetails, Drawing, Edge, EdgeShape, Edges, Face, FaceName, Faces, Fault, FaultCode, Filament,
    Fit, FitSide, Follow, Font, Length, Loop, Mass, Motion, Move, Order, Part, PartFit, Path, Pins,
    Plane, Point2, Point3, Printer, Pushed, Relief, Requirement, Result, RoundLetters, Seam, Solid,
    Summary, Supports, Surface, TextAlign, TextOptions, TextRoom, Verified, Volume,
};

use crate::asks::{About, Asked, Sort};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::host::{Given, List, Opaque, OrEnd, Outcome, Registry, WhichFault};
use crate::machine::{Cause, Flow, Machine, Raised, Shared, halt};
use crate::source::Span;
use crate::types::Type;

pub use assemblies::{Member, MemberPair, Subassembly};
pub use edges::{EdgeChoice, EdgeRound, FaceChoice};
pub use editing::DrillHead;
pub use features::FeatureFinder;
pub use fits::{Item, Side};
pub use grids::{Graded, Implicit};
pub use imports::File;
pub use motion::{
    InsertStep, MotionPart, PlayLimit, SlideMotion, SlideMove, TurnMotion, TurnMove, WayUp,
};
pub use springs::SpringTip;
pub use sweeps::Section;
pub use textures::{CutGrip, LaidTexture, Reach};
pub use tolerance::{Chain, Limits, Link, Loose, Stack, Tolerance};

/// The room between two walls: a class of the printer, or a length that a step still has to check
#[derive(Clone, Copy, Debug)]
pub enum Gap {
    /// As the printer needs it
    Fit(Fit),
    /// Exactly this much
    Exact(Length),
}

impl Gap {
    fn parse(self) -> Result<feruscad::Gap> {
        match self {
            Self::Fit(fit) => Ok(fit.into()),
            Self::Exact(length) => Ok(clearance(length)?.into()),
        }
    }
}

fn clearance(length: Length) -> Result<Clearance> {
    Clearance::new(length).map_err(|error| {
        Fault::from(error).about("clearance").hint("write a gap above 0.02mm, or a class such as `.Sliding`. Use `rests_on` for parts that touch, `press` for a tight fit, and `fit_of` where the class is an input")
    })
}

/// How two pieces line up, with numbers that a step still has to check
#[derive(Clone, Copy, Debug)]
pub struct Joint {
    // with a gap and a count that do not matter
    form: feruscad::Joint,
    gap: Gap,
    count: i64,
}

impl Joint {
    fn new(form: feruscad::Joint, gap: Option<Gap>, count: Option<i64>, usual: usize) -> Self {
        Self {
            form,
            gap: gap.unwrap_or(Gap::Fit(Fit::Snug)),
            count: count.unwrap_or(usual as i64),
        }
    }

    fn parse(self) -> Result<feruscad::Joint> {
        let gap = self.gap.parse()?;
        let count = counted("joint", self.count)?;
        Ok(match self.form {
            feruscad::Joint::Flat => feruscad::Joint::Flat,
            feruscad::Joint::Pins(pins) => feruscad::Joint::Pins(Pins { gap, count, ..pins }),
            feruscad::Joint::Dovetails(tails) => feruscad::Joint::Dovetails(Dovetails {
                gap,
                count,
                ..tails
            }),
        })
    }
}

/// A color with parts that a step still has to check
#[derive(Clone, Copy, Debug)]
pub struct Color([i64; 3]);

impl Color {
    fn parse(self) -> Result<feruscad::Color> {
        let part = |value: i64| {
            u8::try_from(value).map_err(|_| {
                Fault::new(
                    FaultCode::OutOfRange,
                    "color",
                    format!("each part goes from 0 to 255, and not to {value}"),
                )
            })
        };
        let [red, green, blue] = self.0;
        Ok(feruscad::Color::rgb(part(red)?, part(green)?, part(blue)?))
    }
}

impl From<feruscad::Color> for Color {
    fn from(own: feruscad::Color) -> Self {
        Self([own.red, own.green, own.blue].map(i64::from))
    }
}

/// The most conditions of one description, those of the descriptions in it included
const MOST_CONDITIONS: usize = 1000;

/// A description of faces, edges or corners. It knows how much it holds, as a loop could double it in every round
#[derive(Clone)]
pub struct Description<F> {
    finder: Rc<F>,
    size: Size,
}

/// What a description holds, those in it included
#[derive(Clone, Copy)]
struct Size {
    // each description is one by itself, so that many empty ones count too
    conditions: usize,
    // faces, edges and corners in its lists
    listed: usize,
}

impl Size {
    const ONE: Self = Self {
        conditions: 1,
        listed: 0,
    };

    fn and(self, other: Self) -> Self {
        Self {
            conditions: self.conditions.saturating_add(other.conditions),
            listed: self.listed.saturating_add(other.listed),
        }
    }
}

/// A description of faces
pub type FaceFinder = Description<feruscad::FaceFinder>;
/// A description of edges
pub type EdgeFinder = Description<feruscad::EdgeFinder>;
/// A description of corners
pub type CornerFinder = Description<feruscad::CornerFinder>;

/// A description that is wider than another one. It copies all that it holds, so the call pays for that before it is made
struct Wider<F> {
    size: Size,
    make: Box<dyn FnOnce() -> F>,
}

impl<F: Clone + 'static> Outcome for Wider<F>
where
    Description<F>: Opaque,
{
    type Held = <Description<F> as Opaque>::Kept;

    fn ty() -> Type {
        <Description<F> as Given>::ty()
    }

    fn held(self, machine: &mut Machine, span: Span) -> Flow<Self::Held> {
        let Size { conditions, listed } = self.size;
        if conditions > MOST_CONDITIONS {
            let message = format!("this description has more than {MOST_CONDITIONS} conditions");
            return halt(
                Diagnostic::new(ErrorCode::ListTooLong, span, message).hint(
                    "a loop makes its description longer in each round. Give it fewer rounds, or search in each round",
                ),
            );
        }
        machine.elements(conditions.saturating_add(listed), span)?;
        let wider = Description {
            finder: Rc::new((self.make)()),
            size: self.size,
        };
        Ok(wider.keep())
    }
}

impl<F: Clone + 'static> Description<F> {
    fn all(finder: F) -> Self {
        Self {
            finder: Rc::new(finder),
            size: Size::ONE,
        }
    }

    /// With one more condition, and something that belongs to it
    fn with<L: Load>(self, load: L, change: impl FnOnce(F, L::Taken) -> F + 'static) -> Wider<F> {
        Wider {
            size: self.size.and(load.size()),
            make: Box::new(move || change(self.take(), load.take())),
        }
    }
}

/// What a condition brings along. Its size is known before anything is copied
trait Load: 'static {
    /// What the SDK takes
    type Taken;

    /// At least one condition, which another description is by itself
    fn size(&self) -> Size;

    /// Copies it, unless nobody else has it
    fn take(self) -> Self::Taken;
}

impl Load for () {
    type Taken = ();

    fn size(&self) -> Size {
        Size::ONE
    }

    fn take(self) {}
}

impl<F: Clone + 'static> Load for Description<F> {
    type Taken = F;

    fn size(&self) -> Size {
        self.size
    }

    fn take(self) -> F {
        Rc::unwrap_or_clone(self.finder)
    }
}

impl<A: Load, B: Load> Load for (A, B) {
    type Taken = (A::Taken, B::Taken);

    fn size(&self) -> Size {
        self.0.size().and(self.1.size())
    }

    fn take(self) -> Self::Taken {
        (self.0.take(), self.1.take())
    }
}

/// Several descriptions
impl<L: Load> Load for List<L> {
    type Taken = Vec<L::Taken>;

    fn size(&self) -> Size {
        self.0
            .iter()
            .fold(Size::ONE, |sum, own| sum.and(own.size()))
    }

    fn take(self) -> Self::Taken {
        self.0.into_iter().map(L::take).collect()
    }
}

/// Faces, edges or corners that are there already
struct Among<T>(Vec<T>);

impl<T: 'static> Load for Among<T> {
    type Taken = Vec<T>;

    fn size(&self) -> Size {
        Size {
            listed: self.0.len(),
            ..Size::ONE
        }
    }

    fn take(self) -> Vec<T> {
        self.0
    }
}

macro_rules! described {
    ($($name:ident)*) => {$(
        impl Describe for $name {
            fn describe(&self) -> String {
                self.finder.to_string()
            }
        }
    )*};
}

described! { FaceFinder EdgeFinder CornerFinder }

fn counted(what: &str, count: i64) -> Result<usize> {
    usize::try_from(count).map_err(|_| {
        Fault::new(
            FaultCode::BadCount,
            what,
            format!("there cannot be {count} of them"),
        )
    })
}

/// How a value of the SDK looks in `dbg`
pub trait Describe {
    /// In a few words
    fn describe(&self) -> String;
}

impl<T: Describe> Describe for Shared<T> {
    fn describe(&self) -> String {
        T::describe(self)
    }
}

macro_rules! describe {
    ($($ty:ty: $own:ident => $text:expr;)*) => {$(
        impl Describe for $ty {
            fn describe(&self) -> String {
                let $own = self;
                $text
            }
        }
    )*};
}

fn corner(at: Point3) -> String {
    format!("({:.3}, {:.3}, {:.3})", at.x, at.y, at.z)
}

fn flat_corner(at: Point2) -> String {
    format!("({:.3}, {:.3})", at.x, at.y)
}

fn way(own: Direction) -> String {
    for (name, axis) in [
        ("X", Direction::X),
        ("Y", Direction::Y),
        ("Z", Direction::Z),
    ] {
        if own == axis {
            return name.into();
        }
        if own == -axis {
            return format!("-{name}");
        }
    }
    own.to_string()
}

describe! {
    Raised: own => own.cause().to_string();
    Path: own => format!("Path(end: {}, heading: {:.3})", flat_corner(own.end()), own.heading());
    Loop: own => format!("Loop({}, area: {:.3})", own.bounds().describe(), own.area());
    Drawing: own => format!("Drawing({}, area: {:.3}, areas: {})", own.bounds().describe(), own.area(), own.area_count());
    Solid: own => format!("Solid({}, volume: {:.3})", own.bounds().describe(), own.volume());
    Direction: own => way(*own);
    Axis: own => format!("Axis(through: {}, along: {})", corner(own.through), way(own.direction));
    Plane: own => format!("Plane(at: {}, facing: {})", corner(own.origin()), way(own.normal()));
    Move: own => format!("{own:?}");
    Bounds2: own => format!("low: {}, high: {}", flat_corner(own.low()), flat_corner(own.high()));
    Bounds3: own => format!("low: {}, high: {}", corner(own.low()), corner(own.high()));
    Gap: own => match own { Gap::Fit(fit) => format!("{fit:?}"), Gap::Exact(length) => length.to_string() };
    Joint: own => format!("{:?}", own.form);
    Seam: own => format!("Seam({}, {:?})", own.plane().describe(), own.joint());
    Supports: own => format!("{own:?}");
    Brim: own => format!("{own:?}");
    Relief: own => match own { Relief::ByPrinter => "ByPrinter".into(), Relief::By(width) => format!("By({width})") };
    Color: own => format!("rgb({}, {}, {})", own.0[0], own.0[1], own.0[2]);
    Filament: own => format!("Filament(slot: {}, name: {:?}, color: {})", own.slot(), own.name(), own.color());
    Body: own => format!("Body({}, {})", own.name(), own.solid().describe());
    Part: own => if own.is_reference() {
        format!("Reference({}, {} bodies)", own.name(), own.bodies().len())
    } else {
        format!("Part({}, {} bodies, {} seams)", own.name(), own.bodies().len(), own.seams().len())
    };
    Asked<PartFit>: own => { let [first, second] = own.ask.sides().map(FitSide::item); format!("PartFit({first}, {second})") };
    Asked<Requirement>: own => format!("{:?}", own.ask);
    Printer: own => format!("Printer({})", own.name().unwrap_or("not measured"));
    Design: own => format!("Design({} parts, {} fits, {} requirements)", own.parts().len(), own.fits().len(), own.requirements().len());
    Verified: own => format!("Verified({} answers)", own.report().answers.len());
    Font: own => format!("Font({} bytes)", own.bytes().len());
    Order: own => match own { Order::Farthest(to) => format!("Farthest({})", way(*to)), Order::Nearest(to) => format!("Nearest({})", corner(*to)), other => format!("{other:?}") };
    FaceName: own => own.to_string();
    Face: own => own.to_string();
    Edge: own => own.to_string();
    Corner: own => format!("Corner{}", corner(own.at()));
    Faces: _own => "Faces".into();
    Edges: _own => "Edges".into();
}

/// What the elements of a list ask for, or nothing where it is left out
fn asks<T>(all: Option<List<Asked<T>>>) -> Vec<T> {
    let all = all.map(|own| own.0).unwrap_or_default();
    all.into_iter().map(|own| own.ask).collect()
}

/// How a part prints and what its checks allow, as the last arguments of a call that makes one
struct Wishes {
    print: Option<Move>,
    bed: Option<FaceName>,
    place: Option<Move>,
    plate: Option<i64>,
    spot: Option<Point2>,
    pieces: Option<i64>,
    least_contact: Option<Area>,
    most_overhang: Option<Area>,
    most_reach: Option<Length>,
    most_mid_air: Option<i64>,
    least_width: Option<Length>,
    supports: Option<Supports>,
    brim: Option<Brim>,
    body_gap: Option<Gap>,
    relief: Option<Relief>,
    filament: Option<Filament>,
}

impl Wishes {
    fn apply(self, part: Part) -> Result<Part> {
        fn also<T>(
            part: Part,
            wish: Option<T>,
            with: impl FnOnce(&Part, T) -> Result<Part>,
        ) -> Result<Part> {
            match wish {
                Some(wish) => with(&part, wish),
                None => Ok(part),
            }
        }
        let part = also(part, self.print, |part, turn| part.with_print(turn))?;
        let part = also(part, self.bed, |part, face| part.with_bed(&face))?;
        let part = also(part, self.place, |part, by| part.with_place(by))?;
        let plate = self.plate.map(|number| counted("plate", number));
        let part = match (plate.transpose()?, self.spot) {
            (None, None) => part,
            (Some(plate), None) => part.with_plate(plate)?,
            (Some(plate), Some(spot)) => part.with_spot(plate, spot)?,
            (None, Some(spot)) => {
                // a part that can have no spot at all says so first, before anybody adds a plate in vain
                part.with_spot(1, spot)?;
                let subject = format!("part {}", part.name());
                let fault = Fault::new(FaultCode::BadOptions, subject, "its spot is on no plate");
                return Err(fault.hint("name the plate too, as in `plate: 1`"));
            }
        };
        let part = also(part, self.pieces, |part, count| {
            part.with_pieces(counted("pieces", count)?)
        })?;
        let part = also(part, self.least_contact, Part::with_least_contact)?;
        let part = also(part, self.most_overhang, Part::with_most_overhang)?;
        let part = also(part, self.most_reach, Part::with_most_reach)?;
        let part = also(part, self.most_mid_air, |part, count| {
            part.with_most_mid_air(counted("points in the air", count)?)
        })?;
        let part = also(part, self.least_width, Part::with_least_width)?;
        let part = also(part, self.supports, |part, supports| {
            part.with_supports(supports)
        })?;
        let part = also(part, self.brim, |part, brim| part.with_brim(brim))?;
        let part = also(part, self.body_gap, |part, gap| {
            part.with_body_gap(gap.parse()?)
        })?;
        let part = also(part, self.relief, Part::with_relief)?;
        also(part, self.filament, |part, filament| {
            part.with_filament(&filament)
        })
    }
}

/// Adds a call that makes a part, with all that can be wished for one
macro_rules! part_call {
    ($registry:ident, $name:literal, $doc:literal, [$($first:literal),*], |$($own:ident: $ty:ty),*| $make:expr) => {
        $registry.function(
            $name,
            $doc,
            [$($first,)* "print", "!bed", "place", "plate", "spot", "pieces", "least_contact", "most_overhang", "most_reach", "most_mid_air", "least_width", "supports", "brim", "body_gap", "relief", "filament"],
            |$($own: $ty,)* print: Option<Move>, bed: Option<FaceName>, place: Option<Move>, plate: Option<i64>, spot: Option<Point2>, pieces: Option<i64>, least_contact: Option<Area>, most_overhang: Option<Area>,
             most_reach: Option<Length>, most_mid_air: Option<i64>, least_width: Option<Length>, supports: Option<Supports>, brim: Option<Brim>,
             body_gap: Option<Gap>, relief: Option<Relief>, filament: Option<Filament>| {
                let wishes = Wishes { print, bed, place, plate, spot, pieces, least_contact, most_overhang, most_reach, most_mid_air, least_width, supports, brim, body_gap, relief, filament };
                wishes.apply($make?)
            },
        )
    };
}

/// Every function, value and case that a model can use
pub fn registry() -> Registry {
    let mut all = Registry::default();
    values(&mut all);
    drawings(&mut all);
    text(&mut all);
    solids(&mut all);
    places(&mut all);
    names(&mut all);
    descriptions(&mut all);
    parts_of_solids(&mut all);
    edges::register(&mut all);
    features::register(&mut all);
    details::register(&mut all);
    grids::register(&mut all);
    textures::register(&mut all);
    surfaces::register(&mut all);
    inlays::register(&mut all);
    frames::register(&mut all);
    assemblies::register(&mut all);
    displacement::register(&mut all);
    gears::register(&mut all);
    editing::register(&mut all);
    repairs::register(&mut all);
    sweeps::register(&mut all);
    hulls::register(&mut all);
    springs::register(&mut all);
    hardware::register(&mut all);
    walls::register(&mut all);
    imports::register(&mut all);
    directions::register(&mut all);
    printing(&mut all);
    designs(&mut all);
    paint::register(&mut all);
    all
}

fn values(all: &mut Registry) {
    all.function(
        "code",
        "which fault it is, for a `match` with cases such as `.NothingLeft`. One of the model's own is `.Refused`",
        ["fault"],
        |fault: Raised| match fault.cause() {
            Cause::Step(fault) => WhichFault::Step(fault.code),
            Cause::Own(_) => WhichFault::Refused,
        },
    );
    all.function("reason", "what a fault says", ["fault"], |fault: Raised| {
        fault.cause().to_string()
    });
    all.function("polar", "the point at a distance from the origin, in a direction that turns counterclockwise from +x", ["radius", "angle"], feruscad::polar);
    all.function(
        "distance_to",
        "how far two points of a drawing are apart",
        ["from", "to"],
        |a: Point2, b: Point2| a.distance_to(b),
    )
    .in_order();
    all.function(
        "distance_to",
        "how far two points are apart",
        ["from", "to"],
        |a: Point3, b: Point3| a.distance_to(b),
    )
    .in_order();
}

fn drawings(all: &mut Registry) {
    all.function(
        "path",
        "starts an outline at a point. It is open until `close`",
        ["from"],
        |at: Point2| Path::start(at),
    );
    all.function(
        "line",
        "a straight line to a point",
        ["path", "to"],
        |path: Path, to: Point2| path.line(to),
    );
    all.function(
        "arc",
        "an arc of a circle through a point on its way to another",
        ["path", "!through", "!to"],
        |path: Path, through: Point2, to: Point2| path.arc(through, to),
    );
    all.function(
        "tangent_arc",
        "an arc of a circle that goes on in the direction of the pen",
        ["path", "to"],
        |path: Path, to: Point2| path.tangent_arc(to),
    );
    all.function(
        "curve",
        "a smooth curve that leaves toward one point and arrives from another",
        ["path", "!leave", "!arrive", "!to"],
        |path: Path, leave: Point2, arrive: Point2, to: Point2| path.curve(leave, arrive, to),
    );
    all.function(
        "round",
        "rounds the corner between the last two edges",
        ["path", "radius"],
        |path: Path, radius: Length| path.round(radius),
    );
    all.function("end", "where the pen is", ["path"], |path: Path| path.end());
    all.function(
        "heading",
        "where the pen goes, counterclockwise from +x",
        ["path"],
        |path: Path| path.heading(),
    );
    all.function("close", "goes back to the start in a straight line, unless the pen is there. An outline that crosses itself is refused here", ["path"], |path: Path| path.close());

    all.function(
        "polygon",
        "straight lines from corner to corner",
        ["corners"],
        |corners: List<Point2>| Loop::polygon(&corners.0),
    );
    all.function(
        "regular",
        "an outline with equal sides around the origin that stands on one of them, as in `regular(sides: 6, across: 7mm)?` for a nut. `across` goes from flat to flat. With an odd number of sides it is twice the way from the middle to a side",
        ["!sides", "!across", "at"],
        |sides: i64, across: Length, at: Option<Point2>| {
            placed(Loop::regular(counted("sides", sides)?, across)?, at)
        },
    );
    all.function(
        "rectangle",
        "a rectangle around the origin, or around `at`",
        ["!width", "!height", "at"],
        |width: Length, height: Length, at: Option<Point2>| {
            placed(Loop::rectangle(width, height)?, at)
        },
    );
    all.function(
        "rounded_rectangle",
        "a rectangle around the origin, or around `at`, with round corners",
        ["!width", "!height", "!radius", "at"],
        |width: Length, height: Length, radius: Length, at: Option<Point2>| {
            placed(Loop::rounded_rectangle(width, height, radius)?, at)
        },
    );
    all.function(
        "circle",
        "a circle around the origin, or around `at`",
        ["!radius", "at"],
        |radius: Length, at: Option<Point2>| placed(Loop::circle(radius)?, at),
    );
    all.function(
        "ellipse",
        "an ellipse around the origin, or around `at`, with its radii along x and y",
        ["!radius_x", "!radius_y", "at"],
        |x: Length, y: Length, at: Option<Point2>| placed(Loop::ellipse(x, y)?, at),
    );
    all.function(
        "moved",
        "moves it in its plane",
        ["outline", "by"],
        |outline: Loop, by: Point2| outline.moved(by),
    );
    all.function(
        "turned",
        "turns it counterclockwise around the origin",
        ["outline", "angle"],
        |outline: Loop, angle: Angle| outline.turned(angle),
    );
    all.widening(|outline: Loop| outline.drawing());

    all.function(
        "area",
        "the area of material",
        ["drawing"],
        |drawing: Drawing| drawing.area(),
    );
    all.function(
        "edge_length",
        "the length of all outlines and holes",
        ["drawing"],
        |drawing: Drawing| drawing.edge_length(),
    );
    all.function(
        "bounds",
        "the smallest box around it",
        ["drawing"],
        |drawing: Drawing| drawing.bounds(),
    );
    all.function(
        "drawing",
        "the area inside. A loop also works as it is wherever a drawing does",
        ["outline"],
        |outline: Loop| outline.drawing(),
    );
    all.function(
        "area_count",
        "how many separate areas it has",
        ["drawing"],
        |drawing: Drawing| drawing.area_count(),
    );
    all.function(
        "distance_to",
        "the smallest distance to another drawing",
        ["drawing", "other"],
        |drawing: Drawing, other: Drawing| drawing.distance_to(&other),
    )
    .in_order();
    all.function(
        "moved",
        "moves it in its plane",
        ["drawing", "by"],
        |drawing: Drawing, by: Point2| drawing.moved(by),
    );
    all.function(
        "turned",
        "turns it counterclockwise around the origin",
        ["drawing", "angle"],
        |drawing: Drawing, angle: Angle| drawing.turned(angle),
    );
    all.function(
        "mirrored",
        "mirrors it from left to right, so that x becomes -x",
        ["drawing"],
        |drawing: Drawing| drawing.mirrored(),
    );
    all.function(
        "scaled",
        "makes it so many times as large, seen from the origin",
        ["drawing", "times"],
        |drawing: Drawing, times: f64| drawing.scaled(times),
    );
    all.function(
        "centered",
        "moves the middle of its bounds to the origin",
        ["drawing"],
        |drawing: Drawing| drawing.centered(),
    );
    all.function(
        "join",
        "everything in either drawing",
        ["drawing", "other"],
        |drawing: Drawing, other: Drawing| drawing.join(&other),
    )
    .in_order();
    all.function(
        "cut",
        "what is left without the other",
        ["drawing", "other"],
        |drawing: Drawing, other: Drawing| drawing.cut(&other),
    )
    .in_order();
    all.function(
        "join_all",
        "everything in any of the drawings, in one step, as in `join_all(for x in places { circle(radius: 2mm, at: (x, 0mm))? })?`. A list needs at least one",
        ["drawings"],
        |drawings: List<Drawing>| Drawing::join_all(&drawings.0),
    );
    all.function(
        "join_all",
        "it with all of the others, in one step",
        ["drawing", "others"],
        |drawing: Drawing, mut others: List<Drawing>| {
            others.0.insert(0, drawing);
            Drawing::join_all(&others.0)
        },
    );
    all.function(
        "cut_all",
        "what is left without any of the others, in one step. They may overlap and reach over an edge. For holes use `with_holes`, which refuses that",
        ["drawing", "others"],
        |drawing: Drawing, others: List<Drawing>| drawing.cut_all(&others.0),
    );
    all.function(
        "with_holes",
        "the drawing with holes, in one step, as in `plate.with_holes(for x in places { circle(radius: 2mm, at: (x, 0mm))? })?`. Each lies inside the material, apart from its edges and from the other holes, or it is refused",
        ["drawing", "holes"],
        |drawing: Drawing, holes: List<Drawing>| drawing.with_holes(&holes.0),
    );
    all.function(
        "common",
        "everything that is in both",
        ["drawing", "other"],
        |drawing: Drawing, other: Drawing| drawing.common(&other),
    )
    .in_order();
    all.function(
        "offset",
        "moves all edges outward, or inward by a negative distance",
        ["drawing", "distance"],
        |drawing: Drawing, by: Length| drawing.offset(by),
    );
    all.function(
        "rounded",
        "rounds all corners",
        ["drawing", "radius"],
        |drawing: Drawing, radius: Length| drawing.rounded(radius),
    );
    all.function(
        "beveled",
        "cuts all corners straight",
        ["drawing", "radius"],
        |drawing: Drawing, radius: Length| drawing.beveled(radius),
    );
    all.function("extrude", "the solid between the plane of the drawing and a height. The plane is the ground, unless `on` names another", ["drawing", "height", "on"], |drawing: Drawing, height: Length, on: Option<Plane>| {
        match on {
            Some(plane) => drawing.extrude_on(plane, height),
            None => drawing.extrude(height),
        }
    });
    all.function(
        "revolve",
        "the solid that the drawing passes over when it turns around an axis in its plane. `half.revolve(around: Z, on: FRONT)?` is a turned part, from the distance to the axis as x and the height as y",
        ["drawing", "around", "angle", "on"],
        |drawing: Drawing, around: Axis, angle: Option<Angle>, on: Option<Plane>| {
            drawing.revolve_on(
                on.unwrap_or_else(Plane::ground),
                around,
                angle.unwrap_or(Angle::degrees(360.0)),
            )
        },
    );
}

/// The one character of a text
fn only_character(text: &str) -> Result<char> {
    let mut all = text.chars();
    match (all.next(), all.next()) {
        (Some(only), None) => Ok(only),
        _ => Err(Fault::new(
            FaultCode::BadCount,
            "character",
            format!(
                "a text of one character is needed, and this has {}",
                text.chars().count()
            ),
        )),
    }
}

fn text(all: &mut Registry) {
    all.file(Font::parse);
    all.case::<TextAlign, _, _>("Left", "each line starts at the origin", [], || {
        TextAlign::Left
    });
    all.case::<TextAlign, _, _>(
        "Center",
        "the middle of each line is at the origin",
        [],
        || TextAlign::Center,
    );
    all.case::<TextAlign, _, _>("Right", "each line ends at the origin", [], || {
        TextAlign::Right
    });
    all.case::<RoundLetters, _, _>(
        "AsDrawn",
        "O and 8 reach a little beyond B and X, so that they look as tall",
        [],
        || RoundLetters::AsDrawn,
    );
    all.case::<RoundLetters, _, _>(
        "Level",
        "O and 8 end where B and X do, for text of an exact height",
        [],
        || RoundLetters::Level,
    );
    all.open::<TextRoom>();
    all.function(
        "draw",
        "text whose first line stands on the x axis at the origin. Capitals are about 0.7 of the size, and `\\n` starts a new line. `line_spacing` is a multiple of the usual one, `letter_spacing` is added between two letters, and `bend` sets the text along a circle of this radius",
        ["font", "text", "size", "align", "line_spacing", "!letter_spacing", "round_letters", "!bend"],
        |font: Font, text: String, size: Length, align: Option<TextAlign>, line_spacing: Option<f64>, letter_spacing: Option<Length>, round_letters: Option<RoundLetters>, bend: Option<Length>| {
            let usual = TextOptions::default();
            let options = TextOptions {
                align: align.unwrap_or(usual.align),
                line_spacing: line_spacing.unwrap_or(usual.line_spacing),
                letter_spacing: letter_spacing.unwrap_or(usual.letter_spacing),
                round_letters: round_letters.unwrap_or(usual.round_letters),
                bend,
            };
            font.draw_with(&text, size, &options)
        },
    );
    all.function(
        "measure",
        "the room that a text takes on a straight line",
        ["font", "text", "size", "line_spacing", "!letter_spacing"],
        |font: Font,
         text: String,
         size: Length,
         line_spacing: Option<f64>,
         letter_spacing: Option<Length>| {
            let usual = TextOptions::default();
            let options = TextOptions {
                line_spacing: line_spacing.unwrap_or(usual.line_spacing),
                letter_spacing: letter_spacing.unwrap_or(usual.letter_spacing),
                ..usual
            };
            font.measure(&text, size, &options)
        },
    );
    all.function(
        "has",
        "whether the font has a letter for a character, which is a text of one",
        ["font", "character"],
        |font: Font, character: String| font.has(only_character(&character)?),
    );
    all.function(
        "capital_height",
        "how tall flat capitals such as H are at a size",
        ["font", "size"],
        |font: Font, size: Length| font.capital_height(size),
    );
    all.function(
        "size_for_capitals",
        "the size at which flat capitals such as H have this height",
        ["font", "height"],
        |font: Font, height: Length| font.size_for_capitals(height),
    );
}

fn solids(all: &mut Registry) {
    all.function(
        "box",
        "a box around a point, with its width along x, its depth along y and its height along z",
        ["!width", "!depth", "!height", "!center"],
        |width: Length, depth: Length, height: Length, center: Point3| {
            Solid::block(width, depth, height, center)
        },
    );
    all.function(
        "cylinder",
        "an upright cylinder that stands on a point. `cylinder_along(from, to, radius)` is one that lies or leans",
        ["!radius", "!height", "!at"],
        |radius: Length, height: Length, at: Point3| Solid::cylinder(radius, height, at),
    );
    all.function(
        "cylinder_along",
        "a cylinder from one point to another, such as a rod or a hole from the side",
        ["!radius", "!from", "!to"],
        |radius: Length, from: Point3, to: Point3| Solid::cylinder_along(radius, from, to),
    );
    all.function(
        "cone",
        "an upright cone that stands on a point. One of its radii may be zero",
        ["!bottom", "!top", "!height", "!at"],
        |bottom: Length, top: Length, height: Length, at: Point3| {
            Solid::cone(bottom, top, height, at)
        },
    );
    all.function(
        "sphere",
        "a ball around a point",
        ["!radius", "!center"],
        |radius: Length, center: Point3| Solid::sphere(radius, center),
    );
    all.function("torus", "a ring that lies flat around a point, with the radius of its middle line and that of its tube", ["!ring", "!tube", "!center"], |ring: Length, tube: Length, center: Point3| Solid::torus(ring, tube, center));
    all.function(
        "join",
        "everything in either solid",
        ["solid", "other"],
        |solid: Solid, other: Solid| solid.join(&other),
    )
    .in_order();
    all.function(
        "cut",
        "what is left without the other",
        ["solid", "other"],
        |solid: Solid, other: Solid| solid.cut(&other),
    )
    .in_order();
    all.function(
        "join_all",
        "everything in any of the solids, in one step. A list needs at least one",
        ["solids"],
        |solids: List<Solid>| Solid::join_all(&solids.0),
    );
    all.function(
        "join_all",
        "it with all of the others, in one step",
        ["solid", "others"],
        |solid: Solid, mut others: List<Solid>| {
            others.0.insert(0, solid);
            Solid::join_all(&others.0)
        },
    );
    all.function("cut_all", "what is left without any of the tools, in one step. For many small tools this is much faster than one cut after the other", ["solid", "tools"], |solid: Solid, tools: List<Solid>| solid.cut_all(&tools.0));
    all.function(
        "common",
        "everything that is in both",
        ["solid", "other"],
        |solid: Solid, other: Solid| solid.common(&other),
    )
    .in_order();
    all.function(
        "moved",
        "moves it by three lengths, or as a `turn`, `mirror` or `stretch` says",
        ["solid", "by"],
        |solid: Solid, by: Move| solid.moved(by),
    );
    all.function(
        "volume",
        "the volume of material",
        ["solid"],
        |solid: Solid| solid.volume(),
    );
    all.function(
        "area",
        "the area of the whole surface",
        ["solid"],
        |solid: Solid| solid.area(),
    );
    all.function(
        "mass",
        "what it weighs without hollows in the print",
        ["solid", "density"],
        |solid: Solid, density: Density| solid.mass(density),
    );
    all.function(
        "bounds",
        "the smallest box around it",
        ["solid"],
        |solid: Solid| solid.bounds(),
    );
    all.function(
        "centroid",
        "the point where it balances",
        ["solid"],
        |solid: Solid| solid.centroid(),
    );
    all.function(
        "low",
        "the corner with the lowest coordinates",
        ["bounds"],
        Bounds2::low,
    );
    all.function(
        "high",
        "the corner with the highest coordinates",
        ["bounds"],
        Bounds2::high,
    );
    all.function("center", "the middle", ["bounds"], Bounds2::center);
    all.function("width", "the size along x", ["bounds"], Bounds2::width);
    all.function("height", "the size along y", ["bounds"], Bounds2::height);
    all.function(
        "low",
        "the corner with the lowest coordinates",
        ["bounds"],
        Bounds3::low,
    );
    all.function(
        "high",
        "the corner with the highest coordinates",
        ["bounds"],
        Bounds3::high,
    );
    all.function("center", "the middle", ["bounds"], Bounds3::center);
    all.function(
        "size",
        "the sizes along x, y and z",
        ["bounds"],
        Bounds3::size,
    );
}

/// An outline around a point instead of the origin
fn placed(outline: Loop, at: Option<Point2>) -> Result<Loop> {
    match at {
        Some(at) => outline.moved(at),
        None => Ok(outline),
    }
}

fn places(all: &mut Registry) {
    all.constant("X", "the direction to the right, along x", Direction::X);
    all.constant("Y", "the direction to the back, along y", Direction::Y);
    all.constant("Z", "the direction upward, along z", Direction::Z);
    all.constant("GROUND", "the plane at a height of zero that faces upward, where a drawing lies if nothing else is said", Plane::ground());
    let named = |facing: Direction| {
        Plane::facing(Point3::ORIGIN, facing).expect("a plane through the origin along two axes")
    };
    all.constant("FRONT", "the upright plane through the origin that faces -Y. The x of a drawing goes to the right, and its y upward", named(-Direction::Y));
    all.constant("SIDE", "the upright plane through the origin that faces X. The x of a drawing goes to the back, and its y upward", named(Direction::X));
    all.function(
        "reversed",
        "the other way",
        ["direction"],
        |direction: Direction| -direction,
    );
    all.function(
        "step",
        "the step so far along it, to add to a point. `at + way * 5mm` means the same",
        ["direction", "length"],
        |direction: Direction, length: Length| direction * length,
    );
    all.function(
        "angle_to",
        "the angle between two directions, from 0deg to 180deg",
        ["direction", "other"],
        |direction: Direction, other: Direction| direction.angle_to(other),
    )
    .in_order();
    all.function(
        "x",
        "how much of it goes to the right, from -1 to 1. The squares of its three shares add up to 1",
        ["direction"],
        |direction: Direction| direction.x(),
    );
    all.function(
        "y",
        "how much of it goes to the back, from -1 to 1",
        ["direction"],
        |direction: Direction| direction.y(),
    );
    all.function(
        "z",
        "how much of it goes up, from -1 to 1",
        ["direction"],
        |direction: Direction| direction.z(),
    );
    all.function(
        "direction",
        "the way from the origin to a point",
        ["toward"],
        |toward: Point3| Direction::toward(toward),
    );
    all.function(
        "axis",
        "a line to turn around",
        ["!through", "!along"],
        |through: Point3, direction: Direction| Axis { through, direction },
    );
    all.function("through", "a point on the line", ["axis"], |axis: Axis| {
        axis.through
    });
    all.function(
        "at",
        "the point so far along it from where it starts, or before that for a length below zero",
        ["axis", "length"],
        |axis: Axis, length: Length| axis.at(length),
    );
    all.function(
        "direction",
        "the way that it runs",
        ["axis"],
        |axis: Axis| axis.direction,
    );
    all.widening(|direction: Direction| Axis::from(direction));
    all.function(
        "plane",
        "a plane through a point that faces a direction. The y of a drawing on it goes upward. On a level one its x goes to the right, as on `GROUND`. `with_x` says where the x of a drawing goes. `FRONT` and `SIDE` are the upright ones",
        ["!at", "!facing"],
        |at: Point3, facing: Direction| Plane::facing(at, facing),
    );
    all.function(
        "with_x",
        "the same plane with the x of a drawing along a direction",
        ["plane", "x"],
        Plane::with_x,
    );
    all.function(
        "moved",
        "moves, turns or mirrors the plane like a solid",
        ["plane", "by"],
        |plane: Plane, by: Move| plane.moved(by),
    );
    all.function(
        "origin",
        "where the origin of a drawing goes",
        ["plane"],
        Plane::origin,
    );
    all.function("normal", "the side that it faces", ["plane"], Plane::normal);
    all.function("turn", "counterclockwise around an axis, seen from its tip. A direction is the axis through the origin", ["angle", "!around"], |angle: Angle, around: Axis| Move::turn(angle, around));
    all.function(
        "mirror",
        "mirrors through a plane",
        ["through"],
        Move::mirror,
    );
    all.function(
        "stretch",
        "stretches along x, y and z, and keeps one point in place",
        ["!x", "!y", "!z", "!center"],
        |x: f64, y: f64, z: f64, center: Point3| Move::stretch(x, y, z, center),
    );
    all.function(
        "then",
        "this move first, and then another one",
        ["move", "next"],
        |own: Move, next: Move| own.then(next),
    );
    all.widening(|by: Point3| Move::shift(by));
}

fn side(name: FaceName, number: i64, of: i64) -> OrEnd<FaceName> {
    let place = usize::try_from(number).ok().zip(usize::try_from(of).ok());
    OrEnd(match place.filter(|(number, of)| number < of) {
        Some((number, of)) => Ok(name.side(number, of)),
        None => {
            let message = format!("a shape with {of} sides has no side {number}");
            let problem = Diagnostic::new(ErrorCode::BadIndex, Span::default(), message);
            let problem = if of > 0 {
                problem.mismatch(format!("a side from 0 to {}", of - 1), number.to_string())
            } else {
                problem.mismatch("at least one side", of.to_string())
            };
            Err(problem
                .hint("sides count from 0. A box has 4, so its last one is `.side(3, of: 4)`"))
        }
    })
}

fn names(all: &mut Registry) {
    all.function("named", "names every face of it. Do this right after the shape is made: moves, joins and cuts keep the name on the faces", ["solid", "name"], |solid: Solid, name: String| solid.named(&name));
    all.function(
        "with_new_faces_named",
        "names the faces that it has more than the solid before, such as the walls of a pocket",
        ["solid", "name", "before"],
        |solid: Solid, name: String, before: Solid| solid.with_new_faces_named(&name, &before),
    );
    all.function(
        "with_faces_named",
        "names faces that were found on it",
        ["solid", "name", "faces"],
        |solid: Solid, name: String, faces: FaceChoice| {
            let faces = faces.on(&solid)?;
            solid.with_faces_named(&name, &faces)
        },
    );
    all.function(
        "face_names",
        "every name that it knows, in alphabetical order. The faces of some can be gone",
        ["solid"],
        |solid: Solid| List(solid.face_names()),
    );
    all.function(
        "feature",
        "all faces with a name. A `Text` alone means the same where a FaceName is expected",
        ["name"],
        |name: String| FaceName::feature(&name),
    );
    all.widening(|name: String| FaceName::feature(&name));
    all.function(
        "start",
        "the face where the shape with this name begins, such as the bottom of a box",
        ["name"],
        |name: FaceName| name.start(),
    );
    all.function(
        "end",
        "the face where the shape with this name ends, such as the top of a box, or the floor of a hole",
        ["name"],
        |name: FaceName| name.end(),
    );
    all.function("side", "one wall of the shape with this name, counted from 0, and how many there are. A box has 4: front, right, back and left. A cylinder has 1", ["name", "number", "of"], side)
    .in_order();
}

/// The conditions that faces, edges and corners share
macro_rules! combined_conditions {
    ($all:ident $finder:ident $word:literal) => {
        $all.function(
            "any_of",
            concat!($word, " that fit at least one of the descriptions too"),
            ["finder", "others"],
            |own: $finder, others: List<$finder>| {
                own.with(others, |own, others| own.any_of(others))
            },
        );
        $all.function(
            "not",
            concat!($word, " that do not fit the other description"),
            ["finder", "other"],
            |own: $finder, other: $finder| own.with(other, |own, other| own.not(other)),
        )
        .in_order();
        $all.function(
            "and",
            concat!($word, " that fit both descriptions"),
            ["finder", "other"],
            |own: $finder, other: $finder| own.with(other, |own, other| own.and(other)),
        )
        .in_order();
        $all.function(
            "or",
            concat!($word, " that fit this description or the other one"),
            ["finder", "other"],
            |own: $finder, other: $finder| own.with(other, |own, other| own.or(other)),
        )
        .in_order();
    };
}

/// Conditions that every description of a part of the surface has
macro_rules! shared_conditions {
    ($all:ident $finder:ident $part:ident $word:literal) => {
        combined_conditions! { $all $finder $word }
        $all.function(
            "within",
            concat!(
                $word,
                " that lie wholly in a box between two opposite corners"
            ),
            ["finder", "a", "b"],
            |own: $finder, a: Point3, b: Point3| own.with((), move |own, ()| own.within(a, b)),
        )
        .in_order();
        $all.function(
            "at_distance",
            concat!(
                $word,
                " whose nearest place is this far from a point. Zero finds those that go through it"
            ),
            ["finder", "distance", "from"],
            |own: $finder, distance: Length, from: Point3| {
                own.with((), move |own, ()| own.at_distance(distance, from))
            },
        );
        $all.function(
            "among",
            concat!($word, " of a list"),
            ["finder", "list"],
            |own: $finder, list: List<$part>| own.with(Among(list.0), |own, list| own.among(&list)),
        );
    };
}

/// Conditions of one kind of description, which take nothing or plain values
macro_rules! conditions {
    ($all:ident $finder:ident: $($doc:literal $name:ident($($value:ident: $ty:ty),*);)*) => {$(
        $all.function(
            stringify!($name),
            $doc,
            ["finder" $(, stringify!($value))*],
            |own: $finder $(, $value: $ty)*| own.with((), move |own, ()| own.$name($($value),*)),
        );
    )*};
}

use {combined_conditions, conditions};

fn descriptions(all: &mut Registry) {
    all.function("faces", "a description of all faces, to narrow down as in `faces().flat().facing(Z)`. All conditions have to hold", [], || FaceFinder::all(feruscad::faces()));
    all.function("edges", "a description of all edges, to narrow down as in `edges().round().with_radius(3mm)`. All conditions have to hold", [], || EdgeFinder::all(feruscad::edges()));
    all.function(
        "corners",
        "a description of all corners, to narrow down as in `corners().at((0mm, 0mm, 5mm))`",
        [],
        || CornerFinder::all(feruscad::corners()),
    );
    conditions! { all FaceFinder:
        "faces in one plane" flat();
        "faces that are not flat" round();
        "parts of a cylinder, such as the wall of a hole" cylinder();
        "parts of a cone" cone();
        "parts of a ball" sphere();
        "parts of a ring with a round tube, such as a rounded rim" torus();
        "faces that look along a direction or against it" along(way: Direction);
        "flat faces whose direction is exactly this far from another one or its opposite" at_angle(way: Direction, angle: Angle);
        "faces of this area, up to 0.001 mm2 off" with_area(area: Area);
        "parts of a cylinder or ball of this radius, up to 0.001 mm off" with_radius(radius: Length);
        "faces that lie in a plane, whichever way they look" on_plane(plane: Plane);
    }
    all.function("facing", "faces that look along a direction, exactly or up to an angle off. A face that closes around itself, such as the wall of a hole, looks nowhere", ["finder", "way", "up_to"], |own: FaceFinder, way: Direction, up_to: Option<Angle>| {
        own.with((), move |own, ()| own.facing_up_to(way, up_to.unwrap_or(Angle::ZERO)))
    });
    all.function(
        "named",
        "pieces of the faces with this name. Several names find the faces that have all of them",
        ["finder", "name"],
        |own: FaceFinder, name: FaceName| own.with((), move |own, ()| own.named(&name)),
    );
    all.function(
        "beside",
        "faces that share an edge with a face that fits the other description",
        ["finder", "face"],
        |own: FaceFinder, face: FaceFinder| own.with(face, |own, face| own.beside(face)),
    );
    all.function(
        "at",
        "faces that go through a point",
        ["finder", "place"],
        |own: FaceFinder, place: Point3| {
            own.with((), move |own, ()| own.at_distance(Length::ZERO, place))
        },
    );
    shared_conditions! { all FaceFinder Face "faces" }

    conditions! { all EdgeFinder:
        "straight edges" straight();
        "circles and parts of circles" round();
        "edges that are neither straight nor part of a circle" curved();
        "edges without ends, such as the rim of a cylinder" closed();
        "edges that stick out, as on a box" convex();
        "inner edges, as between a wall and a floor" concave();
        "edges that run along a direction or against it, measured at half their length" along(way: Direction);
        "edges at exactly this angle to a direction or its opposite, measured at half their length" at_angle(way: Direction, angle: Angle);
        "edges of this length, up to 0.001 mm off" with_length(length: Length);
        "parts of a circle with this radius, up to 0.001 mm off" with_radius(radius: Length);
        "edges where the angle through the material lies between two angles, both included" with_angle(from: Angle, to: Angle);
        "edges that lie in a plane" on_plane(plane: Plane);
    }
    all.function(
        "beside",
        "edges of a face that fits",
        ["finder", "face"],
        |own: EdgeFinder, face: FaceFinder| own.with(face, |own, face| own.beside(face)),
    );
    all.function(
        "between",
        "edges with a face that fits the first description on one side, and one that fits the second on the other side",
        ["finder", "one", "other"],
        |own: EdgeFinder, one: FaceFinder, other: FaceFinder| {
            own.with((one, other), |own, (one, other)| own.between(one, other))
        },
    )
    .in_order();
    all.function(
        "at",
        "edges that go through a point",
        ["finder", "place"],
        |own: EdgeFinder, place: Point3| {
            own.with((), move |own, ()| own.at_distance(Length::ZERO, place))
        },
    );
    shared_conditions! { all EdgeFinder Edge "edges" }

    conditions! { all CornerFinder:
        "the corner at a place, up to 0.0001 mm off" at(place: Point3);
    }
    all.function(
        "beside",
        "corners of a face that fits",
        ["finder", "face"],
        |own: CornerFinder, face: FaceFinder| own.with(face, |own, face| own.beside(face)),
    );
    shared_conditions! { all CornerFinder Corner "corners" }

    all.case::<Order, _, _>("Largest", "the largest area or length", [], || {
        Order::Largest
    });
    all.case::<Order, _, _>("Smallest", "the smallest area or length", [], || {
        Order::Smallest
    });
    all.case::<Order, _, _>(
        "Farthest",
        "the center farthest along a direction. `.Farthest(Z)` is the highest",
        ["way"],
        Order::Farthest,
    );
    all.case::<Order, _, _>("Nearest", "the nearest to a point", ["to"], Order::Nearest);
}

fn parts_of_solids(all: &mut Registry) {
    all.function(
        "find_face",
        "the only face that fits a description. The fault names the nearest one if none fits",
        ["solid", "finder"],
        |solid: Solid, finder: FaceFinder| solid.find_face(&finder.finder),
    );
    all.function(
        "find_edge",
        "the only edge that fits a description",
        ["solid", "finder"],
        |solid: Solid, finder: EdgeFinder| solid.find_edge(&finder.finder),
    );
    all.function(
        "find_corner",
        "the only corner that fits a description",
        ["solid", "finder"],
        |solid: Solid, finder: CornerFinder| solid.topology()?.find_corner(&finder.finder),
    );
    all.function(
        "find_faces",
        "all faces that fit a description, at least one, for a step that works on them together",
        ["solid", "finder"],
        |solid: Solid, finder: FaceFinder| solid.find_faces(&finder.finder),
    );
    all.function(
        "find_edges",
        "all edges that fit a description, at least one, for a step that works on them together",
        ["solid", "finder"],
        |solid: Solid, finder: EdgeFinder| solid.find_edges(&finder.finder),
    );
    all.function(
        "first_face",
        "of the faces that fit a description the first one in an order, such as `.Largest`",
        ["solid", "finder", "order"],
        |solid: Solid, finder: FaceFinder, order: Order| {
            solid.topology()?.first_face(&finder.finder, order)
        },
    );
    all.function(
        "first_edge",
        "of the edges that fit a description the first one in an order, such as `.Farthest(Z)`",
        ["solid", "finder", "order"],
        |solid: Solid, finder: EdgeFinder, order: Order| {
            solid.topology()?.first_edge(&finder.finder, order)
        },
    );
    all.function(
        "faces",
        "a list of its faces, or of those that fit a description, for a loop. It can be empty",
        ["solid", "finder"],
        |solid: Solid, finder: Option<FaceFinder>| {
            let all = solid.topology()?;
            Ok(List(match finder {
                Some(finder) => all.find_faces(&finder.finder)?,
                None => all.faces(),
            }))
        },
    );
    all.function(
        "edges",
        "a list of its edges, or of those that fit a description, for a loop. It can be empty",
        ["solid", "finder"],
        |solid: Solid, finder: Option<EdgeFinder>| {
            let all = solid.topology()?;
            Ok(List(match finder {
                Some(finder) => all.find_edges(&finder.finder)?,
                None => all.edges(),
            }))
        },
    );
    all.function(
        "corners",
        "a list of its corners, or of those that fit a description, for a loop. It can be empty",
        ["solid", "finder"],
        |solid: Solid, finder: Option<CornerFinder>| {
            let all = solid.topology()?;
            Ok(List(match finder {
                Some(finder) => all.find_corners(&finder.finder)?,
                None => all.corners(),
            }))
        },
    );
    all.function(
        "edges_of",
        "the edges around one of its faces",
        ["solid", "face"],
        |solid: Solid, face: Face| solid.topology()?.edges_of(&face).map(List),
    );
    all.function(
        "neighbors_of",
        "the faces that share an edge with one of its faces",
        ["solid", "face"],
        |solid: Solid, face: Face| solid.topology()?.neighbors_of(&face).map(List),
    );
    all.function(
        "faces_of",
        "the two faces that meet at one of its edges",
        ["solid", "edge"],
        |solid: Solid, edge: Edge| solid.topology()?.faces_of(&edge).map(<(Face, Face)>::from),
    );
    all.function(
        "drawing_of",
        "one of its flat faces as a drawing, and the plane that it lies on",
        ["solid", "face"],
        |solid: Solid, face: Face| solid.topology()?.drawing_of(&face),
    );
    all.function(
        "nearest_on",
        "the place on one of its faces that is nearest to a point",
        ["solid", "face", "to"],
        |solid: Solid, face: Face, to: Point3| solid.topology()?.nearest_on(&face, to),
    );
    all.function(
        "outward_at",
        "the direction away from the material on one of its faces, at the place nearest to a point",
        ["solid", "face", "to"],
        |solid: Solid, face: Face, to: Point3| solid.topology()?.outward_at(&face, to),
    );
    all.function(
        "named_face",
        "the one face behind a name",
        ["solid", "name"],
        |solid: Solid, name: FaceName| solid.topology()?.named_face(&name),
    );
    all.function(
        "names_of",
        "every name that leads to one of its faces",
        ["solid", "face"],
        |solid: Solid, face: Face| solid.topology()?.names_of(&face).map(List),
    );
    all.function("named_surface", "the exact surface behind a name, such as the plane of a top or the radius of a hole. It does not matter in how many pieces the face is", ["solid", "name"], |solid: Solid, name: FaceName| {
        solid.named_surface(&name)
    });
    all.function(
        "named_faces",
        "the faces behind a name, for a step that works on them together",
        ["solid", "name"],
        |solid: Solid, name: FaceName| solid.named_faces(&name),
    );
    all.function(
        "named_edges",
        "the edges where the faces behind two names meet",
        ["solid", "one", "other"],
        |solid: Solid, one: FaceName, other: FaceName| solid.named_edges(&one, &other),
    )
    .in_order();
    all.function(
        "summary",
        "how many bodies, faces, edges and corners it has",
        ["solid"],
        |solid: Solid| solid.summary(),
    );
    all.widening(|face: Face| Faces::from(&face));
    all.widening(|edge: Edge| Edges::from(&edge));
    all.open::<Summary>();
    all.open::<Surface>();
    all.open::<EdgeShape>();

    all.function(
        "surface",
        "the surface that it follows, for a `match` with cases such as `.Flat(plane)`",
        ["face"],
        |face: Face| face.surface(),
    );
    all.function("area", "its area", ["face"], |face: Face| face.area());
    all.function(
        "center",
        "where it balances as a thin sheet. On a round face that is off the surface",
        ["face"],
        |face: Face| face.center(),
    );
    all.function(
        "bounds",
        "the smallest box around it",
        ["face"],
        |face: Face| face.bounds(),
    );
    all.function(
        "outward",
        "the mean direction away from the material. A face that closes around itself, such as the wall of a hole, has none",
        ["face"],
        |face: Face| face.outward(),
    );
    all.function(
        "is_same",
        "whether both are the same face of equal solids",
        ["face", "other"],
        |face: Face, other: Face| face.is_same(&other),
    )
    .in_order();
    all.function(
        "shape",
        "the curve that it follows, for a `match` with cases such as `.Straight(along)`",
        ["edge"],
        |edge: Edge| edge.shape(),
    );
    all.function("length", "its length", ["edge"], |edge: Edge| edge.length());
    all.function(
        "angle",
        "the angle through the material: 90deg on a box, and 270deg between a wall and a floor",
        ["edge"],
        |edge: Edge| edge.angle(),
    );
    all.function(
        "center",
        "where it balances as a thin wire",
        ["edge"],
        |edge: Edge| edge.center(),
    );
    all.function(
        "start",
        "where it starts. One without ends starts anywhere",
        ["edge"],
        |edge: Edge| edge.start(),
    );
    all.function("end", "where it ends", ["edge"], |edge: Edge| edge.end());
    all.function(
        "is_closed",
        "whether it has no ends, such as the rim of a cylinder",
        ["edge"],
        |edge: Edge| edge.is_closed(),
    );
    all.function(
        "is_same",
        "whether both are the same edge of equal solids",
        ["edge", "other"],
        |edge: Edge, other: Edge| edge.is_same(&other),
    )
    .in_order();
    all.function("at", "its place", ["corner"], |corner: Corner| corner.at());
    all.function(
        "is_same",
        "whether both are the same corner of equal solids",
        ["corner", "other"],
        |corner: Corner, other: Corner| corner.is_same(&other),
    )
    .in_order();
}

fn printing(all: &mut Registry) {
    all.case::<Fit, _, _>("Press", "goes together with force and stays", [], || {
        Fit::Press
    });
    all.case::<Fit, _, _>(
        "Snug",
        "goes together by hand and holds by friction",
        [],
        || Fit::Snug,
    );
    all.case::<Fit, _, _>(
        "Sliding",
        "moves freely without wobbling much, such as a drawer or a lid",
        [],
        || Fit::Sliding,
    );
    all.case::<Fit, _, _>("Loose", "drops in or turns with room to spare", [], || {
        Fit::Loose
    });
    all.widening(Gap::Fit);
    all.widening(Gap::Exact);
    all.function(
        "gap",
        "the space between two walls that the printer needs for a class of fit. It is for one side",
        ["printer", "fit"],
        |printer: Printer, fit: Fit| printer.gap(fit),
    );
    all.function(
        "hole",
        "the diameter to model for an upright round hole that should measure this after printing",
        ["printer", "diameter"],
        |printer: Printer, diameter: Length| printer.hole(diameter),
    );
    all.function(
        "bed",
        "the space that it can print in, along x, y and z",
        ["printer"],
        |printer: Printer| {
            let bed = printer.bed();
            Point3::new(bed.width, bed.depth, bed.height)
        },
    );
    all.function(
        "first_layer",
        "the height of the first layer",
        ["printer"],
        |printer: Printer| printer.first_layer(),
    );
    all.function(
        "first_layer_spread",
        "how much wider the first layer comes out on each side",
        ["printer"],
        |printer: Printer| printer.first_layer_spread(),
    );
    all.function(
        "pieces_for",
        "how many pieces a length needs, so that each one fits on the bed with room for the joint",
        ["printer", "length", "joint"],
        |printer: Printer, length: Length, joint: Joint| printer.pieces_for(length, &joint.form),
    );

    all.case::<Joint, _, _>("Flat", "flat faces for glue", [], || {
        Joint::new(feruscad::Joint::Flat, None, None, 1)
    });
    all.case::<Joint, _, _>("Pins", "round pins at a right angle to the cut. Fixed ones belong to one piece, and others are parts of their own", ["diameter", "depth", "count", "wall", "gap", "upright_holes", "fixed"], |diameter: Option<Length>, depth: Option<Length>, count: Option<i64>, wall: Option<Length>, gap: Option<Gap>, upright_holes: Option<bool>, fixed: Option<bool>| {
        let usual = Pins::default();
        let pins = Pins {
            diameter: diameter.unwrap_or(usual.diameter),
            depth: depth.unwrap_or(usual.depth),
            wall: wall.unwrap_or(usual.wall),
            upright_holes: upright_holes.unwrap_or(usual.upright_holes),
            fixed: fixed.unwrap_or(usual.fixed),
            ..usual
        };
        Joint::new(feruscad::Joint::Pins(pins), gap, count, usual.count)
    });
    all.case::<Joint, _, _>(
        "Dovetails",
        "tails that slide in along the cut and hold the pieces together",
        ["slide", "width", "depth", "count", "wall", "gap"],
        |slide: Direction,
         width: Option<Length>,
         depth: Option<Length>,
         count: Option<i64>,
         wall: Option<Length>,
         gap: Option<Gap>| {
            let usual = Dovetails::along(slide);
            let tails = Dovetails {
                width: width.unwrap_or(usual.width),
                depth: depth.unwrap_or(usual.depth),
                wall: wall.unwrap_or(usual.wall),
                ..usual
            };
            Joint::new(feruscad::Joint::Dovetails(tails), gap, count, usual.count)
        },
    );
    all.function(
        "seam",
        "a plane that cuts a part in two, with the joint that lines both sides up",
        ["at", "joint"],
        |at: Plane, joint: Joint| Seam::new(at, joint.parse()?),
    );
    all.function("seams", "seams that cut a solid into pieces of the same length along a direction, for `split`. One piece needs none", ["solid", "along", "pieces", "joint"], |solid: Solid, along: Direction, pieces: i64, joint: Joint| Seam::evenly(&solid, along, counted("pieces", pieces)?, joint.parse()?).map(List));

    all.case::<Supports, _, _>("Everywhere", "wherever something hangs over", [], || {
        Supports::Everywhere
    });
    all.case::<Supports, _, _>(
        "FromBed",
        "only where they can stand on the bed",
        [],
        || Supports::FromBed,
    );
    all.case::<Supports, _, _>("Off", "nowhere", [], || Supports::Off);
    all.case::<Brim, _, _>("Auto", "as the slicer sees fit", [], || Brim::Auto);
    all.case::<Brim, _, _>("Width", "so wide", ["width"], Brim::Width);
    all.case::<Brim, _, _>("Off", "none", [], || Brim::Off);
    all.case::<Relief, _, _>(
        "ByPrinter",
        "as much as the first layer of the printer spreads",
        [],
        || Relief::ByPrinter,
    );
    all.case::<Relief, _, _>("By", "so much on each side", ["width"], Relief::By);

    all.function(
        "rgb",
        "a color with parts from 0 to 255",
        ["red", "green", "blue"],
        |red: i64, green: i64, blue: i64| Color([red, green, blue]),
    )
    .in_order();
    all.function(
        "filament",
        "a filament in a slot of the printer, from 1 to 32",
        ["slot", "name", "color"],
        |slot: i64, name: String, color: Color| {
            let slot = u32::try_from(slot).map_err(|_| {
                Fault::new(
                    FaultCode::BadSlot,
                    format!("slot {slot}"),
                    "slots go from 1 to 32",
                )
            })?;
            Filament::new(slot, &name, color.parse()?)
        },
    );
}

fn designs(all: &mut Registry) {
    all.function(
        "body",
        "a piece of a part. Without a `filament` of its own it takes the one of its part",
        ["name", "solid", "filament"],
        |name: String, solid: Solid, filament: Option<Filament>| {
            Body::new(&name, &solid, &filament)
        },
    );
    part_call!(
        all,
        "part",
        "a part of one body, modeled where it goes. `print` turns it to the way it prints, or `bed` names the flat face that it stands on",
        ["name", "solid"],
        |name: String, solid: Solid| Part::new(&name, &solid)
    );
    part_call!(
        all,
        "part_of_bodies",
        "a part of several bodies, each in a filament of its own or in the `filament` of the part. They may touch, and must not overlap",
        ["name", "bodies"],
        |name: String, bodies: List<Body>| Part::of_bodies(&name, bodies.0)
    );
    part_call!(
        all,
        "split",
        "a part that seams cut into pieces, for one that is larger than the bed. `prints` gives the first pieces turns of their own, in place of `print` or `bed`",
        ["name", "whole", "seams", "!prints"],
        |name: String, whole: Solid, seams: List<Seam>, prints: Option<List<Move>>| {
            let part = Part::split(&name, &whole, seams.0);
            match prints {
                Some(turns) => part.and_then(|part| part.with_prints(turns.0)),
                None => part,
            }
        }
    );

    all.function(
        "reference",
        "a part that nobody prints, such as a motor, a bearing or a screw. It is in the finished object for all fits and overlaps, and on no plate and in no file to print. It takes nothing about printing",
        ["name", "solid", "place", "color"],
        |name: String, solid: Solid, place: Option<Move>, color: Option<Color>| {
            let part = Part::reference(&name, &solid)?;
            let part = place.map_or(Ok(part.clone()), |by| part.with_place(by))?;
            color.map_or(Ok(part.clone()), |color| part.with_color(color.parse()?))
        },
    );

    fits::register(all);
    tolerance::register(all);
    all.function(
        "slide_clearance",
        "a requirement that a part sliding along a fixed direction keeps a gap from a stationary part throughout the range",
        ["moving", "still", "!along", "!from", "!to", "!gap"],
        |moving: Part, still: Part, along: Direction, from: Length, to: Length, gap: Length| {
            Motion::new(from, to)?
                .with_part(&moving, &[Pushed::along(along)])?
                .with_part(&still, &[])?
                .keeps_clear(gap)
                .map(|own| About::new(own, Sort::SlideClearance, [&moving, &still]))
        },
    );
    all.function(
        "turn_clearance",
        "a requirement that a part turning about a fixed axis keeps a gap from a stationary part throughout the range",
        ["moving", "still", "!around", "!from", "!to", "!gap"],
        |moving: Part, still: Part, around: Axis, from: Angle, to: Angle, gap: Length| {
            Motion::new(from, to)?
                .with_part(&moving, &[Follow::around(around)])?
                .with_part(&still, &[])?
                .keeps_clear(gap)
                .map(|own| About::new(own, Sort::TurnClearance, [&moving, &still]))
        },
    );
    all.function(
        "volume_at_most",
        "the part has at most this much material",
        ["part", "limit"],
        |part: Part, limit: Volume| {
            Requirement::volume_at_most(&part, limit)
                .map(|own| About::new(own, Sort::VolumeAtMost, [&part]))
        },
    );
    all.function(
        "volume_at_least",
        "the part has at least this much material",
        ["part", "limit"],
        |part: Part, limit: Volume| {
            Requirement::volume_at_least(&part, limit)
                .map(|own| About::new(own, Sort::VolumeAtLeast, [&part]))
        },
    );
    all.function(
        "mass_at_most",
        "the part weighs at most this much, printed without hollows",
        ["part", "limit", "density"],
        |part: Part, limit: Mass, density: Density| {
            Requirement::mass_at_most(&part, limit, density)
                .map(|own| About::new(own, Sort::MassAtMost, [&part]))
        },
    );
    all.function(
        "fits_in",
        "the part as modeled is no larger than this along x, y and z",
        ["part", "size"],
        |part: Part, size: Point3| {
            Requirement::fits_in(&part, size).map(|own| About::new(own, Sort::FitsIn, [&part]))
        },
    );
    motion::register(all);
    all.function(
        "design",
        "parts of a finished object, with the fits between them and what else has to hold",
        ["printer", "parts", "fits", "requirements"],
        |printer: Printer,
         parts: List<Part>,
         fits: Option<List<Asked<PartFit>>>,
         requirements: Option<List<Asked<Requirement>>>| {
            Design::new(&printer, parts.0, asks(fits), asks(requirements))
        },
    )
    .with_printer();
    all.function("verify", "looks at everything that the design has to hold. The command does that by itself, so a model needs it only to choose between designs", ["design"], |design: Design| -> Result<Verified> {
        Ok(design.verify(&feruscad::Exceptions::none())?)
    });
}
