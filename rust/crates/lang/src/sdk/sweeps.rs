//! Drawings that follow a path, lofts, walls that lean and pipes

use bloodcad::{
    Angle, Direction, Drawing, DrawingAt, ExtrudeOptions, Length, LoftCourse, LoftOptions, PipeArm,
    Plane, Point3, PunchOptions, Quantity, SizeAt, Solid, SweepChange, SweepFrame, SweepGuides,
    SweepOptions, SweepSize, SweepTwist, SweepWall, TwistAt, Wire,
};

use super::Describe;
use crate::host::{List, Registry};

/// A drawing on a plane, as one of the outlines of a loft
#[derive(Clone)]
pub struct Section {
    drawing: Drawing,
    on: Plane,
}

impl Describe for Section {
    fn describe(&self) -> String {
        "Section".into()
    }
}

impl Describe for SweepFrame {
    fn describe(&self) -> String {
        match self {
            Self::Steady => "Steady".into(),
            Self::Bending => "Bending".into(),
            Self::Upright(up) => format!("Upright({})", up.describe()),
            Self::Toward(_) => "Toward(..)".into(),
        }
    }
}

impl Describe for TwistAt {
    fn describe(&self) -> String {
        format!("twist_at({}, {})", self.part, Quantity::from(self.angle))
    }
}

impl Describe for SizeAt {
    fn describe(&self) -> String {
        format!("size_at({}, {}, {})", self.part, self.x, self.y)
    }
}

impl Describe for DrawingAt {
    fn describe(&self) -> String {
        format!("drawing_at({}, ..)", self.part)
    }
}

impl Describe for SweepTwist {
    fn describe(&self) -> String {
        match self {
            Self::None => "None".into(),
            Self::Total(angle) => format!("Total({})", Quantity::from(*angle)),
            Self::Eased(angle) => format!("Eased({})", Quantity::from(*angle)),
            Self::TurnEvery(length) => format!("TurnEvery({})", Quantity::from(*length)),
            Self::Stops(all) => format!("Stops({} stops)", all.len()),
            Self::EvenStops(all) => format!("EvenStops({} stops)", all.len()),
        }
    }
}

impl Describe for SweepSize {
    fn describe(&self) -> String {
        match self {
            Self::Same => "Same".into(),
            Self::To(end) => format!("To({end})"),
            Self::EasedTo(end) => format!("EasedTo({end})"),
            Self::Stops(all) => format!("Stops({} stops)", all.len()),
            Self::EvenStops(all) => format!("EvenStops({} stops)", all.len()),
            Self::WidthTo(_) => "WidthTo(..)".into(),
            Self::ReachTo(_) => "ReachTo(..)".into(),
            Self::Guides(_) => "Guides(..)".into(),
        }
    }
}

impl Describe for SweepWall {
    fn describe(&self) -> String {
        match *self {
            Self::Solid => "Solid".into(),
            Self::Inside(wall) => format!("Inside({})", Quantity::from(wall)),
            Self::Outside(wall) => format!("Outside({})", Quantity::from(wall)),
        }
    }
}

impl Describe for SweepChange {
    fn describe(&self) -> String {
        match *self {
            Self::Smooth { bulge } => format!("Smooth({})", Quantity::from(bulge)),
            Self::Straight => "Straight".into(),
            Self::Eased => "Eased".into(),
        }
    }
}

impl Describe for LoftCourse {
    fn describe(&self) -> String {
        match *self {
            Self::Ruled => "Ruled".into(),
            Self::Smooth { bulge } => format!("Smooth({})", Quantity::from(bulge)),
        }
    }
}

impl Describe for PipeArm {
    fn describe(&self) -> String {
        format!("pipe_arm(.., bore: {})", Quantity::from(self.bore))
    }
}

pub(super) fn register(all: &mut Registry) {
    frames(all);
    twists(all);
    sizes(all);
    walls(all);
    sweeps(all);
    prisms(all);
    lofts(all);
    pipes(all);
}

