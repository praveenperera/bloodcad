//! Drawings along a path, the paths, and pipes with arms

use bloodcad::{
    Direction, Drawing, DrawingAt, Hand, Loop, PipeArm, SizeAt, Solid, SweepChange, SweepFrame,
    SweepGuides, SweepOptions, SweepSize, SweepTwist, SweepWall, TwistAt, Wire, degrees, mm,
};

use crate::exact::{assert_caught, assert_listed, assert_same, assert_wrong_unit, at};
use crate::model::printed;

fn circle(radius: f64) -> Drawing {
    Loop::circle(mm(radius)).unwrap().drawing()
}

fn rectangle(width: f64, height: f64) -> Drawing {
    let made = Loop::rectangle(mm(width), mm(height)).unwrap();
    made.drawing()
}

fn line(from: [f64; 3], to: [f64; 3]) -> Wire {
    let ends = [from, to].map(|[x, y, z]| at(x, y, z));
    Wire::lines(&ends).unwrap()
}

/// The corners of a handle, as a model writes them
const CORNERS: &str =
    "let corners = [(0mm, 0mm, 0mm), (0mm, 0mm, 30mm), (80mm, 0mm, 30mm), (80mm, 0mm, 0mm)]
let bar = circle(radius: 5mm)?
let _known = (corners, bar)
";

fn corners() -> [bloodcad::Point3; 4] {
    [
        at(0.0, 0.0, 0.0),
        at(0.0, 0.0, 30.0),
        at(80.0, 0.0, 30.0),
        at(80.0, 0.0, 0.0),
    ]
}

#[test]
fn a_handle_and_a_hose_follow_their_path() {
    let path = Wire::bent(&corners(), mm(12.0)).unwrap();
    let walls = [
        ("", SweepWall::Solid),
        (", wall: .Solid", SweepWall::Solid),
        (", wall: .Inside(1mm)", SweepWall::Inside(mm(1.0))),
        (", wall: .Outside(1mm)", SweepWall::Outside(mm(1.0))),
    ];
    for (written, wall) in walls {
        let options = SweepOptions {
            wall,
            ..SweepOptions::default()
        };
        assert_same(
            &format!(
                "{CORNERS}let made = bar.sweep(along: wire_bent(corners, radius: 12mm)?{written})?"
            ),
            &circle(5.0).sweep(&path, &options).unwrap(),
        );
    }
    let tight = "bar.sweep(along: wire_bent(corners, radius: 4mm)?)";
    assert_caught(CORNERS, tight, "BendTooTight");
    assert_caught(CORNERS, "wire_bent(corners, radius: 50mm)", "ShortPiece");
    let two = "bar.drawing().join(circle(radius: 1mm, at: (9mm, 0mm))?.drawing())?.sweep(along: wire(corners)?)";
    assert_caught(CORNERS, two, "BadSections");
}

