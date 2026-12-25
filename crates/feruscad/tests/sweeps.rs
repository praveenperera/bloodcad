//! How a model sweeps, lofts and winds, and what it hears when that does not work

use std::f64::consts::PI;

use feruscad::{
    CompressionSpring, Direction, Drawing, DrawingAt, ExtensionSpring, ExtrudeOptions, Face,
    FaultCode, FaultPlace, Hand, Lap, LapGaps, Length, LoftCourse, LoftOptions, Loop, PipeArm,
    Plane, Point2, Point3, PunchOptions, Quantity, RidgeOptions, SizeAt, Solid, SpringRise,
    SpringWire, SweepChange, SweepFrame, SweepGuides, SweepOptions, SweepSize, SweepTwist,
    SweepWall, ThreadOptions, ThreadSize, TorsionSpring, TwistAt, Wire, degrees, faces, mm,
};
use feruscad_trig::{sin, tan};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn circle(radius: f64) -> Drawing {
    Loop::circle(mm(radius)).unwrap().drawing()
}

fn rectangle(width: f64, height: f64) -> Drawing {
    let made = Loop::rectangle(mm(width), mm(height)).unwrap();
    made.drawing()
}

fn level(height: f64) -> Plane {
    Plane::level(mm(height)).unwrap()
}

fn upright(height: f64) -> Wire {
    Wire::lines(&[at(0.0, 0.0, 0.0), at(0.0, 0.0, height)]).unwrap()
}

fn walled(wall: SweepWall) -> SweepOptions {
    SweepOptions {
        wall,
        ..SweepOptions::default()
    }
}

#[track_caller]
fn assert_volume(s: &Solid, wanted: f64, slack: f64) {
    let found = s.volume().in_mm3();
    assert!((found - wanted).abs() < slack, "{found} and not {wanted}");
}

#[track_caller]
fn assert_near(found: Length, wanted: f64, slack: f64) {
    let off = (found.in_mm() - wanted).abs();
    assert!(off <= slack, "{found} and not {wanted} mm");
}

/// The only flat face that looks this way
#[track_caller]
fn end_of(s: &Solid, way: Direction) -> Face {
    let found = s.topology().unwrap();
    found.find_face(&faces().flat().facing(way)).unwrap()
}

#[test]
fn a_handle_follows_its_path() {
    let corners = [
        at(0.0, 0.0, 0.0),
        at(0.0, 0.0, 30.0),
        at(80.0, 0.0, 30.0),
        at(80.0, 0.0, 0.0),
    ];
    let path = Wire::bent(&corners, mm(12.0)).unwrap();
    // four pieces of 12 mm are gone for two quarters of a circle
    assert_near(path.length(), 140.0 - 48.0 + 12.0 * PI, 1e-9);
    let bar = circle(5.0).sweep(&path, &SweepOptions::default()).unwrap();
    // the volume is the area times the way of its middle, and facets take 0.3% off
    let volume = |square: f64| square * PI * path.length().in_mm() * 0.998;
    assert_volume(&bar, volume(25.0), 15.0);
    let (low, high) = (bar.bounds().low(), bar.bounds().high());
    assert_near(low.x, -5.0, 0.011);
    assert_near(high.x, 85.0, 0.011);
    assert_near(high.z, 35.0, 0.011);
    assert_eq!(low.z, mm(0.0));

    let tube = circle(5.0)
        .sweep(&path, &walled(SweepWall::Inside(mm(1.0))))
        .unwrap();
    assert_volume(&tube, volume(9.0), 15.0);
    let hose = circle(4.0)
        .sweep(&path, &walled(SweepWall::Outside(mm(1.0))))
        .unwrap();
    assert_volume(&hose, volume(9.0), 15.0);
}

