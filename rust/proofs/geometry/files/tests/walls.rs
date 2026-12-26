//! Thin walls that a check passes. Those that are still open are ignored with their reason
//!
//! `cargo test --test walls -- --ignored` shows which of them still go wrong

use feruscad::{
    Basis, Body, Design, Direction, Exceptions, Move, Part, Point3, Printer, Relief, Solid,
    Subject, Verdict, degrees, mm,
};
use feruscad_kernel as kernel;
use feruscad_proofs_files::narrow::Walls;
use feruscad_proofs_files::{about, block, body, judged, part, rod, stair, stl_of};

/// A block 40 x 20 x 20 with two level bores along y, `web` apart, with their middle at `z`
fn two_bores(z: f64, web: f64) -> Solid {
    let bore = |x| rod(2.5, 30.0, [x, -5.0, z], Direction::Y);
    let one = block([40.0, 20.0, 20.0], [0.0; 3])
        .cut(&bore(15.0))
        .unwrap();
    one.cut(&bore(20.0 + web)).unwrap()
}

/// A plate 3 mm thick with a groove of 53 degrees that ends `web` over its other side
fn grooved(web: f64) -> Solid {
    let bar = block([3.0, 30.0, 3.0], [-1.5, -5.0, -1.5]);
    let bar = bar.moved(Move::turn(degrees(45.0), Direction::Y)).unwrap();
    let slim = Move::stretch(0.5, 1.0, 1.0, Point3::ORIGIN);
    let place = Move::shift((mm(20.0), mm(0.0), mm(web + 3.0 / 2.0_f64.sqrt())));
    let bar = bar.moved(slim.then(place)).unwrap();
    block([40.0, 20.0, 3.0], [0.0; 3]).cut(&bar).unwrap()
}

/// Two square pockets whose corners are `web` apart
fn corner_to_corner(web: f64) -> Solid {
    let at = 10.0 + web / 2.0_f64.sqrt();
    let one = block([40.0, 20.0, 20.0], [0.0; 3]).cut(&block([5.0, 5.0, 30.0], [5.0, 5.0, -5.0]));
    one.unwrap()
        .cut(&block([5.0, 5.0, 30.0], [at, at, -5.0]))
        .unwrap()
}

/// A prism along y with this outline in x and z
fn prism(outline: &[(f64, f64)]) -> Solid {
    let at: Vec<kernel::V2> = outline.iter().map(|&(x, z)| kernel::v2(x, z)).collect();
    let profile = kernel::Profile::new(kernel::Loop::polygon(&at).unwrap()).unwrap();
    let flat = kernel::extrude(&profile, 30.0, kernel::Tolerance::STANDARD).unwrap();
    let upright = Move::turn(degrees(90.0), Direction::X);
    Solid::from(flat).moved(upright).unwrap()
}

/// A bar with a dovetail slot whose lower edge comes within `web` of the outer side, 4 mm above the
/// bed. The wall beside it leans by 30 degrees and stands on its thin end
fn dovetailed(web: f64) -> Solid {
    let foot = 20.0 - web;
    let top = foot - 6.0 / 3.0_f64.sqrt();
    prism(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 10.0),
        (top, 10.0),
        (foot, 4.0),
        (4.0, 4.0),
        (4.0, 10.0),
        (0.0, 10.0),
    ])
}

/// A wall 1.6 mm thick and 20 mm high with a groove for a snap, 0.55 mm deep with its bottom at z 7
fn notched() -> Solid {
    prism(&[
        (0.0, 0.0),
        (1.6, 0.0),
        (1.6, 6.45),
        (1.05, 7.0),
        (1.6, 7.55),
        (1.6, 20.0),
        (0.0, 20.0),
    ])
}

/// A plate with an inlaid bar of width `wide` from the bed to its top
fn inlaid(wide: f64, tall: f64) -> Vec<Body> {
    let bar = block([20.0, wide, tall], [5.0, 5.0, 0.0]);
    let plate = block([30.0, 20.0, tall], [0.0; 3]).cut(&bar).unwrap();
    vec![body("plate", &plate, 1), body("bar", &bar, 2)]
}

