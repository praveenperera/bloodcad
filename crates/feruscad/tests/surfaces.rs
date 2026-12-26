//! Free-form surfaces, and parts that get longer or shorter

use std::f64::consts::PI;

use feruscad::{
    ControlOptions, Direction, DrawingAt, FaceName, FaultCode, FaultPlace, FreePatch, FreeSurface,
    GuidedLoft, Length, LineEnds, LoftEnd, Loop, Move, PatchOptions, Path, Plane, Point3, Result,
    Solid, SurfaceOptions, SurfaceSweep, SweepSize, SweepTwist, WallSide, Wire, degrees, faces, mm,
};
use feruscad_trig::asin;

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn level(height: f64) -> Plane {
    Plane::facing(at(0.0, 0.0, height), Direction::Z).unwrap()
}

fn ring(radius: f64, height: f64) -> Wire {
    Loop::circle(mm(radius)).unwrap().on(level(height))
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, by: f64) {
    assert!((found - wanted).abs() <= by, "{found} instead of {wanted}");
}

fn code<T: std::fmt::Debug>(made: Result<T>) -> FaultCode {
    made.unwrap_err().code
}

/// A sheet of 20 x 10 mm that bends up along x as a circle of 12 mm does
fn trough() -> FreeSurface {
    let bent = |along: f64, up: f64| {
        let x = 20.0 * along - 10.0;
        at(x, 10.0 * up, 12.0 - (144.0 - x * x).sqrt())
    };
    FreeSurface::along(3, 21, SurfaceOptions::default(), bent).unwrap()
}

#[test]
fn a_loft_is_the_cylinder_or_the_cone_that_its_rings_lie_on() {
    let straight = [ring(5.0, 0.0), ring(5.0, 12.0)];
    let post = FreeSurface::loft(&straight, &GuidedLoft::default()).unwrap();
    let solid = post.filled().unwrap();
    assert_near(solid.volume().in_mm3(), PI * 25.0 * 12.0, 1.0);
    let half_way = post.spot(0.25, 0.5).unwrap();
    assert_near(half_way.at.z.in_mm(), 6.0, 1e-9);
    assert_near(
        half_way.at.distance_to(at(0.0, 0.0, 6.0)).in_mm(),
        5.0,
        1e-3,
    );

    let tip = GuidedLoft {
        end: LoftEnd::Point(at(0.0, 0.0, 9.0)),
        ..GuidedLoft::default()
    };
    let cone = FreeSurface::loft(&[ring(6.0, 0.0)], &tip).unwrap();
    let cone = cone.filled().unwrap();
    assert_near(cone.volume().in_mm3(), PI * 36.0 * 9.0 / 3.0, 1.0);

    // a dome lies between the cone and the cylinder
    let round = GuidedLoft {
        start: LoftEnd::Along(Direction::Z),
        end: LoftEnd::Round(at(0.0, 0.0, 6.0)),
        ..GuidedLoft::default()
    };
    let dome = FreeSurface::loft(&[ring(6.0, 0.0)], &round).unwrap();
    let share = dome.filled().unwrap().volume().in_mm3() / (PI * 36.0 * 6.0);
    assert!(share > 0.6 && share < 0.75, "{share}");
}

#[test]
fn a_loft_that_swells_says_how_far_and_that_much_works() {
    let outlines = [ring(12.0, 0.0), ring(12.0, 20.0), ring(6.0, 30.0)];
    let tight = GuidedLoft {
        bulge: mm(0.05),
        ..GuidedLoft::default()
    };
    let fault = FreeSurface::loft(&outlines, &tight).unwrap_err();
    assert_eq!(fault.code, FaultCode::Bulges);
    assert_eq!(fault.required, Some(mm(0.05).into()));
    let by: Length = fault.measured.unwrap().typed().unwrap();
    let Some(FaultPlace::Space(place)) = fault.place else {
        panic!("{fault}");
    };
    // it swells between the two rings of the same size
    assert!(place.z > mm(0.0) && place.z < mm(20.0), "{fault}");
    let wide = GuidedLoft {
        bulge: by * 1.01,
        ..GuidedLoft::default()
    };
    let made = FreeSurface::loft(&outlines, &wide).unwrap();
    let size = made.filled().unwrap().bounds().size();
    assert_near((size.x - mm(24.0)).in_mm(), 2.0 * by.in_mm(), 0.05);
}

