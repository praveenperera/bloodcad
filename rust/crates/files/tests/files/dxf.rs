use std::f64::consts::PI;

use bloodcad_files::{
    Dxf, DxfOptions, DxfOutline, FileUnit, ImportError, ImportErrorKind, ScaleSource, read_dxf,
};
use bloodcad_kernel::{Chain, Path, ShapeErrorKind, Tolerance, extrude, trig, v2};

use super::support::{assert_near, on_line};

/// A DXF file from codes and values between blanks
fn text(entities: &str, header: &str) -> String {
    let start = "0\nSECTION\n2\nHEADER\n";
    let words: String = entities
        .split_whitespace()
        .map(|w| format!("{w}\n"))
        .collect();
    format!("{start}{header}  0\nENDSEC\n  0\nSECTION\n  2\nENTITIES\n{words}0\nENDSEC\n0\nEOF\n")
}

fn read_with(entities: &str, header: &str, options: &DxfOptions) -> Result<Dxf, ImportError> {
    read_dxf(text(entities, header).as_bytes(), options)
}

fn read(entities: &str) -> Dxf {
    read_with(entities, "", &DxfOptions::default()).unwrap()
}

fn refused(entities: &str) -> ImportError {
    read_with(entities, "", &DxfOptions::default()).unwrap_err()
}

/// The areas of all outlines with their holes
fn areas(d: &Dxf) -> Vec<f64> {
    let drawing = d.drawing().unwrap();
    drawing.profiles().iter().map(|p| p.area()).collect()
}

#[track_caller]
fn assert_area(d: &Dxf, wanted: f64, off: f64) {
    let found = areas(d);
    assert_eq!(found.len(), 1);
    assert_near(found[0], wanted, off);
}

fn open(o: &DxfOutline) -> &Path {
    match &o.chain {
        Chain::Open(path) => path,
        Chain::Closed(_) => panic!("the ends are apart"),
    }
}

fn end(p: &Path) -> bloodcad_kernel::V2 {
    p.curves().last().unwrap().to_point()
}

fn out_of_reach() -> ImportErrorKind {
    ImportErrorKind::Shape(ShapeErrorKind::OutOfReach.into())
}

#[test]
fn lines_and_an_arc_in_any_order_and_direction_make_one_profile() {
    // a door shape of 10 by 20 with a round top, and a round hole
    let d = read(
        "0 LINE 8 cut 10 0 20 0 11 10 21 0  0 ARC 8 cut 10 5 20 20 40 5 50 0 51 180
         0 LINE 8 cut 10 10 20 20 11 10 21 0  0 LINE 8 cut 10 0 20 20 11 0 21 0
         0 CIRCLE 8 holes 10 5 20 10 40 2",
    );
    let layers: Vec<&str> = d.outlines.iter().map(|o| o.layer.as_str()).collect();
    assert_eq!((layers, d.skipped.len()), (vec!["cut", "holes"], 0));
    let area = 200.0 + 12.5 * PI - 4.0 * PI;
    assert_area(&d, area, 1e-9);
    let drawing = d.drawing().unwrap();
    let s = extrude(&drawing.profiles()[0], 3.0, Tolerance::STANDARD).unwrap();
    assert_near(s.volume(), 3.0 * area, 0.6);
    assert_eq!((s.euler(), s.self_crossing().unwrap()), (0, None));
}

fn arched(bulge: &str, extra: &str) -> Dxf {
    read(&format!(
        "0 LWPOLYLINE 8 0 90 4 70 1 {extra} 10 0 20 0 10 10 20 0 10 10 20 10 42 {bulge} 10 0 20 10"
    ))
}

#[test]
fn bulges_turn_to_the_side_of_their_sign_also_in_a_mirrored_plane() {
    // the top runs from (10, 10) to (0, 10) as half a circle
    assert_area(&arched("1", ""), 100.0 + 12.5 * PI, 1e-9);
    assert_area(&arched("-1", ""), 100.0 - 12.5 * PI, 1e-9);
    let below = arched("1", "210 0 220 0 230 -1 38 4");
    let b = below.drawing().unwrap().bounds();
    assert_near(b.low().x, -10.0, 1e-9);
    assert_near(b.high().x, 0.0, 1e-9);
    assert_near(b.high().y, 15.0, 0.0101);
    assert_eq!(arched("1", "230 -1 38 4").outlines[0].height, -4.0);
}

