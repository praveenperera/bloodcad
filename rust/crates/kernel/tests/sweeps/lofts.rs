//! Walls between outlines that need not look alike

use std::f64::consts::{FRAC_PI_3, PI};

use bloodcad_kernel::trig::{cos, sin, sin_cos};
use bloodcad_kernel::{
    Affine, Affine2, Direction, Drawing, LoftCourse, LoftOptions, Loop, ORIGIN, Path, Plane,
    Profile, RectanglePosition, Section, ShapeErrorKind, Sheet, Solid, SweepChange, SweepError,
    SweepOptions, SweepStop, Taper, V2, V3, Wire, loft, loft_shaped, sweep_between, v2, v3,
};

use super::support::{
    assert_near, assert_shape, at_height, circle, disc, filled, holed, level, on_circle, plate,
    polygon, rectangle, refused, shifted, sound, tolerance, turned,
};

const SMOOTH: LoftOptions = LoftOptions {
    course: LoftCourse::SMOOTH,
    start_point: None,
    end_point: None,
    tolerance: super::support::STANDARD,
};

fn fine() -> LoftOptions {
    LoftOptions {
        tolerance: tolerance(0.0005, 2.0),
        ..LoftOptions::default()
    }
}

fn loft_through(sections: &[Section]) -> Result<Solid, SweepError> {
    loft_shaped(sections, &LoftOptions::default())
}

fn between(low: &Drawing, high: &Drawing, height: f64, options: &LoftOptions) -> Solid {
    sound(level(low, 0.0).loft(&[level(high, height)], options))
}

/// The largest distance from a corner on the plane at height `z` to the nearest corner of the solid
/// seen in a mirror
fn lopsided(s: &Solid, z: f64, mirror: V2) -> f64 {
    let level: Vec<V2> = s
        .points()
        .iter()
        .filter(|p| (p.z - z).abs() < 1e-9)
        .map(|p| v2(p.x, p.y))
        .collect();
    assert!(level.len() > 8);
    let nearest = |p: &V2| {
        let seen = v2(p.x * mirror.x, p.y * mirror.y);
        level
            .iter()
            .map(|q| (seen - *q).len())
            .fold(f64::INFINITY, f64::min)
    };
    level.iter().map(nearest).fold(0.0, f64::max)
}

#[test]
fn a_rectangle_becomes_a_circle_evenly_on_all_sides() {
    let (low, high) = (plate(40.0, 10.0), disc(5.0));
    let s = between(&low, &high, 20.0, &LoftOptions::default());
    assert_eq!(s.euler(), 2);
    // both mirrors of the part map its corners onto themselves
    for mirror in [v2(-1.0, 1.0), v2(1.0, -1.0)] {
        assert!(lopsided(&s, 20.0, mirror) < 1e-6);
    }
    let top = s.bounds().high;
    assert_near(top.x, 20.0, 1e-12);
    assert_near(top.z, 20.0, 1e-12);
    // h/3 (A + B + M), where M is at most the mixed area of both, half the outline times the radius
    let (a, b) = (400.0, 25.0 * PI);
    assert!(s.volume() < 20.0 / 3.0 * (a + b + 50.0 * 5.0));
    assert!(s.volume() > 20.0 / 3.0 * (a + b + f64::sqrt(a * b)));
    // the other way up is the same part
    let down = between(&high, &low, 20.0, &LoftOptions::default());
    assert_near(down.volume(), s.volume(), 1e-6);
}

/// A circle of radius 4 out of arcs through points on it that start at these angles
fn circle_through(degrees: &[f64]) -> Drawing {
    let mut path = Path::start(on_circle(4.0, degrees[0])).unwrap();
    for (i, &from) in degrees.iter().enumerate() {
        let next = degrees.get(i + 1).copied().unwrap_or(degrees[0] + 360.0);
        let end = degrees[(i + 1) % degrees.len()];
        let middle = on_circle(4.0, 0.5 * (from + next));
        path.arc_through(middle, on_circle(4.0, end)).unwrap();
    }
    filled(path.close().unwrap()).into()
}

