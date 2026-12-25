//! Lofts that follow guides

use std::f64::consts::PI;

use feruscad_kernel::{
    Direction, FreeSurface,
    FreeformErrorKind::{Askew, Astray, Creased},
    GuidedLoftOptions, LoftEnd, ORIGIN, Tolerance, TurnOptions, V3, Wire,
    trig::sin_cos_degrees,
    v3,
};

use super::lofts::{arc, ends, gap_to_wire, loft, plain, ring};
use super::{assert_near, coarse, gap_to_all, kind_of, refusal};

/// Two equal rings around the z axis with a radius of 20 mm
fn pair(height: f64) -> [Wire; 2] {
    [ring(0.0, 20.0, 0.0), ring(0.0, 20.0, height)]
}

fn guided(guides: &[Wire]) -> GuidedLoftOptions {
    GuidedLoftOptions {
        guides: guides.to_vec(),
        ..plain()
    }
}

fn upright(height: f64) -> Wire {
    Wire::line(v3(20.0, 0.0, 0.0), v3(20.0, 0.0, height)).unwrap()
}

#[test]
fn a_loft_follows_its_guides() {
    let guides: Vec<Wire> = (0..3)
        .map(|k| {
            let (s, c) = sin_cos_degrees(120.0 * f64::from(k) + 40.0);
            let at = |r: f64, z| v3(r * c, r * s, z);
            let points = [
                at(20.0, 0.0),
                at(26.0, 20.0),
                at(16.0, 42.0),
                at(20.0, 60.0),
            ];
            let g = Wire::through(&points).unwrap();
            // drawn from either end
            if k == 1 { g.reversed() } else { g }
        })
        .collect();
    let s = loft(&pair(60.0), &guided(&guides));
    // the first column lies on the first guide
    for i in 0..=40 {
        let p = s.spot(0.0, f64::from(i) / 40.0).unwrap().at;
        assert_near(gap_to_wire(p, &guides[0]), 0.0, 0.003);
    }
    let vase = s.filled(coarse()).unwrap();
    let skin: Vec<[V3; 3]> = vase.places().collect();
    for (g, i) in guides.iter().flat_map(|g| (0..=20).map(move |i| (g, i))) {
        let p = g.at(f64::from(i) / 20.0).unwrap();
        assert_near(gap_to_all(&skin, p), 0.0, 0.055);
    }
    // one guide moves the whole loft
    let middle = v3(35.0, 0.0, 30.0);
    let bend = Wire::arc_through(v3(20.0, 0.0, 0.0), middle, v3(20.0, 0.0, 60.0)).unwrap();
    let bent = loft(&pair(60.0), &guided(&[bend]))
        .filled(coarse())
        .unwrap();
    assert_near(bent.bounds().high.x, 35.0, 0.03);
    assert_near(bent.volume(), PI * 400.0 * 60.0, 200.0);
    // it has to touch every outline
    let lost = Wire::line(v3(20.0, 0.0, 0.0), v3(21.0, 0.0, 60.0)).unwrap();
    let e = refusal(FreeSurface::loft(&pair(60.0), &guided(&[lost])));
    assert_eq!(e.kind, Astray);
    assert_near(e.place.unwrap().z, 60.0, 0.1);
}

#[test]
fn guides_that_are_no_smooth_way_from_end_to_end_are_refused() {
    let refused = |g: Wire| refusal(FreeSurface::loft(&pair(60.0), &guided(&[g])));
    assert_eq!(refused(ring(0.0, 20.0, 30.0)).kind, Astray);
    let middle = v3(25.0, 0.0, 30.0);
    let bent = Wire::lines(&[v3(20.0, 0.0, 0.0), middle, v3(20.0, 0.0, 60.0)]).unwrap();
    let e = refused(bent);
    assert_eq!(e.kind, Creased);
    assert_near((e.place.unwrap() - middle).len(), 0.0, 1e-9);
    // it does not end in the tip
    let tip = v3(0.0, 0.0, 30.0);
    let options = GuidedLoftOptions {
        guides: vec![upright(30.0)],
        ..ends(LoftEnd::Free, LoftEnd::Point(tip))
    };
    let e = refusal(FreeSurface::loft(&[ring(0.0, 20.0, 0.0)], &options));
    assert_eq!((e.kind, e.place), (Astray, Some(tip)));
}