#[test]
fn old_polylines_are_read() {
    let old = read(
        "0 POLYLINE 8 a 66 1 70 1 30 2 0 VERTEX 8 a 10 0 20 0 0 VERTEX 8 a 10 6 20 0 42 0.5
         0 VERTEX 8 a 10 6 20 6 0 SEQEND 8 a",
    );
    // a bulge of a half over a chord of 6: the radius is 3.75
    let turn = 4.0 * trig::atan(0.5);
    let area = 18.0 + 3.75 * 3.75 / 2.0 * (turn - trig::sin(turn));
    assert_area(&old, area, 1e-9);
    assert_eq!(old.outlines[0].height, 2.0);
    // grids are left out, and so are the control points of a spline whose curve is there
    let points = "0 VERTEX 10 0 20 0 0 VERTEX 10 4 20 0 0 VERTEX 70 16 10 9 20 9
                  0 VERTEX 10 0 20 3 0 SEQEND";
    let both = read(&format!(
        "0 POLYLINE 70 1 {points} 0 POLYLINE 70 16 {points}"
    ));
    assert_area(&both, 6.0, 1e-12);
    assert_eq!(both.skipped, [("POLYLINE".into(), 1)]);
    // in space, all points have to be at one height
    let flat = "0 POLYLINE 70 9 0 VERTEX 10 0 20 0 30 5 0 VERTEX 10 4 20 0 30 5
                0 VERTEX 10 0 20 3 30 5 0 SEQEND";
    assert_eq!(read(flat).outlines[0].height, 5.0);
    let bent = refused(&flat.replace("3 30 5", "3 30 6"));
    assert_eq!(bent.kind, ImportErrorKind::Unsupported);
    let cut = refused("0 POLYLINE 70 1 0 VERTEX 10 0 20 0");
    assert_eq!(cut, on_line(ImportErrorKind::Truncated, 12));
}

/// Nine points with weights that give an exact circle of radius 5
const CIRCLE: &str = "0 SPLINE 8 0 70 8 71 2 72 12 73 9 40 0 40 0 40 0 40 1 40 1 40 2 40 2 40 3
    40 3 40 4 40 4 40 4 41 1 41 W 41 1 41 W 41 1 41 W 41 1 41 W 41 1 10 5 20 0 10 5 20 5
    10 0 20 5 10 -5 20 5 10 -5 20 0 10 -5 20 -5 10 0 20 -5 10 5 20 -5 10 5 20 0";

#[test]
fn ellipses_and_splines_are_read() {
    let e = read("0 ELLIPSE 8 0 10 1 20 2 11 3 21 4 40 0.5 41 0 42 6.283185307179586");
    assert_area(&e, 12.5 * PI, 1e-9);
    let c = read(&CIRCLE.replace('W', "0.7071067811865476"));
    // the arcs may be 0.0011 mm off along a length of 31 mm
    assert_area(&c, 25.0 * PI, 0.035);
    for curve in c.outlines[0].chain.curves() {
        assert_near(curve.at(0.5).len(), 5.0, 0.0011);
    }
}

#[test]
fn the_unit_comes_from_the_file_or_from_the_caller() {
    let square = "0 LWPOLYLINE 70 1 10 0 20 0 10 1 20 0 10 1 20 1 10 0 20 1";
    let own = DxfOptions::default();
    let named = |code: &str| format!("9\n$INSUNITS\n 70\n     {code}\n");
    let inch = read_with(square, &named("1"), &own).unwrap();
    assert_area(&inch, 25.4 * 25.4, 1e-9);
    assert_eq!(inch.scale.source, ScaleSource::File);
    let options = DxfOptions {
        unit: Some(FileUnit::Centimeter),
        ..DxfOptions::default()
    };
    // also when the file has a unit that nobody knows
    for code in ["1", "3"] {
        let told = read_with(square, &named(code), &options).unwrap();
        assert_area(&told, 100.0, 1e-9);
        assert_eq!(told.scale.source, ScaleSource::Caller);
    }
    let unknown = read_with(square, &named("3"), &own).unwrap_err();
    assert_eq!(unknown, on_line(ImportErrorKind::BadUnit, 8));
    // a file that says nothing, or that it has no unit
    for header in [String::new(), named("0")] {
        let silent = read_with(square, &header, &own).unwrap();
        assert_area(&silent, 1.0, 1e-12);
        assert_eq!(silent.scale.source, ScaleSource::Assumed);
    }
}