#[test]
fn a_bar_turns_and_grows_on_its_way() {
    let bar = rectangle(10.0, 6.0);
    let path = line([0.0; 3], [0.0, 0.0, 20.0]);
    let twist = |part, angle| TwistAt {
        part,
        angle: degrees(angle),
    };
    let size = |part, x, y| SizeAt { part, x, y };
    let right = || line([5.0, 0.0, 0.0], [15.0, 0.0, 20.0]);
    let left = || line([-5.0, 0.0, 0.0], [-5.0, 0.0, 20.0]);
    let twists = [
        (".None", SweepTwist::None),
        (".Total(90deg)", SweepTwist::Total(degrees(90.0))),
        (".Eased(90deg)", SweepTwist::Eased(degrees(90.0))),
        (".TurnEvery(80mm)", SweepTwist::TurnEvery(mm(80.0))),
        (
            ".Stops([twist_at(0, 0deg), twist_at(0.3, 60deg), twist_at(1, 90deg)])",
            SweepTwist::Stops(vec![twist(0.0, 0.0), twist(0.3, 60.0), twist(1.0, 90.0)]),
        ),
        (
            ".EvenStops([twist_at(0, 0deg), twist_at(1, 90deg)])",
            SweepTwist::EvenStops(vec![twist(0.0, 0.0), twist(1.0, 90.0)]),
        ),
    ];
    let sizes = [
        (".Same", SweepSize::Same),
        (".To(2)", SweepSize::To(2.0)),
        (".EasedTo(0.5)", SweepSize::EasedTo(0.5)),
        (
            ".Stops([size_at(part: 0, x: 1, y: 1), size_at(part: 0.5, x: 0.5, y: 1), size_at(part: 1, x: 1, y: 1.5)])",
            SweepSize::Stops(vec![
                size(0.0, 1.0, 1.0),
                size(0.5, 0.5, 1.0),
                size(1.0, 1.0, 1.5),
            ]),
        ),
        (
            ".EvenStops([size_at(part: 0, x: 1, y: 1), size_at(part: 1, x: 2, y: 1)])",
            SweepSize::EvenStops(vec![size(0.0, 1.0, 1.0), size(1.0, 2.0, 1.0)]),
        ),
        (".WidthTo(right)", SweepSize::WidthTo(right())),
        (".ReachTo(right)", SweepSize::ReachTo(right())),
        (
            ".Guides(right: right, left: left)",
            SweepSize::Guides(SweepGuides {
                right: Some(right()),
                left: Some(left()),
                ..SweepGuides::default()
            }),
        ),
    ];
    let before = "let bar = rectangle(width: 10mm, height: 6mm)?
let path = wire([(0mm, 0mm, 0mm), (0mm, 0mm, 20mm)])?
let right = wire([(5mm, 0mm, 0mm), (15mm, 0mm, 20mm)])?
let left = wire([(-5mm, 0mm, 0mm), (-5mm, 0mm, 20mm)])?
let _known = (bar, path, right, left)
";
    let usual = SweepOptions {
        up: Direction::Y,
        ..SweepOptions::default()
    };
    let check = |written: String, options: &SweepOptions| {
        assert_same(
            &format!("{before}let made = bar.sweep(along: path, up: Y, {written})?"),
            &bar.sweep(&path, options).unwrap(),
        );
    };
    for (written, twist) in twists {
        let options = SweepOptions {
            twist,
            ..usual.clone()
        };
        check(format!("twist: {written}"), &options);
    }
    for (written, size) in sizes {
        let options = SweepOptions {
            size,
            ..usual.clone()
        };
        check(format!("size: {written}"), &options);
    }

    let call = |rest: &str| format!("bar.sweep(along: path, up: Y, {rest})");
    // a turn over no length at all is no answer, and neither is a stop past the end
    assert_caught(before, &call("twist: .TurnEvery(0mm)"), "BadAngle");
    assert_caught(before, &call("twist: .Stops([])"), "BadSections");
    assert_caught(before, &call("size: .To(0)"), "BadSize");
}

#[test]
fn a_drawing_keeps_to_its_frame() {
    let bar = rectangle(4.0, 6.0);
    let path = Wire::helix(mm(20.0), mm(15.0), mm(30.0), Hand::Left, Direction::Z).unwrap();
    let axis = || line([0.0; 3], [0.0, 0.0, 30.0]);
    let frames = [
        (".Steady", SweepFrame::Steady),
        (".Bending", SweepFrame::Bending),
        (".Upright(Z)", SweepFrame::Upright(Direction::Z)),
        (".Toward(axis)", SweepFrame::Toward(axis())),
    ];
    for (written, frame) in frames {
        let options = SweepOptions {
            frame,
            ..SweepOptions::default()
        };
        assert_same(
            &format!(
                "let axis = wire([(0mm, 0mm, 0mm), (0mm, 0mm, 30mm)])?
let turns = wire_helix(radius: 20mm, pitch: 15mm, height: 30mm, around: Z, hand: .Left)?
let made = rectangle(width: 4mm, height: 6mm)?.sweep(along: turns, frame: {written})?
let _axis = axis"
            ),
            &bar.sweep(&path, &options).unwrap(),
        );
    }
}