#[test]
fn a_circle_or_an_ellipse_makes_the_same_walls_however_it_was_drawn() {
    let four = circle_through(&[0.0, 90.0, 180.0, 270.0]);
    let three = circle_through(&[10.0, 100.0, 250.0]);
    let whole = 80.0 * PI;
    let wide = Affine2::scale(2.0, 1.0);
    for (low, high) in [
        (&four, &turned(&four, 33.0)),
        (&four, &three),
        (&three, &disc(4.0)),
        (&disc(4.0), &three),
    ] {
        let s = between(low, high, 5.0, &fine());
        assert!(s.volume() < whole && s.volume() > whole - 0.08);
        // an ellipse of 8 x 4 mm that starts elsewhere
        let [low, high] = [low, high].map(|d| d.moved(wide).unwrap());
        let s = between(&low, &high, 5.0, &fine());
        assert!(s.volume() < 2.0 * whole && s.volume() > 2.0 * whole - 0.12);
    }
    // from an ellipse to the same one lying across. The middle is a circle of 6 mm
    let egg = three.moved(wide).unwrap();
    let across = four.moved(Affine2::scale(1.0, 2.0)).unwrap();
    let across = between(&egg, &across, 6.0, &fine());
    assert_near(across.volume(), PI * (32.0 + 4.0 * 36.0 + 32.0), 0.2);
}

#[test]
fn outlines_turn_to_the_start_that_fits() {
    let straight = LoftOptions::default();
    // the same rectangle, drawn from another corner
    let corners = [v2(3.0, 2.0), v2(-3.0, 2.0), v2(-3.0, -2.0), v2(3.0, -2.0)];
    let started: Drawing = filled(polygon(&corners)).into();
    let post = between(&plate(6.0, 4.0), &started, 5.0, &straight);
    assert_near(post.volume(), 120.0, 1e-9);
    assert_eq!(post.triangle_count(), 12);
    // a circle that starts elsewhere, and one that starts below an ellipse
    let round = disc(4.0);
    let other = turned(&round, 33.0);
    let upright = between(&round, &round, 5.0, &straight);
    let same = between(&round, &other, 5.0, &straight);
    assert_near(same.volume(), upright.volume(), 1e-9);
    assert_eq!(same.triangle_count(), upright.triangle_count());
    let egg: Drawing = filled(Loop::ellipse(4.0, 2.0).unwrap()).into();
    let egg = turned(&egg, 25.0);
    let [low, high] = [round, other].map(|top| between(&egg, &top, 5.0, &fine()));
    // the middle is an ellipse with the half axes 4 and 3
    assert_near(low.volume(), high.volume(), 1e-9);
    let wanted = 5.0 / 6.0 * PI * (8.0 + 48.0 + 16.0);
    assert_near(low.volume(), wanted, 0.1);
    // a square to one on its corner turns counterclockwise, whichever way it was drawn
    let square = plate(4.0, 4.0);
    let leans = [45.0, 135.0, -45.0]
        .map(|degrees| between(&square, &turned(&square, degrees), 6.0, &straight).volume());
    assert_near(leans[0], leans[1], 1e-9);
    assert_near(leans[0], leans[2], 1e-9);
}

