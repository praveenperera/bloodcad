//! What a listing of a STEP file says

use feruscad_files::{
    BodyNumber, ImportError, ImportErrorKind, NoSuchBody, StepBody, StepFault, StepModel, StepShape,
};
use feruscad_kernel::{
    Affine, Bounds, BoxPosition, Direction, ORIGIN, Placement, RingOptions, RoundOptions, Solid,
    Tolerance, V3, block, cone, cylinder, sphere, v3,
};

/// A box from its low corner
fn brick(size: V3, corner: V3) -> Solid {
    block(size, BoxPosition::Corner(corner)).unwrap()
}

/// A box around its middle
fn centered(size: V3, middle: V3) -> Solid {
    block(size, BoxPosition::Center(middle)).unwrap()
}

/// An upright cylinder from its foot
fn pin(radius: f64, height: f64, foot: V3) -> Solid {
    let options = RoundOptions {
        at: foot,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

fn coarse(at: V3) -> RoundOptions {
    RoundOptions {
        at,
        tolerance: Tolerance::new(0.01, 5.0).unwrap(),
        ..RoundOptions::default()
    }
}

fn shift(x: f64, y: f64, z: f64) -> Affine {
    Affine::shift(v3(x, y, z))
}

fn place(by: Affine) -> Placement {
    Placement::new(by).unwrap()
}

fn joined(parts: &[Solid]) -> Solid {
    let (first, rest) = parts.split_first().unwrap();
    rest.iter()
        .fold(first.clone(), |all, s| all.union(s).unwrap())
}

fn body_at(name: &str, solid: Solid, places: Vec<Placement>) -> StepBody {
    StepBody {
        name: name.into(),
        places,
        span: Some(solid.bounds()),
        shape: Ok(StepShape {
            painted: solid.painted(),
            off: 0.0,
        }),
    }
}

fn body(name: &str, solid: Solid) -> StepBody {
    body_at(name, solid, vec![place(shift(0.0, 0.0, 0.0))])
}

fn missing(name: &str, fault: StepFault, size: f64) -> StepBody {
    StepBody {
        name: name.into(),
        places: vec![place(shift(0.0, 0.0, 0.0))],
        shape: Err(fault),
        span: Some(Bounds {
            low: ORIGIN,
            high: v3(size, size, size),
        }),
    }
}

fn spline(faces: usize) -> StepFault {
    StepFault::Surface {
        kind: "spline".into(),
        faces,
    }
}

fn model(bodies: Vec<StepBody>) -> StepModel {
    StepModel {
        bodies,
        unit: Some(1.0),
    }
}

fn listed(bodies: Vec<StepBody>) -> Vec<String> {
    let text = model(bodies).listing("x.step");
    text.lines().map(String::from).collect()
}

#[track_caller]
fn assert_has(lines: &[String], line: &str) {
    assert!(
        lines.iter().any(|l| l == line),
        "no line `{line}` in {lines:#?}"
    );
}

#[track_caller]
fn assert_starts(lines: &[String], start: &str) -> String {
    let found = lines.iter().find(|l| l.starts_with(start));
    found
        .unwrap_or_else(|| panic!("no line starts with `{start}` in {lines:#?}"))
        .clone()
}

/// A motor: a body of 42 x 42 x 20 mm, a centering ring of 22 x 2 mm, and a shaft of 5 mm with a flat
/// at its free end
fn motor() -> Solid {
    let shaft = pin(2.5, 20.0, v3(0.0, 0.0, 22.0))
        .cut(&brick(v3(10.0, 10.0, 15.0), v3(2.0, -5.0, 30.0)))
        .unwrap();
    let mut s = joined(&[
        brick(v3(42.0, 42.0, 20.0), v3(-21.0, -21.0, 0.0)),
        pin(11.0, 2.0, v3(0.0, 0.0, 20.0)),
        shaft,
    ]);
    for x in [-15.5, 15.5] {
        for y in [-15.5, 15.5] {
            s = s.cut(&pin(1.5, 10.0, v3(x, y, 15.5))).unwrap();
        }
    }
    s
}

#[test]
fn step_a_motor_is_told_by_its_shaft_its_ring_and_its_screw_holes() {
    let lines = listed(vec![body("motor", motor())]);
    assert_eq!(
        lines[0],
        "x.step: 1 body. Lengths in mm, places as (x, y, z)"
    );
    assert_starts(
        &lines[1..2],
        "body 1 \"motor\": 42 x 42 x 42, from (-21, -21, 0) to (21, 21, 42), ",
    );
    assert_has(
        &lines,
        "  4 holes, each 3 wide and 4.5 deep, open toward +z, 31 x 31 apart around (0, 0, 20): \
         (-15.5, -15.5, 20), (-15.5, 15.5, 20), (15.5, -15.5, 20), (15.5, 15.5, 20)",
    );
    assert_has(
        &lines,
        "  flat face toward -z, about 1760 mm2, from (-21, -21, 0) to (21, 21, 0)",
    );
    let shaft = assert_starts(
        &lines,
        "  shaft 5 wide and 20 long, then 22 wide and 2 long, along z, ",
    );
    assert!(shaft.contains("from (0, 0, 42) to (0, 0, 20)"), "{shaft}");
    assert!(
        shaft.contains("with a flat 2 from its middle toward +x from (0, 0, 30) to (0, 0, 42)"),
        "{shaft}"
    );
}

#[test]
fn step_a_square_on_a_shaft_is_told_once() {
    let middle = v3(0.0, 0.0, 26.0);
    let square = centered(v3(6.0, 6.0, 8.0), middle)
        .intersect(&pin(5.0, 40.0, ORIGIN))
        .unwrap();
    let s = joined(&[pin(5.0, 22.0, ORIGIN), square]);
    assert_starts(
        &listed(vec![body("spindle", s)]),
        "  shaft 10 wide and 22 long",
    );
    let ring = centered(v3(20.0, 20.0, 8.0), middle)
        .cut(&centered(v3(8.0, 8.0, 9.0), middle))
        .unwrap();
    let whole = pin(5.0, 30.0, ORIGIN).cut(&ring).unwrap();
    let line = assert_starts(
        &listed(vec![body("spindle", whole)]),
        "  shaft 10 wide and 30 long, along z",
    );
    assert!(
        line.contains(", with 4 flats 4 from its middle, one toward "),
        "{line}"
    );
    assert!(line.ends_with(", from (0, 0, 22) to (0, 0, 30)"), "{line}");
}

#[test]
fn step_holes_say_their_steps_their_mouth_and_which_way_they_open() {
    // a bearing seat over a smaller bore, a slot, and a hole for a flat head screw on the other side
    let sink = cone(
        4.0,
        2.0,
        2.0,
        RoundOptions {
            at: v3(50.0, 10.0, 0.0),
            ..RoundOptions::default()
        },
    );
    let mut s = brick(v3(60.0, 40.0, 10.0), ORIGIN);
    for tool in [
        pin(8.0, 20.0, v3(15.0, 20.0, -5.0)),
        pin(11.0, 10.0, v3(15.0, 20.0, 3.0)),
        joined(&[sink.unwrap(), pin(2.0, 20.0, v3(50.0, 10.0, 2.0))]),
        joined(&[
            brick(v3(10.0, 4.0, 20.0), v3(35.0, 28.0, -5.0)),
            pin(2.0, 20.0, v3(35.0, 30.0, -5.0)),
            pin(2.0, 20.0, v3(45.0, 30.0, -5.0)),
        ]),
    ] {
        s = s.cut(&tool).unwrap();
    }
    let lines = listed(vec![body("plate", s)]);
    assert_has(
        &lines,
        "  hole 16 wide and 3 deep, then 22 wide and 7 deep, through, along z, from (15, 20, 0) to \
         (15, 20, 10)",
    );
    assert_has(
        &lines,
        "  slot 4 wide, 14 long along x and 10 deep, through, along z, from (40, 30, 0) to \
         (40, 30, 10)",
    );
    assert_has(
        &lines,
        "  hole a cone from 8 to 4 wide and 2 deep, then 4 wide and 8 deep, through, along z, from \
         (50, 10, 0) to (50, 10, 10)",
    );
}

#[test]
fn step_a_chamfer_is_no_step_of_a_shaft() {
    let at = RoundOptions {
        at: v3(0.0, 0.0, 19.0),
        ..RoundOptions::default()
    };
    let s = joined(&[pin(5.0, 19.0, ORIGIN), cone(5.0, 4.0, 1.0, at).unwrap()]);
    assert_has(
        &listed(vec![body("pin", s)]),
        "  shaft 10 wide and 20 long, chamfered, along z, from (0, 0, 0) to (0, 0, 20)",
    );
}

#[test]
fn step_faces_without_a_radius_are_counted_so_a_soft_body_is_not_taken_for_a_plain_one() {
    let egg = sphere(5.0, RingOptions::default())
        .unwrap()
        .moved(Affine::scale(1.0, 1.2, 2.0, ORIGIN))
        .unwrap();
    let egg = egg.moved(shift(0.0, 0.0, 28.0)).unwrap();
    let knob = joined(&[pin(2.0, 20.0, ORIGIN), egg]);
    let line = assert_starts(&listed(vec![body("knob", knob)]), "  1 free-form face");
    assert_eq!(
        line,
        "  1 free-form face without a radius to name, about 583 mm2, from (-4.99, -5.976, 18.588) \
         to (4.99, 5.976, 38)"
    );
    let ball = sphere(5.0, RingOptions::default()).unwrap();
    let lines = listed(vec![body("ball", ball)]);
    assert!(!lines.iter().any(|l| l.contains("free-form")), "{lines:#?}");
}

#[test]
fn step_a_ring_is_as_wide_as_its_circles_and_not_as_its_facets() {
    // a coarse circle, whose facets end up to 0.2 mm before it
    let ring = cylinder(11.0, 7.0, coarse(ORIGIN))
        .unwrap()
        .cut(&cylinder(4.0, 9.0, coarse(v3(0.0, 0.0, -1.0))).unwrap())
        .unwrap();
    let moved = ring.moved(Affine::turn_z(1.3)).unwrap();
    assert!(moved.bounds().size().x < 21.9999);
    let lines = listed(vec![body("608", moved)]);
    assert_starts(
        &lines[1..2],
        "body 1 \"608\": 22 x 22 x 7, from (-11, -11, 0) to (11, 11, 7), ",
    );
    assert_has(
        &lines,
        "  hole 8 wide and 7 deep, through, along z, from (0, 0, 0) to (0, 0, 7)",
    );
}

#[test]
fn step_a_ball_is_as_large_as_its_exact_face() {
    let round = RingOptions {
        tolerance: coarse(ORIGIN).tolerance,
        ..RingOptions::default()
    };
    let ball = sphere(5.0, round)
        .unwrap()
        .moved(Affine::turn_x(1.3))
        .unwrap();
    assert!(ball.bounds().size().z < 9.9999);
    assert_starts(
        &listed(vec![body("ball", ball)])[1..2],
        "body 1 \"ball\": 10 x 10 x 10, from (-5, -5, -5) to (5, 5, 5), ",
    );
}

#[test]
fn step_bodies_come_by_size_copies_together_and_what_is_missing_first() {
    let screw = pin(1.5, 8.0, ORIGIN);
    let there = vec![place(shift(5.0, 0.0, 0.0)), place(shift(25.0, 0.0, 0.0))];
    let lines = listed(vec![
        body("small", brick(v3(2.0, 3.0, 4.0), ORIGIN)),
        body_at("screw", screw.clone(), there),
        body("screw (2)", screw.moved(shift(0.0, 40.0, 0.0)).unwrap()),
        missing("wing", spline(2), 50.0),
        body("block", brick(v3(30.0, 30.0, 30.0), ORIGIN)),
    ]);
    assert_eq!(
        lines[..3],
        [
            "x.step: 5 bodies, of which 1 COULD NOT BE READ. Lengths in mm, places as (x, y, z)",
            "whole: 51.5 x 51.5 x 50, from (-1.5, -1.5, 0) to (50, 50, 50), with the edges of what \
             could not be read",
            "NOT READ: body 4 \"wing\", because 2 of its faces are of a kind that is not read yet \
             (spline). Its edges span 50 x 50 x 50, from (0, 0, 0) to (50, 50, 50)",
        ]
    );
    let heads: Vec<&String> = lines
        .iter()
        .filter(|l| l.starts_with("body") || l.contains("alike"))
        .collect();
    assert_eq!(heads.len(), 3);
    assert!(heads[0].starts_with("body 5 \"block\""), "{}", heads[0]);
    assert!(
        heads[1].starts_with(
            "2 bodies alike, 2 \"screw\", 3 \"screw (2)\": 3 x 3 x 8, from (3.5, -1.5, 0) to \
             (6.5, 1.5, 8), "
        ) && heads[1].contains("It is there 3 times, with its middle at "),
        "{}",
        heads[1]
    );
    assert!(heads[2].starts_with("body 1 \"small\""), "{}", heads[2]);
}

#[test]
fn step_plates_that_differ_in_where_their_hole_is_are_no_copies() {
    let plate = brick(v3(40.0, 30.0, 5.0), ORIGIN);
    let bored = |x, y| plate.cut(&pin(2.0, 9.0, v3(x, y, -2.0))).unwrap();
    let left = bored(10.0, 10.0);
    let right = bored(30.0, 20.0).moved(shift(60.0, 0.0, 0.0)).unwrap();
    let same = left.moved(shift(0.0, 60.0, 0.0)).unwrap();
    let lines = listed(vec![
        body("left", left),
        body("right", right),
        body("left (2)", same),
    ]);
    assert_starts(&lines, "2 bodies alike, 1 \"left\", 3 \"left (2)\"");
    assert_starts(&lines, "body 2 \"right\"");
    for place in ["(10, 10, 0) to (10, 10, 5)", "(90, 20, 0) to (90, 20, 5)"] {
        let line = format!("  hole 4 wide and 5 deep, through, along z, from {place}");
        assert_has(&lines, &line);
    }
}

#[test]
fn step_a_body_without_any_edges_is_not_counted_into_the_whole_in_silence() {
    let damaged = StepFault::Damaged(ImportError::from(ImportErrorKind::Cycle));
    let lost = StepBody {
        span: None,
        ..missing("wing", damaged, 1.0)
    };
    let lines = listed(vec![
        body("block", brick(v3(30.0, 30.0, 30.0), ORIGIN)),
        lost,
    ]);
    assert_eq!(
        lines[1],
        "whole: 30 x 30 x 30, from (0, 0, 0) to (30, 30, 30), WITHOUT 1 body whose edges could not \
         be read either"
    );
    let why = ImportErrorKind::Cycle;
    assert_eq!(
        lines[2],
        format!("NOT READ: body 2 \"wing\", because its records are damaged: {why}")
    );
}

#[test]
fn step_a_long_listing_ends_in_time_and_says_how_to_get_the_rest() {
    // bodies of different sizes, so that none are alike, and more that cannot be read than have a line
    let numbered = |i: u32| {
        let size = v3(f64::from(i), 10.0, 10.0);
        body(&format!("part number {i}"), brick(size, ORIGIN))
    };
    let mut bodies: Vec<StepBody> = (1..=80).map(numbered).collect();
    bodies.extend((1..=12).map(|i| missing(&format!("shell {i}"), spline(i), i as f64)));
    let model = model(bodies);
    let text = model.listing("x.step");
    assert!(text.len() < 4000 && text.len() > 3000, "{}", text.len());
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines[2].starts_with("NOT READ: body 92 \"shell 12\""),
        "{}",
        lines[2]
    );
    assert!(
        lines[5].starts_with(
            "NOT READ: 9 smaller bodies, because of faces of a kind that is not read yet (spline): "
        ) && lines[5].ends_with(" and 3 more"),
        "{}",
        lines[5]
    );
    assert!(
        lines[6].starts_with("body 80 \"part number 80\": 80 x 10 x 10"),
        "{}",
        lines[6]
    );
    let last = "For one body with all it has, add its number or its name to the command";
    assert!(lines[lines.len() - 1].ends_with(last));
    // the body alone has all its faces
    let one = model.listing_of("x.step", model.find_body("3").unwrap());
    let one: Vec<&str> = one.lines().collect();
    assert_eq!(
        one[0],
        "x.step, one of 92 bodies. Lengths in mm, places as (x, y, z)"
    );
    assert_eq!(one.len(), 8, "{one:#?}");
}

#[test]
fn step_a_hole_is_only_through_when_its_axis_leaves_the_body() {
    let block = brick(v3(40.0, 40.0, 20.0), ORIGIN);
    let hole = block.cut(&pin(4.0, 20.0, v3(20.0, 20.0, 10.0))).unwrap();
    let told = |tool: &Solid| {
        let lines = listed(vec![body("a", hole.cut(tool).unwrap())]);
        assert_starts(&lines, "  hole 8 wide and 10 deep, open toward +z")
    };
    assert_has(
        &listed(vec![body("a", hole.clone())]),
        "  hole 8 wide and 10 deep, open toward +z, from (20, 20, 20) to (20, 20, 10)",
    );
    // a bottom like a ball, a square one, and a room inside of the block
    let middle = v3(20.0, 20.0, 10.0);
    let fine = RingOptions {
        at: middle,
        tolerance: Tolerance::new(0.001, 2.0).unwrap(),
        ..RingOptions::default()
    };
    let ball = told(&sphere(4.0, fine).unwrap());
    assert!(
        ball.starts_with(
            "  hole 8 wide and 10 deep, open toward +z, and free for about 4 more behind it, from \
             (20, 20, 20)"
        ),
        "{ball}"
    );
    let ends = "from (20, 20, 20) to (20, 20, 10)";
    let mouth = "  hole 8 wide and 10 deep, open toward +z";
    assert_eq!(
        told(&centered(v3(4.0, 4.0, 10.0), middle)),
        format!("{mouth}, and a narrower opening goes on in its bottom for about 5, {ends}")
    );
    assert_eq!(
        told(&centered(v3(4.0, 4.0, 30.0), middle)),
        format!("{mouth}, and a narrower opening goes through its bottom, {ends}")
    );
    assert_eq!(
        told(&centered(v3(20.0, 20.0, 6.0), v3(20.0, 20.0, 7.0))),
        format!("{mouth}, and free for about 6 more behind it, {ends}")
    );
}

#[test]
fn step_a_hole_around_a_hub_is_a_groove_also_when_the_hub_has_a_bore() {
    let foot = v3(0.0, 0.0, 2.0);
    let wheel = pin(20.0, 10.0, ORIGIN).cut(&pin(18.0, 9.0, foot)).unwrap();
    let hub = joined(&[wheel.clone(), pin(6.0, 8.0, foot)]);
    let bored = hub.cut(&pin(2.5, 30.0, v3(0.0, 0.0, -5.0))).unwrap();
    let groove = "  round groove 36 wide and 8 deep, open toward +z, from (0, 0, 10) to (0, 0, 2)";
    assert_has(&listed(vec![body("a", hub)]), groove);
    let lines = listed(vec![body("a", bored)]);
    assert_has(&lines, groove);
    assert_has(
        &lines,
        "  hole 5 wide and 10 deep, through, along z, from (0, 0, 0) to (0, 0, 10)",
    );
    // a short post leaves it a hole
    let post = joined(&[wheel, pin(6.0, 3.0, v3(5.0, 0.0, 2.0))]);
    let line = assert_starts(
        &listed(vec![body("a", post)]),
        "  hole 36 wide and 8 deep, open toward +z",
    );
    assert!(
        line.contains(", with something standing in it, from "),
        "{line}"
    );
}

#[test]
fn step_a_groove_for_a_key_is_no_flat() {
    let shaft = pin(7.0, 60.0, ORIGIN);
    let start = "  shaft 14 wide and 60 long, along z, ";
    let told = |s: &Solid| assert_starts(&listed(vec![body("a", s.clone())]), start);
    let key = shaft
        .cut(&brick(v3(5.0, 5.0, 30.0), v3(4.0, -2.5, 40.0)))
        .unwrap();
    let line = told(&key);
    assert!(
        line.ends_with(
            ", with a groove or step 5 wide, whose bottom is 4 from its middle, toward +x from \
             (0, 0, 40) to (0, 0, 60)"
        ),
        "{line}"
    );
    let two = key
        .cut(&brick(v3(5.0, 5.0, 30.0), v3(-9.0, -2.5, 40.0)))
        .unwrap();
    let line = told(&two);
    assert!(
        line.contains(
            ", with 2 grooves or steps 5 wide, each with its bottom 4 from its middle, toward "
        ) && line.ends_with(", from (0, 0, 40) to (0, 0, 60)"),
        "{line}"
    );
    let flat = shaft
        .cut(&brick(v3(5.0, 20.0, 30.0), v3(4.0, -10.0, 40.0)))
        .unwrap();
    let line = told(&flat);
    let end = ", with a flat 4 from its middle toward +x from (0, 0, 40) to (0, 0, 60)";
    assert!(line.ends_with(end), "{line}");
}

#[test]
fn step_two_halves_of_holes_with_a_wall_between_them_are_no_slot() {
    let mut s = brick(v3(60.0, 40.0, 20.0), ORIGIN);
    for (x, side) in [(20.0, -1.0), (40.0, 1.0)] {
        let half = pin(5.0, 40.0, v3(x, 20.0, -10.0))
            .intersect(&centered(
                v3(10.0, 20.0, 50.0),
                v3(x + 5.0 * side, 20.0, 0.0),
            ))
            .unwrap();
        s = s.cut(&half).unwrap();
    }
    let lines = listed(vec![body("a", s)]);
    assert_has(
        &lines,
        "  2 holes, each 10 wide and 20 deep, through, along z, round for 180 of 360 degrees, 20 \
         apart, at (20, 20, 0) and (40, 20, 0)",
    );
    assert!(!lines.iter().any(|l| l.contains("slot")), "{lines:#?}");
}

#[test]
fn step_copies_that_lie_another_way_round_have_a_box_of_their_own() {
    let bracket = brick(v3(30.0, 10.0, 5.0), ORIGIN);
    let there = vec![
        place(shift(0.0, 0.0, 0.0)),
        place(Affine::turn_z(90.0).then(shift(100.0, 0.0, 0.0))),
        place(shift(0.0, 50.0, 0.0)),
    ];
    let lines = listed(vec![body_at("bracket", bracket.clone(), there.clone())]);
    assert_eq!(
        lines[1..4],
        [
            "whole: 100 x 60 x 5, from (0, 0, 0) to (100, 60, 5)",
            "body 1 \"bracket\": 30 x 10 x 5, from (0, 0, 0) to (30, 10, 5), about 1500 mm3. It is \
             there 3 times, 2 of them this way round, with its middle 50 apart, at (15, 5, 2.5) and \
             (15, 55, 2.5)",
            "  turned, with its +x toward +y and its +z toward +z: 10 x 30 x 5, from (90, 0, 0) to \
             (100, 30, 5)",
        ]
    );
    // a pin looks the same after a turn around its axis
    let lines = listed(vec![body_at("pin", pin(2.0, 8.0, ORIGIN), there.clone())]);
    assert!(
        lines[2].contains("It is there 3 times, with its middle at "),
        "{}",
        lines[2]
    );
    assert!(!lines.iter().any(|l| l.contains("turned")), "{lines:#?}");
    // copies of what cannot be read count one by one too
    let lost = StepBody {
        places: vec![there[0], there[2]],
        span: Some(bracket.bounds()),
        ..missing("cover", spline(1), 1.0)
    };
    let end = "Its edges span 30 x 10 x 5, from (0, 0, 0) to (30, 10, 5). It is there 2 times, with \
        its middle 50 apart, at (15, 5, 2.5) and (15, 55, 2.5)";
    let lines = listed(vec![lost]);
    assert!(lines[2].ends_with(end), "{}", lines[2]);
}

#[test]
fn step_one_long_line_leaves_room_for_the_others() {
    // a pipe with many ribs beside a plate with a hole
    let ring = |i: u32| {
        let radius = if i.is_multiple_of(2) { 5.0 } else { 4.0 };
        pin(radius, 1.0, v3(0.0, 0.0, f64::from(i)))
    };
    let rings: Vec<Solid> = (0..40).map(ring).collect();
    let plate = brick(v3(20.0, 20.0, 5.0), ORIGIN)
        .cut(&pin(2.0, 9.0, v3(10.0, 10.0, -2.0)))
        .unwrap();
    let lines = listed(vec![
        body("pipe", joined(&rings)),
        body("plate", plate.clone()),
    ]);
    let pipe = assert_starts(
        &lines,
        "  shaft 10 wide and 1 long, then 8 wide and 1 long, ",
    );
    let rest = ", then 35 more steps, all between 8 and 10 wide, 40 long in all, along z, from ";
    assert!(pipe.contains(rest), "{pipe}");
    let hole = "  hole 4 wide and 5 deep, through, along z, from (10, 10, 0) to (10, 10, 5)";
    assert_has(&lines, hole);
    // a reason without end is cut
    let long = StepFault::Surface {
        kind: "surface ".repeat(1000).into(),
        faces: 1,
    };
    let lines = listed(vec![missing("odd", long, 5.0), body("plate", plate)]);
    let start = "NOT READ: body 1 \"odd\", because 1 of its faces is of a kind that is not read yet \
        (surface surface ";
    assert!(
        lines[2].starts_with(start) && lines[2].len() < 910 && lines[2].ends_with(" ..."),
        "{}",
        lines[2]
    );
    assert_has(&lines, hole);
}

#[test]
fn step_names_cannot_move_the_cursor_or_color_the_page() {
    let odd = "a\n\"b\"\u{1b}[31m\u{202e}c\u{e9}";
    let model = model(vec![body(odd, brick(v3(1.0, 1.0, 1.0), ORIGIN))]);
    let text = model.listing("x\u{1b}.step");
    assert!(text.starts_with("x .step: 1 body. "), "{text}");
    assert!(
        text.contains("body 1 \"a  b  [31m c\u{e9}\": 1 x 1 x 1"),
        "{text}"
    );
}

#[test]
fn step_a_hole_that_leans_is_as_deep_as_its_axis_and_leaning_copies_are_told_apart() {
    // through a plate of 10 mm along (1, 1, 2), so its axis meets the faces 5 mm apart in x and in y
    let plate = brick(v3(60.0, 60.0, 10.0), v3(-30.0, -30.0, 0.0));
    let leaning = |way: V3| {
        let way = Direction::new(way).unwrap();
        let options = RoundOptions {
            at: v3(0.0, 0.0, 5.0) - way.vector() * 30.0,
            axis: way,
            ..RoundOptions::default()
        };
        plate.cut(&cylinder(2.0, 60.0, options).unwrap()).unwrap()
    };
    let one = leaning(v3(1.0, 1.0, 2.0));
    let other = leaning(v3(1.0, -1.0, 2.0));
    assert_has(
        &listed(vec![body("a", one.clone())]),
        "  hole 4 wide and 12.247 deep, measured on its axis as it ends on a slope, through, along \
         (0.408, 0.408, 0.816), from (-2.5, -2.5, 0) to (2.5, 2.5, 10)",
    );
    let both = listed(vec![body("a", one), body("b", other)]);
    assert!(!both.iter().any(|l| l.contains("alike")), "{both:#?}");
    let second = "along (0.408, -0.408, 0.816), from (-2.5, 2.5, 0) to (2.5, -2.5, 10)";
    assert!(both.iter().any(|l| l.ends_with(second)), "{both:#?}");
    // the ends of a hole across a shaft are no planes
    let across = RoundOptions {
        at: v3(0.0, -15.0, 20.0),
        axis: Direction::new(v3(0.0, 1.0, 0.0)).unwrap(),
        ..RoundOptions::default()
    };
    let shaft = pin(5.0, 40.0, ORIGIN)
        .cut(&cylinder(1.5, 30.0, across).unwrap())
        .unwrap();
    assert_has(
        &listed(vec![body("a", shaft)]),
        "  hole 3 wide and up to 10 deep, through, along y, from (0, -5, 20) to (0, 5, 20)",
    );
}

#[test]
fn step_a_body_is_asked_for_by_its_number_its_name_or_a_part_of_it() {
    let names = ["Motor NEMA17", "Shaft", "Shaft collar", "7"];
    let brick = brick(v3(1.0, 2.0, 3.0), ORIGIN);
    let model = model(names.map(|n| body(n, brick.clone())).into());
    let row = |asked: &str| model.find_body(asked).map(BodyNumber::row);
    assert_eq!(
        [row("2"), row("nema"), row("collar")],
        [Ok(1), Ok(0), Ok(2)]
    );
    // a whole name wins over a part of another one, and a name over a number
    assert_eq!([row("Shaft"), row("7")], [Ok(1), Ok(3)]);
    let several = row("shaft").unwrap_err();
    assert!(matches!(&several, NoSuchBody::Several { bodies, .. } if bodies.len() == 2));
    assert_eq!(
        several.to_string(),
        "2 bodies have \"shaft\" in its name. There are 2 \"Shaft\", 3 \"Shaft collar\""
    );
    assert_eq!(
        row("9").unwrap_err().to_string(),
        "no body has \"9\" in its name. There are 1 \"Motor NEMA17\", 2 \"Shaft\", 3 \"Shaft \
         collar\", 4 \"7\""
    );
}

#[test]
fn step_patterns_of_holes_are_told_as_such() {
    let plate = brick(v3(60.0, 60.0, 4.0), v3(-30.0, -30.0, 0.0));
    let told = |places: &[(f64, f64)]| {
        let bored = places.iter().fold(plate.clone(), |s, &(x, y)| {
            s.cut(&pin(1.0, 9.0, v3(x, y, -2.0))).unwrap()
        });
        let line = assert_starts(
            &listed(vec![body("a", bored)]),
            &format!("  {} holes", places.len()),
        );
        line.split_once("along z, ").unwrap().1.to_owned()
    };
    let six: Vec<(f64, f64)> = (0..6)
        .map(|k| {
            let turned = Affine::turn_z(60.0 * f64::from(k)).point(v3(10.0, 0.0, 0.0));
            (turned.x, turned.y)
        })
        .collect();
    assert_eq!(
        told(&six),
        "evenly on a circle 20 wide around (0, 0, 0), one at (-10, 0, 0)"
    );
    assert_eq!(
        told(&[(1.0, 0.0), (4.5, 0.0), (8.0, 0.0)]),
        "in a row, 3.5 apart, from (1, 0, 0) to (8, 0, 0)"
    );
    assert_eq!(
        told(&[(1.0, 0.0), (1.0, 8.0)]),
        "8 apart, at (1, 0, 0) and (1, 8, 0)"
    );
    // one of the three is off, so nothing else is claimed
    assert_eq!(
        told(&[(1.0, 0.0), (4.5, 0.0), (8.0, 0.1)]),
        "at (1, 0, 0), (4.5, 0, 0), (8, 0.1, 0)"
    );
    // a trapezoid on a circle is no rectangle
    assert_eq!(
        told(&[(3.0, 4.0), (-3.0, 4.0), (4.0, -3.0), (-4.0, -3.0)]),
        "at (-4, -3, 0), (-3, 4, 0), (3, 4, 0), (4, -3, 0)"
    );
}
