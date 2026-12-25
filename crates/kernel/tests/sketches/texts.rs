//! Outlines as SVG paths

use feruscad_kernel::{Affine2, Curve, Drawing, Loop, Path, Profile, RectanglePosition, v2};

use crate::assert_near;

fn disc(radius: f64) -> Drawing {
    Profile::new(Loop::circle(radius).unwrap()).unwrap().into()
}

#[test]
fn outlines_become_svg_paths_with_y_downward() {
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    assert_eq!(p.svg_path(), "M 0 0");
    p.line_to(v2(4.0, 0.0)).unwrap();
    p.arc_through(v2(5.0, 1.0), v2(4.0, 2.0)).unwrap();
    p.cubic_to(v2(3.0, 3.0), v2(1.0, 3.0), v2(0.0, 2.5))
        .unwrap();
    let open = "M 0 0 L 4 0 A 1 1 0 0 0 4 -2 C 3 -3 1 -3 0 -2.5";
    assert_eq!(p.svg_path(), open);
    assert!(p.is_counterclockwise());
    assert_eq!(p.close().unwrap().svg_path(), format!("{open} L 0 0 Z"));
    let mut back = Path::start(v2(0.0, 0.0)).unwrap();
    back.sagitta_arc_to(v2(2.0, 0.0), 1.0).unwrap();
    assert!(!back.is_counterclockwise());
    // a hole runs the other way, and a stretched circle has the axes of its ellipse
    let text = disc(2.0).cut(&disc(1.0)).unwrap().svg_path();
    assert!(text.contains("A 2 2 0 0 0") && text.contains("A 1 1 0 0 1"));
    assert!(!text.contains("A 1 1 0 0 0"), "{text}");
    let wider = Affine2::stretch(1.5, v2(1.0, 1.0), v2(0.0, 0.0)).unwrap();
    let tilted = disc(2.0).moved(wider).unwrap().svg_path();
    let is_tilted = tilted.contains("A 3 2 -45 0 0") || tilted.contains("A 2 3 45 0 0");
    assert!(is_tilted, "{tilted}");
}

#[test]
fn loops_meet_where_their_edges_do() {
    let l = Loop::rectangle(4.0, 4.0, RectanglePosition::default()).unwrap();
    let circle = |radius| Loop::circle(radius).unwrap();
    assert!(l.meets(&circle(2.5)) && l.meets(&circle(2.0)) && l.meets(&l));
    assert!(!l.meets(&circle(1.9)) && !l.meets(&circle(3.0)));
    let far = Loop::rectangle(1.0, 1.0, RectanglePosition::Center(v2(9.0, 0.0))).unwrap();
    assert!(!l.meets(&far));
}

#[test]
fn a_whole_turn_takes_two_arcs() {
    // an arc back to its own start would vanish in SVG
    let round = [Curve::Arc {
        from: v2(3.0, 0.0),
        to: v2(3.0, 0.0),
        center: v2(0.0, 0.0),
        u: v2(3.0, 0.0),
        v: v2(0.0, 3.0),
        start: 0.0,
        sweep: std::f64::consts::TAU,
    }];
    let l = Loop::from_curves(&round).unwrap();
    assert_near(l.area(), 9.0 * std::f64::consts::PI, 1e-9);
    assert_eq!(l.svg_path(), "M 3 0 A 3 3 0 0 0 -3 0 A 3 3 0 0 0 3 0 Z");
}

#[test]
fn a_tiny_sweep_on_a_huge_radius_stays_in_svg() {
    // R = 100_000 mm, chord = 0.0002 mm -> sweep = 2e-9 rad < 1e-9 * PI
    let r = 100_000.0;
    let sweep = 2e-9_f64;
    let center = v2(0.0, r);
    let u = v2(0.0, -r);
    let v = v2(r, 0.0);
    let from = v2(0.0, 0.0);
    // R * (1 - cos(2e-9)) = 2e-13 mm, far below MEET
    let to = v2(0.0002, 0.0);
    let tip = v2(0.0001, 1.0);
    let curves = [
        Curve::Arc {
            from,
            to,
            center,
            u,
            v,
            start: 0.0,
            sweep,
        },
        Curve::Line { from: to, to: tip },
        Curve::Line {
            from: tip,
            to: from,
        },
    ];
    let l = Loop::from_curves(&curves).unwrap();
    let svg = l.svg_path();
    assert_eq!(
        svg,
        "M 0 0 A 100000 100000 0 0 0 0.0002 0 L 0.0001 -1 L 0 0 Z"
    );
}
