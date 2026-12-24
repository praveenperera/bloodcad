//! Drawings that follow a path, the paths themselves, and pipes with arms

use bloodcad::{
    Angle, Axis, Direction, Drawing, DrawingAt, Hand, Length, PipeArm, Point3, SizeAt, Solid,
    SweepChange, SweepFrame, SweepGuides, SweepOptions, SweepSize, SweepTwist, SweepWall, TwistAt,
    Wire,
};

use crate::host::{List, Registry};

impl<T> From<List<T>> for Vec<T> {
    fn from(list: List<T>) -> Self {
        list.0
    }
}

impl<T> From<Vec<T>> for List<T> {
    fn from(all: Vec<T>) -> Self {
        Self(all)
    }
}

choices! {
    Hand {
        "counterclockwise on the way up, seen from the tip of the axis, as common screws do" Right() [Self::Right];
        "clockwise on the way up" Left() [Self::Left];
    }
    SweepFrame {
        "never turns around the path more than it has to. The right choice for pipes and handles" Steady() [Self::Steady];
        "follows the bend of the path, as a screw thread does. A straight part keeps the turn before it" Bending() [Self::Bending];
        "keeps y of the drawing as close to a fixed direction as the path allows, as for a ramp that must not tip" Upright(up: Direction) [Self::Upright(up)];
        "keeps x of the drawing pointing at a second path, at the same part of the way along both" Toward(path: Wire) [Self::Toward(path)];
    }
    SweepTwist {
        "not at all" None() [Self::None];
        "so far over the whole path, at an even rate" Total(angle: Angle) [Self::Total(angle)];
        "so far over the whole path, slowly at both ends" Eased(angle: Angle) [Self::Eased(angle)];
        "one full turn over each such length, and clockwise for one below zero" TurnEvery(length: Length) [Self::TurnEvery(length)];
        "smoothly from stop to stop, and never past one. The stops rise from 0 to 1" Stops(stops: List<TwistAt>) [Self::Stops(stops)];
        "at an even rate from each stop to the next" EvenStops(stops: List<TwistAt>) [Self::EvenStops(stops)];
    }
    SweepSize {
        "not at all" Same() [Self::Same];
        "the size of the end compared with the start, reached at an even rate" To(end: f64) [Self::To(end)];
        "the size of the end compared with the start, reached slowly at both ends" EasedTo(end: f64) [Self::EasedTo(end)];
        "smoothly from stop to stop, and never past one. The stops rise from 0 to 1" Stops(stops: List<SizeAt>) [Self::Stops(stops)];
        "at an even rate from each stop to the next, which can leave an edge at a stop" EvenStops(stops: List<SizeAt>) [Self::EvenStops(stops)];
        "stretches the drawing along its x until its largest x lies on a second path. Its x has to look at that side, so set `up` or the frame"
            WidthTo(path: Wire) [Self::WidthTo(path)];
        "the same with one factor for x and y" ReachTo(path: Wire) [Self::ReachTo(path)];
        "stretches and moves the drawing until its sides lie on the paths given. `right` is where its largest x goes, `left` the smallest, `top` the largest y, and `bottom` the smallest"
            Guides(right: Option<Wire>, left: Option<Wire>, top: Option<Wire>, bottom: Option<Wire>) [Self::Guides(SweepGuides { right, left, top, bottom })];
    }
    SweepWall {
        "the drawing is filled" Solid() [Self::Solid];
        "a tube with this wall inside the outline, open at both ends. The wall is measured square to the surface" Inside(wall: Length) [Self::Inside(wall)];
        "a tube with this wall around the outline, which is the size of the passage" Outside(wall: Length) [Self::Outside(wall)];
    }
    SweepChange {
        "on smooth curves through the outlines of all stops, which may swing past them by `bulge`" Smooth(bulge: Length) [Self::Smooth { bulge }];
        "straight from stop to stop, with a crease at each" Straight() [Self::Straight];
        "slowly near every stop. Two equal drawings leave a straight piece between them, such as a collar for a hose" Eased() [Self::Eased];
    }
}

records! {
    TwistAt {
        "the part of the way, from 0 to 1" part: f64;
        "how far it has turned there" angle: Angle;
    }
    SizeAt {
        "the part of the way, from 0 to 1" part: f64;
        "the factor along x of the drawing" x: f64;
        "the factor along y of the drawing" y: f64;
    }
    DrawingAt {
        "the part of the way, from 0 to 1" part: f64;
        "the drawing there" drawing: Drawing;
    }
    PipeArm {
        "the middle of the passage" path: Wire;
        "the diameter of the passage" bore: Length;
    }
}

pub(super) fn register(all: &mut Registry) {
    paths(all);
    choices(all);
    sweeps(all);
    pipes(all);
}

