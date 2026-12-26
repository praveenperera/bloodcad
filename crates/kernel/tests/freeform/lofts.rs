//! Lofts with a say in how they begin and end

use std::f64::consts::{PI, TAU};

use feruscad_kernel::{
    Direction, FreeSurface,
    FreeformErrorKind::{BadSize, Bulges, Creased, Doubled, NotClosed, Pinched, Shape, Uneven},
    GuidedLoftOptions, LoftEnd, Loop, ORIGIN, Plane, PlaneName, RectanglePosition, RoundOptions,
    ShapeErrorKind::BadAngle,
    SurfaceOptions, Tolerance, TurnOptions, V3, WallSide, Wire, cylinder,
    trig::{hypot, sin_cos_degrees},
    v3,
};

use super::{assert_near, assert_sound, coarse, kind_of, refusal, shell_count};

/// A level circle
pub(super) fn ring(x: f64, radius: f64, z: f64) -> Wire {
    let turn = TurnOptions {
        at: v3(x, 0.0, z),
        ..TurnOptions::default()
    };
    Wire::circle(radius, turn).unwrap()
}

/// Rings around the z axis with a radius and a height each
fn rings(sizes: &[(f64, f64)]) -> Vec<Wire> {
    sizes.iter().map(|&(r, z)| ring(0.0, r, z)).collect()
}

pub(super) fn loft(outlines: &[Wire], options: &GuidedLoftOptions) -> FreeSurface {
    FreeSurface::loft(outlines, options).unwrap()
}

pub(super) fn plain() -> GuidedLoftOptions {
    GuidedLoftOptions::default()
}

pub(super) fn ends(start: LoftEnd, end: LoftEnd) -> GuidedLoftOptions {
    GuidedLoftOptions {
        start,
        end,
        ..plain()
    }
}

fn standard() -> Tolerance {
    Tolerance::default()
}

fn rectangle(x: f64, y: f64) -> Loop {
    Loop::rectangle(x, y, RectanglePosition::default()).unwrap()
}

fn on_level(l: &Loop, z: f64) -> Wire {
    l.on(Plane::named(PlaneName::Xy, z).unwrap())
}