#[test]
fn a_duct_changes_from_stop_to_stop() {
    let stops = [
        DrawingAt {
            part: 0.0,
            drawing: rectangle(20.0, 20.0),
        },
        DrawingAt {
            part: 1.0,
            drawing: circle(8.0),
        },
    ];
    let path = Wire::tangent_arc(at(0.0, 0.0, 0.0), Direction::Z, at(40.0, 0.0, 40.0)).unwrap();
    let tube = SweepOptions {
        wall: SweepWall::Inside(mm(1.2)),
        ..SweepOptions::default()
    };
    let before = "let square = rectangle(width: 20mm, height: 20mm)?
let round = circle(radius: 8mm)?
let path = wire_tangent_arc(from: (0mm, 0mm, 0mm), leave: Z, to: (40mm, 0mm, 40mm))?
let _known = (square, round, path)
";
    let changes = [
        ("", SweepChange::default()),
        (", change: .Straight", SweepChange::Straight),
        (", change: .Eased", SweepChange::Eased),
        (
            ", change: .Smooth(1mm)",
            SweepChange::Smooth { bulge: mm(1.0) },
        ),
    ];
    for (written, change) in changes {
        assert_same(
            &format!(
                "{before}let made = sweep_between([drawing_at(0, square), drawing_at(1, round)], along: path{written}, wall: .Inside(1.2mm))?"
            ),
            &Solid::sweep_between(&stops, &path, change, &tube).unwrap(),
        );
    }
    let few = "sweep_between([drawing_at(0, square)], along: path)";
    assert_caught(before, few, "BadSections");
    let falling = "sweep_between([drawing_at(1, square), drawing_at(0, round)], along: path)";
    assert_caught(before, falling, "BadSections");
}

#[test]
fn a_tee_has_one_passage() {
    let arm = |path: Wire, bore: f64| PipeArm {
        path,
        bore: mm(bore),
    };
    let arms = [
        arm(line([-30.0, 0.0, 0.0], [30.0, 0.0, 0.0]), 10.0),
        arm(line([0.0; 3], [0.0, 0.0, 25.0]), 6.0),
    ];
    let before = "let run = wire([(-30mm, 0mm, 0mm), (30mm, 0mm, 0mm)])?
let branch = wire([(0mm, 0mm, 0mm), (0mm, 0mm, 25mm)])?
let arms = [pipe_arm(run, bore: 10mm), pipe_arm(branch, bore: 6mm)]
let _known = arms
";
    assert_same(
        &format!("{before}let made = pipe(arms, wall: 1.5mm)?"),
        &Solid::pipe(&arms, mm(1.5)).unwrap(),
    );
    assert_same(
        &format!("{before}let made = rounded_pipe(arms, wall: 1.5mm, radius: 3mm)?"),
        &Solid::rounded_pipe(&arms, mm(1.5), mm(3.0)).unwrap(),
    );
    let apart = "pipe([pipe_arm(run, bore: 10mm), pipe_arm(branch.moved(by: (50mm, 0mm, 0mm))?, bore: 6mm)], wall: 1.5mm)";
    assert_caught(before, apart, "Missed");
    assert_caught(before, "pipe(arms, wall: 0mm)", "BadSize");
    let large = "rounded_pipe(arms, wall: 1.5mm, radius: -1mm)";
    assert_caught(before, large, "BadSize");
}