fn frames(all: &mut Registry) {
    all.case::<SweepFrame, _, _>(
        "Steady",
        "it never turns around the path more than it has to, which is right for pipes and handles",
        [],
        || SweepFrame::Steady,
    );
    all.case::<SweepFrame, _, _>(
        "Bending",
        "it follows the bend of the path, as a screw thread does",
        [],
        || SweepFrame::Bending,
    );
    all.case::<SweepFrame, _, _>(
        "Upright",
        "y of the drawing stays as close to this direction as the path allows, for ramps and rails that must not tip",
        ["up"],
        |up: Direction| SweepFrame::Upright(up),
    );
    all.case::<SweepFrame, _, _>(
        "Toward",
        "x of the drawing points at a second path, at the same part of the way along both",
        ["path"],
        |path: Wire| SweepFrame::Toward(path),
    );
}

fn twists(all: &mut Registry) {
    all.widening(SweepTwist::Total);
    all.function(
        "twist_at",
        "how far a drawing has turned at a part of the way, which goes from 0 to 1",
        ["part", "angle"],
        |part: f64, angle: Angle| TwistAt { part, angle },
    );
    all.case::<SweepTwist, _, _>("None", "it does not turn", [], || SweepTwist::None);
    all.case::<SweepTwist, _, _>(
        "Total",
        "so far over the whole path, at an even rate. A plain angle means this",
        ["angle"],
        |angle: Angle| SweepTwist::Total(angle),
    );
    all.case::<SweepTwist, _, _>(
        "Eased",
        "so far over the whole path, slowly at both ends",
        ["angle"],
        |angle: Angle| SweepTwist::Eased(angle),
    );
    all.case::<SweepTwist, _, _>(
        "TurnEvery",
        "one full turn over each such length, and clockwise for one below zero",
        ["length"],
        |length: Length| SweepTwist::TurnEvery(length),
    );
    all.case::<SweepTwist, _, _>(
        "Stops",
        "smoothly from stop to stop, as in `.Stops([twist_at(0, 0deg), twist_at(1, 90deg)])`. The stops rise from 0 to 1",
        ["stops"],
        |stops: List<TwistAt>| SweepTwist::Stops(stops.0),
    );
    all.case::<SweepTwist, _, _>(
        "EvenStops",
        "at an even rate from each stop to the next, so the rate changes at once at a stop",
        ["stops"],
        |stops: List<TwistAt>| SweepTwist::EvenStops(stops.0),
    );
}

fn sizes(all: &mut Registry) {
    all.function(
        "size_at",
        "how large a drawing is at a part of the way, which goes from 0 to 1. Both factors go along its own axes, before it twists",
        ["part", "x", "y"],
        |part: f64, x: f64, y: f64| SizeAt { part, x, y },
    );
    all.case::<SweepSize, _, _>("Same", "it keeps its size", [], || SweepSize::Same);
    all.case::<SweepSize, _, _>(
        "To",
        "the size of the end compared with the start, at an even rate",
        ["end"],
        |end: f64| SweepSize::To(end),
    );
    all.case::<SweepSize, _, _>(
        "EasedTo",
        "the size of the end compared with the start, slowly at both ends",
        ["end"],
        |end: f64| SweepSize::EasedTo(end),
    );
    all.case::<SweepSize, _, _>(
        "Stops",
        "smoothly from stop to stop, as in `.Stops([size_at(0, 1, 1), size_at(1, 2, 0.5)])`. The stops rise from 0 to 1",
        ["stops"],
        |stops: List<SizeAt>| SweepSize::Stops(stops.0),
    );
    all.case::<SweepSize, _, _>(
        "EvenStops",
        "at an even rate from each stop to the next, which can leave an edge at a stop",
        ["stops"],
        |stops: List<SizeAt>| SweepSize::EvenStops(stops.0),
    );
    all.case::<SweepSize, _, _>(
        "WidthTo",
        "stretched along x until the largest x of the drawing lies on a second path. That path has to lie on the side to which x points, so set `up` or `frame`",
        ["path"],
        |path: Wire| SweepSize::WidthTo(path),
    );
    all.case::<SweepSize, _, _>(
        "ReachTo",
        "the same with one factor for x and y",
        ["path"],
        |path: Wire| SweepSize::ReachTo(path),
    );
    all.case::<SweepSize, _, _>(
        "Guides",
        "stretched and moved until the sides of the drawing lie on these paths: `right` is where its largest x goes, `top` where its largest y goes",
        ["!right", "!left", "!top", "!bottom"],
        |right: Option<Wire>, left: Option<Wire>, top: Option<Wire>, bottom: Option<Wire>| {
            SweepSize::Guides(SweepGuides {
                right,
                left,
                top,
                bottom,
            })
        },
    );
}