#[test]
fn a_sheet_that_looks_back_joins_from_behind() {
    // an L seen from above, and the same L on a plane that faces down
    let corners = [
        v2(0.0, 0.0),
        v2(8.0, 0.0),
        v2(8.0, 3.0),
        v2(3.0, 3.0),
        v2(3.0, 9.0),
        v2(0.0, 9.0),
    ];
    let ell: Drawing = filled(polygon(&corners)).into();
    let down = Plane::new(v3(0.0, 0.0, 4.0), Direction::X, Direction::Z.reversed()).unwrap();
    let mirrored = ell.moved(Affine2::scale(1.0, -1.0)).unwrap();
    let straight = LoftOptions::default();
    let s = sound(level(&ell, 0.0).loft(&[mirrored.on(down)], &straight));
    assert_near(s.volume(), 4.0 * (24.0 + 18.0), 1e-9);
    // both ends of a pipe that turns by 90 degrees, on planes that look apart
    let out = Plane::new(v3(10.0, 0.0, 10.0), Direction::Y, Direction::X).unwrap();
    let elbow = level(&disc(3.0), 0.0).loft(&[plate(4.0, 4.0).on(out)], &straight);
    let elbow = sound(elbow);
    assert_eq!(elbow.euler(), 2);
    assert_near(elbow.bounds().high.x, 10.0, 1e-9);
}

#[test]
fn sheets_run_smoothly_through_several_outlines_and_end_in_tips() {
    let square = level(&plate(6.0, 6.0), 0.0);
    let sheets = [level(&disc(3.0), 5.0), level(&plate(6.0, 6.0), 10.0)];
    let straight = sound(square.loft(&sheets, &LoftOptions::default()));
    let smooth = sound(square.loft(&sheets, &SMOOTH));
    // the smooth waist lies inside the straight walls near the ends, so it has less room there
    assert!(smooth.volume() < straight.volume());
    assert!(smooth.volume() > 10.0 * PI * 9.0);
    let tip = LoftOptions {
        end_point: Some(v3(1.0, 0.0, 5.0)),
        ..LoftOptions::default()
    };
    assert_near(sound(square.loft(&[], &tip)).volume(), 60.0, 1e-9);
    let e = refused(sheets[0].loft(&[], &LoftOptions::default()));
    assert_eq!(e, SweepError::Mismatch);
}

/// A door 8 mm wide with straight sides of 6 mm under a half circle, whose arc is drawn in this many
/// pieces
fn arch(pieces: u32) -> Drawing {
    let over = |share: f64| {
        let (s, c) = sin_cos(PI * share);
        v2(4.0 * c, 2.0 + 4.0 * s)
    };
    let mut pen = Path::start(v2(4.0, 2.0)).unwrap();
    for i in 0..pieces {
        let share = |t: f64| (f64::from(i) + t) / f64::from(pieces);
        pen.arc_through(over(share(0.5)), over(share(1.0))).unwrap();
    }
    pen.line_to(v2(-4.0, -4.0)).unwrap();
    pen.line_to(v2(4.0, -4.0)).unwrap();
    filled(pen.close().unwrap()).into()
}

#[test]
fn edges_that_fit_badly_join_by_the_share_of_the_way_around() {
    let options = LoftOptions::default();
    let low = arch(1);
    let straight = between(&low, &low, 10.0, &options).volume();
    assert_near(straight, 10.0 * (48.0 + 8.0 * PI), 1.0);
    // edge by edge, a turn by half a round would meet in one line
    for degrees in [90.0, 150.0, 180.0, -120.0] {
        for pieces in [1, 2] {
            let s = between(&low, &turned(&arch(pieces), degrees), 10.0, &options);
            assert!(s.volume() > 0.95 * straight && s.volume() < 1.02 * straight);
        }
    }
    // a small turn keeps the edges together. A straight way from p to p turned has
    // 1 - 2/3 sin²(turn / 2) of its area
    let some = between(&low, &turned(&low, 30.0), 10.0, &options);
    let lean = sin(PI / 12.0);
    assert_near(
        some.volume(),
        (1.0 - 2.0 / 3.0 * lean * lean) * straight,
        1.0,
    );
}

