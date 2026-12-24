//! Which functions of the SDK a model can call, by which names
//!
//! Nothing here computes a shape or judges one. Where the language is wider than the SDK, such as a gap that can be a class or a
//! length, a small type here holds what the model wrote until a step that can fail takes it

use bloodcad::{
    Angle, Area, Axis, Body, Bounds2, Bounds3, Brim, Clearance, Density, Design, Direction,
    Dovetails, Drawing, Fault, FaultCode, Filament, Fit, Font, Length, Loop, Mass, Move, Part,
    PartFit, Path, Pins, Plane, Point2, Point3, Printer, Requirement, Result, Seam, Solid,
    Supports, Verified, Volume,
};

use crate::host::{List, Opaque, Registry, WhichFault};
use crate::kinds::Text;
use crate::lexer::MOST_INT;
use crate::machine::{Cause, Raised};

/// The room between two walls: a class of the printer, or a length that a step still has to check
#[derive(Clone, Copy, Debug)]
pub enum Gap {
    /// As the printer needs it
    Fit(Fit),
    /// Exactly this much
    Exact(Length),
}

impl Gap {
    fn parse(self) -> Result<bloodcad::Gap> {
        match self {
            Self::Fit(fit) => Ok(fit.into()),
            Self::Exact(length) => Ok(clearance(length)?.into()),
        }
    }
}

fn clearance(length: Length) -> Result<Clearance> {
    Clearance::new(length).map_err(|error| {
        Fault::from(error).about("clearance").hint("write a gap above zero, or a class such as `.Sliding`. Use `rests_on` for parts that touch, and `press` for a tight fit")
    })
}

/// How two pieces line up, with numbers that a step still has to check
#[derive(Clone, Copy, Debug)]
pub struct Joint {
    // with a gap and a count that do not matter
    form: bloodcad::Joint,
    gap: Gap,
    count: i64,
}

impl Joint {
    fn new(form: bloodcad::Joint, gap: Option<Gap>, count: Option<i64>, usual: usize) -> Self {
        Self {
            form,
            gap: gap.unwrap_or(Gap::Fit(Fit::Snug)),
            count: count.unwrap_or(usual as i64),
        }
    }