fn paths(all: &mut Registry) {
    all.open::<Hand>();
    all.function(
        "wire_bent",
        "straight lines from corner to corner with an arc of this radius at every one of them, as a tube or a handle is bent. Repeat the first corner at the end to close it",
        ["corners", "radius"],
        |corners: List<Point3>, radius: Length| Wire::bent(&corners.0, radius),
    );
    all.function(
        "wire_helix",
        "a screw line that climbs by `pitch` with each turn, up to `height` above where the axis starts. It is right-handed, unless `hand` is `.Left`",
        ["!radius", "!pitch", "!height", "!around", "!hand"],
        |radius: Length, pitch: Length, height: Length, around: Axis, hand: Option<Hand>| {
            Wire::helix(radius, pitch, height, hand.unwrap_or_default(), around)
        },
    );
    all.function(
        "wire_tangent_arc",
        "an arc of a circle in space that leaves a point in a direction, on its way to another point",
        ["!from", "leave", "!to"],
        |from: Point3, leave: Direction, to: Point3| Wire::tangent_arc(from, leave, to),
    );
    all.function(
        "wire_bezier",
        "a curve that leaves the first point towards the second one and arrives at the last one from the one before it, as drawing programs have it",
        ["points"],
        |points: List<Point3>| Wire::bezier(&points.0),
    );
    all.function(
        "at",
        "the point at a part of the way, from 0 at its start to 1 at its end",
        ["wire", "part"],
        |own: Wire, part: f64| own.at(part),
    );
    all.function(
        "direction",
        "the way that it runs at a part of the way, from 0 at its start to 1 at its end",
        ["wire", "part"],
        |own: Wire, part: f64| own.direction(part),
    );
    all.function(
        "reversed",
        "the same from its end to its start",
        ["wire"],
        |own: Wire| own.reversed(),
    );
}

fn choices(all: &mut Registry) {
    all.open::<SweepFrame>();
    all.open::<SweepTwist>();
    all.open::<SweepSize>();
    all.open::<SweepWall>();
    all.open::<SweepChange>();
    all.open::<TwistAt>();
    all.open::<SizeAt>();
    all.open::<DrawingAt>();
    all.open::<PipeArm>();
    all.function(
        "twist_at",
        "how far a sweep has turned at a part of the way from 0 to 1, for the stops of a `SweepTwist`",
        ["part", "angle"],
        |part: f64, angle: Angle| TwistAt { part, angle },
    );
    all.function(
        "size_at",
        "the size of a sweep at a part of the way from 0 to 1, as factors along x and y of its drawing, for the stops of a `SweepSize`",
        ["!part", "!x", "!y"],
        |part: f64, x: f64, y: f64| SizeAt { part, x, y },
    );
    all.function(
        "drawing_at",
        "a drawing at a part of the way from 0 to 1, for `sweep_between`",
        ["part", "drawing"],
        |part: f64, drawing: Drawing| DrawingAt { part, drawing },
    );
}

/// What a drawing does on its way, as the last arguments of both sweeps
fn on_its_way(
    frame: Option<SweepFrame>,
    up: Option<Direction>,
    twist: Option<SweepTwist>,
    size: Option<SweepSize>,
    wall: Option<SweepWall>,
) -> SweepOptions {
    let usual = SweepOptions::default();
    SweepOptions {
        frame: frame.unwrap_or(usual.frame),
        up: up.unwrap_or(usual.up),
        twist: twist.unwrap_or(usual.twist),
        size: size.unwrap_or(usual.size),
        wall: wall.unwrap_or(usual.wall),
    }
}

fn sweeps(all: &mut Registry) {
    all.function(
        "sweep",
        "moves a drawing along a path, with its origin on the path and square to it, as in `bar.sweep(along: wire_bent(corners, radius: 12mm)?)?`. Its y points `up` at the start, which is Z, and `frame` says how it turns with the path. `wall: .Inside(1mm)` leaves a tube. The drawing has one area. A bend that is too tight is refused, with its place and a radius that works",
        ["drawing", "along", "!frame", "!up", "!twist", "!size", "!wall"],
        |drawing: Drawing, along: Wire, frame: Option<SweepFrame>, up: Option<Direction>, twist: Option<SweepTwist>, size: Option<SweepSize>, wall: Option<SweepWall>| {
            drawing.sweep(&along, &on_its_way(frame, up, twist, size, wall))
        },
    );
    all.function(
        "sweep_between",
        "moves along a path while the drawing changes from stop to stop, as in `sweep_between([drawing_at(0, square), drawing_at(1, round)], along: path)?`. The stops rise from 0 to 1. The walls are smooth curves that may swing past the outlines by 0.1 mm, unless `change` says otherwise. The path cannot be closed. The rest is as for `sweep`",
        ["stops", "along", "!change", "!frame", "!up", "!twist", "!size", "!wall"],
        |stops: List<DrawingAt>, along: Wire, change: Option<SweepChange>, frame: Option<SweepFrame>, up: Option<Direction>, twist: Option<SweepTwist>, size: Option<SweepSize>, wall: Option<SweepWall>| {
            let options = on_its_way(frame, up, twist, size, wall);
            Solid::sweep_between(&stops.0, &along, change.unwrap_or_default(), &options)
        },
    );
}

fn pipes(all: &mut Registry) {
    all.function(
        "pipe_arm",
        "an arm for `pipe`, with the middle of its passage and the diameter of that. It is open at both ends, except where an end lies inside another arm",
        ["path", "bore"],
        |path: Wire, bore: Length| PipeArm { path, bore },
    );
    all.function(
        "pipe",
        "a pipe with several arms and one open passage through all of them. A tee is a straight arm and one that starts on its middle line",
        ["arms", "wall"],
        |arms: List<PipeArm>, wall: Length| Solid::pipe(&arms.0, wall),
    );
    all.function(
        "rounded_pipe",
        "the same with rounded crotches, as if a ball of this radius had been pressed along them from outside. The passage gets rounds that are wider by the wall",
        ["arms", "!wall", "!radius"],
        |arms: List<PipeArm>, wall: Length, radius: Length| {
            Solid::rounded_pipe(&arms.0, wall, radius)
        },
    );
}