#[test]
fn a_layer_can_be_chosen_and_what_is_left_out_is_counted() {
    let all = "0 CIRCLE 8 a 10 0 20 0 40 2 0 CIRCLE 8 b 10 9 20 0 40 3 0 TEXT 8 a 1 hi
               0 TEXT 8 b 1 ho 0 INSERT 8 a 2 bolt";
    let layer = |name: &str| DxfOptions {
        layer: Some(name.into()),
        ..DxfOptions::default()
    };
    let d = read_with(all, "", &layer("a")).unwrap();
    assert_area(&d, 4.0 * PI, 1e-9);
    assert_eq!(d.skipped, [("TEXT".into(), 1), ("INSERT".into(), 1)]);
    assert_eq!(read(all).skipped[0], ("TEXT".into(), 2));
    let none = read_with(all, "", &layer("c")).unwrap_err();
    assert_eq!(none, ImportErrorKind::Empty.into());
}

#[test]
fn open_and_branching_lines_stay_open_and_make_no_profile() {
    let is_open = |d: &Dxf| {
        assert_eq!(
            d.drawing().unwrap_err(),
            ImportErrorKind::OpenOutline.into()
        );
    };
    let row = read("0 LINE 10 0 20 0 11 5 21 0 0 LINE 10 5 20 5 11 5 21 0");
    assert_eq!(row.outlines.len(), 1);
    assert_eq!(open(&row.outlines[0]).curves().len(), 2);
    is_open(&row);
    // a triangle with a fourth line at one corner
    let star = read(
        "0 LINE 10 0 20 0 11 5 21 0 0 LINE 10 5 20 0 11 5 21 5 0 LINE 10 5 20 5 11 0 21 0
         0 LINE 10 0 20 0 11 -5 21 0",
    );
    assert_eq!(star.outlines.len(), 2);
    is_open(&star);
}

#[test]
fn damaged_files_are_refused_with_the_line() {
    use ImportErrorKind::{BadNumber, BadSyntax, Empty, Truncated, Unsupported};
    let options = DxfOptions::default();
    let raw = |data: &[u8]| read_dxf(data, &options).unwrap_err();
    let good = text("0 CIRCLE 8 0 10 0 20 0 40 5", "");
    let lines = good.lines().count();
    let cut = raw(&good.as_bytes()[..good.len() - 6]);
    assert_eq!(cut, on_line(Truncated, lines - 2));
    assert_eq!(raw(b"not a dxf file"), on_line(BadNumber, 1));
    assert_eq!(raw(b""), Truncated.into());
    let binary = raw(b"AutoCAD Binary DXF\r\n\x1a\x00");
    assert_eq!(binary, on_line(Unsupported, 1));
    let unnamed = raw(b"0\nSECTION\n9\nHEADER\n0\nEOF\n");
    assert_eq!(unnamed, on_line(BadSyntax, 4));
    let headless = raw(b"0\nSECTION\n2\nENTITIES\n10\n1\n0\nEOF\n");
    assert_eq!(headless, on_line(BadSyntax, 6));
    for (entities, kind, line) in [
        ("0 CIRCLE 8 0 10 0 20 0 40 five", BadNumber, 20),
        ("0 CIRCLE 8 0 10 0 20 0", BadNumber, 12),
        ("0 CIRCLE 10 0 20 0 40 -5", BadNumber, 12),
        ("0 LINE 10 0 20 0 30 0 11 5 21 0 31 1", Unsupported, 12),
        ("0 CIRCLE 10 0 20 0 40 5 210 1 220 0 230 0", Unsupported, 12),
        ("0 ELLIPSE 10 0 20 0 11 1 21 0 40 1.5", BadNumber, 12),
        // the angle between ends this far apart is no number, and not a whole turn
        (
            "0 ELLIPSE 10 0 20 0 11 1 21 0 40 1 41 -1e308 42 1e308",
            BadNumber,
            12,
        ),
        ("0 LWPOLYLINE 70 1", BadSyntax, 12),
        ("0 LWPOLYLINE 20 1 10 1", BadSyntax, 14),
        ("0 SPLINE 71 3 40 0 40 1 10 0 20 0 10 1 20 1", BadSyntax, 12),
        ("0 SPLINE 71 3 11 0 21 0 11 4 21 4", Unsupported, 12),
        (
            "0 SPLINE 71 1 40 0 40 1 40 0 40 1 10 0 20 0 10 1 20 1",
            BadNumber,
            12,
        ),
        ("0 CIRCLE 10 0 20 0 40 2e6", out_of_reach(), 12),
        (
            "0 LINE 10 0 20 0 30 1e20 11 10 21 0 31 1e20",
            out_of_reach(),
            12,
        ),
        ("0 CIRCLE 10 0 20 0 30 -1e20 40 5", out_of_reach(), 12),
    ] {
        assert_eq!(refused(entities), on_line(kind, line), "{entities}");
    }
    assert_eq!(refused(""), Empty.into());
}

