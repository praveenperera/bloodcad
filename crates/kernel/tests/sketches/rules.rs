//! Points whose places follow from rules

use feruscad_kernel::{Sketch, SketchError, SketchRule, v2};

use crate::assert_near;

#[test]
fn rules_find_a_right_triangle() {
    let mut s = Sketch::new();
    let a = s.pin(v2(0.1, -0.1));
    let b = s.pin(v2(3.0, 0.4));
    let c = s.pin(v2(0.3, 2.0));
    s.require(SketchRule::At {
        pin: a,
        place: v2(0.0, 0.0),
    });
    s.require(SketchRule::Horizontal { a, b });
    s.require(SketchRule::Distance { a, b, length: 4.0 });
    s.require(SketchRule::Angle {
        a,
        b,
        c: a,
        d: c,
        degrees: 90.0,
    });
    assert_eq!(s.solve().unwrap().freedom(), 1);
    s.require(SketchRule::Distance {
        a: b,
        b: c,
        length: 5.0,
    });
    let done = s.solve().unwrap();
    assert_eq!(done.freedom(), 0);
    assert_near(done.place(b).unwrap().x, 4.0, 1e-8);
    assert!((done.place(c).unwrap() - v2(0.0, 3.0)).len() < 1e-8);
    // the side of 4 mm cannot be 1 mm long as well
    let short = SketchRule::Distance { a, b, length: 1.0 };
    s.require(short);
    let Err(SketchError::Conflict { off, .. }) = s.solve() else {
        panic!("two lengths for one side");
    };
    // least squares settle halfway between the two
    assert_near(off, 1.5, 0.4);
}

#[test]
fn rules_for_lines_lengths_and_verticals() {
    let mut s = Sketch::new();
    let a = s.pin(v2(0.0, 0.0));
    let b = s.pin(v2(6.0, 1.0));
    let middle = s.pin(v2(2.0, 2.0));
    let top = s.pin(v2(3.0, 3.0));
    for rule in [
        SketchRule::At {
            pin: a,
            place: v2(0.0, 0.0),
        },
        SketchRule::At {
            pin: b,
            place: v2(6.0, 0.0),
        },
        SketchRule::OnLine { pin: middle, a, b },
        SketchRule::EqualLength {
            a,
            b: middle,
            c: middle,
            d: b,
        },
        SketchRule::Vertical { a: middle, b: top },
        SketchRule::Distance {
            a: middle,
            b: top,
            length: 2.0,
        },
    ] {
        s.require(rule);
    }
    let done = s.solve().unwrap();
    assert!((done.place(middle).unwrap() - v2(3.0, 0.0)).len() < 1e-8);
    assert!((done.place(top).unwrap() - v2(3.0, 2.0)).len() < 1e-8);
    assert_eq!(done.freedom(), 0);
}

#[test]
fn a_point_of_another_sketch_is_refused() {
    let stranger = Sketch::new().pin(v2(0.0, 0.0));
    let mut s = Sketch::new();
    let own = s.pin(v2(5.0, 0.0));
    let unknown = SketchError::UnknownPin;
    assert_eq!(s.solve().unwrap().place(stranger), Err(unknown));
    let mut copy = s.clone();
    let place = v2(9.0, 0.0);
    s.require(SketchRule::At {
        pin: stranger,
        place,
    });
    assert_eq!(s.solve().unwrap_err(), unknown);
    copy.require(SketchRule::At { pin: own, place });
    assert!((copy.solve().unwrap().place(own).unwrap() - place).len() < 1e-8);
}

#[test]
fn numbers_that_are_none_are_refused() {
    let mut s = Sketch::new();
    let a = s.pin(v2(f64::NAN, 0.0));
    assert_eq!(s.solve().unwrap_err(), SketchError::OutOfReach);
    let mut s = Sketch::new();
    assert_ne!(a, s.pin(v2(1.0, 0.0)));
    let a = s.pin(v2(2.0, 0.0));
    s.require(SketchRule::At {
        pin: a,
        place: v2(f64::INFINITY, 0.0),
    });
    assert_eq!(s.solve().unwrap_err(), SketchError::OutOfReach);
}