fn walls(all: &mut Registry) {
    all.case::<SweepWall, _, _>("Solid", "all of the inside stays", [], || SweepWall::Solid);
    all.case::<SweepWall, _, _>(
        "Inside",
        "a tube with this wall inside the outline, open at both ends",
        ["wall"],
        |wall: Length| SweepWall::Inside(wall),
    );
    all.case::<SweepWall, _, _>(
        "Outside",
        "a tube with this wall around the outline, which gives the size of the passage",
        ["wall"],
        |wall: Length| SweepWall::Outside(wall),
    );
    all.case::<SweepChange, _, _>(
        "Smooth",
        "on smooth curves through the outlines of all stops, which may swing past them by `bulge`",
        ["bulge"],
        |bulge: Length| SweepChange::Smooth { bulge },
    );
    all.case::<SweepChange, _, _>(
        "Straight",
        "straight from stop to stop, with a crease at each",
        [],
        || SweepChange::Straight,
    );
    all.case::<SweepChange, _, _>(
        "Eased",
        "slowly near every stop. Two equal drawings leave a straight piece between them, such as a collar for a hose",
        [],
        || SweepChange::Eased,
    );
}

fn options(
    frame: Option<SweepFrame>,
    up: Option<Direction>,
    twist: Option<SweepTwist>,
    size: Option<SweepSize>,
    wall: Option<SweepWall>,
) -> SweepOptions {
    let usual = SweepOptions::default();
    SweepOptions {
        frame: frame.unwrap_or_default(),
        up: up.unwrap_or(usual.up),
        twist: twist.unwrap_or_default(),
        size: size.unwrap_or_default(),
        wall: wall.unwrap_or_default(),
    }
}

fn sweeps(all: &mut Registry) {
    all.function(
        "sweep",
        "moves a drawing along a path, with its origin on the path and square to it, as in `circle(radius: 5mm)?.sweep(wire_bent(corners, radius: 12mm)?)?`. The drawing has one area, which may have holes. Its y points to `up` at the start, which is Z if it is not named, and its x to the left of the way. A closed path gives a ring",
        ["drawing", "path", "!frame", "!up", "!twist", "!size", "!wall"],
        |drawing: Drawing,
         path: Wire,
         frame: Option<SweepFrame>,
         up: Option<Direction>,
         twist: Option<SweepTwist>,
         size: Option<SweepSize>,
         wall: Option<SweepWall>| {
            drawing.sweep(&path, &options(frame, up, twist, size, wall))
        },
    );
    all.function(
        "drawing_at",
        "what a drawing of `sweep_between` looks like at a part of the way, which goes from 0 to 1",
        ["part", "drawing"],
        |part: f64, drawing: Drawing| DrawingAt { part, drawing },
    );
    all.function(
        "sweep_between",
        "moves along a path while the drawing changes from stop to stop, as in `sweep_between([drawing_at(0, square), drawing_at(1, round)], way, wall: .Inside(1.2mm))?`. The stops rise from 0 to 1, and the path has two ends",
        [
            "stops", "path", "!change", "!frame", "!up", "!twist", "!size", "!wall",
        ],
        |stops: List<DrawingAt>,
         path: Wire,
         change: Option<SweepChange>,
         frame: Option<SweepFrame>,
         up: Option<Direction>,
         twist: Option<SweepTwist>,
         size: Option<SweepSize>,
         wall: Option<SweepWall>| {
            let options = options(frame, up, twist, size, wall);
            Solid::sweep_between(&stops.0, &path, change.unwrap_or_default(), &options)
        },
    );
}