#[test]
fn a_guide_shapes_the_side_of_a_loft_and_has_to_touch_every_outline() {
    let outlines = [ring(8.0, 0.0), ring(8.0, 20.0)];
    let guide = |x: f64| Wire::arc(at(8.0, 0.0, 0.0), at(x, 0.0, 10.0), at(8.0, 0.0, 20.0));
    let with = |guides: Vec<Wire>| GuidedLoft {
        guides,
        ..GuidedLoft::default()
    };
    let made = FreeSurface::loft(&outlines, &with(vec![guide(11.0).unwrap()])).unwrap();
    let solid = made.filled().unwrap();
    assert_near(solid.bounds().high().x.in_mm(), 11.0, 0.01);
    let beside = guide(11.0).unwrap().moved(at(1.0, 0.0, 0.0)).unwrap();
    let astray = FreeSurface::loft(&outlines, &with(vec![beside]));
    assert_eq!(code(astray), FaultCode::StrayGuide);
}

#[test]
fn an_outline_along_a_bent_path_has_a_skin_that_becomes_a_wall() {
    let corners = [at(0.0, 0.0, 0.0), at(0.0, 0.0, 30.0), at(40.0, 0.0, 30.0)];
    let path = Wire::bent(&corners, mm(12.0)).unwrap();
    let round = Loop::circle(mm(4.0)).unwrap();
    let plain = SurfaceSweep::default();
    let skin = FreeSurface::sweep(&round, &path, &plain).unwrap();
    let wall = skin.with_thickness(mm(1.0), WallSide::Back).unwrap();
    // two straight pieces of 18 and 28 mm with a quarter of a circle of 12 mm between them
    let length = 18.0 + 28.0 + 0.5 * PI * 12.0;
    assert_near(
        wall.volume().in_mm3(),
        PI * (16.0 - 9.0) * length,
        0.06 * length,
    );

    // a sharp corner has no smooth skin, and a bend that is too tight shows in the solid
    let sharp = Wire::lines(&corners).unwrap();
    assert_eq!(
        code(FreeSurface::sweep(&round, &sharp, &plain)),
        FaultCode::BadPath
    );
    let tight = Wire::bent(&corners, mm(3.0)).unwrap();
    let tight = FreeSurface::sweep(&round, &tight, &plain).and_then(|s| s.filled());
    assert_eq!(code(tight), FaultCode::Pinched);

    // twice as large and a quarter turned at the end
    let how = SurfaceSweep {
        twist: SweepTwist::Total(degrees(90.0)),
        size: SweepSize::To(2.0),
        ..plain.clone()
    };
    let up = Wire::lines(&[at(0.0, 0.0, 0.0), at(0.0, 0.0, 40.0)]).unwrap();
    let flat = Loop::ellipse(mm(6.0), mm(3.0)).unwrap();
    let horn = FreeSurface::sweep(&flat, &up, &how)
        .unwrap()
        .filled()
        .unwrap();
    let area = PI * 6.0 * 3.0;
    assert_near(
        horn.volume().in_mm3(),
        area * 40.0 * 7.0 / 3.0,
        0.002 * area * 40.0,
    );
    let size = horn.bounds().size();
    assert_near(size.y.in_mm(), 24.0, 0.02);

    // a collar between two drawings swells past them, and the fault says how far and where
    let drawn = |part: f64, radius: f64| DrawingAt {
        part,
        drawing: Loop::circle(mm(radius)).unwrap().drawing(),
    };
    let stops = [drawn(0.0, 9.0), drawn(0.4, 9.0), drawn(1.0, 4.0)];
    let fault = FreeSurface::sweep_between(&stops, &up, &plain).unwrap_err();
    assert_eq!(fault.code, FaultCode::Bulges);
    assert!(fault.place.is_some() && fault.measured.is_some());
    assert!(fault.hints.iter().any(|h| h.contains("bulge")));
    assert!(fault.hints.iter().all(|h| !h.contains("direction")));
    let allowed = SurfaceSweep {
        bulge: mm(2.0),
        ..plain.clone()
    };
    assert!(FreeSurface::sweep_between(&stops, &up, &allowed).is_ok());

    // smooth growth across a line-to-arc curvature jump creases the inner bend
    let kinked = Wire::bent(
        &[at(0.0, 0.0, 0.0), at(0.0, 0.0, 40.0), at(50.0, 0.0, 40.0)],
        mm(17.0),
    )
    .unwrap();
    let growing = SurfaceSweep {
        size: SweepSize::To(3.5),
        ..plain.clone()
    };
    let creased = FreeSurface::sweep(&Loop::circle(mm(6.0)).unwrap(), &kinked, &growing).unwrap();
    assert_eq!(
        code(creased.with_thickness(mm(1.6), WallSide::Back)),
        FaultCode::Creased
    );

    // Upright and Toward frames orient an oval along a curved 3D path
    let curve = Wire::bezier(&[
        at(0.0, 0.0, 0.0),
        at(20.0, 0.0, 5.0),
        at(35.0, 15.0, 20.0),
        at(50.0, 25.0, 35.0),
    ])
    .unwrap();
    let target = Wire::lines(&[at(0.0, 0.0, 120.0), at(50.0, 25.0, 120.0)]).unwrap();
    let upright = FreeSurface::sweep(
        &flat,
        &curve,
        &SurfaceSweep {
            frame: feruscad::SweepFrame::Upright(Direction::Z),
            up: Direction::Y,
            ..plain.clone()
        },
    )
    .unwrap()
    .filled()
    .unwrap();
    let toward = FreeSurface::sweep(
        &flat,
        &curve,
        &SurfaceSweep {
            frame: feruscad::SweepFrame::Toward(target),
            up: Direction::Y,
            ..plain
        },
    )
    .unwrap()
    .filled()
    .unwrap();
    assert!(upright.volume().in_mm3() > 1000.0 && toward.volume().in_mm3() > 1000.0);
    assert!(
        (upright.bounds().size().z - toward.bounds().size().z)
            .abs()
            .in_mm()
            > 1.0
    );
}