#[test]
fn many_lines_from_one_point_stay_apart_and_do_not_take_forever() {
    let rays = (1..=20_000).map(|x| format!("0 LINE 8 0 10 0 20 0 11 {x} 21 1  "));
    let d = read(&rays.collect::<String>());
    assert_eq!(d.outlines.len(), 20_000);
    assert_eq!(end(open(&d.outlines[7])), v2(8.0, 1.0));
}

#[test]
fn arcs_around_far_centers_stop_at_the_limit_of_curves() {
    // a flat arc of 80 m around a center 2 km away takes some hundred lines, there and back
    let there = "10 0 20 0 42 0.01 10 80000 20 0 42 0.01 ".repeat(1000);
    let most = 200_000;
    let found = refused(&format!("0 LWPOLYLINE 8 0 {there}"));
    assert_eq!(found, on_line(ImportErrorKind::TooMany { most }, 12));
    // and so do many entities
    let some = "10 0 20 0 42 0.01 10 80000 20 0 42 0.01 ".repeat(100);
    let found = refused(&format!("0 LWPOLYLINE 8 0 {some} ").repeat(10));
    assert_eq!(found.kind, ImportErrorKind::TooMany { most });
}

#[test]
fn a_spline_of_high_degree_keeps_the_bends_between_its_regular_places() {
    // it crosses the line between its ends at a quarter, a half and three quarters
    let knots = format!("{}{}", "40 0 ".repeat(8), "40 1 ".repeat(8));
    let (low, high) = ("44.642857142857146", "116.07142857142857");
    let heights = [
        "0".into(),
        "0".into(),
        format!("-{low}"),
        high.into(),
        format!("-{high}"),
        low.into(),
        "0".into(),
        "0".into(),
    ];
    let points = heights.iter().enumerate();
    let points: String = points
        .map(|(i, y)| format!("10 {} 20 {y} ", i as f64 * 10.0 / 7.0))
        .collect();
    let d = read(&format!("0 SPLINE 8 0 71 7 {knots}{points}"));
    let ends = open(&d.outlines[0]).curves().iter().map(|c| c.to_point().y);
    assert_near(ends.fold(0.0, f64::min), -3.522_955_261_267_291_4, 0.05);
}