#[test]
fn a_wire_tells_its_places() {
    let lines = "let curve = wire_bezier([(0mm, 0mm, 0mm), (10mm, 0mm, 0mm), (10mm, 10mm, 0mm)])?
let _middle = dbg(curve.at(0.5)?)
let _start = dbg(curve.direction(part: 0)?)
let back = curve.reversed()
let _back = dbg(back.start().distance_to(curve.end()) == 0mm && back.end().distance_to(curve.start()) == 0mm)
let turn = wire_helix(radius: 5mm, pitch: 2mm, height: 4mm, around: Z)?
let _quarter = dbg(turn.at(0.125)?.y > 4.9mm)
let _past = dbg(match curve.at(1.5) { Ok(_) => \"made\", Err(own) => \"{own.code}\" })";
    let found = printed(lines);
    let ends = [
        "(7.5mm, 2.5mm, 0mm)",
        "(1, 0, 0)",
        "true",
        "true",
        "OutOfReach",
    ];
    for (found, end) in found.iter().zip(ends) {
        assert!(found.ends_with(end), "{found} and not {end}");
    }
    assert_eq!(found.len(), ends.len());
    assert_caught("", "wire_bezier([])", "Degenerate");
    let still = "wire_tangent_arc(from: (0mm, 0mm, 0mm), leave: Z, to: (0mm, 0mm, 0mm))";
    assert_caught("", still, "Degenerate");
    let flat = "wire_helix(radius: 5mm, pitch: 0mm, height: 4mm, around: Z)";
    assert_caught("", flat, "Degenerate");
}

#[test]
fn a_wrong_unit_does_not_run() {
    let bar = "circle(radius: 1mm)?.sweep(along: wire([(0mm, 0mm, 0mm), (0mm, 0mm, 9mm)])?";
    let corners = "[(0mm, 0mm, 0mm), (0mm, 0mm, 9mm)]";
    for lines in [
        format!("{bar}, twist: .Total(5mm))?"),
        format!("{bar}, twist: .TurnEvery(5deg))?"),
        format!("{bar}, size: .To(2mm))?"),
        format!("{bar}, wall: .Inside(1deg))?"),
        format!("wire_bent({corners}, radius: 3deg)?"),
        format!("pipe([pipe_arm(wire({corners})?, bore: 3deg)], wall: 1mm)?"),
        format!("pipe([pipe_arm(wire({corners})?, bore: 3mm)], wall: 1mm2)?"),
        format!("rounded_pipe([pipe_arm(wire({corners})?, bore: 3mm)], wall: 1mm, radius: 1deg)?"),
        format!(
            "sweep_between([drawing_at(0, circle(radius: 1mm)?)], along: wire({corners})?, change: .Smooth(1deg))?"
        ),
        format!("wire_bezier({corners})?.at(5mm)?"),
        format!("wire_bezier({corners})?.direction(5mm)?"),
        "wire_helix(radius: 5mm, pitch: 2deg, height: 4mm, around: Z)?".into(),
        "wire_tangent_arc(from: (0mm, 0mm, 0mm), leave: 5mm, to: (0mm, 0mm, 9mm))?".into(),
        "twist_at(0.5, 3mm)".into(),
        "size_at(part: 0.5, x: 3mm, y: 1)".into(),
        "drawing_at(3mm, circle(radius: 1mm)?)".into(),
    ] {
        assert_wrong_unit(&format!("let _made = {lines}"));
    }
}

#[test]
fn the_lists_show_every_call() {
    for (name, words) in [
        ("sweep", ["along: Wire", "wall: Option<SweepWall>"]),
        (
            "sweep_between",
            ["stops: List<DrawingAt>", "change: Option<SweepChange>"],
        ),
        ("wire_bent", ["corners: List<Point3>", "radius: Length"]),
        ("wire_helix", ["pitch: Length", "hand: Option<Hand>"]),
        ("wire_tangent_arc", ["leave: Direction", "to: Point3"]),
        ("wire_bezier", ["points: List<Point3>", "Wire"]),
        ("pipe", ["arms: List<PipeArm>", "wall: Length"]),
        ("rounded_pipe", ["arms: List<PipeArm>", "radius: Length"]),
        ("Wire", ["reversed(", "-> Wire"]),
        ("Wire", ["at(wire", "part: Number"]),
        ("SweepTwist", ["SweepTwist.Stops(", "List<TwistAt>"]),
        ("SweepSize", ["SweepSize.Guides(", "bottom: Option<Wire>"]),
        ("SweepFrame", ["SweepFrame.Toward(", "path: Wire"]),
        ("PipeArm", ["pipe_arm(", "bore: Length"]),
    ] {
        assert_listed(name, &words);
    }
    let meaning = bloodcad_lang::explain("bend_too_tight").expect("the SDK has this code");
    assert!(meaning.text.len() > 20, "{}", meaning.text);
}
