use std::f64::consts::TAU;

use super::{Profile, loops_meet};
use crate::affine::Affine2;
use crate::curve::Curve;
use crate::drawing::Drawing;
use crate::error::{Excess, ShapeError, ShapeErrorKind};
use crate::path::{Loop, Path, RectanglePosition};
use crate::plane::{Plane, PlaneName};
use crate::solid::Solid;
use crate::sweep::extrude;
use crate::tolerance::{MOST_DRAWN, Tolerance};
use crate::trig::asin;
use crate::vector::{V2, v2};

fn circle(radius: f64) -> Loop {
    Loop::circle(radius).unwrap()
}

fn aside(l: &Loop, x: f64) -> Loop {
    l.moved(Affine2::shift(x, 0.0)).unwrap()
}

/// The same circle with other places for its corners
fn turned_circle(radius: f64, degrees: f64) -> Loop {
    circle(radius).moved(Affine2::turn(degrees)).unwrap()
}

fn raised(d: Drawing) -> Solid {
    d.on(Plane::named(PlaneName::Xy, 0.0).unwrap())
        .extrude(1.0, Tolerance::STANDARD)
        .unwrap()
}

fn refusal<T>(made: Result<T, ShapeError>) -> Option<ShapeErrorKind> {
    made.err().map(|e| e.kind)
}

#[test]
fn strips_thinner_than_the_chord_get_enough_facets() {
    // what a circle leaves above a line at 0.004 mm below its top is a crescent of 2/3 of width
    // times height
    let half = (4.0f64 - 1.996 * 1.996).sqrt();
    let mut path = Path::start(v2(half, 1.996)).unwrap();
    path.arc_through(v2(0.0, 2.0), v2(-half, 1.996)).unwrap();
    let drawn = Profile::new(path.close().unwrap()).unwrap();
    // the same, cut out of the circle by a square that ends at that line
    let disc = Drawing::from(Profile::new(circle(2.0)).unwrap());
    let square = Loop::rectangle(10.0, 10.0, RectanglePosition::Center(v2(0.0, -3.004)));
    let square = Drawing::from(Profile::new(square.unwrap()).unwrap());
    let left = disc.cut(&square).unwrap();
    assert_eq!(left.profiles().len(), 1);
    let area = 4.0 * asin(half / 2.0) - 1.996 * half;
    assert!((area - 0.004 * half * 4.0 / 3.0).abs() < 1e-5);
    for cap in [&drawn, &left.profiles()[0]] {
        assert!((cap.area() - area).abs() < 1e-9);
        // the facets only have to stay within 0.01 mm
        let part = extrude(cap, 1.0, Tolerance::STANDARD).unwrap();
        assert_eq!(part.self_crossing().unwrap(), None);
        assert!(part.volume() > 0.7 * area && part.volume() < area);
    }
    // two profiles with 0.003 mm and less between them, where facets that turn by 8 degrees reach
    // across. The facets of both get finer until they stay apart
    for gap in [0.003, 0.001, 0.0001] {
        let ring = Profile::with_holes(circle(5.0), vec![circle(4.0)]).unwrap();
        let inner = Profile::new(turned_circle(4.0 - gap, 3.0)).unwrap();
        let both = Drawing::checked(vec![ring, inner]).unwrap();
        let (wanted, off) = (both.area(), 0.01 * both.edge_length());
        let tight = raised(both);
        assert_eq!(tight.shell_count(), 2);
        assert_eq!(tight.self_crossing().unwrap(), None, "{gap}");
        assert!((tight.volume() - wanted).abs() < off);
    }
    // real crossings are still found
    let out = aside(&circle(1.0), 1.0001);
    assert_eq!(
        refusal(Profile::with_holes(circle(2.0), vec![out])),
        Some(ShapeErrorKind::SelfCrossing)
    );
}