#[test]
fn a_loft_cannot_end_on_its_own_start() {
    // around a ring of radius 20, upright planes through the z axis
    let stops: Vec<Sheet> = (0..7)
        .map(|i| {
            let (s, c) = sin_cos(FRAC_PI_3 * f64::from(i % 6));
            let out = v3(c, s, 0.0);
            let way = Direction::new(v3(-s, c, 0.0)).unwrap();
            let plane = Plane::new(out * 20.0, Direction::new(out).unwrap(), way).unwrap();
            plate(4.0, 4.0).on(plane)
        })
        .collect();
    let options = LoftOptions::default();
    let e = refused(stops[0].loft(&stops[1..], &options));
    assert_shape(e, ShapeErrorKind::Tangled);
    // all but the last step is a part
    sound(stops[0].loft(&stops[1..6], &options));
}

#[track_caller]
fn bulge(made: Result<Solid, SweepError>) -> (V3, f64) {
    match refused(made) {
        SweepError::Bulges { at, by } => (at, by),
        e => panic!("{e:?}"),
    }
}

#[test]
fn smooth_walls_between_drawings_are_refused_where_they_swell_past_them() {
    // a square, a circle of its width and a tip
    let (low, high) = (level(&plate(20.0, 20.0), 0.0), level(&disc(10.0), 10.0));
    let top = LoftOptions {
        end_point: Some(v3(0.0, 0.0, 20.0)),
        ..SMOOTH
    };
    let (at, by) = bulge(low.loft(std::slice::from_ref(&high), &top));
    assert!(by > 0.3 && by < 3.0 && at.z > 0.0 && at.z < 20.0);
    // as much as it says is enough, and then it is that much wider
    let allowed = LoftOptions {
        course: LoftCourse::Smooth { bulge: by + 1e-6 },
        ..top
    };
    assert_eq!(low.loft(&[high], &allowed).unwrap().euler(), 2);
    // the walls of a hole count as well: it swells between two equal circles and a small one, while
    // the outside is straight
    let sheets = [(20.0, 0.0), (20.0, 20.0), (10.0, 30.0)]
        .map(|(r, z)| level(&plate(60.0, 60.0).cut(&disc(r)).unwrap(), z));
    let (at, _) = bulge(sheets[0].loft(&sheets[1..], &SMOOTH));
    let far = v2(at.x, at.y).len();
    assert!(far > 20.1 && far < 25.0);
}

#[test]
fn unlike_outlines_join_without_a_twist() {
    // from 40 mm across to 20 and to 70 mm, so halfway up the loft reaches 15 and 27.5 mm out on
    // both sides
    let (round, flat) = (filled(circle(20.0)), filled(rectangle(20.0, 70.0)));
    for (low, high) in [(&round, &flat), (&flat, &round)] {
        let made = loft_through(&[at_height(low, 0.0), at_height(high, 40.0)]).unwrap();
        for side in [-1.0, 1.0] {
            assert!(made.contains(v3(14.9 * side, 0.0, 20.0)));
            assert!(!made.contains(v3(15.1 * side, 0.0, 20.0)));
            assert!(made.contains(v3(0.0, 27.4 * side, 20.0)));
            assert!(!made.contains(v3(0.0, 27.6 * side, 20.0)));
        }
    }
}

#[test]
fn like_outlines_join_without_a_twist_from_whichever_corner_they_are_drawn() {
    let low = [v2(0.0, 0.0), v2(6.0, 0.0), v2(6.0, 4.0), v2(0.0, 4.0)];
    let low = filled(polygon(&low));
    let mut corners = [v2(1.0, 1.0), v2(5.0, 1.0), v2(5.0, 3.0), v2(1.0, 3.0)];
    let up = Wire::line(ORIGIN, v3(0.0, 0.0, 5.0)).unwrap();
    for _ in 0..4 {
        let high = filled(polygon(&corners));
        // 6 - 2t by 4 - 2t over the height
        let made = loft_through(&[at_height(&low, 0.0), at_height(&high, 5.0)]);
        assert_near(sound(made).volume(), 230.0 / 3.0, 1e-9);
        let stops = [(&low, 0.0), (&high, 1.0)].map(|(p, at)| SweepStop {
            profile: p.clone(),
            at,
        });
        let options = SweepOptions::default();
        // between two stops a smooth change is a straight one
        for change in [SweepChange::Straight, SweepChange::SMOOTH] {
            let swept = sweep_between(&stops, &up, change, &options);
            assert_near(swept.unwrap().volume(), 230.0 / 3.0, 1e-9);
        }
        corners.rotate_left(1);
    }
}