/// A one-layer trim strip flush against one side of a plate
fn flush_trim(wide: f64) -> Vec<Body> {
    let plate = block([20.0, 20.0, 5.0], [0.0; 3]);
    let trim = block([wide, 20.0, 0.2], [20.0, 0.0, 0.0]);
    vec![body("plate", &plate, 1), body("trim", &trim, 2)]
}

/// An upright wall beside a block that has a 2:1 bottom bevel, so part of the bevel stays inside
/// the narrowed first layer
fn wall_beside_shallow_bevel(wide: f64) -> Solid {
    let base = prism(&[
        (0.0, 0.0),
        (8.0, 0.0),
        (10.0, 1.0),
        (10.0, 10.0),
        (0.0, 10.0),
    ])
    .moved(Move::shift((mm(29.5), mm(20.0), mm(0.0))))
    .unwrap();
    block([30.0, wide, 10.0], [0.0; 3]).join(&base).unwrap()
}

/// Body-width verdicts on a printer with a given first-layer height and 0.15 mm relief
fn widths_on_layer(part: Part, height_mm: f64) -> Vec<Verdict> {
    let text = format!(
        "{{\"format\": \"kit-printer\", \"version\": 1, \"first_layer\": {{\"relief_mm\": 0.15, \"height_mm\": {height_mm}}}}}"
    );
    let printer = Printer::parse(&text).unwrap();
    let design = Design::new(&printer, vec![part], vec![], vec![]).unwrap();
    let answers = match design.verify(&Exceptions::none()) {
        Ok(v) => v.report().answers.to_vec(),
        Err(r) => r.report.answers.to_vec(),
    };
    answers
        .into_iter()
        .filter(|a| a.subject == Subject::BodyWidth)
        .map(|a| a.verdict)
        .collect()
}

/// How thin the thinnest place really is
fn truth(s: &Solid) -> f64 {
    let faces = s
        .kernel()
        .places()
        .map(|t| t.map(|p| [p.x, p.y, p.z]))
        .collect();
    Walls::new(faces).thinnest(3.0, |_| true).unwrap().size
}

/// What the SDK says when the part asks for walls of 1 mm
fn width(s: &Solid) -> Verdict {
    let asked = part(s).with_least_width(mm(1.0)).unwrap();
    about(asked, Subject::BodyWidth)[0].verdict
}

fn judge_passes(s: &Solid) -> bool {
    judged(&stl_of(s), "wall min 1\n").contains("no wall is thinner")
}

#[test]
fn the_shapes_are_as_thin_as_they_are_meant_to_be() {
    for (s, size) in [
        (two_bores(5.0, 0.2), 0.2),
        (grooved(0.3), 0.3),
        (grooved(0.05), 0.05),
        (corner_to_corner(0.3), 0.3),
        (stair(300), 0.05),
        (dovetailed(0.25), 0.25),
        (notched(), 1.05),
    ] {
        assert!(
            (truth(&s) - size).abs() < 1e-3,
            "{} in place of {size}",
            truth(&s)
        );
    }
}

#[test]
fn what_each_check_does_find() {
    // halfway up the block, where the SDK cuts
    assert_eq!(width(&two_bores(10.0, 0.2)), Verdict::Fails(Basis::Sampled));
    assert_eq!(
        width(&corner_to_corner(0.3)),
        Verdict::Fails(Basis::Sampled)
    );
    assert_eq!(width(&stair(200)), Verdict::Fails(Basis::Sampled));
    assert!(!judge_passes(&two_bores(5.0, 0.2)));
    // without relief the inlaid bar fails as it should
    let bare = Part::of_bodies("thing", inlaid(0.45, 4.0))
        .unwrap()
        .with_least_width(mm(0.7))
        .unwrap();
    assert_eq!(
        widths_on_layer(bare, 0.2),
        [
            Verdict::Holds(Basis::Sampled),
            Verdict::Fails(Basis::Sampled)
        ]
    );
    // at a 0.2 mm first layer the relieved wall beside the bevel holds as it should
    let low = part(&wall_beside_shallow_bevel(0.9))
        .with_least_width(mm(0.8))
        .unwrap()
        .with_relief(Relief::ByPrinter)
        .unwrap();
    assert_eq!(widths_on_layer(low, 0.2), [Verdict::Holds(Basis::Sampled)]);
}