#[test]
fn more_facets_never_hide_a_real_crossing() {
    // the hole reaches 0.0001 mm out of the disc, and only the first facets show it
    let disc = circle(50.0);
    let hole = turned_circle(1.0, 2.0);
    let out = aside(&hole, 49.0001);
    assert_eq!(
        refusal(Profile::with_holes(disc.clone(), vec![out.clone()])),
        Some(ShapeErrorKind::SelfCrossing)
    );
    // a wall of 0.0001 mm at the same place is thin, but right
    let thin = Profile::with_holes(disc.clone(), vec![aside(&hole, 48.9999)]).unwrap();
    let part = extrude(&thin, 1.0, Tolerance::STANDARD).unwrap();
    assert_eq!((part.self_crossing().unwrap(), part.euler()), (None, 0));
    assert!((part.volume() - thin.area()).abs() < 0.01 * TAU * 51.0);
    assert!(loops_meet(&[disc, out]).unwrap());
    assert!(!loops_meet(thin.loops()).unwrap());
    // smooth joints part slowly and are no crossing, nor are the two corners of a half disc
    let soft = |w, h, rx, ry| Loop::soft_rectangle(w, h, rx, ry).unwrap();
    assert!(!loops_meet(&[soft(30.0, 20.0, 5.0, 3.0), soft(9.0, 4.0, 2.0, 2.0)]).unwrap());
    let mut top = Path::start(v2(1.0, 0.0)).unwrap();
    top.arc_through(v2(0.0, 1.0), v2(-1.0, 0.0)).unwrap();
    let base = Curve::Line {
        from: v2(-1.0, 0.0),
        to: v2(1.0, 0.0),
    };
    assert!(!loops_meet(&[Loop::from_curves(&[top.curves()[0], base]).unwrap()]).unwrap());
}

#[test]
fn edges_too_short_to_see_are_no_crossing() {
    // four sides of this length between four round corners, and a wall of 0.003 mm
    for side in [0.0, 1e-8, 1e-5, 1.9e-5, 2.1e-5, 3e-5] {
        let size = 10.0 + side;
        let outline =
            Loop::rounded_rectangle(size, size, 5.0, RectanglePosition::default()).unwrap();
        let p = Profile::with_holes(outline, vec![turned_circle(4.997, 3.0)]).unwrap();
        let part = extrude(&p, 1.0, Tolerance::STANDARD).unwrap();
        assert_eq!((part.self_crossing().unwrap(), part.euler()), (None, 0));
        assert!((part.volume() - p.area()).abs() < 0.01 * p.loops()[0].length());
        assert_eq!(refusal(Drawing::checked(vec![p])), None);
    }
}

#[test]
fn a_drawing_may_have_half_a_million_points() {
    // and one curve alone has a limit of its own
    let count = |points: &[usize]| super::count_points(points.iter().copied());
    assert_eq!(count(&[10_000; 50]), Ok(()));
    assert_eq!(
        refusal(count(&[&[10_000; 50][..], &[1]].concat())),
        Some(ShapeErrorKind::TooManyPoints(Excess {
            count: MOST_DRAWN + 1,
            most: MOST_DRAWN
        }))
    );
    assert_eq!(refusal(count(&[10_001])), Some(ShapeErrorKind::TooFine));
}

#[test]
fn an_edge_that_all_but_lies_on_another_one_is_unclear() {
    // a slot 5 mm deep and 0.00001 mm wide, which the ends of joined curves could close
    let slotted = |wide: f64| -> Vec<V2> {
        vec![
            v2(0.0, 0.0),
            v2(10.0, 0.0),
            v2(10.0, 10.0),
            v2(5.0 + wide, 10.0),
            v2(5.0 + wide, 5.0),
            v2(5.0, 5.0),
            v2(5.0, 10.0),
            v2(0.0, 10.0),
        ]
    };
    let checked = |wide: f64| {
        let l = Loop::polygon(&slotted(wide)).unwrap();
        Drawing::checked(vec![Profile::new(l).unwrap()])
    };
    assert_eq!(refusal(checked(1e-5)), Some(ShapeErrorKind::Unclear));
    let open = checked(1e-3).unwrap();
    assert!((open.area() - (100.0 - 5e-3)).abs() < 1e-9);
    assert!((raised(open).volume() - 99.995).abs() < 1e-9);
}