#[test]
fn a_bend_that_is_too_tight_says_where_and_what_works() {
    let corners = [at(0.0, 0.0, 0.0), at(40.0, 0.0, 0.0), at(40.0, 40.0, 0.0)];
    let path = Wire::bent(&corners, mm(4.0)).unwrap();
    let fault = circle(5.0)
        .sweep(&path, &SweepOptions::default())
        .unwrap_err();
    assert_eq!(fault.code, FaultCode::BendTooTight);
    let Some(FaultPlace::Space(place)) = fault.place else {
        panic!("no place in {fault}");
    };
    assert!(place.distance_to(at(38.8, 1.2, 0.0)) < mm(6.0), "{place}");
    assert_eq!(fault.measured, Some(Quantity::from(mm(4.0))));
    let least = fault.required.unwrap().typed::<Length>().unwrap();
    // what it says does work
    let path = Wire::bent(&corners, least).unwrap();
    circle(5.0).sweep(&path, &SweepOptions::default()).unwrap();

    let fault = Wire::bent(&corners, mm(50.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::ShortPiece);
    assert_eq!(fault.required, Some(Quantity::from(mm(50.0))));
    assert!(fault.place.is_some());
}

#[test]
fn a_path_that_comes_back_is_refused() {
    let corners = [
        at(0.0, 0.0, 0.0),
        at(30.0, 0.0, 0.0),
        at(30.0, 20.0, 0.0),
        at(10.0, 20.0, 0.0),
        at(10.0, -20.0, 0.0),
    ];
    let knot = Wire::bent(&corners, mm(5.0)).unwrap();
    let fault = circle(2.0)
        .sweep(&knot, &SweepOptions::default())
        .unwrap_err();
    assert_eq!(fault.code, FaultCode::MeetsItself);
    let Some(FaultPlace::Space(place)) = fault.place else {
        panic!("no place in {fault}");
    };
    assert!(place.distance_to(at(10.0, 0.0, 0.0)) < mm(6.0), "{place}");
    let two = circle(2.0).join(&circle(2.0).moved((mm(9.0), mm(0.0))).unwrap());
    let fault = two
        .unwrap()
        .sweep(&upright(5.0), &SweepOptions::default())
        .unwrap_err();
    assert_eq!(fault.code, FaultCode::BadSections);
}

#[test]
fn drawings_turn_and_grow_on_their_way() {
    let bar = rectangle(10.0, 6.0);
    let options = |twist, size| SweepOptions {
        twist,
        size,
        up: Direction::Y,
        ..SweepOptions::default()
    };
    let made = |twist, size| bar.sweep(&upright(20.0), &options(twist, size)).unwrap();
    let quarter = [
        SweepTwist::Total(degrees(90.0)),
        SweepTwist::Eased(degrees(90.0)),
        SweepTwist::TurnEvery(mm(80.0)),
        SweepTwist::Stops(vec![
            TwistAt {
                part: 0.0,
                angle: degrees(0.0),
            },
            TwistAt {
                part: 1.0,
                angle: degrees(90.0),
            },
        ]),
    ];
    for twist in quarter {
        let s = made(twist, SweepSize::Same);
        assert_volume(&s, 1200.0, 3.0);
        // the end lies across the start
        let size = end_of(&s, Direction::Z).bounds().size();
        assert_near(size.x, 6.0, 1e-6);
        assert_near(size.y, 10.0, 1e-6);
    }
    // a frustum: the mean of the squares of 1 to 2 is 7/3
    let grown = made(SweepTwist::None, SweepSize::To(2.0));
    assert_volume(&grown, 1200.0 * 7.0 / 3.0, 1e-6);
    let size = |part, x, y| SizeAt { part, x, y };
    let waist = vec![
        size(0.0, 1.0, 1.0),
        size(0.5, 0.5, 1.0),
        size(1.0, 1.0, 1.0),
    ];
    let waisted = made(SweepTwist::None, SweepSize::EvenStops(waist));
    assert_volume(&waisted, 1200.0 * 0.75, 1e-6);
    // the right side goes from x = 5 to 15, so the width grows from 10 to 30 on the same middle
    let right = Wire::lines(&[at(5.0, 0.0, 0.0), at(15.0, 0.0, 20.0)]).unwrap();
    let left = Wire::lines(&[at(-5.0, 0.0, 0.0), at(-5.0, 0.0, 20.0)]).unwrap();
    let wide = made(SweepTwist::None, SweepSize::WidthTo(right.clone()));
    assert_volume(&wide, 1200.0 * 2.0, 1e-6);
    let guides = SweepGuides {
        right: Some(right),
        left: Some(left),
        ..SweepGuides::default()
    };
    let leaning = made(SweepTwist::None, SweepSize::Guides(guides));
    assert_volume(&leaning, 1200.0 * 1.5, 1e-6);
    assert_near(leaning.bounds().low().x, -5.0, 1e-6);
    assert_near(leaning.bounds().high().x, 15.0, 1e-6);

    // a screw line with an upright strip on it stays on its two radii
    let turns = Wire::helix(mm(20.0), mm(15.0), mm(30.0), Hand::Right, Direction::Z).unwrap();
    let ramp = rectangle(4.0, 6.0)
        .sweep(
            &turns,
            &SweepOptions {
                frame: SweepFrame::Upright(Direction::Z),
                ..SweepOptions::default()
            },
        )
        .unwrap();
    assert_near(ramp.bounds().high().y, 22.0, 0.02);
}

#[test]
fn a_duct_goes_from_a_square_to_a_circle() {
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
    let path = Wire::arc(
        at(0.0, 0.0, 0.0),
        at(40.0 * (1.0 - 0.5f64.sqrt()), 0.0, 40.0 * 0.5f64.sqrt()),
        at(40.0, 0.0, 40.0),
    )
    .unwrap();
    let duct = |change| {
        let options = walled(SweepWall::Inside(mm(1.2)));
        Solid::sweep_between(&stops, &path, change, &options)
    };
    for change in [
        SweepChange::Straight,
        SweepChange::Eased,
        SweepChange::default(),
    ] {
        let s = duct(change).unwrap();
        // the open end is a rim of 1.2 mm. Walls that lean in at once make it a little wider
        let rim = end_of(&s, -Direction::Z).area().in_mm2();
        let square = 20.0 * 20.0 - 17.6 * 17.6;
        assert!(rim > square - 1e-6 && rim < square * 1.01, "{rim}");
    }
    let few = Solid::sweep_between(
        &stops[..1],
        &path,
        SweepChange::Straight,
        &SweepOptions::default(),
    );
    assert_eq!(few.unwrap_err().code, FaultCode::BadSections);
}

#[test]
fn prisms_lean_turn_and_end_on_a_roof() {
    let bar = rectangle(10.0, 6.0);
    let shaped = |options: &ExtrudeOptions| bar.extrude_shaped(Plane::ground(), mm(10.0), options);
    let lean = ExtrudeOptions {
        taper: degrees(10.0),
        ..ExtrudeOptions::default()
    };
    let x = 10.0 * tan(10f64.to_radians());
    // the height times the mean of the areas of both ends and four times that in the middle
    let area = |x: f64| (10.0 - 2.0 * x) * (6.0 - 2.0 * x);
    let wanted = (area(0.0) + 4.0 * area(x / 2.0) + area(x)) / 6.0 * 10.0;
    assert_volume(&shaped(&lean).unwrap(), wanted, 1e-6);
    let turned = ExtrudeOptions {
        twist: degrees(45.0),
        end_scale: 0.5,
        is_eased: true,
        back: mm(2.0),
        ..ExtrudeOptions::default()
    };
    let s = shaped(&turned).unwrap();
    assert_eq!(s.bounds().low().z, mm(-2.0));
    let steep = ExtrudeOptions {
        taper: degrees(45.0),
        ..ExtrudeOptions::default()
    };
    assert_eq!(shaped(&steep).unwrap_err().code, FaultCode::InsetTooLarge);

    let two = bar
        .join(&circle(3.0).moved((mm(20.0), mm(0.0))).unwrap())
        .unwrap();
    let keys = two.extrude_beveled(level(3.0), mm(5.0), mm(1.0)).unwrap();
    // a layer of 1 mm at each end of the block is a frustum
    let block = 60.0 * 3.0 + 2.0 * (60.0 + 4.0 * 9.0 * 5.0 + 32.0) / 6.0;
    let disk = PI * (9.0 * 3.0 + 2.0 * (9.0 + 4.0 * 6.25 + 4.0) / 6.0);
    assert_volume(&keys, block + disk, 0.5);
    assert_eq!(keys.bounds().low().z, mm(3.0));
    let fault = bar.extrude_beveled(Plane::ground(), mm(2.0), mm(1.0));
    assert_eq!(fault.unwrap_err().code, FaultCode::NoRoom);

    // a roof that rises by one in two, 20 mm over the origin
    let roof = Solid::hull_of_points(&[
        at(-40.0, -20.0, 0.0),
        at(40.0, -20.0, 40.0),
        at(-40.0, 20.0, 0.0),
        at(40.0, 20.0, 40.0),
        at(-40.0, -20.0, 60.0),
        at(40.0, -20.0, 60.0),
        at(-40.0, 20.0, 60.0),
        at(40.0, 20.0, 60.0),
    ])
    .unwrap();
    let post = bar.extrude_to(Plane::ground(), &roof, mm(0.2)).unwrap();
    assert_volume(&post, 60.0 * 20.2, 1e-6);
    let whole = roof.join(&post).unwrap();
    assert_volume(&whole, roof.volume().in_mm3() + 60.0 * 20.0, 1e-6);
    let apart = bar.extrude_to(Plane::ground(), &roof, mm(-0.3)).unwrap();
    assert_volume(&apart, 60.0 * 19.7, 1e-6);
    let beside = bar.moved((mm(38.0), mm(0.0))).unwrap();
    let fault = beside.extrude_to(Plane::ground(), &roof, mm(0.2));
    assert_eq!(fault.unwrap_err().code, FaultCode::Missed);
    let fault = bar.extrude_to(level(30.0), &roof, mm(0.2)).unwrap_err();
    assert_eq!(fault.code, FaultCode::Buried);
}

#[test]
fn punches_and_molds_have_leaning_walls() {
    let plate = Solid::block(mm(40.0), mm(30.0), mm(8.0), Point3::ORIGIN).unwrap();
    let plate = plate.named("plate").unwrap();
    let hole = rectangle(10.0, 10.0);
    let options = PunchOptions {
        depth: Some(mm(5.0)),
        draft: degrees(5.0),
    };
    let made = plate.punch(&hole, level(4.0), &options).unwrap();
    let x = 2.0 * 5.0 * tan(5f64.to_radians());
    let square = |side: f64| side * side;
    let taken = (100.0 + 4.0 * square(10.0 - x / 2.0) + square(10.0 - x)) / 6.0 * 5.0;
    assert_volume(&made, 9600.0 - taken, 1e-6);
    let through = plate.punch(&hole, level(4.0), &PunchOptions::default());
    assert_volume(&through.unwrap(), 9600.0 - 800.0, 1e-6);
    let closes = PunchOptions {
        draft: degrees(40.0),
        ..PunchOptions::default()
    };
    let fault = plate.punch(&hole, level(4.0), &closes).unwrap_err();
    assert_eq!(fault.code, FaultCode::NothingLeft);

    let sides = plate
        .find_faces(&faces().at_angle(Direction::Z, degrees(90.0)))
        .unwrap();
    let mold = plate.draft(&sides, level(-4.0), degrees(3.0)).unwrap();
    let x = 8.0 * tan(3f64.to_radians());
    let area = |x: f64| (40.0 - 2.0 * x) * (30.0 - 2.0 * x);
    let wanted = (area(0.0) + 4.0 * area(x / 2.0) + area(x)) / 6.0 * 8.0;
    assert_volume(&mold, wanted, 1e-6);
    let top = plate.find_faces(&faces().facing(Direction::Z)).unwrap();
    let fault = plate.draft(&top, Plane::ground(), degrees(3.0));
    assert_eq!(fault.unwrap_err().code, FaultCode::BadEdge);
}

#[test]
fn lofts_run_straight_or_smooth_and_end_in_tips() {
    let sections = [
        (rectangle(20.0, 20.0), level(0.0)),
        (circle(6.0), level(15.0)),
    ];
    let adapter = Solid::loft(&sections, &LoftOptions::default()).unwrap();
    assert_eq!(adapter.bounds().size().z, mm(15.0));
    assert_near(adapter.bounds().size().x, 20.0, 1e-9);
    let tip = LoftOptions {
        end_point: Some(at(0.0, 0.0, 9.0)),
        ..LoftOptions::default()
    };
    let pyramid = Solid::loft(&sections[..1], &tip).unwrap();
    assert_volume(&pyramid, 400.0 * 3.0, 1e-6);

    let vase = [
        (circle(10.0), level(0.0)),
        (circle(10.0), level(20.0)),
        (circle(5.0), level(40.0)),
    ];
    let smooth = |bulge| LoftOptions {
        course: LoftCourse::Smooth { bulge },
        ..LoftOptions::default()
    };
    let fault = Solid::loft(&vase, &smooth(mm(0.1))).unwrap_err();
    assert_eq!(fault.code, FaultCode::Bulges);
    assert_eq!(fault.required, Some(Quantity::from(mm(0.1))));
    let by = fault.measured.unwrap().typed::<Length>().unwrap();
    let swollen = Solid::loft(&vase, &smooth(by * 1.01)).unwrap();
    assert_near(swollen.bounds().high().x, 10.0 + by.in_mm(), 0.02);

    let none = Solid::loft(&[], &LoftOptions::default()).unwrap_err();
    assert_eq!(none.code, FaultCode::EmptyList);
    let one = Solid::loft(&sections[..1], &LoftOptions::default()).unwrap_err();
    assert_eq!(one.code, FaultCode::BadSections);
}

/// Drawings at heights with their areas. The walls between two of them are straight, so the area in the
/// middle follows from the drawing there and Simpson's rule gives the volume exactly
fn risen(levels: &[f64], drawn: impl Fn(f64) -> Drawing) -> (Vec<(Drawing, Plane)>, f64) {
    let area = |z: f64| drawn(z).area().in_mm2();
    let sections = levels.iter().map(|&z| (drawn(z), level(z))).collect();
    let bands = levels.windows(2).map(|band| {
        let (low, high) = (band[0], band[1]);
        (high - low) / 6.0 * (area(low) + 4.0 * area(0.5 * (low + high)) + area(high))
    });
    (sections, bands.sum())
}

/// A value at a height between those of a table
fn mixed(table: &[[f64; 4]], z: f64) -> [f64; 4] {
    let i = table
        .partition_point(|row| row[0] < z)
        .clamp(1, table.len() - 1);
    let (a, b) = (table[i - 1], table[i]);
    let t = (z - a[0]) / (b[0] - a[0]);
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

#[test]
fn a_basket_is_a_straight_loft_through_its_levels() {
    // height, growth at the ends, inset at the sides and corner radius
    let table = [
        [0.0, 1.0, 19.8, 18.0],
        [0.8, 1.8, 19.0, 18.8],
        [3.2, 1.8, 18.4, 19.0],
        [25.0, 1.8, 13.4, 22.0],
        [33.0, 1.8, 5.6, 25.0],
        [35.0, 1.45, 6.2, 25.0],
        [44.0, 1.8, 0.0, 26.0],
        [48.0, 1.8, 0.0, 26.0],
        [52.0, 1.68, 1.53, 25.3],
        [54.0, 1.0, 6.0, 24.0],
    ];
    let heights = table.map(|row| row[0]);
    let (sections, volume) = risen(&heights, |z| {
        let [_, end, side, radius] = mixed(&table, z);
        let (length, width) = (250.8 + 2.0 * end, 170.0 - 2.0 * side);
        let level = Loop::rounded_rectangle(mm(length), mm(width), mm(radius)).unwrap();
        level.drawing()
    });
    let straight = LoftOptions::default();
    let basket = Solid::loft(&sections, &straight).unwrap();
    // facets take at most 0.01 mm off the four corners
    assert_volume(&basket, volume, 0.01 * 2.0 * PI * 26.0 * 54.0);
    assert_near(basket.bounds().size().x, 250.8 + 3.6, 1e-9);
    assert_near(basket.bounds().size().y, 170.0, 1e-9);

    // a level below the one before it folds the walls
    let mut folded = sections;
    folded.swap(3, 4);
    let fault = Solid::loft(&folded, &straight).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadSections);
}

#[test]
fn a_beveled_rail_that_leans_is_a_straight_loft() {
    // a window as thick as its frame. Each level is moved aside, so that it leans
    let table = [
        [-3.0, 0.9, 0.0, 0.0],
        [-1.8, 0.0, 0.0, 0.0],
        [1.8, 0.0, 0.0, 0.0],
        [3.0, 0.9, 0.0, 0.0],
    ];
    let heights = table.map(|row| row[0]);
    let (sections, volume) = risen(&heights, |z| {
        let inset = mixed(&table, z)[1];
        let (lower, upper) = (8.0 - inset, 60.0 + inset);
        let half = |y: f64| 70.0 + inset - 0.3 * y;
        let corners = [
            (-half(lower), lower),
            (half(lower), lower),
            (half(upper), upper),
            (-half(upper), upper),
        ];
        let corners = corners.map(|(x, y)| Point2::new(mm(x), mm(y - 0.2 * z)));
        Loop::polygon(&corners).unwrap().drawing()
    });
    let rail = Solid::loft(&sections, &LoftOptions::default()).unwrap();
    assert_volume(&rail, volume, 1e-6);
    // the narrow end is highest at the back and lowest at the front
    assert_near(rail.bounds().high().y, 60.9 + 0.6, 1e-9);
    assert_near(rail.bounds().low().y, 7.1 - 0.6, 1e-9);
}

#[test]
fn a_tee_has_one_passage() {
    let arm = |path: Wire, bore: f64| PipeArm {
        path,
        bore: mm(bore),
    };
    let run = Wire::lines(&[at(-30.0, 0.0, 0.0), at(30.0, 0.0, 0.0)]).unwrap();
    let up = |x: f64| Wire::lines(&[at(x, 0.0, 0.0), at(x, 0.0, 25.0)]).unwrap();
    let arms = [arm(run.clone(), 10.0), arm(up(0.0), 6.0)];
    let tee = Solid::pipe(&arms, mm(1.5)).unwrap();
    assert_near(tee.bounds().size().x, 60.0, 1e-6);
    assert_near(tee.bounds().high().z, 25.0, 1e-6);
    let round = Solid::rounded_pipe(&arms, mm(1.5), mm(3.0)).unwrap();
    // the round of the passage is wider by the wall, so it takes more than the outside gains
    let less = tee.volume() - round.volume();
    assert!(less.in_mm3() > 5.0 && less.in_mm3() < 40.0, "{less}");
    assert_eq!(round.bounds(), tee.bounds());
    let apart = [arm(run, 10.0), arm(up(50.0), 6.0)];
    assert_eq!(
        Solid::pipe(&apart, mm(1.5)).unwrap_err().code,
        FaultCode::Missed
    );
}

#[test]
fn springs_know_their_lengths() {
    let wire = SpringWire::Round(mm(2.0));
    let sizes = CompressionSpring::new(wire, mm(16.0), 5.0, SpringRise::Length(mm(40.0)));
    let spring = sizes.wind().unwrap();
    assert_eq!(spring.free_length(), mm(40.0));
    assert!(spring.solid_length() < mm(16.0));
    let solid = spring.solid().unwrap();
    assert_near(solid.bounds().size().z, 40.0, 1e-6);
    assert_near(solid.bounds().size().x, 18.0, 0.05);
    let left = CompressionSpring {
        hand: Hand::Left,
        ..sizes
    };
    let mirrored = left.wind().unwrap().solid().unwrap();
    assert_volume(&mirrored, solid.volume().in_mm3(), 0.5);
    let short = CompressionSpring {
        rise: SpringRise::Length(mm(12.0)),
        ..sizes
    };
    let fault = short.wind().unwrap_err();
    assert_eq!(fault.code, FaultCode::CoilsTouch);
    assert!(fault.measured.is_some() && fault.required.is_some());

    let pulled = ExtensionSpring::new(mm(2.0), mm(14.0), 6.0).wind().unwrap();
    // 0.4 mm between six coils
    let shorter = pulled.free_length() - pulled.solid_length();
    assert_near(shorter, 2.4, 1e-9);
    pulled.solid().unwrap();

    let flat = SpringWire::Flat {
        width: mm(3.0),
        height: mm(2.0),
    };
    let wound = TorsionSpring::new(flat, mm(20.0), 4.25, mm(15.0))
        .wind()
        .unwrap();
    let solid = wound.solid().unwrap();
    assert!(solid.bounds().size().z > mm(4.25 * 2.4));
    assert_near(wound.path().start().x, 10.0, 1e-9);
}

#[test]
fn a_rod_goes_into_the_hole_of_its_cutter() {
    let size = ThreadSize {
        diameter: mm(12.0),
        pitch: mm(2.0),
        length: mm(10.0),
        clearance: mm(0.4),
    };
    let options = ThreadOptions::default();
    let rod = Solid::threaded_rod(size, &options).unwrap();
    assert_near(rod.bounds().size().x, 11.6, 0.03);
    let block = Solid::block(mm(20.0), mm(20.0), mm(10.0), Point3::ORIGIN).unwrap();
    let cutter = Solid::thread_cutter(size, &options).unwrap();
    let nut = block.cut(&cutter).unwrap();
    // nothing of the rod touches the nut
    assert_eq!(nut.common(&rod).unwrap_err().code, FaultCode::NothingLeft);
    // without the lead of the thread they would meet: half a pitch further on they do
    let off = rod.moved(at(0.0, 0.0, 1.0)).unwrap();
    assert!(nut.common(&off).unwrap().volume().in_mm3() > 10.0);

    let ridge = |height| {
        let options = RidgeOptions::default();
        Solid::thread_ridge(mm(8.0), mm(3.0), height, &options)
    };
    let tooth = ridge(mm(6.0)).unwrap();
    // 0.6 of the pitch out of the wall
    assert_near(tooth.bounds().high().x, 9.8, 0.02);
    assert_eq!(ridge(mm(0.0)).unwrap_err().code, FaultCode::BadSize);
}

#[test]
fn hulls_sums_and_halves() {
    let ball = Solid::sphere(mm(2.0), Point3::ORIGIN).unwrap();
    let far = ball.moved(at(10.0, 0.0, 0.0)).unwrap();
    let pill = Solid::hull(&[ball.clone(), far]).unwrap();
    assert!(pill.is_convex());
    assert_volume(&pill, PI * 4.0 * 10.0 + 4.0 / 3.0 * PI * 8.0, 1.0);
    let block = Solid::block(mm(10.0), mm(8.0), mm(6.0), Point3::ORIGIN).unwrap();
    let round = block.grown_by(&ball).unwrap();
    assert_near(round.bounds().size().x, 14.0, 0.02);
    let ring = Solid::torus(mm(6.0), mm(1.0), Point3::ORIGIN).unwrap();
    assert!(!ring.is_convex());
    let fault = block.grown_by(&ring).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadOptions);
    assert_eq!(
        Solid::hull_of_points(&[]).unwrap_err().code,
        FaultCode::EmptyList
    );
    let flat = [
        at(0.0, 0.0, 0.0),
        at(1.0, 0.0, 0.0),
        at(0.0, 1.0, 0.0),
        at(1.0, 1.0, 0.0),
    ];
    assert_eq!(
        Solid::hull_of_points(&flat).unwrap_err().code,
        FaultCode::Degenerate
    );

    let halves = block.halved(level(2.0)).unwrap();
    assert_volume(&halves.front.unwrap(), 80.0 * 1.0, 1e-9);
    assert_volume(&halves.back.unwrap(), 80.0 * 5.0, 1e-9);
    assert!(block.halved(level(9.0)).unwrap().front.is_none());

    let points = [
        at(0.0, 0.0, 0.0),
        at(3.0, 0.0, 0.0),
        at(0.0, 3.0, 0.0),
        at(0.0, 0.0, 3.0),
    ];
    let wedge = |last: usize| {
        let faces = [
            vec![0, 2, 1],
            vec![0, 1, 3],
            vec![1, 2, 3],
            vec![0, last, 2],
        ];
        Solid::polyhedron(&points, &faces)
    };
    assert_volume(&wedge(3).unwrap(), 4.5, 1e-9);
    for stray in [4, usize::MAX] {
        assert_eq!(wedge(stray).unwrap_err().code, FaultCode::OpenSurface);
    }
}