#[test]
fn rules_and_solutions_beyond_reach_are_refused() {
    let mut s = Sketch::new();
    let a = s.pin(v2(0.0, 0.0));
    s.require(SketchRule::At {
        pin: a,
        place: v2(2e6, 0.0),
    });
    assert_eq!(s.solve().unwrap_err(), SketchError::OutOfReach);

    let mut s = Sketch::new();
    let a = s.pin(v2(0.0, 0.0));
    let b = s.pin(v2(10.0, 0.0));
    s.require(SketchRule::Distance { a, b, length: 2e6 });
    assert_eq!(s.solve().unwrap_err(), SketchError::OutOfReach);

    let mut s = Sketch::new();
    let a = s.pin(v2(0.0, 0.0));
    let b = s.pin(v2(10.0, 0.0));
    let c = s.pin(v2(0.0, 10.0));
    s.require(SketchRule::Angle {
        a,
        b,
        c: a,
        d: c,
        degrees: 2e6,
    });
    assert_eq!(s.solve().unwrap_err(), SketchError::OutOfReach);

    // guesses and rule values in reach, but the exact solved point lands at (1_200_000, 0)
    let mut s = Sketch::new();
    let a = s.pin(v2(600_000.0, 0.0));
    let b = s.pin(v2(900_000.0, 0.0));
    s.require(SketchRule::At {
        pin: a,
        place: v2(600_000.0, 0.0),
    });
    s.require(SketchRule::Horizontal { a, b });
    s.require(SketchRule::Distance {
        a,
        b,
        length: 600_000.0,
    });
    assert_eq!(s.solve().unwrap_err(), SketchError::OutOfReach);

    // two lines whose pins and guess lie in reach, but meet at (1_200_000, 0)
    let mut s = Sketch::new();
    let p0 = v2(0.0, 0.0);
    let p1 = v2(500_000.0, 0.0);
    let q0 = v2(0.0, 600_000.0);
    let q1 = v2(500_000.0, 350_000.0);
    let a = s.pin(p0);
    let b = s.pin(p1);
    let c = s.pin(q0);
    let d = s.pin(q1);
    let meet = s.pin(v2(900_000.0, 0.0));
    for (pin, place) in [(a, p0), (b, p1), (c, q0), (d, q1)] {
        s.require(SketchRule::At { pin, place });
    }
    s.require(SketchRule::OnLine { pin: meet, a, b });
    s.require(SketchRule::OnLine {
        pin: meet,
        a: c,
        b: d,
    });
    assert_eq!(s.solve().unwrap_err(), SketchError::OutOfReach);
}

#[test]
fn an_angle_on_a_collapsed_segment_is_refused() {
    let mut s = Sketch::new();
    let a = s.pin(v2(0.0, 0.0));
    let b = s.pin(v2(10.0, 0.0));
    let c = s.pin(v2(0.0, 0.0));
    let angle = SketchRule::Angle {
        a,
        b,
        c: a,
        d: c,
        degrees: 90.0,
    };
    s.require(SketchRule::Horizontal { a, b: c });
    s.require(SketchRule::Distance {
        a: b,
        b: c,
        length: 10.0,
    });
    s.require(angle);
    assert_eq!(
        s.solve().unwrap_err(),
        SketchError::Conflict {
            rule: angle,
            off: 180.0,
        }
    );

    // even with a and b pinned and 0 degrees asked, a zero-length leg has no direction
    let mut s = Sketch::new();
    let a = s.pin(v2(0.0, 0.0));
    let b = s.pin(v2(10.0, 0.0));
    let c = s.pin(v2(0.0, 0.0));
    let angle = SketchRule::Angle {
        a,
        b,
        c: a,
        d: c,
        degrees: 0.0,
    };
    s.require(SketchRule::At {
        pin: a,
        place: v2(0.0, 0.0),
    });
    s.require(SketchRule::At {
        pin: b,
        place: v2(10.0, 0.0),
    });
    s.require(SketchRule::Distance {
        a,
        b: c,
        length: 0.0,
    });
    s.require(angle);
    assert_eq!(
        s.solve().unwrap_err(),
        SketchError::Conflict {
            rule: angle,
            off: 180.0,
        }
    );
}