#[test]
fn no_small_bump_is_lost_between_two_rows() {
    // a bump of 0.6 mm on a guide of 200 mm
    let (from, to) = (v3(20.0, 0.0, 65.6), v3(20.0, 0.0, 68.4));
    let bump = Wire::through(&[
        from,
        v3(20.1, 0.0, 66.2),
        v3(20.6, 0.0, 67.0),
        v3(20.1, 0.0, 67.8),
        to,
    ]);
    let guide = Wire::joined(&[
        Wire::line(v3(20.0, 0.0, 0.0), from).unwrap(),
        bump.unwrap(),
        Wire::line(to, v3(20.0, 0.0, 200.0)).unwrap(),
    ]);
    // its ends are corners, so the guide is not smooth
    let made = FreeSurface::loft(&pair(200.0), &guided(&[guide.unwrap()]));
    let e = refusal(made);
    assert_eq!(e.kind, Creased);
    assert_near(e.place.unwrap().z, 65.6, 2.9);
}

#[test]
fn a_guide_that_is_given_more_than_once_counts_once_unless_its_copies_part() {
    let (low, high) = (v3(20.0, 0.0, 0.0), v3(20.0, 0.0, 60.0));
    let middle = v3(26.0, 0.0, 30.0);
    let bow = Wire::arc_through(low, middle, high).unwrap();
    let back = Wire::arc_through(high, middle, low).unwrap();
    let s = loft(&pair(60.0), &guided(&[bow.clone(), back, bow.clone()]));
    assert_near(s.spot(0.0, 0.5).unwrap().at.x, 26.0, 0.012);
    let e = refusal(FreeSurface::loft(
        &pair(60.0),
        &guided(&[bow, upright(60.0)]),
    ));
    assert_eq!(e.kind, Astray);
    let p = e.place.unwrap();
    assert!(p.x > 19.9 && p.x < 26.1 && p.z > 0.0 && p.z < 60.0, "{p:?}");
    // however small the place is where they part
    let at = |x, z| v3(x, 0.0, z);
    let bump = [
        at(20.0, 66.1),
        at(20.0, 66.2),
        at(20.107, 66.3),
        at(20.0, 66.4),
        at(20.0, 66.5),
    ];
    let bumped = Wire::joined(&[
        Wire::line(at(20.0, 0.0), bump[0]).unwrap(),
        Wire::bezier(&bump).unwrap(),
        Wire::line(bump[4], at(20.0, 200.0)).unwrap(),
    ]);
    let guides = guided(&[upright(200.0), bumped.unwrap()]);
    let e = refusal(FreeSurface::loft(&pair(200.0), &guides));
    assert_eq!(e.kind, Astray);
    let z = e.place.unwrap().z;
    assert!(z > 66.1 && z < 66.5, "{z}");
}

#[test]
fn a_guide_may_miss_an_outline_by_a_hair() {
    for off in [0.0007, 0.003, 0.009] {
        let line = Wire::line(v3(20.0, 0.0, 0.0), v3(20.0 + off, 0.0, 60.0)).unwrap();
        let s = loft(&pair(60.0), &guided(&[line]));
        assert_near(s.spot(0.0, 0.5).unwrap().at.x, 20.0, 0.012);
    }
    // also at the end of an open outline
    let edge = Wire::line(v3(-15.0 + 1e-7, 0.0, 0.0), v3(-15.0, 20.0, 0.0)).unwrap();
    let s = loft(&[arc(0.0), arc(20.0)], &guided(&[edge]));
    assert!(s.spot(0.5, 0.5).unwrap().at.z > 3.99);
}

