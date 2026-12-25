//! Frames of round bars between points

use std::f64::consts::PI;

use feruscad::{
    Bar, Fault, FaultCode, FaultPlace, FrameBodies, FrameOptions, Length, Point3, Solid, degrees,
    mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn bar(from: Point3, to: Point3, radius: f64) -> Bar {
    Bar::new(from, to, mm(radius))
}

fn refused(bars: &[Bar], how: &FrameOptions) -> Fault {
    Solid::frame(bars, how).unwrap_err()
}

fn place(f: &Fault) -> Point3 {
    match f.place {
        Some(FaultPlace::Space(p)) => p,
        _ => panic!("{f}"),
    }
}

#[test]
fn bars_that_end_at_the_same_point_meet_in_a_ball() {
    let corner = at(0.0, 0.0, 0.0);
    // the same place, though its zeros have another sign
    let again = at(-0.0, 0.0, -0.0);
    let bars = [
        bar(corner, at(20.0, 0.0, 0.0), 1.0),
        bar(at(0.0, 20.0, 0.0), again, 2.0),
    ];
    let s = Solid::frame(&bars, &FrameOptions::default()).unwrap();
    // the ball is a seventh larger than the thicker bar
    assert!((s.bounds().low().z - mm(-2.3)).abs() < mm(0.05));
    assert!((s.bounds().high().x - mm(21.15)).abs() < mm(0.05));
    let alone = bars[0].solid().unwrap();
    assert!((alone.volume().in_mm3() - PI * 20.0).abs() < 0.8);
    let leaning = bar(corner, at(3.0, 4.0, -5.0), 1.0);
    assert!((leaning.lean().unwrap() - degrees(45.0)).abs() < degrees(1e-9));
    let nowhere = bar(corner, again, 1.0);
    assert_eq!(nowhere.lean().unwrap_err().code, FaultCode::Degenerate);
    let how = FrameOptions::default();
    assert_eq!(refused(&[nowhere], &how).code, FaultCode::Degenerate);
    assert_eq!(refused(&[], &how).code, FaultCode::EmptyList);
}

#[test]
fn faults_of_a_frame_name_the_place_and_the_size_that_fits() {
    let how = FrameOptions::default();
    let (a, b, c) = (at(0.0, 0.0, 0.0), at(10.0, 0.0, 0.0), at(20.0, 0.0, 0.0));
    let thick = [bar(a, b, 1.0), bar(b, c, 2.0)];

    let small = FrameOptions {
        ball: Some(mm(1.5)),
        ..FrameOptions::default()
    };
    let fault = refused(&thick, &small);
    assert_eq!((fault.code, place(&fault)), (FaultCode::SmallBall, b));
    let least: Length = fault.required.unwrap().typed().unwrap();
    assert!(least > mm(2.0) && least < mm(2.2), "{least}");
    let enough = FrameOptions {
        ball: Some(least),
        ..FrameOptions::default()
    };
    assert!(Solid::frame(&thick, &enough).is_ok());

    let fault = refused(&[bar(a, c, 1.0), bar(a, b, 1.0)], &how);
    assert_eq!((fault.code, place(&fault)), (FaultCode::PassesPoint, b));
    let fault = refused(&[bar(a, b, 1.0), bar(b, a, 1.0)], &how);
    assert_eq!(fault.code, FaultCode::SameBar);
    let hair = at(10.0, 0.001, 0.0);
    let fault = refused(&[bar(a, b, 1.0), bar(hair, c, 1.0)], &how);
    assert_eq!((fault.code, place(&fault)), (FaultCode::ClosePoints, b));
    let fault = refused(&[bar(a, at(2e6, 0.0, 0.0), 1.0)], &how);
    assert_eq!(fault.code, FaultCode::OutOfReach);
    let fault = refused(&[bar(a, b, 0.0)], &how);
    assert_eq!(fault.code, FaultCode::BadSize);
}

#[test]
fn a_frame_is_one_body_unless_several_are_allowed() {
    let posts = [
        bar(at(0.0, 0.0, 0.0), at(0.0, 0.0, 9.0), 1.0),
        bar(at(8.0, 0.0, 0.0), at(8.0, 0.0, 9.0), 1.0),
    ];
    let fault = refused(&posts, &FrameOptions::default());
    assert_eq!(fault.code, FaultCode::Apart);
    assert_eq!(place(&fault), at(8.0, 0.0, 0.0));
    let several = FrameOptions {
        bodies: FrameBodies::Several,
        ..FrameOptions::default()
    };
    let both = Solid::frame(&posts, &several).unwrap();
    let box_around = Solid::block(mm(6.0), mm(6.0), mm(30.0), Point3::ORIGIN).unwrap();
    let one = FrameOptions {
        trim: Some(box_around),
        ..FrameOptions::default()
    };
    let one = Solid::frame(&posts, &one).unwrap();
    assert!((both.volume() - one.volume() * 2.0).in_mm3().abs() < 0.1);
    let far = Solid::block(mm(1.0), mm(1.0), mm(1.0), at(50.0, 0.0, 0.0)).unwrap();
    let nothing = FrameOptions {
        trim: Some(far),
        ..FrameOptions::default()
    };
    assert_eq!(refused(&posts, &nothing).code, FaultCode::NothingLeft);
}