#[test]
fn a_wall_along_a_bend_has_the_thickness_that_the_fault_names() {
    let trough = trough();
    let wall = trough.with_thickness(mm(2.0), WallSide::Middle).unwrap();
    // the middle layer of a wall has the mean area
    let length = 2.0 * 12.0 * asin(10.0 / 12.0);
    assert_near(wall.volume().in_mm3(), 2.0 * 10.0 * length, 0.5);

    // the center of the bend is in front of the sheet, and nothing stops a wall behind it
    assert!(trough.with_thickness(mm(20.0), WallSide::Back).is_ok());
    for (side, layers) in [(WallSide::Front, 1.0), (WallSide::Middle, 2.0)] {
        let fault = trough.with_thickness(mm(40.0), side).unwrap_err();
        assert_eq!(fault.code, FaultCode::BendTooTight);
        assert_eq!(fault.measured, Some(mm(40.0).into()));
        assert!(fault.place.is_some());
        let fits: Length = fault.required.unwrap().typed().unwrap();
        assert_near(fits.in_mm(), layers * 12.0, layers * 0.6);
        assert!(trough.with_thickness(fits, side).is_ok(), "{fits}");
    }
}

#[test]
fn a_block_under_a_surface_needs_to_see_all_of_it() {
    let block = trough().down_to(level(-2.0)).unwrap();
    // what the circle leaves under it: the mean of 12 - sqrt(144 - x²) over 20 mm
    let circle = 10.0 * (144.0f64 - 100.0).sqrt() + 144.0 * asin(10.0 / 12.0);
    let mean = 12.0 - circle / 20.0;
    assert_near(block.volume().in_mm3(), 20.0 * 10.0 * (mean + 2.0), 0.5);
    assert_eq!(code(trough().down_to(level(1.0))), FaultCode::BelowFloor);
    let side = Plane::facing(at(-20.0, 0.0, 0.0), Direction::X).unwrap();
    assert_eq!(code(trough().down_to(side)), FaultCode::Overhangs);
    assert_eq!(code(trough().filled()), FaultCode::OpenSurface);
}