#[test]
fn a_guide_turns_the_ends_only_near_itself_and_has_to_end_level_in_a_dome() {
    let options = GuidedLoftOptions {
        guides: vec![upright(60.0)],
        ..ends(LoftEnd::Leaning(20.0), LoftEnd::Free)
    };
    let s = loft(&pair(60.0), &options);
    let (sine, _) = sin_cos_degrees(20.0);
    let lean = |along| s.spot(along, 0.0).unwrap().front.vector().z;
    assert_near(lean(0.0), 0.0, 1e-3);
    assert_near(lean(0.5), -sine, 0.01);

    let top = v3(0.0, 0.0, 30.0);
    let base = [ring(0.0, 20.0, 0.0)];
    let slanted = Wire::arc_through(v3(20.0, 0.0, 0.0), v3(16.0, 0.0, 16.0), top).unwrap();
    let options = GuidedLoftOptions {
        guides: vec![slanted],
        ..ends(LoftEnd::Free, LoftEnd::Round(top))
    };
    let e = refusal(FreeSurface::loft(&base, &options));
    assert_eq!((e.kind, e.place), (Askew, Some(top)));
    let turn = TurnOptions {
        at: ORIGIN,
        axis: Direction::Y.reversed(),
        x: Some(Direction::X),
    };
    let options = GuidedLoftOptions {
        guides: vec![Wire::ellipse_arc(20.0, 30.0, 0.0, 90.0, turn).unwrap()],
        ..ends(LoftEnd::Leaning(0.0), LoftEnd::Round(top))
    };
    let dome = loft(&base, &options);
    for i in 0..12 {
        let spot = dome.spot(f64::from(i) / 12.0, 1.0).unwrap();
        assert!(spot.front.vector().z > 0.999);
    }
}

#[test]
fn guides_that_arrive_at_a_tip_in_another_order_are_refused() {
    // the ways of two of them cross on the way up to the tip
    let top = v3(0.0, 0.0, 30.0);
    let to = |degrees: f64, aside: f64| {
        let (s, c) = sin_cos_degrees(degrees);
        let (t, d) = sin_cos_degrees(degrees + aside);
        let points = [
            v3(20.0 * c, 20.0 * s, 0.0),
            v3(14.0 * c, 14.0 * s, 12.0),
            v3(5.0 * d, 5.0 * t, 25.0),
            top,
        ];
        Wire::bezier(&points).unwrap()
    };
    let guides = vec![to(0.0, 100.0), to(60.0, -100.0), to(200.0, 0.0)];
    let options = GuidedLoftOptions {
        guides,
        ..ends(LoftEnd::Free, LoftEnd::Point(top))
    };
    let made = FreeSurface::loft(&[ring(0.0, 20.0, 0.0)], &options);
    let e = refusal(made);
    assert_eq!(e.kind, feruscad_kernel::FreeformErrorKind::Crosses);
    assert_eq!(e.place, Some(top));
}

#[test]
fn a_guide_on_outlines_of_many_points_is_found_quickly() {
    let made = [0.0, 30.0].map(|z| {
        let points: Vec<V3> = (0..400)
            .map(|i| {
                let (s, c) = sin_cos_degrees(0.9 * f64::from(i));
                v3(30.0 * c, 30.0 * s, z)
            })
            .collect();
        Wire::ring_through(&points).unwrap()
    });
    let guide = Wire::line(v3(30.0, 0.0, 0.0), v3(30.0, 0.0, 30.0)).unwrap();
    let s = loft(&made, &guided(&[guide]));
    let p = s.spot(0.5, 0.5).unwrap().at;
    assert_near(p.len(), 1125f64.sqrt(), 0.01);
    assert!(s.filled(Tolerance::default()).unwrap().volume() > 84_000.0);
    // a side of another loft has no such guide
    let far = Wire::line(v3(31.0, 0.0, 0.0), v3(30.0, 0.0, 30.0)).unwrap();
    assert_eq!(kind_of(FreeSurface::loft(&made, &guided(&[far]))), Astray);
}