#[test]
fn a_control_point_with_next_to_no_weight_has_next_to_no_pull() {
    // each hides the middle point, so what is left is the line between the ends
    for (w, pull) in [("1e-3", 1e-3), ("1e-10", 1e-10), ("1e-100", 1e-100)] {
        let d = read(&format!(
            "0 SPLINE 8 0 71 2 40 0 40 0 40 0 40 1 40 1 40 1 10 0 20 0 10 5 20 5 10 10 20 0
             41 1 41 {w} 41 1"
        ));
        let path = open(&d.outlines[0]);
        for c in path.curves() {
            let y = c.to_point().y;
            assert!(y >= -1e-6 && y <= 5.0 * pull / (1.0 + pull) + 1e-4);
        }
        assert_near(end(path).x, 10.0, 1e-9);
    }
    // the middle point of a quarter circle weighs half the root of two
    let round = read(
        "0 SPLINE 8 0 71 2 40 0 40 0 40 0 40 1 40 1 40 1 10 5 20 0 10 5 20 5 10 0 20 5
         41 1 41 0.7071067811865476 41 1",
    );
    for c in open(&round.outlines[0]).curves() {
        assert_near(c.to_point().len(), 5.0, 1e-3);
    }
}

#[test]
fn outlines_above_each_other_join_at_their_own_heights() {
    let square = "0 LINE 8 0 10 0 20 0 30 Z 11 5 21 0 31 Z  0 LINE 8 0 10 5 20 0 30 Z 11 5 21 5 31 Z
                  0 LINE 8 0 10 5 20 5 30 Z 11 0 21 5 31 Z  0 LINE 8 0 10 0 20 5 30 Z 11 0 21 0 31 Z ";
    let all = ["0", "1", "2", "-3"].map(|z| square.replace('Z', z));
    let d = read(&all.concat());
    let heights: Vec<f64> = d.outlines.iter().map(|o| o.height).collect();
    assert_eq!(heights, [0.0, 1.0, 2.0, -3.0]);
    for o in &d.outlines {
        let Chain::Closed(l) = &o.chain else {
            panic!("four sides close");
        };
        assert_near(l.area().abs(), 25.0, 1e-9);
    }
}

#[test]
fn rounding_dots_and_invisible_entities_do_not_spoil_the_others() {
    // a side with a bulge that turns around a center 2500 m away
    let flat =
        read("0 LWPOLYLINE 8 0 70 1 10 0 20 0 42 0.00001 10 100 20 0 10 100 20 50 10 0 20 50");
    assert_area(&flat, 5000.0, 0.1);
    let noisy = read("0 LINE 8 0 10 0 20 0 30 0 11 5 21 0 31 1e-15");
    assert_eq!((noisy.outlines.len(), noisy.outlines[0].height), (1, 0.0));
    // the third side is shorter than the distance over which ends meet
    let short = read(
        "0 LINE 10 0 20 0 11 10 21 0 0 LINE 10 10 20 0 11 0 21 10 0 LINE 10 0 20 10 11 0 21 9.9995
         0 LINE 10 0 20 9.9995 11 0 21 0",
    );
    assert_area(&short, 50.0, 0.01);
    let dot = read("0 LWPOLYLINE 8 0 70 0 10 3 20 3 0 CIRCLE 10 0 20 0 40 5");
    assert_eq!((dot.outlines.len(), dot.skipped.len()), (1, 0));
    // half of an ellipse 100 mm long and next to no wide, whose ends nearly meet
    let long = read(
        "0 ELLIPSE 10 0 20 0 11 100 21 0 40 0.000001 41 1.5707963267948966 42 4.71238898038469
         0 CIRCLE 10 200 20 0 40 10",
    );
    assert_eq!(long.outlines.len(), 2);
    let secret = read("0 CIRCLE 10 0 20 0 40 5 0 CIRCLE 60 1 10 0 20 0 40 2");
    assert_area(&secret, 25.0 * PI, 1e-9);
    assert_eq!(secret.skipped, [("CIRCLE".into(), 1)]);
    let marked = format!("\u{feff}{}", text("0 CIRCLE 10 0 20 0 40 5", ""));
    let marked = read_dxf(marked.as_bytes(), &DxfOptions::default()).unwrap();
    assert_area(&marked, 25.0 * PI, 1e-9);
}

#[test]
fn entities_have_a_limit_also_when_they_say_nothing() {
    let most = 4_000_000;
    let found = refused(&"0 A ".repeat(most + 1));
    assert_eq!(
        found,
        on_line(ImportErrorKind::TooMany { most }, 10 + 2 * (most + 1))
    );
}