#[test]
fn points_that_were_measured_and_control_points_give_surfaces_too() {
    let noise = |i: usize, k: usize| if (i * 3 + k * 5) % 7 < 3 { 0.05 } else { -0.05 };
    let rows: Vec<Vec<Point3>> = (0..8)
        .map(|k| {
            let point = |i: usize| at(4.0 * i as f64, 4.0 * k as f64, 5.0 + noise(i, k));
            (0..9).map(point).collect()
        })
        .collect();
    let ends = SurfaceOptions::default();
    let rough = FreeSurface::through(&rows, ends).unwrap();
    let smooth = FreeSurface::near(&rows, mm(0.12), ends).unwrap();
    let is_level = |s: &FreeSurface| {
        let front = s.spot(0.37, 0.61).unwrap().front;
        let up = Plane::facing(Point3::ORIGIN, front).unwrap().normal();
        up == Direction::Z
    };
    assert!(!is_level(&rough));
    let height = smooth.spot(0.37, 0.61).unwrap().at.z.in_mm();
    assert_near(height, 5.0, 0.06);

    let corners: Vec<Vec<Point3>> = [0.0, 10.0]
        .map(|y| [0.0, 10.0].map(|x| at(x, y, 2.0)).to_vec())
        .to_vec();
    let flat = ControlOptions {
        degree_along: 1,
        degree_up: 1,
        ..ControlOptions::default()
    };
    let plate = FreeSurface::from_controls(&corners, &flat).unwrap();
    let plate = plate.down_to(Plane::ground()).unwrap();
    assert_near(plate.volume().in_mm3(), 200.0, 1e-6);
    let too_high = FreeSurface::from_controls(&corners, &ControlOptions::default());
    assert_eq!(code(too_high), FaultCode::BadControls);
    let one_row = FreeSurface::through(&rows[..1], ends);
    assert_eq!(code(one_row), FaultCode::BadRows);
}

#[test]
fn a_ring_of_points_becomes_a_tube() {
    let ends = SurfaceOptions {
        rows: LineEnds::Ring,
        columns: LineEnds::Open,
    };
    let round = |along: f64, up: f64| {
        let angle = 360.0 * along;
        let place = feruscad::polar(mm(7.0), degrees(angle));
        Point3::new(place.x, place.y, mm(30.0) * up)
    };
    let tube = FreeSurface::along(2, 24, ends, round).unwrap();
    let tube = tube.with_thickness(mm(1.0), WallSide::Back).unwrap();
    assert_near(tube.volume().in_mm3(), PI * (49.0 - 36.0) * 30.0, 2.0);
}

#[test]
fn a_patch_closes_a_loop_and_goes_on_from_its_neighbors() {
    let path = Path::start((mm(-6.0), Length::ZERO)).unwrap();
    let path = path.arc((Length::ZERO, mm(2.0)), (mm(6.0), Length::ZERO));
    let upright = Plane::facing(Point3::ORIGIN, -Direction::Y).unwrap();
    let bow = path
        .unwrap()
        .on(upright.with_x(Direction::X).unwrap())
        .unwrap();
    assert_eq!(
        (bow.start(), bow.end()),
        (at(-6.0, 0.0, 0.0), at(6.0, 0.0, 0.0))
    );
    let far = bow.moved(at(0.0, 9.0, 0.0)).unwrap();
    let sides = [-6.0, 6.0].map(|x| Wire::lines(&[at(x, 0.0, 0.0), at(x, 9.0, 0.0)]).unwrap());
    let [left, right] = sides;
    let outline = Wire::joined(&[bow.clone(), right, far, left]).unwrap();
    assert!(outline.is_closed() && !bow.is_closed());
    let roof = FreePatch::across(&outline, &PatchOptions::default()).unwrap();
    // the bows hold it on both sides, and it stays near them in between
    let top = roof.spot(at(0.0, 4.5, 0.0)).unwrap();
    assert!(top.at.z > mm(1.5) && top.at.z < mm(2.5), "{}", top.at);
    let wall = roof.with_thickness(mm(1.0), WallSide::Middle).unwrap();
    let block = roof.down_to(level(-1.0)).unwrap();
    assert!(wall.volume() < block.volume());

    // the slope of a ball of 10 mm at its rim. A plate that bends as little as it can rises there as
    // a parabola does
    let rim = ring(6.0, 8.0);
    let front = |p: Point3| Direction::toward(p).unwrap();
    let cap = FreePatch::meeting(&rim, &PatchOptions::default(), front).unwrap();
    let top = cap.spot(at(0.0, 0.0, 8.0)).unwrap().at.z.in_mm();
    assert_near(top, 8.0 + 0.5 * 6.0 * 6.0 / 8.0, 1e-3);
    let flat = FreePatch::across(&rim, &PatchOptions::default()).unwrap();
    assert_near(
        flat.spot(at(0.0, 0.0, 8.0)).unwrap().at.z.in_mm(),
        8.0,
        1e-9,
    );

    let outside = PatchOptions {
        points: vec![at(9.0, 0.0, 8.0)],
        ..PatchOptions::default()
    };
    assert_eq!(
        code(FreePatch::across(&rim, &outside)),
        FaultCode::StrayPoint
    );
    assert_eq!(
        code(FreePatch::across(&bow, &PatchOptions::default())),
        FaultCode::OpenSurface
    );
}