    fn parse(self) -> Result<bloodcad::Joint> {
        let gap = self.gap.parse()?;
        let count = counted("joint", self.count)?;
        Ok(match self.form {
            bloodcad::Joint::Flat => bloodcad::Joint::Flat,
            bloodcad::Joint::Pins(pins) => bloodcad::Joint::Pins(Pins { gap, count, ..pins }),
            bloodcad::Joint::Dovetails(tails) => bloodcad::Joint::Dovetails(Dovetails {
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
    fn parse(self) -> Result<bloodcad::Color> {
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
        Ok(bloodcad::Color::rgb(part(red)?, part(green)?, part(blue)?))
    }
}

fn counted(what: &str, count: i64) -> Result<usize> {
    usize::try_from(count).map_err(|_| {
        Fault::new(
            FaultCode::BadCount,
            what,
            format!("there cannot be {count} of them"),
        )
    })
}

fn whole(count: usize) -> i64 {
    // the SDK gives its largest number for a count without an end, and a model can still add to the largest one here
    i64::try_from(count).unwrap_or(MOST_INT).min(MOST_INT)
}

/// How a value of the SDK looks in `dbg`
pub trait Describe {
    /// In a few words
    fn describe(&self) -> String;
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

describe! {
    Raised: own => own.cause.to_string();
    Path: own => format!("Path(end: {}, heading: {:.3})", flat_corner(own.end()), own.heading());
    Loop: own => format!("Loop({}, area: {:.3})", own.bounds().describe(), own.area());
    Drawing: own => format!("Drawing({}, area: {:.3}, areas: {})", own.bounds().describe(), own.area(), own.area_count());
    Solid: own => format!("Solid({}, volume: {:.3})", own.bounds().describe(), own.volume());
    Direction: own => format!("{own:?}");
    Axis: own => format!("{own:?}");
    Plane: own => format!("Plane(at: {}, facing: {:?})", corner(own.origin()), own.normal());
    Move: own => format!("{own:?}");
    Bounds2: own => format!("low: {}, high: {}", flat_corner(own.low()), flat_corner(own.high()));
    Bounds3: own => format!("low: {}, high: {}", corner(own.low()), corner(own.high()));
    Gap: own => match own { Gap::Fit(fit) => format!("{fit:?}"), Gap::Exact(length) => length.to_string() };
    Joint: own => format!("{:?}", own.form);
    Seam: own => format!("Seam({}, {:?})", own.plane().describe(), own.joint());
    Supports: own => format!("{own:?}");
    Brim: own => format!("{own:?}");
    Color: own => format!("rgb({}, {}, {})", own.0[0], own.0[1], own.0[2]);
    Filament: own => format!("Filament(slot: {}, name: {:?}, color: {})", own.slot(), own.name(), own.color());
    Body: own => format!("Body({}, {})", own.name(), own.solid().describe());
    Part: own => format!("Part({}, {} bodies, {} seams)", own.name(), own.bodies().len(), own.seams().len());
    PartFit: own => format!("PartFit({}, {})", own.parts()[0], own.parts()[1]);
    Requirement: own => format!("{own:?}");
    Printer: own => format!("Printer({})", own.name().unwrap_or("not measured"));
    Design: own => format!("Design({} parts, {} fits, {} requirements)", own.parts().len(), own.fits().len(), own.requirements().len());
    Verified: own => format!("Verified({} answers)", own.report().answers.len());
    Font: own => format!("Font({} bytes)", own.bytes().len());
}

macro_rules! opaque {
    ($($ty:ty)*) => { $(impl Opaque for $ty {})* };
}

opaque! {
    Raised Path Loop Drawing Solid Direction Axis Plane Move Bounds2 Bounds3 Gap Joint Seam Supports Brim Color Filament Body Part PartFit
    Requirement Printer Design Verified Font
}

/// How a part prints and what its checks allow, as the last arguments of a call that makes one
struct Wishes {
    print: Option<Move>,
    place: Option<Move>,
    plate: Option<i64>,
    pieces: Option<i64>,
    least_contact: Option<Area>,
    most_overhang: Option<Area>,
    most_reach: Option<Length>,
    most_mid_air: Option<i64>,
    least_width: Option<Length>,
    supports: Option<Supports>,
    brim: Option<Brim>,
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
        let part = also(part, self.place, |part, by| part.with_place(by))?;
        let part = also(part, self.plate, |part, number| {
            part.with_plate(counted("plate", number)?)
        })?;
        let part = also(part, self.pieces, |part, count| {
            part.with_pieces(counted("pieces", count)?)
        })?;
        let part = also(part, self.least_contact, Part::with_least_contact)?;
        let part = also(part, self.most_overhang, Part::with_most_overhang)?;
        let part = also(part, self.most_reach, Part::with_most_reach)?;
        let part = also(part, self.most_mid_air, |part, count| {
            Ok(part.with_most_mid_air(counted("points in the air", count)?))
        })?;
        let part = also(part, self.least_width, Part::with_least_width)?;
        let part = also(part, self.supports, |part, supports| {
            Ok(part.with_supports(supports))
        })?;
        also(part, self.brim, |part, brim| Ok(part.with_brim(brim)))
    }
}

/// Adds a call that makes a part, with all that can be wished for one
macro_rules! part_call {
    ($registry:ident, $name:literal, $doc:literal, [$($first:literal),*], |$($own:ident: $ty:ty),*| $make:expr) => {
        $registry.function(
            $name,
            $doc,
            [$($first,)* "print", "place", "plate", "pieces", "least_contact", "most_overhang", "most_reach", "most_mid_air", "least_width", "supports", "brim"],
            |$($own: $ty,)* print: Option<Move>, place: Option<Move>, plate: Option<i64>, pieces: Option<i64>, least_contact: Option<Area>, most_overhang: Option<Area>,
             most_reach: Option<Length>, most_mid_air: Option<i64>, least_width: Option<Length>, supports: Option<Supports>, brim: Option<Brim>| {
                let wishes = Wishes { print, place, plate, pieces, least_contact, most_overhang, most_reach, most_mid_air, least_width, supports, brim };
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
    solids(&mut all);
    places(&mut all);
    printing(&mut all);
    designs(&mut all);
    all
}

fn values(all: &mut Registry) {
    all.function(
        "code",
        "which fault it is, for a `match` with cases such as `.NothingLeft`. One of the model's own is `.Refused`",
        ["fault"],
        |fault: Raised| match &*fault.cause {
            Cause::Step(fault) => WhichFault::Step(fault.code),
            Cause::Own(_) => WhichFault::Refused,
        },
    );
    all.function("reason", "what a fault says", ["fault"], |fault: Raised| {
        Text::from(fault.cause.to_string())
    });
    all.function("polar", "the point at a distance from the origin, in a direction that turns counterclockwise from +x", ["radius", "angle"], bloodcad::polar);
    all.function(
        "distance_to",
        "how far two points of a drawing are apart",
        ["from", "to"],
        |a: Point2, b: Point2| a.distance_to(b),
    );
    all.function(
        "distance_to",
        "how far two points are apart",
        ["from", "to"],
        |a: Point3, b: Point3| a.distance_to(b),
    );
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
        |corners: List<Point2>| Loop::polygon(&corners.values()),
    );
    all.function(
        "rectangle",
        "a rectangle around the origin",
        ["!width", "!height"],
        Loop::rectangle,
    );
    all.function(
        "rounded_rectangle",
        "a rectangle around the origin with round corners",
        ["!width", "!height", "!radius"],
        Loop::rounded_rectangle,
    );
    all.function(
        "circle",
        "a circle around the origin",
        ["!radius"],
        Loop::circle,
    );
    all.function(
        "ellipse",
        "an ellipse around the origin with its radii along x and y",
        ["!radius_x", "!radius_y"],
        Loop::ellipse,
    );
    all.function(
        "with_holes",
        "the area inside without some holes",
        ["outline", "holes"],
        |outline: Loop, holes: List<Loop>| outline.with_holes(&holes.values()),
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
        "area_count",
        "how many separate areas it has",
        ["drawing"],
        |drawing: Drawing| whole(drawing.area_count()),
    );
    all.function(
        "distance_to",
        "the smallest distance to another drawing",
        ["drawing", "other"],
        |drawing: Drawing, other: Drawing| drawing.distance_to(&other),
    );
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
    );
    all.function(
        "cut",
        "what is left without the other",
        ["drawing", "other"],
        |drawing: Drawing, other: Drawing| drawing.cut(&other),
    );
    all.function(
        "common",
        "everything that is in both",
        ["drawing", "other"],
        |drawing: Drawing, other: Drawing| drawing.common(&other),
    );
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
        "the solid that the drawing passes over when it turns around an axis in its plane",
        ["drawing", "around", "angle", "on"],
        |drawing: Drawing, around: Axis, angle: Option<Angle>, on: Option<Plane>| {
            drawing.revolve_on(
                on.unwrap_or_else(Plane::ground),
                around,
                angle.unwrap_or(Angle::degrees(360.0)),
            )
        },
    );
    all.file(Font::parse);
    all.function("draw", "one line of text that starts at the origin and stands on the x axis. Capitals are about 0.7 of the size", ["font", "text", "size"], |font: Font, text: Text, size: Length| font.draw(&text, size));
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
        "an upright cylinder that stands on a point",
        ["!radius", "!height", "!at"],
        |radius: Length, height: Length, at: Point3| Solid::cylinder(radius, height, at),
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
    );
    all.function(
        "cut",
        "what is left without the other",
        ["solid", "other"],
        |solid: Solid, other: Solid| solid.cut(&other),
    );
    all.function(
        "common",
        "everything that is in both",
        ["solid", "other"],
        |solid: Solid, other: Solid| solid.common(&other),
    );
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

fn places(all: &mut Registry) {
    all.constant("X", "the direction to the right, along x", Direction::X);
    all.constant("Y", "the direction to the back, along y", Direction::Y);
    all.constant("Z", "the direction upward, along z", Direction::Z);
    all.constant("GROUND", "the plane at a height of zero that faces upward, where a drawing lies if nothing else is said", Plane::ground());
    all.function(
        "reversed",
        "the other way",
        ["direction"],
        |direction: Direction| -direction,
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
    all.widening(|direction: Direction| Axis::from(direction));
    all.function(
        "plane",
        "a plane through a point that faces a direction",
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
        "pieces_for",
        "how many pieces a length needs, so that each one fits on the bed with room for the joint",
        ["printer", "length", "joint"],
        |printer: Printer, length: Length, joint: Joint| {
            whole(printer.pieces_for(length, &joint.form))
        },
    );

    all.case::<Joint, _, _>("Flat", "flat faces for glue", [], || {
        Joint::new(bloodcad::Joint::Flat, None, None, 1)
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
        Joint::new(bloodcad::Joint::Pins(pins), gap, count, usual.count)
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
            Joint::new(bloodcad::Joint::Dovetails(tails), gap, count, usual.count)
        },
    );
    all.function(
        "seam",
        "a plane that cuts a part in two, with the joint that lines both sides up",
        ["at", "joint"],
        |at: Plane, joint: Joint| Seam::new(at, joint.parse()?),
    );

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
        |slot: i64, name: Text, color: Color| {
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
        "a piece of a part in a filament of its own",
        ["name", "solid", "filament"],
        |name: Text, solid: Solid, filament: Filament| Body::new(&name, &solid, &filament),
    );
    part_call!(
        all,
        "part",
        "a part of one body, modeled where it goes. `print` turns it to the way it prints",
        ["name", "solid"],
        |name: Text, solid: Solid| Part::new(&name, &solid)
    );
    part_call!(
        all,
        "part_of_bodies",
        "a part whose bodies have filaments of their own. They may touch, and must not overlap",
        ["name", "bodies"],
        |name: Text, bodies: List<Body>| Part::of_bodies(&name, bodies.values())
    );
    part_call!(
        all,
        "split",
        "a part that seams cut into pieces, for one that is larger than the bed",
        ["name", "whole", "seams"],
        |name: Text, whole: Solid, seams: List<Seam>| Part::split(&name, &whole, seams.values())
    );

    all.function("clearance", "a gap between two parts: a class, or a length above zero. `pull` moves the second part before the gap is measured", ["first", "second", "gap", "!pull", "!within", "round_hole"], |first: Part, second: Part, gap: Gap, pull: Option<Point3>, within: Option<Length>, round_hole: Option<bool>| {
        let fit = PartFit::clearance(&first, &second, gap.parse()?)?;
        let fit = pull.map_or(Ok(fit.clone()), |by| fit.pulled(by))?;
        let fit = match within {
            Some(within) => fit.within(clearance(within)?)?,
            None => fit,
        };
        if round_hole == Some(true) { fit.in_round_hole() } else { Ok(fit) }
    });
    all.function(
        "press",
        "parts that go together with force",
        ["first", "second"],
        |first: Part, second: Part| PartFit::press(&first, &second),
    );
    all.function(
        "rests_on",
        "the first part lies on the second one",
        ["upper", "lower"],
        |upper: Part, lower: Part| PartFit::rests_on(&upper, &lower),
    );
    all.function(
        "volume_at_most",
        "the part has at most this much material",
        ["part", "limit"],
        |part: Part, limit: Volume| Requirement::volume_at_most(&part, limit),
    );
    all.function(
        "volume_at_least",
        "the part has at least this much material",
        ["part", "limit"],
        |part: Part, limit: Volume| Requirement::volume_at_least(&part, limit),
    );
    all.function(
        "mass_at_most",
        "the part weighs at most this much, printed without hollows",
        ["part", "limit", "density"],
        |part: Part, limit: Mass, density: Density| {
            Requirement::mass_at_most(&part, limit, density)
        },
    );
    all.function(
        "fits_in",
        "the part as modeled is no larger than this along x, y and z",
        ["part", "size"],
        |part: Part, size: Point3| Requirement::fits_in(&part, size),
    );
    all.function(
        "design",
        "parts of a finished object, with the fits between them and what else has to hold",
        ["printer", "parts", "fits", "requirements"],
        |printer: Printer,
         parts: List<Part>,
         fits: Option<List<PartFit>>,
         requirements: Option<List<Requirement>>| {
            Design::new(
                &printer,
                parts.values(),
                fits.map(|own| own.values()).unwrap_or_default(),
                requirements.map(|own| own.values()).unwrap_or_default(),
            )
        },
    )
    .with_printer();
    all.function("verify", "looks at everything that the design has to hold. The command does that by itself, so a model needs it only to choose between designs", ["design"], |design: Design| -> Result<Verified> {
        Ok(design.verify(&bloodcad::Exceptions::none())?)
    });
}
