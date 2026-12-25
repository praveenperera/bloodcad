//! Which surface a drawing lands on that falls from its plane

use std::f64::consts::PI;

use feruscad_kernel::{
    Affine, BoxPosition, DetailError,
    DetailErrorKind::{self, OffFace, StartsInside},
    Drawing, InlayLip, Loop, MOST_STRETCH, Plane, PlaneName, Profile, RectanglePosition, Solid,
    Tolerance, V3, block, extrude, v2, v3,
};

use super::made::{assert_sound, bar, bar_at};
use crate::support::assert_near;

const PLAIN: Tolerance = Tolerance::STANDARD;

fn level(z: f64) -> Plane {
    Plane::named(PlaneName::Xy, z).unwrap()
}

/// A block between two corners
fn between(low: V3, high: V3) -> Solid {
    block(high - low, BoxPosition::Corner(low)).unwrap()
}

fn joined(first: Solid, rest: &[Solid]) -> Solid {
    rest.iter().fold(first, |all, s| all.union(s).unwrap())
}

/// A floor at 5 with a shelf from 8 to 12 over its left half
fn shelf() -> Solid {
    joined(
        between(v3(-15.0, -10.0, 0.0), v3(15.0, 10.0, 5.0)),
        &[
            between(v3(-15.0, -10.0, 4.0), v3(-13.0, 10.0, 9.0)),
            between(v3(-15.0, -10.0, 8.0), v3(0.0, 10.0, 12.0)),
        ],
    )
}

/// A floor at 4, and a roof from 16 to 20 over all of it
fn bracket() -> Solid {
    joined(
        between(v3(-10.0, -10.0, 0.0), v3(10.0, 10.0, 4.0)),
        &[
            between(v3(-10.0, -10.0, 3.0), v3(-8.0, 10.0, 17.0)),
            between(v3(-10.0, -10.0, 16.0), v3(10.0, 10.0, 20.0)),
        ],
    )
}

/// Every way to put a drawing on a part from a plane, 1 mm high or deep
fn all_ways(s: &Solid, areas: &[Profile], from: Plane) -> [Result<Solid, DetailError>; 3] {
    let one_by_one: Vec<_> = areas.iter().cloned().map(Drawing::from).collect();
    let drawing = Drawing::join_all(&one_by_one.iter().collect::<Vec<_>>());
    [
        s.raised_along(areas, from, 1.0, MOST_STRETCH, PLAIN)
            .map(|p| p.solid),
        s.engraved_along(areas, from, 1.0, MOST_STRETCH, PLAIN)
            .map(|p| p.solid),
        s.inlaid_along(&drawing.unwrap(), from, 1.0, None, MOST_STRETCH, PLAIN)
            .map(|i| i.inlay),
    ]
}

/// The heights at which a line straight down passes the surface of a solid
fn levels(s: &Solid, x: f64, y: f64) -> Vec<f64> {
    let at = v2(x, y);
    let passed = s.places().filter_map(|[a, b, c]| {
        let flat = |p: V3| v2(p.x, p.y);
        let share = |p: V3, q: V3| (flat(q) - flat(p)).cross(at - flat(p));
        let (u, v, w) = (share(b, c), share(c, a), share(a, b));
        let all = u + v + w;
        let is_passed = all.abs() > 1e-9 && [u, v, w].iter().all(|s| s / all >= 0.0);
        is_passed.then_some((a.z * u + b.z * v + c.z * w) / all)
    });
    let mut all: Vec<f64> = passed.collect();
    all.sort_by(f64::total_cmp);
    all.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    all
}

#[track_caller]
fn assert_levels(s: &Solid, x: f64, wanted: &[f64]) {
    let found = levels(s, x + 0.1, 0.2);
    assert_eq!(found.len(), wanted.len(), "{found:?} and not {wanted:?}");
    for (f, w) in found.iter().zip(wanted) {
        assert_near(*f, *w, 1e-6);
    }
}

#[test]
fn areas_on_a_shelf_and_on_the_floor_beside_it_get_one_inlay_each() {
    let part = shelf();
    let areas = [bar_at(4.0, 4.0, (-6.0, 0.0)), bar_at(4.0, 4.0, (6.0, 0.0))];
    let [raised, engraved, inlay] = all_ways(&part, &areas, level(20.0)).map(Result::unwrap);
    // the floor under the shelf stays at 5 in all of them
    assert_near(raised.volume() - part.volume(), 32.0, 1e-6);
    assert_levels(&raised, -6.0, &[0.0, 5.0, 8.0, 13.0]);
    assert_near(part.volume() - engraved.volume(), 32.0, 1e-6);
    assert_levels(&engraved, -6.0, &[0.0, 5.0, 8.0, 11.0]);
    assert_near(inlay.volume(), 32.0, 1e-6);
    assert_eq!(inlay.bodies().unwrap().len(), 2);
    assert_levels(&inlay, -6.0, &[11.0, 12.0]);
    assert_levels(&inlay, 6.0, &[4.0, 5.0]);
    for s in [raised, engraved, inlay] {
        assert_sound(&s);
    }
}