#[test]
fn lofts_join_different_outlines_end_in_tips_and_run_smoothly() {
    let square = filled(rectangle(6.0, 6.0));
    let round = filled(circle(2.0));
    let base = at_height(&square, 0.0);
    let funnel = sound(loft_through(&[base.clone(), at_height(&round, 5.0)]));
    assert_eq!(funnel.euler(), 2);
    assert!(funnel.volume() > 5.0 * 12.5 && funnel.volume() < 5.0 * 36.0);
    assert_near(funnel.bounds().high.x, 3.0, 1e-12);
    assert_near(funnel.bounds().low.y, -3.0, 1e-12);
    let tips = |start_point, end_point| LoftOptions {
        start_point,
        end_point,
        ..LoftOptions::default()
    };
    let one = std::slice::from_ref(&base);
    let pyramid = loft_shaped(one, &tips(None, Some(v3(1.0, 0.0, 5.0)))).unwrap();
    assert_near(pyramid.volume(), 60.0, 1e-9);
    assert_eq!(pyramid.triangle_count(), 6);
    let both = tips(Some(v3(0.0, 0.0, -2.0)), Some(v3(0.0, 0.0, 5.0)));
    let spindle = loft_shaped(one, &both).unwrap();
    assert_near(spindle.volume(), 84.0, 1e-9);
    // through half widths 3, 2 and 3 at even heights runs the parabola 2 + (z/5 - 1)²
    let small = filled(rectangle(4.0, 4.0));
    let waist = [
        base.clone(),
        at_height(&small, 5.0),
        at_height(&square, 10.0),
    ];
    let exact = LoftOptions {
        tolerance: tolerance(0.0005, 8.0),
        ..SMOOTH
    };
    let smooth = sound(loft_shaped(&waist, &exact));
    let wanted = 4.0 * 10.0 * (4.0 + 4.0 / 3.0 + 0.2);
    assert_near(smooth.volume(), wanted, 0.05);
    assert_eq!(refused(loft_through(one)), SweepError::Mismatch);
    let ring = holed(rectangle(6.0, 6.0), circle(1.0));
    let e = refused(loft_through(&[base, at_height(&ring, 5.0)]));
    assert_eq!(e, SweepError::Mismatch);
}

#[test]
fn smooth_lofts_say_where_they_leave_their_sections() {
    // radii 2, 2 and 0 at 0, 5 and 5 + sqrt(29) along the sides are a parabola that is 0.2235 wider
    // at 2.5
    let round = |r: f64, z| at_height(&filled(circle(r)), z);
    let cap = [round(2.0, 0.0), round(2.0, 5.0)];
    let tip = LoftOptions {
        end_point: Some(v3(0.0, 0.0, 10.0)),
        ..SMOOTH
    };
    let (at, by) = bulge(loft_shaped(&cap, &tip));
    assert_near(by, 0.2235, 0.001);
    assert_near(v2(at.x, at.y).len(), 2.0 + by, 1e-9);
    let allowed = LoftOptions {
        course: LoftCourse::Smooth { bulge: 0.3 },
        ..tip
    };
    let wide = loft_shaped(&cap, &allowed).unwrap();
    assert_near(wide.bounds().high.x, 2.2235, 0.01);
    // over the last section and back down to it, and to the side while the sections shrink
    let flat = [round(100.0, 0.0), round(40.0, 40.0), round(5.0, 41.0)];
    let (at, by) = bulge(loft_shaped(&flat, &SMOOTH));
    assert_near(at.z - 41.0, by, 1e-9);
    assert!(by > 1.0 && by < 1.1);
    let aside = [(60.0, 0.0, 0.0), (40.0, 20.0, 40.0), (5.0, 35.0, 80.0)];
    let aside = aside.map(|(r, x, z)| Section {
        profile: filled(circle(r)),
        place: Affine::shift(v3(x, 0.0, z)),
    });
    let (at, by) = bulge(loft_shaped(&aside, &SMOOTH));
    assert_near(at.x - 60.0, by, 0.05);
    assert!(by > 2.0 && by < 2.2);
    // a swell of 0.19 mm on sections of 20 m, close beside the first one
    let mut z = 0.0;
    let mut before: Option<f64> = None;
    let steep = [10_000.0, 8020.0, 2000.0].map(|half| {
        if let Some(before) = before {
            // the corners of one section and the next are 20000 mm apart
            let step: f64 = before - half;
            z += f64::sqrt(4e8 - 2.0 * step * step);
        }
        before = Some(half);
        at_height(&filled(rectangle(2.0 * half, 2.0 * half)), z)
    });
    let (_, by) = bulge(loft_shaped(&steep, &SMOOTH));
    assert!(by > 0.19 && by < 0.4);
}