#[test]
fn a_wall_comes_apart_with_a_tongue() {
    let wall = Solid::block(mm(60.0), mm(20.0), mm(4.0), Point3::ORIGIN).unwrap();
    let wall = wall.named("wall").unwrap();
    let across = |x: f64| Plane::facing(at(x, 0.0, 0.0), Direction::X).unwrap();
    let lap = Lap {
        at: across(0.0),
        end: across(8.0),
        faces: wall.find_faces(&faces().facing(Direction::Z)).unwrap(),
        thickness: mm(2.0),
        gaps: LapGaps::default(),
    };
    let pieces = wall.split_lap(&lap).unwrap();
    assert_volume(&pieces.back, 20.0 * (30.0 * 4.0 + 8.0 * 2.0), 1e-6);
    let thin = Lap {
        thickness: mm(3.7),
        ..lap.clone()
    };
    let fault = wall.split_lap(&thin).unwrap_err();
    assert!(fault.measured.is_some(), "{fault}");
    let swapped = Lap {
        at: across(8.0),
        end: across(0.0),
        ..lap
    };
    let fault = wall.split_lap(&swapped).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadOptions);
}

#[test]
fn paths_go_through_places_that_a_function_gives() {
    let path = Wire::along(|t| at(40.0 * t, 5.0 * sin(PI * t), 0.0)).unwrap();
    assert!(path.at(0.5).unwrap().distance_to(at(20.0, 5.0, 0.0)) < mm(1e-4));
    assert_eq!(path.reversed().end(), at(0.0, 0.0, 0.0));
    let quarter = Wire::tangent_arc(at(0.0, 0.0, 0.0), Direction::X, at(5.0, 5.0, 0.0)).unwrap();
    assert_near(quarter.length(), 2.5 * PI, 1e-9);
    let way = quarter.direction(1.0).unwrap();
    let ahead = Plane::facing(at(0.0, 0.0, 0.0), way).unwrap();
    assert!(ahead.with_x(Direction::X).is_ok() && ahead.with_x(Direction::Y).is_err());
    let curve = Wire::bezier(&[at(0.0, 0.0, 0.0), at(0.0, 10.0, 0.0), at(10.0, 10.0, 0.0)]);
    assert!(
        curve
            .unwrap()
            .at(0.5)
            .unwrap()
            .distance_to(at(2.5, 7.5, 0.0))
            < mm(1e-6)
    );
    assert!(Wire::along(|_| at(0.0, 0.0, 0.0)).is_err());
}