#[test]
fn a_lip_keeps_an_inlay_on_a_shelf_and_one_on_the_floor_apart() {
    let part = shelf();
    // two bars on the shelf whose lips join, and one on the floor
    let areas = [(-7.0, 2.0), (-4.0, 2.0), (6.0, 4.0)].map(|(x, w)| bar_at(w, 4.0, (x, 0.0)));
    let drawing = Drawing::join_all(&areas.map(Drawing::from).each_ref()).unwrap();
    let lip = InlayLip {
        width: 0.8,
        below: 1.0,
    };
    let made = part
        .inlaid_along(&drawing, level(20.0), 2.0, Some(lip), MOST_STRETCH, PLAIN)
        .unwrap();
    assert_eq!(made.inlay.bodies().unwrap().len(), 2);
    assert_near(
        made.inlay.volume() + made.body.volume(),
        part.volume(),
        1e-6,
    );
    // the drawing goes 1 mm deep, and then its lips do, with round corners. Those of the two bars
    // have 2.922 mm² in common
    let lip = |w: f64, h: f64| w * h + 1.6 * (w + h) + 0.64 * PI;
    let lips = 2.0 * lip(2.0, 4.0) - 2.922 + lip(4.0, 4.0);
    assert_near(made.inlay.volume(), 32.0 + lips, 0.1);
    assert_levels(&made.inlay, 6.0, &[3.0, 5.0]);
    assert_sound(&made.inlay);
    assert_sound(&made.body);
}

#[test]
fn a_drawing_lands_below_its_plane_and_never_over_it() {
    let part = bracket();
    let area = [bar_at(4.0, 4.0, (2.0, 0.0))];
    // from over the roof, and from between the roof and the floor. A plane in one of the faces
    // counts as over it, and so does one in the ceiling
    for (from, raised_to, engraved_to) in [
        (30.0, 21.0, 19.0),
        (20.0, 21.0, 19.0),
        (16.0, 5.0, 3.0),
        (10.0, 5.0, 3.0),
        (4.0, 5.0, 3.0),
    ] {
        let [raised, engraved, inlay] = all_ways(&part, &area, level(from)).map(Result::unwrap);
        let [mut up, mut down] = [vec![0.0, 4.0, 16.0, 20.0], vec![0.0, 4.0, 16.0, 20.0]];
        let own = if raised_to > 20.0 { 3 } else { 1 };
        up[own] = raised_to;
        down[own] = engraved_to;
        assert_levels(&raised, 2.0, &up);
        assert_levels(&engraved, 2.0, &down);
        assert_levels(&inlay, 2.0, &[engraved_to, engraved_to + 1.0]);
    }
}

#[track_caller]
fn refused(s: &Solid, area: Profile, from: f64, wanted: DetailErrorKind) -> V3 {
    let mut place = None;
    for made in all_ways(s, &[area], level(from)) {
        let e = made.unwrap_err();
        assert_eq!(e.kind, wanted, "{e}");
        place = e.spot();
    }
    place.unwrap()
}

#[test]
fn a_plane_inside_of_the_material_or_under_the_part_is_refused() {
    let part = bracket();
    // in the roof, in the floor, and in the post at the side with half of the area
    for (x, from) in [(2.0, 18.0), (2.0, 2.0), (-8.0, 10.0)] {
        let at = refused(&part, bar_at(4.0, 4.0, (x, 0.0)), from, StartsInside);
        assert_near(at.z, from, 0.01);
        assert!((at.x - x).abs() < 2.0 && at.y.abs() < 2.0, "{at:?}");
        assert!(part.contains(at));
    }
    refused(&part, bar_at(4.0, 4.0, (2.0, 0.0)), 0.0, OffFace);
    refused(&part, bar_at(4.0, 4.0, (2.0, 0.0)), -3.0, OffFace);
}

#[test]
fn an_area_that_would_land_half_on_a_shelf_is_refused() {
    let part = shelf();
    let at = refused(&part, bar(4.0, 4.0), 20.0, OffFace);
    assert!(at.x > 0.0, "{at:?}");
    // from below the shelf all of it lands on the floor
    for made in all_ways(&part, &[bar(4.0, 4.0)], level(7.0)) {
        assert_sound(&made.unwrap());
    }
    // a slope from 14 down to 0 that goes on under a shelf at its low end
    let slope = tilted_under_a_shelf();
    let at = refused(&slope, bar(16.0, 4.0), 30.0, OffFace);
    assert!(at.x > 2.0 && at.z > 9.9, "{at:?}");
    for made in all_ways(&slope, &[bar(16.0, 4.0)], level(30.0)) {
        assert!(made.is_err());
    }
}

/// A slope from 14 at the left to 6 at the right, with a shelf at 10 over its right end that hangs
/// on a post beside it
fn tilted_under_a_shelf() -> Solid {
    let slope = wedge(-10.0, 14.0, 10.0, 6.0);
    joined(
        slope,
        &[
            between(v3(9.0, -10.0, 0.0), v3(12.0, 10.0, 10.0)),
            between(v3(3.0, -10.0, 9.5), v3(12.0, 10.0, 10.0)),
        ],
    )
}