#[test]
fn a_thin_strip_joins_sections_as_it_does_in_a_plain_prism() {
    // 0.003 mm of wall, less than the chord of its curves
    let inner = circle(4.997).moved(Affine2::turn(3.0)).unwrap();
    let strip = holed(circle(5.0), inner);
    let plain = strip.area() * 10.0;
    let sections = [0.0, 4.0, 10.0].map(|z| at_height(&strip, z));
    let joined = sound(loft_shaped(&sections, &SMOOTH));
    assert_near(joined.volume(), plain, 0.01 * plain);
}

#[test]
fn a_hose_joins_a_rounded_rectangle_with_the_hole_around_it_whichever_is_below() {
    let rounded = |width, height, radius| {
        let middle = RectanglePosition::default();
        Loop::rounded_rectangle(width, height, radius, middle).unwrap()
    };
    let nozzle = holed(rounded(60.0, 30.0, 4.0), rounded(56.0, 26.0, 2.0));
    let hose = holed(circle(17.5), circle(15.5));
    let made = |low: &Profile, high: &Profile| {
        sound(loft_through(&[at_height(low, 0.0), at_height(high, 40.0)]))
    };
    let (up, down) = (made(&nozzle, &hose), made(&hose, &nozzle));
    // drawings find the same walls, but for the places of their facets
    let joined = between(&nozzle.into(), &hose.into(), 40.0, &LoftOptions::default());
    // between 40 mm of the walls at both ends, which have 340.6 and 207.3 mm²
    assert_eq!(up.euler(), 0);
    assert!(up.volume() > 40.0 * 207.3 && up.volume() < 40.0 * 340.6);
    assert_near(down.volume(), up.volume(), 1e-6);
    assert_near(joined.volume(), up.volume(), 1.0);
    // the walls stay about 2 mm thick
    let wall = up.thinnest(Taper::STANDARD).unwrap().wall.unwrap().size;
    assert!(wall > 1.5 && wall < 2.0);
}

#[test]
fn an_empty_place_beside_a_drawing_is_no_way_to_loft() {
    // the second drawing lies in the plane of the first one
    let beside = level(&shifted(&plate(4.0, 4.0), 9.0, 0.0), 0.0);
    let e = refused(level(&plate(4.0, 4.0), 0.0).loft(&[beside], &LoftOptions::default()));
    assert_shape(e, ShapeErrorKind::Folded);
}