#[test]
fn a_part_gets_as_much_shorter_as_the_fault_says() {
    let bar = Solid::block(mm(60.0), mm(20.0), mm(6.0), Point3::ORIGIN).unwrap();
    let hole = Solid::cylinder(mm(3.0), mm(20.0), at(20.0, 0.0, -10.0)).unwrap();
    let bracket = bar.named("bar").unwrap().cut(&hole).unwrap();
    // also where it lies askew
    let askew = Move::turn(degrees(33.0), Direction::Y).then(at(5.0, 6.0, 7.0));
    for (part, facing) in [
        (bracket.clone(), Direction::X),
        (
            bracket.moved(askew).unwrap(),
            bracket
                .moved(askew)
                .unwrap()
                .named_surface(&FaceName::feature("bar").side(1, 4))
                .map(|s| match s {
                    feruscad::Surface::Flat(p) => p.normal(),
                    _ => panic!("a side of a block is flat"),
                })
                .unwrap(),
        ),
    ] {
        let end = part.find_face(&faces().facing(facing)).unwrap();
        let fault = part.stretched_at(&end, mm(-7.5)).unwrap_err();
        assert_eq!(fault.code, FaultCode::NotStraight);
        assert_eq!(fault.measured, Some(mm(-7.5).into()));
        let most: Length = fault.required.unwrap().typed().unwrap();
        assert_near(most.in_mm(), -7.0, 1e-3);
        let short = part.stretched_at(&end, most).unwrap();
        let gone = part.volume() - short.volume();
        assert_near(gone.in_mm3(), 7.0 * 20.0 * 6.0, 0.05);
        let still_there = short.named_surface(&FaceName::feature("bar").side(1, 4));
        assert!(still_there.is_ok());
    }

    let across = Plane::facing(at(21.0, 0.0, 0.0), Direction::X).unwrap();
    let fault = bracket.stretched(across, mm(5.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::NotStraight);
    assert!(fault.place.is_some());
    let beside = Plane::facing(at(31.0, 0.0, 0.0), Direction::X).unwrap();
    assert_eq!(code(bracket.stretched(beside, mm(5.0))), FaultCode::Missed);
    // a plane between two bodies has nothing to make longer or shorter
    let block = |x| Solid::block(mm(5.0), mm(5.0), mm(5.0), at(x, 0.0, 0.0)).unwrap();
    let apart = block(0.0).join(&block(20.0)).unwrap();
    let between = Plane::facing(at(10.0, 0.0, 0.0), Direction::X).unwrap();
    for by in [3.0, -3.0] {
        assert_eq!(code(apart.stretched(between, mm(by))), FaultCode::Missed);
    }
    let nothing = bracket.stretched(across, Length::ZERO);
    assert_eq!(code(nothing), FaultCode::BadSize);
    let other = bar.find_face(&faces().facing(Direction::X)).unwrap();
    assert_eq!(
        code(bracket.stretched_at(&other, mm(1.0))),
        FaultCode::WrongSolid
    );
}