#[test]
#[ignore = "open: the SDK cuts halfway between flat faces and beside them, and nowhere else"]
fn two_level_bores_side_by_side_are_too_close_at_any_height() {
    assert_eq!(width(&two_bores(5.0, 0.2)), Verdict::Fails(Basis::Sampled));
}

#[test]
#[ignore = "open: the SDK drops all but the 256 largest levels and says nothing"]
fn a_neck_beside_a_stair_with_many_steps_is_too_thin() {
    assert_ne!(width(&stair(300)), Verdict::Holds(Basis::Sampled));
}

#[test]
fn a_groove_that_nearly_cuts_a_plate_leaves_a_thin_wall() {
    let passed = [0.3, 0.05].map(|web| judge_passes(&grooved(web)));
    assert_eq!(passed, [false; 2]);
}

#[test]
fn pockets_corner_to_corner_leave_a_thin_wall() {
    assert!(!judge_passes(&corner_to_corner(0.3)));
}

#[test]
#[ignore = "open: the SDK cuts halfway between flat faces and beside them, and nowhere else"]
fn a_groove_for_a_snap_makes_a_wall_too_thin() {
    let asked = part(&notched()).with_least_width(mm(1.2)).unwrap();
    assert_eq!(
        about(asked, Subject::BodyWidth)[0].verdict,
        Verdict::Fails(Basis::Sampled)
    );
}

#[test]
#[ignore = "open: the SDK takes a wall that stands on its thin end for a pointed tip"]
fn a_wall_beside_a_dovetail_stands_on_a_thin_foot() {
    assert_eq!(width(&dovetailed(0.25)), Verdict::Fails(Basis::Sampled));
    // without a request it has to warn
    assert!(about(part(&dovetailed(0.25)), Subject::BodyWidth)[0].is_warning);
}

#[test]
fn an_inlaid_body_in_a_relieved_part_still_keeps_its_wall_limit() {
    let narrow = Part::of_bodies("thing", inlaid(0.45, 4.0))
        .unwrap()
        .with_least_width(mm(0.7))
        .unwrap()
        .with_relief(Relief::ByPrinter)
        .unwrap();
    assert_eq!(
        widths_on_layer(narrow, 0.2),
        [
            Verdict::Holds(Basis::Sampled),
            Verdict::Fails(Basis::Sampled)
        ]
    );

    let hair = Part::of_bodies("thing", inlaid(0.1, 10.0))
        .unwrap()
        .with_least_width(mm(0.8))
        .unwrap()
        .with_relief(Relief::By(mm(0.5)))
        .unwrap();
    assert_eq!(
        widths_on_layer(hair, 0.2),
        [
            Verdict::Holds(Basis::Sampled),
            Verdict::Fails(Basis::Sampled)
        ]
    );

    let trim = Part::of_bodies("thing", flush_trim(0.66))
        .unwrap()
        .with_least_width(mm(0.8))
        .unwrap()
        .with_relief(Relief::ByPrinter)
        .unwrap();
    assert_eq!(
        widths_on_layer(trim, 0.2),
        [
            Verdict::Holds(Basis::Sampled),
            Verdict::Fails(Basis::Sampled)
        ]
    );
}

#[test]
fn a_wall_in_a_relieved_first_layer_above_0_2_mm_holds_beside_a_bevel() {
    let relieved = part(&wall_beside_shallow_bevel(0.9))
        .with_least_width(mm(0.8))
        .unwrap()
        .with_relief(Relief::ByPrinter)
        .unwrap();
    assert_eq!(
        widths_on_layer(relieved, 0.3),
        [Verdict::Holds(Basis::Sampled)]
    );
}