fn prisms(all: &mut Registry) {
    all.function(
        "extrude_shaped",
        "a prism that may turn, lean and change its size on the way up, all around the origin of the plane. `twist` is the turn over the whole height, `end_scale` the size of the end compared with the start, slowly at both ends if it is `eased`, and `taper` how far every wall leans into the material. `back` goes on at the other side of the plane, and then all of it starts at that end",
        [
            "drawing", "height", "!on", "!twist", "!end_scale", "!eased", "!taper", "!back",
        ],
        |drawing: Drawing,
         height: Length,
         on: Option<Plane>,
         twist: Option<Angle>,
         end_scale: Option<f64>,
         eased: Option<bool>,
         taper: Option<Angle>,
         back: Option<Length>| {
            let usual = ExtrudeOptions::default();
            let options = ExtrudeOptions {
                twist: twist.unwrap_or(usual.twist),
                end_scale: end_scale.unwrap_or(usual.end_scale),
                is_eased: eased.unwrap_or(usual.is_eased),
                taper: taper.unwrap_or(usual.taper),
                back: back.unwrap_or(usual.back),
            };
            drawing.extrude_shaped(on.unwrap_or(Plane::ground()), height, &options)
        },
    );
    all.function(
        "extrude_beveled",
        "a prism with a flat bevel of 45 degrees along all edges of both ends",
        ["drawing", "height", "!bevel", "!on"],
        |drawing: Drawing, height: Length, bevel: Length, on: Option<Plane>| {
            drawing.extrude_beveled(on.unwrap_or(Plane::ground()), height, bevel)
        },
    );
    all.function(
        "extrude_to",
        "a prism that goes on until its walls meet another solid, such as a post under a slanted roof. It ends `into` the material, and 0.2mm do well for a part that you join with the solid. Below zero it stays that far below the surface",
        ["drawing", "solid", "!into", "!on"],
        |drawing: Drawing, solid: Solid, into: Length, on: Option<Plane>| {
            drawing.extrude_to(on.unwrap_or(Plane::ground()), &solid, into)
        },
    );
    all.function(
        "punch",
        "cuts a drawing into a part, from its plane against the side that the plane faces. It goes all the way through, or as deep as `depth` says. The walls lean inward on the way down by `draft`, or outward for one below zero",
        ["solid", "drawing", "!on", "!depth", "!draft"],
        |solid: Solid,
         drawing: Drawing,
         on: Plane,
         depth: Option<Length>,
         draft: Option<Angle>| {
            let options = PunchOptions {
                depth,
                draft: draft.unwrap_or(Angle::ZERO),
            };
            solid.punch(&drawing, on, &options)
        },
    );
}

fn lofts(all: &mut Registry) {
    all.function(
        "section",
        "a drawing on a plane, as one of the outlines of a loft",
        ["drawing", "!on"],
        |drawing: Drawing, on: Plane| Section { drawing, on },
    );
    all.case::<LoftCourse, _, _>("Ruled", "straight from drawing to drawing", [], || {
        LoftCourse::Ruled
    });
    all.case::<LoftCourse, _, _>(
        "Smooth",
        "on smooth curves through all of them, which may leave the range of the drawings by `bulge`",
        ["bulge"],
        |bulge: Length| LoftCourse::Smooth { bulge },
    );
    all.function(
        "loft",
        "the solid through drawings on planes, as in `loft([section(square, on: GROUND), section(round, on: level)])?`. It finds which corners belong together. Its walls are straight if `course` is not named. `start` and `end` are tips before the first and after the last drawing. A loft of a list of `Wire` is a surface, which can follow guides",
        ["sections", "!course", "!start", "!end"],
        |sections: List<Section>,
         course: Option<LoftCourse>,
         start: Option<Point3>,
         end: Option<Point3>| {
            let sections: Vec<(Drawing, Plane)> = sections
                .0
                .into_iter()
                .map(|own| (own.drawing, own.on))
                .collect();
            Solid::loft(
                &sections,
                &LoftOptions {
                    course: course.unwrap_or_default(),
                    start_point: start,
                    end_point: end,
                },
            )
        },
    );
}

fn pipes(all: &mut Registry) {
    all.function(
        "pipe_arm",
        "one arm of a pipe. `path` is the middle of its passage, and `bore` the diameter",
        ["path", "!bore"],
        |path: Wire, bore: Length| PipeArm { path, bore },
    );
    all.function(
        "pipe",
        "a pipe with one open passage through all of its arms. A tee is a straight arm and one that starts on its middle line, and a Y has three arms that end in one place",
        ["arms", "!wall"],
        |arms: List<PipeArm>, wall: Length| Solid::pipe(&arms.0, wall),
    );
    all.function(
        "rounded_pipe",
        "the same with rounds of this radius where the arms meet",
        ["arms", "!wall", "!radius"],
        |arms: List<PipeArm>, wall: Length, radius: Length| {
            Solid::rounded_pipe(&arms.0, wall, radius)
        },
    );
}