#[test]
fn a_loft_turns_until_its_walls_pull_through_each_other() {
    let square = filled(rectangle(4.0, 4.0));
    let turned = |degrees| {
        let place = Affine::turn_z(degrees).then(Affine::shift(v3(0.0, 0.0, 6.0)));
        let top = Section {
            profile: square.clone(),
            place,
        };
        loft(&[at_height(&square, 0.0), top], super::support::STANDARD)
    };
    // straight lines from foot to top leave a waist, which shrinks to a point at half a turn
    for degrees in [30.0, 90.0, 170.0] {
        let s = sound(turned(degrees).map_err(SweepError::from));
        assert_eq!(s.euler(), 2);
        let wanted = 32.0 * (2.0 + cos(degrees * PI / 180.0));
        // the tolerance on all four walls
        assert_near(s.volume(), wanted, 0.01 * 16.0 * 6.0);
    }
    let through = turned(180.0).unwrap_err();
    assert_eq!(through.kind, ShapeErrorKind::Tangled);
}

/// A level of a basket: height, growth at the ends, inset at the sides and corner radius
type Level = [f64; 4];

/// How far a place is from the exact skin of a basket at its height
///
/// Every straight band keeps round corners, so halfway between two levels the corner is a circle
/// halfway between theirs. That gives an exact answer without the solid
fn off_skin(size: V2, levels: &[Level], p: V3) -> f64 {
    let next = levels.partition_point(|l| l[0] < p.z);
    let next = next.clamp(1, levels.len() - 1);
    let (a, b) = (levels[next - 1], levels[next]);
    let t = (p.z - a[0]) / (b[0] - a[0]);
    let [end, side, radius] = [1, 2, 3].map(|k| a[k] + (b[k] - a[k]) * t);
    let x = p.x.abs() - (0.5 * size.x + end - radius);
    let y = p.y.abs() - (0.5 * size.y - side - radius);
    let out = if x > 0.0 && y > 0.0 {
        v2(x, y).len()
    } else {
        x.max(y)
    };
    (out - radius).abs()
}

#[test]
fn a_straight_loft_stays_within_the_tolerance_of_the_exact_skin() {
    let outside: &[Level] = &[
        [0.0, 1.0, 19.8, 18.0],
        [3.2, 1.8, 18.4, 19.0],
        [25.0, 1.8, 13.4, 22.0],
        [33.0, 1.8, 5.6, 25.0],
        [35.0, 1.45, 6.2, 25.0],
        [44.0, 1.8, 0.0, 26.0],
        [52.0, 1.68, 1.53, 25.3],
        [54.0, 1.0, 6.0, 24.0],
    ];
    let inside: &[Level] = &[
        [3.2, 0.0, 20.2, 17.2],
        [28.0, 0.0, 12.4, 21.0],
        [40.0, 0.0, 14.0, 20.8],
        [53.2, 0.28, 11.0, 22.0],
        [55.0, 0.8, 8.0, 23.0],
    ];
    for (size, levels) in [
        (v2(250.8, 170.0), outside),
        (v2(200.0, 180.0), inside),
        (v2(160.0, 148.0), outside),
    ] {
        let sections = levels.iter().map(|&[z, end, side, radius]| {
            let (long, wide) = (size.x + 2.0 * end, size.y - 2.0 * side);
            let ring =
                Loop::rounded_rectangle(long, wide, radius, RectanglePosition::default()).unwrap();
            Section::at_height(Profile::new(ring).unwrap(), z)
        });
        let s = loft(&sections.collect::<Vec<_>>(), super::support::STANDARD).unwrap();
        let (mut largest, mut counted) = (0f64, 0);
        for t in s.triangles() {
            let [a, b, c] = s.triangle(t);
            // the flat ends are not part of the skin
            if a.z == b.z && b.z == c.z {
                continue;
            }
            for i in 0..=8 {
                for j in 0..=8 - i {
                    let (u, v) = (f64::from(i) / 8.0, f64::from(j) / 8.0);
                    let p = a + (b - a) * u + (c - a) * v;
                    largest = largest.max(off_skin(size, levels, p));
                    counted += 1;
                }
            }
        }
        assert!(largest <= 0.01 + 1e-9 && largest > 0.005, "{largest}");
        assert!(counted > 10_000, "{counted}");
    }
}