/// Distance from a point to the nearest of many places on a curve, measured to the straight lines
/// between them
pub(super) fn gap_to_wire(p: V3, w: &Wire) -> f64 {
    let places = w
        .curves()
        .iter()
        .flat_map(|c| (0..=100).map(|i| c.at(f64::from(i) / 100.0)));
    let places: Vec<V3> = places.collect();
    places
        .windows(2)
        .map(|w| {
            let way = w[1] - w[0];
            let square = way.dot(way);
            let share = if square > 0.0 {
                ((p - w[0]).dot(way) / square).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (p - w[0] - way * share).len()
        })
        .fold(f64::INFINITY, f64::min)
}

/// An arc across x at `y`, 30 wide and 4 high
pub(super) fn arc(y: f64) -> Wire {
    Wire::arc_through(v3(-15.0, y, 0.0), v3(0.0, y, 4.0), v3(15.0, y, 0.0)).unwrap()
}

#[test]
fn a_cap_leaves_a_wall_upright_and_ends_in_a_round_top() {
    // half a ball on a circle
    let top = v3(0.0, 0.0, 30.0);
    let options = ends(LoftEnd::Leaning(0.0), LoftEnd::Round(top));
    let s = loft(&rings(&[(20.0, 10.0)]), &options);
    for i in 0..10 {
        let along = 0.1 * f64::from(i) + 0.03;
        let at = |up| s.spot(along, up).unwrap();
        assert_near(at(0.0).front.vector().z, 0.0, 1e-6);
        assert_near((at(1.0).at - top).len(), 0.0, 1e-9);
        for up in [0.2, 0.5, 0.8, 0.95] {
            assert_near((at(up).at - v3(0.0, 0.0, 10.0)).len(), 20.0, 0.03);
        }
    }
    let cap = s.filled(coarse()).unwrap();
    assert_near(cap.volume(), 2.0 / 3.0 * PI * 8000.0, 60.0);
    assert_sound(&cap);
    // it goes on from a cylinder without an edge
    let round = RoundOptions {
        tolerance: coarse(),
        ..RoundOptions::default()
    };
    let part = cylinder(20.0, 10.0, round).unwrap().union(&cap).unwrap();
    assert_eq!(shell_count(&part), 1);
    assert_near(part.bounds().high.z, 30.0, 1e-9);
}

#[test]
fn a_loft_leaves_a_square_with_an_even_lean() {
    // straight sides with a lean of 45 degrees move out by as much as they rise, at the corners as
    // well
    let square = on_level(&rectangle(20.0, 20.0), 0.0);
    let wide = on_level(&rectangle(40.0, 40.0), 10.0).reversed();
    let options = ends(LoftEnd::Leaning(45.0), LoftEnd::Leaning(45.0));
    let s = loft(&[square, wide], &options);
    for i in 0..40 {
        let p = s.spot(f64::from(i) / 40.0 + 0.004, 0.37).unwrap().at;
        assert_near(p.x.abs().max(p.y.abs()), 10.0 + p.z, 1e-6);
    }
    let whole = s.filled(standard()).unwrap();
    assert_near(whole.volume(), 10.0 / 3.0 * (400.0 + 1600.0 + 800.0), 1e-3);
}

#[test]
fn a_loft_runs_from_a_square_into_a_circle() {
    let square = on_level(&rectangle(40.0, 30.0), 0.0);
    let outlines = [square.clone(), ring(5.0, 12.0, 40.0).reversed()];
    let options = ends(LoftEnd::Leaning(0.0), LoftEnd::Leaning(0.0));
    let s = loft(&outlines, &options);
    for i in 0..24 {
        let along = f64::from(i) / 24.0 + 0.01;
        let [low, high] = [0.0, 1.0].map(|up| s.spot(along, up).unwrap());
        assert_near(gap_to_wire(low.at, &square), 0.0, 1e-3);
        assert_near((high.at - v3(5.0, 0.0, 40.0)).len(), 12.0, 0.003);
        assert_near(low.front.vector().z, 0.0, 0.01);
        assert_near(high.front.vector().z, 0.0, 0.01);
    }
    let whole = s.filled(coarse()).unwrap();
    assert_near(whole.bounds().high.x, 20.0, 1e-6);
    assert_near(whole.bounds().low.x, -20.0, 1e-6);
    // a wall has no direction at the edges of the square
    let e = refusal(s.with_thickness(2.0, WallSide::Front, coarse()));
    assert_eq!(e.kind, Creased);
    let p = e.place.unwrap();
    assert!((p.x.abs() - 20.0).abs() < 8.1 && (p.y.abs() - 15.0).abs() < 15.1);
}

#[test]
fn open_outlines_make_a_sheet_and_one_of_another_kind_is_refused() {
    // three arcs of a tube, one of them drawn the other way
    let s = loft(&[arc(0.0), arc(20.0).reversed(), arc(45.0)], &plain());
    let radius = (15.0 * 15.0 + 16.0) / 8.0;
    for (i, j) in (0..=8).flat_map(|i| (0..=4).map(move |j| (i, j))) {
        let p = s.spot(f64::from(i) / 8.0, f64::from(j) / 4.0).unwrap().at;
        assert_near(hypot(p.x, p.z - 4.0 + radius), radius, 0.003);
    }
    let cover = s.with_thickness(2.0, WallSide::Middle, coarse()).unwrap();
    assert_eq!(shell_count(&cover), 1);
    assert_near(cover.bounds().high.y, 45.0, 1e-6);
    let refused = |outlines: &[Wire], options: &GuidedLoftOptions| {
        kind_of(FreeSurface::loft(outlines, options))
    };
    let circle = ring(0.0, 10.0, 40.0);
    assert_eq!(refused(&[arc(0.0), circle.clone()], &plain()), NotClosed);
    assert_eq!(refused(&[arc(0.0)], &plain()), Uneven);
    assert_eq!(refused(&[arc(0.0), arc(0.0)], &plain()), Doubled);
    // an open outline has no way out
    let leaning = ends(LoftEnd::Leaning(0.0), LoftEnd::Free);
    assert_eq!(refused(&[arc(0.0), arc(9.0)], &leaning), NotClosed);

    let two = [circle, ring(0.0, 10.0, 80.0)];
    let flat = ends(LoftEnd::Leaning(90.0), LoftEnd::Free);
    assert_eq!(refused(&two, &flat), Shape(BadAngle));
    assert_eq!(refused(&[], &plain()), BadSize);
    for (start_pull, bulge) in [(0.0, 0.1), (101.0, 0.1), (1.0, -0.1), (1.0, f64::NAN)] {
        let options = GuidedLoftOptions {
            start_pull,
            bulge,
            ..plain()
        };
        assert_eq!(refused(&two, &options), BadSize);
    }
}

/// A square of 100 mm with a smooth rib on its side at y = -50, 2.8 mm wide and 0.6 mm high
fn ribbed(x: f64, z: f64) -> Wire {
    let (l, r) = (v3(x - 1.4, -50.0, z), v3(x + 1.4, -50.0, z));
    let first = v3(-50.0, -50.0, z);
    let rib = [
        l,
        v3(x - 0.7, -50.3, z),
        v3(x, -50.6, z),
        v3(x + 0.7, -50.3, z),
        r,
    ];
    let [b, c, d] = [v3(50.0, -50.0, z), v3(50.0, 50.0, z), v3(-50.0, 50.0, z)];
    Wire::joined(&[
        Wire::lines(&[first, l]).unwrap(),
        Wire::through(&rib).unwrap(),
        Wire::lines(&[r, b, c, d, first]).unwrap(),
    ])
    .unwrap()
}

#[test]
fn no_small_rib_is_lost_between_two_columns() {
    for x in [2.0, 6.25, 17.3] {
        let s = loft(&[ribbed(x, 0.0), ribbed(x, 40.0)], &plain());
        let s = s.filled(standard()).unwrap();
        assert_near(s.bounds().low.y, -50.6, 0.01);
    }
}

#[test]
fn a_loft_holds_large_boxes_with_small_round_corners() {
    for (w, d, r) in [(200.0, 120.0, 0.5), (200.0, 120.0, 2.0), (100.0, 60.0, 0.5)] {
        let outline = Loop::rounded_rectangle(w, d, r, RectanglePosition::default()).unwrap();
        let s = loft(
            &[on_level(&outline, 0.0), on_level(&outline, 40.0)],
            &plain(),
        );
        let s = s.filled(standard()).unwrap();
        assert_near(s.volume() / 40.0, w * d - (4.0 - PI) * r * r, 0.5);
    }
}

#[test]
fn a_loft_that_turns_back_makes_a_cup() {
    // up outside, over a round lip and down inside
    let rings = rings(&[
        (20.0, 0.0),
        (20.0, 15.0),
        (20.0, 30.0),
        (20.0, 38.0),
        (18.5, 39.5),
        (17.0, 38.0),
        (17.0, 30.0),
        (17.0, 15.0),
        (17.0, 3.0),
    ]);
    let options = GuidedLoftOptions {
        bulge: 1.0,
        ..plain()
    };
    let cup = loft(&rings, &options).filled(coarse()).unwrap();
    let whole = PI * (400.0 * 38.0 - 289.0 * 35.0 + TAU * 18.5 * 1.5 * 1.5 / 2.0);
    assert_eq!(shell_count(&cup), 1);
    assert_near(cup.volume(), whole, 60.0);
}

/// Where and by how much a loft bulges
#[track_caller]
fn bulge(outlines: &[Wire], options: &GuidedLoftOptions) -> (V3, f64) {
    let e = refusal(FreeSurface::loft(outlines, options));
    match (e.kind, e.place) {
        (Bulges { by }, Some(at)) => (at, by),
        _ => panic!("{e}"),
    }
}

#[test]
fn a_loft_that_would_leave_its_outlines_is_refused_with_the_place_and_the_size() {
    // radii 10, 10 and 0 at even steps along the sides give the parabola 10 + 5 t - 5 t^2
    let cap = rings(&[(10.0, 0.0), (10.0, 12.5)]);
    let tip = |z| ends(LoftEnd::Free, LoftEnd::Point(v3(0.0, 0.0, z)));
    let (at, by) = bulge(&cap, &tip(20.0));
    assert_near(by, 1.25, 0.001);
    assert_near(at.z, 6.875, 0.01);
    assert_near(at.x * at.x + at.y * at.y, 11.25 * 11.25, 0.05);
    let allowed = GuidedLoftOptions {
        bulge: 1.26,
        ..tip(20.0)
    };
    let p = loft(&cap, &allowed).spot(0.0, 0.25).unwrap().at;
    assert_near((p - v3(0.0, 0.0, 6.875)).len(), 11.25, 0.001);
    // a neck that gets thinner than both ends of it, and rings that swing to the far side first
    let neck = rings(&[(30.0, 0.0), (28.0, 10.0), (10.0, 30.0), (9.0, 50.0)]);
    bulge(&neck, &plain());
    let swing = [
        ring(0.0, 10.0, 0.0),
        ring(0.0, 10.0, 20.0),
        ring(10.0, 10.0, 40.0),
    ];
    bulge(&swing, &plain());
    // over the last outline and back down to it, over the tip, and up and back by a direction with
    // too much pull
    let flat = rings(&[(100.0, 0.0), (40.0, 40.0), (5.0, 41.0)]);
    let (at, by) = bulge(&flat, &plain());
    assert_near(at.z - 41.0, by, 1e-9);
    assert!(by > 1.0 && by < 1.1, "{by}");
    bulge(&rings(&[(30.0, 0.0), (15.0, 10.0)]), &tip(10.5));
    let pulled = GuidedLoftOptions {
        start_pull: 3.0,
        ..ends(LoftEnd::Leaning(0.0), LoftEnd::Free)
    };
    bulge(&rings(&[(20.0, 0.0), (10.0, 20.0)]), &pulled);
    // rings that shrink while they move, so that neither their size nor their middle is out of range
    let aside = [
        ring(0.0, 60.0, 0.0),
        ring(20.0, 40.0, 40.0),
        ring(35.0, 5.0, 80.0),
    ];
    let (at, by) = bulge(&aside, &plain());
    assert!(at.x > 60.3 && by > 2.0 && by < 2.2, "{at:?} {by}");
}

#[test]
fn straight_narrowing_waisted_and_bent_lofts_stay_inside() {
    let leaning = [ring(0.0, 10.0, 0.0), ring(4.0, 6.0, 20.0)];
    let cone = loft(&leaning, &plain()).filled(coarse()).unwrap();
    assert_near(cone.volume(), PI * 20.0 / 3.0 * (100.0 + 60.0 + 36.0), 40.0);
    let waist = rings(&[(20.0, 0.0), (14.0, 30.0), (20.0, 60.0)]);
    let p = loft(&waist, &plain()).spot(0.0, 0.5).unwrap().at;
    assert_near(hypot(p.x, p.y), 14.0, 0.003);
    // a bent path of equal rings has no side to leave
    let arch: Vec<Wire> = (0..6)
        .map(|i| {
            let (s, c) = sin_cos_degrees(40.0 * f64::from(i));
            let turn = TurnOptions {
                at: v3(30.0 * c, 0.0, 30.0 * s),
                axis: Direction::new(v3(-s, 0.0, c)).unwrap(),
                ..TurnOptions::default()
            };
            Wire::circle(5.0, turn).unwrap()
        })
        .collect();
    let s = loft(&arch, &plain());
    for i in 0..=20 {
        let p = s.spot(0.3, f64::from(i) / 20.0).unwrap().at;
        assert_near(hypot(hypot(p.x, p.z) - 30.0, p.y), 5.0, 0.2);
    }
}

#[test]
fn a_wall_that_runs_back_over_itself_is_refused_and_not_cut_short() {
    let pair = rings(&[(10.0, 0.0), (10.0, 20.0)]);
    for start_pull in [2.5, 5.0, 10.0] {
        let options = GuidedLoftOptions {
            start_pull,
            bulge: 100.0,
            ..ends(LoftEnd::Leaning(0.0), LoftEnd::Free)
        };
        let s = loft(&pair, &options);
        let e = refusal(s.filled(coarse()));
        assert_eq!(e.kind, Pinched);
        let p = e.place.unwrap();
        assert!(p.z > 20.0);
        assert_near(p.x * p.x + p.y * p.y, 100.0, 0.1);
        let wall = s.with_thickness(1.0, WallSide::Back, standard());
        assert_eq!(kind_of(wall), Pinched);
    }
    let options = GuidedLoftOptions {
        bulge: 100.0,
        ..ends(LoftEnd::Along(Direction::Z.reversed()), LoftEnd::Free)
    };
    let back = loft(&pair, &options);
    assert_eq!(kind_of(back.filled(standard())), Pinched);
}

#[test]
fn a_wall_that_runs_back_for_a_short_way_only_is_refused_too() {
    let pair = rings(&[(10.0, 0.0), (10.0, 2000.0)]);
    let pulled = |start_pull, end_pull| {
        let options = GuidedLoftOptions {
            start_pull,
            end_pull,
            ..ends(LoftEnd::Leaning(0.0), LoftEnd::Leaning(0.0))
        };
        loft(&pair, &options)
    };
    // on 2 m the first runs back for 0.03 mm and the second for 0.0003 mm
    for (start, end) in [
        (3.183_722_841_896_907_2, 2.809_370_354_714_580_3),
        (3.0001, 3.0001),
    ] {
        let s = pulled(start, end);
        assert_eq!(kind_of(s.filled(standard())), Pinched);
        let wall = s.with_thickness(1.0, WallSide::Back, standard());
        assert_eq!(kind_of(wall), Pinched);
    }
    // this one gets slow in the middle and goes on
    let slow = pulled(2.9, 2.9).filled(standard()).unwrap();
    assert_near(slow.bounds().high.z, 2000.0, 0.0);
}

#[test]
fn a_surface_that_turns_back_right_between_two_of_its_pieces_is_refused() {
    // up to 10 mm and back down. The first one also dips below its first row before it rises
    for (step, is_top) in [(6.0, false), (5.0, true)] {
        let there: Vec<Vec<V3>> = [0.0, step, 10.0, step, 0.0]
            .iter()
            .map(|&h| vec![v3(0.0, 0.0, h), v3(10.0, 0.0, h), v3(20.0, 0.0, h)])
            .collect();
        let s = FreeSurface::through(&there, SurfaceOptions::default()).unwrap();
        let e = refusal(s.with_thickness(1.0, WallSide::Middle, standard()));
        assert_eq!(e.kind, Pinched);
        let z = e.place.unwrap().z;
        assert!(
            if is_top {
                (z - 10.0).abs() < 1e-9
            } else {
                z < 0.0
            },
            "{z}"
        );
    }
}

#[test]
fn a_tip_beside_its_outline_has_no_level_ways() {
    // the round top lies right over the rim, where the way to it has no length
    let options = ends(LoftEnd::Free, LoftEnd::Round(v3(10.0, 0.0, 5.0)));
    let e = refusal(FreeSurface::loft(&[ring(0.0, 10.0, 0.0)], &options));
    assert_eq!((e.kind, e.place), (Pinched, Some(v3(10.0, 0.0, 5.0))));
    assert_eq!(ORIGIN.len(), 0.0);
}