/// A block that is 20 mm deep, with a straight top between two heights over two places
fn wedge(x0: f64, z0: f64, x1: f64, z1: f64) -> Solid {
    ramp((x0, x1), (-10.0, 10.0), (z0, z1), None)
}

/// A slab of a thickness, or one down to the ground, whose top goes from one height to another
/// along x
fn ramp(x: (f64, f64), y: (f64, f64), z: (f64, f64), thickness: Option<f64>) -> Solid {
    let foot = |z: f64| thickness.map_or(0.0, |t| z - t);
    let corners =
        [(x.0, foot(z.0)), (x.1, foot(z.1)), (x.1, z.1), (x.0, z.0)].map(|(a, b)| v2(a, b));
    let side = Profile::new(Loop::polygon(&corners).unwrap()).unwrap();
    let plane = Plane::named(PlaneName::Xz, -y.1).unwrap();
    extrude(&side, y.1 - y.0, PLAIN)
        .unwrap()
        .moved(Affine::onto(plane))
        .unwrap()
}

/// A square stair of ramps that winds around a hole of 8 mm. Its ways are 6 mm wide, and the fifth
/// side goes over its own start
fn stair(sides: u32) -> Solid {
    let turned = |s: Solid, degrees: f64| s.moved(Affine::turn_z(degrees)).unwrap();
    // one side of the square with the corner at its end, seen from the front
    let side = |k: u32| {
        let low = 1.0 + f64::from(k);
        let way = ramp((-4.0, 4.0), (-10.0, -4.0), (low, low + 1.0), Some(1.5));
        let end = ramp(
            (4.0, 10.0),
            (-10.0, -4.0),
            (low + 1.0, low + 1.0),
            Some(1.5),
        );
        turned(way.union(&end).unwrap(), 90.0 * f64::from(k))
    };
    let rest: Vec<Solid> = (1..sides).map(side).collect();
    joined(side(0), &rest)
}

/// A square of 18 mm with a hole of 10 mm, which goes once around the way of a stair
fn ring() -> Profile {
    Profile::with_holes(
        Loop::rectangle(18.0, 18.0, RectanglePosition::default()).unwrap(),
        vec![Loop::rectangle(10.0, 10.0, RectanglePosition::default()).unwrap()],
    )
    .unwrap()
}

#[test]
fn a_drawing_across_a_step_is_refused_where_the_surface_hangs_together_around_it() {
    // after one turn the stair ends 4 mm over its start, right beside it. Each place of the ring
    // has one surface below it, and a groove would come out through the riser between both
    let part = stair(4);
    let step = -4.0;
    for made in all_ways(&part, &[ring()], level(20.0)) {
        let e = made.unwrap_err();
        assert_eq!(e.kind, OffFace);
        let at = e.spot().unwrap();
        assert!(
            (at.x - step).abs() < 1e-6 && at.y < -5.0 && at.y > -9.0,
            "{at:?}"
        );
    }
    // beside the riser there is room
    let beside = [bar_at(3.0, 4.0, (step + 2.0, -7.0))];
    for made in all_ways(&part, &beside, level(20.0)) {
        made.unwrap();
    }
}

#[test]
fn a_surface_that_winds_over_itself_takes_only_what_lands_on_its_top() {
    let part = stair(5);
    // the whole ring lies twice over the start. A full square also lies over the hole, which what
    // winds over itself makes up for
    refused(&part, ring(), 20.0, OffFace);
    refused(&part, bar(18.0, 18.0), 20.0, OffFace);
    // a square on the way at the front lies over the start of the same surface, 4 mm lower
    let front = [bar_at(4.0, 4.0, (0.0, -7.0))];
    for (from, top) in [(20.0, 5.75), (3.5, 1.75)] {
        let [raised, engraved, inlay] = all_ways(&part, &front, level(from)).map(Result::unwrap);
        assert_near(raised.volume() - part.volume(), 16.0, 1e-6);
        assert_near(part.volume() - engraved.volume(), 16.0, 1e-6);
        // square to the surface, so a little more than 1 mm straight down
        assert_near(inlay.volume(), 16.0 * (1.0_f64 + 1.0 / 64.0).sqrt(), 0.01);
        let b = inlay.bounds();
        assert!(
            (b.high.z - top).abs() < 1e-6 && b.low.z > top - 1.6,
            "{b:?}"
        );
        assert_eq!(inlay.bodies().unwrap().len(), 1);
    }
}

#[test]
fn a_raised_drawing_that_goes_through_a_roof_reports_the_roof() {
    let part = bracket();
    let e = part
        .raised_along(
            &[bar_at(4.0, 4.0, (2.0, 0.0))],
            level(10.0),
            17.0,
            MOST_STRETCH,
            PLAIN,
        )
        .unwrap_err();
    assert_eq!(e.kind, OffFace);
    assert_near(e.spot().unwrap().z, 16.0, 0.01);
}
