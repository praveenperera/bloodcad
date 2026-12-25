//! Edits of parts that were made as a half and mirrored, so one wall has two face numbers

use std::f64::consts::PI;

use bloodcad_kernel::{
    ChamferSize, Direction, DrillHead, EditError, FaceReach, Feature, FeatureKind, ORIGIN, Plane,
    RoundOptions, Solid, Surface, Tolerance, cylinder, v3,
};

use super::parts::{
    any, assert_same_part, assert_same_size, cube, drilled, nearest, pin, rod, rounded, with,
    without,
};
use crate::support::assert_near;

/// The half behind the plane y = 0 and its mirror image
fn doubled(half: &Solid) -> Solid {
    let plane = Plane::facing(ORIGIN, Direction::Y).unwrap();
    half.with_mirror(plane).unwrap()
}

/// The part with y above 0
fn half_of(s: &Solid) -> Solid {
    without(s, &cube([200.0, 100.0, 200.0], [-100.0, -100.0, -100.0]))
}

/// A mirrored plate of 40 x 40 x 10 mm with a round hole, or with a boss
fn plate(radius: f64, x: f64) -> Solid {
    let half = cube([40.0, 20.0, 10.0], [0.0; 3]);
    doubled(&without(&half, &pin(radius, 30.0, [x, 0.0, -10.0])))
}

fn bossed(radius: f64, x: f64) -> Solid {
    let half = cube([40.0, 20.0, 10.0], [0.0; 3]);
    doubled(&with(&half, &half_of(&pin(radius, 15.0, [x, 0.0, 0.0]))))
}

/// A bracket like a U with an axle hole through both walls
fn bracket(radii: [f64; 2]) -> Solid {
    let half = cube([40.0, 10.0, 20.0], [0.0; 3]);
    let half = without(&half, &cube([28.0, 10.0, 16.0], [6.0, 0.0, 4.0]));
    let [left, right] = radii;
    let holes = [(left, -10.0), (right, 20.0)];
    let half = if left == right {
        // one drill, so both holes have the same number
        without(&half, &rod(left, 60.0, [-10.0, 0.0, 12.0], Direction::X))
    } else {
        holes.into_iter().fold(half, |s, (r, x)| {
            without(&s, &rod(r, 30.0, [x, 0.0, 12.0], Direction::X))
        })
    };
    doubled(&half)
}

fn holes(s: &Solid) -> Vec<Feature> {
    let t = s.topology().unwrap();
    let all = t.features();
    let is_hole = |f: &&Feature| matches!(f.kind(), FeatureKind::Hole { .. });
    all.iter().filter(is_hole).cloned().collect()
}

/// Holds an edited part against the one built like that, and each corner against the surface that
/// its own face number claims
#[track_caller]
fn assert_true(name: &str, made: Result<Solid, EditError>, want: &Solid) -> Solid {
    let made = made.unwrap_or_else(|e| panic!("{name}: {e}"));
    for t in made.triangles() {
        let n = made.face_numbers()[t];
        if let Surface::Cylinder { axis, radius, .. } = made.surface(n).unwrap() {
            for p in made.triangle(t) {
                let way = axis.direction.vector();
                let away = (p - axis.through).cross(way).len();
                // a cut through a facet leaves corners a little under the surface
                let is_on = away < radius + 1e-6 && away > radius - 0.02;
                assert!(is_on, "{name}: {away} and {radius}");
            }
        }
    }
    assert_same_part(name, Ok::<_, EditError>(made.clone()), want);
    made
}

#[test]
fn a_mirrored_hole_or_boss_changes_as_a_whole() {
    let part = plate(3.0, 20.0);
    let [hole] = &holes(&part)[..] else {
        panic!("one hole");
    };
    let wide = part.resize_feature(hole, 8.0);
    let wide = assert_true("wider hole", wide, &plate(4.0, 20.0));
    // the edited part takes another edit
    let back = wide.resize_feature(&holes(&wide)[0], 6.0);
    assert_true("and back", back, &part);
    let moved = part.move_feature(hole, v3(8.0, 0.0, 0.0));
    assert_true("moved hole", moved, &plate(3.0, 28.0));

    let part = bossed(3.0, 20.0);
    let boss = nearest(&part, &any().bosses(), v3(20.0, 0.0, 15.0));
    let wide = part.resize_feature(&boss, 8.0);
    assert_true("wider boss", wide, &bossed(4.0, 20.0));
    let moved = part.move_feature(&boss, v3(5.0, 0.0, 0.0));
    assert_true("moved boss", moved, &bossed(3.0, 25.0));
}

#[test]
fn a_mirrored_hole_with_a_soft_mouth_gets_wider() {
    let soft = |radius: f64| {
        let part = plate(radius, 20.0);
        rounded(&part, &[v3(20.0 + radius, 0.0, 10.0)], 1.0)
    };
    let part = soft(3.0);
    let wide = part.resize_feature(&holes(&part)[0], 7.0);
    assert_true("soft", wide, &soft(3.5));

    // cutting at an angle splits a circular chord of the mouth round; widening still keeps the torus
    let whole = rounded(
        &without(
            &cube([40.0, 40.0, 10.0], [0.0; 3]),
            &pin(3.0, 30.0, [20.0, 20.0, -10.0]),
        ),
        &[v3(23.0, 20.0, 10.0)],
        0.55,
    );
    let slant = Direction::new(v3(-3.0, 13.0, 0.0)).unwrap();
    let cut = whole
        .halved(Plane::facing(v3(20.0, 20.0, 0.0), slant).unwrap())
        .unwrap();
    let joined = with(&cut.front.unwrap(), &cut.back.unwrap());
    let wide_joined = joined.resize_feature(&holes(&joined)[0], 7.4).unwrap();
    let wide_whole = whole.resize_feature(&holes(&whole)[0], 7.4).unwrap();
    assert_true("slanted soft", Ok(wide_joined), &wide_whole);
}

#[test]
fn one_of_two_mirrored_holes_of_one_drill_changes() {
    let part = bracket([2.0, 2.0]);
    for (x, radii) in [(0.0, [3.0, 2.0]), (40.0, [2.0, 3.0])] {
        let hole = nearest(&part, &any().holes(), v3(x, 0.0, 12.0));
        // two halves of a wall part from the other hole at once, so two numbers are new
        let made = part.resize_feature(&hole, 6.0);
        let made = assert_true("bracket", made, &bracket(radii));
        assert_eq!(made.face_count(), part.face_count() + 2);
    }
}

#[test]
fn a_pushed_wall_keeps_its_counterbore_or_fails() {
    let block = cube([60.0, 40.0, 20.0], [0.0; 3]);
    let head = DrillHead::Counterbore {
        radius: 4.0,
        depth: 2.0,
    };
    let part = drilled(&block, v3(30.0, 20.0, 20.0), 2.0, None, head);
    let wall = part.faces_at(&[v3(32.0, 20.0, 5.0)], FaceReach::Smooth);
    let wall = wall.unwrap();
    // the ring under the head is 0.1 mm wide, and with the last one 0.00001 mm
    let made = part.push_faces(&wall, -1.9).unwrap();
    let [hole] = &holes(&made)[..] else {
        panic!("one hole");
    };
    assert!(hole.to_string().contains("counterbore 8 mm"), "{hole}");
    for by in [-1.995, -1.99999, -2.0] {
        let fault = part.push_faces(&wall, by).unwrap_err();
        assert!(matches!(fault, EditError::TooLarge(_)), "{by}: {fault}");
    }
    let ring = PI * (3.9 * 3.9 - 2.0 * 2.0) * 18.0;
    assert_near(made.volume(), part.volume() - ring, 3.0);
}

#[test]
fn a_chamfer_cut_across_a_facet_keeps_its_width() {
    let base = cube([60.0, 40.0, 20.0], [0.0; 3]);
    let whole = with(&base, &pin(4.0, 30.0, [30.0, 20.0, 0.0]));
    let rim = whole.edges_at(&[v3(34.0, 20.0, 20.0)]).unwrap();
    let whole = whole.chamfer(&rim, ChamferSize::Even(0.6), None).unwrap();
    // a plane tilted by about 13 degrees hits the middle of a circular chord instead of a corner
    let slant = Direction::new(v3(-3.0, 13.0, 0.0)).unwrap();
    let cut = whole
        .halved(Plane::facing(v3(30.0, 20.0, 0.0), slant).unwrap())
        .unwrap();
    let halves = with(&cut.front.unwrap(), &cut.back.unwrap());
    let chamfer_of = |s: &Solid| {
        let t = s.topology().unwrap();
        let all = t.features();
        all.iter()
            .find(|f| matches!(f.kind(), FeatureKind::Chamfer { .. }))
            .cloned()
            .unwrap()
    };
    let (a, b) = (chamfer_of(&whole), chamfer_of(&halves));
    let (
        FeatureKind::Chamfer {
            width: wa,
            length: la,
            ..
        },
        FeatureKind::Chamfer {
            width: wb,
            length: lb,
            ..
        },
    ) = (a.kind(), b.kind())
    else {
        unreachable!();
    };
    assert_near(wa, wb, 1e-9);
    assert_near(la, lb, 1e-9);
    assert_near((a.at() - b.at()).len(), 0.0, 1e-9);
}

#[test]
fn resizing_a_hole_in_a_boss_refuses_a_rim_narrower_than_tolerance() {
    let disc = pin(12.0, 4.0, [0.0, 0.0, 0.0]);
    for r_boss in [0.5, 1.0, 2.0, 5.0] {
        let boss = pin(r_boss, 10.0, [0.0, 0.0, 0.0]);
        let part = without(
            &with(&disc, &boss),
            &pin(0.5 * r_boss, 20.0, [0.0, 0.0, -5.0]),
        );
        let hole = &holes(&part)[0];
        // a rim wider than 0.01 mm still fits
        let ok_dia = 2.0 * (r_boss - 0.05);
        assert!(
            part.resize_feature(hole, ok_dia).is_ok(),
            "boss {r_boss}: 0.05 mm rim"
        );
        for rim in [0.009, 0.006, 0.004] {
            let dia = 2.0 * (r_boss - rim);
            let err = part.resize_feature(hole, dia).unwrap_err();
            if r_boss <= 2.0 {
                assert!(
                    matches!(err, EditError::TooLarge(_)),
                    "boss {r_boss}, rim {rim}: {err}"
                );
            } else {
                assert!(
                    matches!(err, EditError::TooLarge(_) | EditError::MeetsOther(_)),
                    "boss {r_boss}, rim {rim}: {err}"
                );
            }
        }
    }
}

#[test]
fn a_coarse_slanted_cut_round_keeps_its_torus() {
    for (angle, cut_normal) in [(20.0, v3(-3.0, 13.0, 0.0)), (15.0, v3(-3.0, 9.0, 0.0))] {
        let tol = Tolerance::new(1.0, angle).unwrap();
        let drill = cylinder(
            3.0,
            30.0,
            RoundOptions {
                at: v3(20.0, 20.0, -10.0),
                tolerance: tol,
                ..RoundOptions::default()
            },
        )
        .unwrap();
        let plate = without(&cube([40.0, 40.0, 10.0], [0.0; 3]), &drill);
        let rim = plate.edges_at(&[v3(23.0, 20.0, 10.0)]).unwrap();
        let whole = plate.fillet(&rim, 0.55, tol).unwrap();
        let slant = Direction::new(cut_normal).unwrap();
        let cut = whole
            .halved(Plane::facing(v3(20.0, 20.0, 0.0), slant).unwrap())
            .unwrap();
        let joined = with(&cut.front.unwrap(), &cut.back.unwrap());
        let wide_joined = joined.resize_feature(&holes(&joined)[0], 7.4).unwrap();
        let wide_whole = whole.resize_feature(&holes(&whole)[0], 7.4).unwrap();
        let t = wide_joined.topology().unwrap();
        assert!(
            t.faces()
                .iter()
                .any(|f| matches!(f.surface(), Surface::Torus { .. })),
            "angle {angle}: mouth round lost its torus"
        );
        assert!(
            !t.faces()
                .iter()
                .any(|f| matches!(f.surface(), Surface::Free)),
            "angle {angle}: unexpected Free face"
        );
        let hole = t
            .features()
            .one(&any().holes())
            .expect("one hole")
            .to_string();
        assert_eq!(
            hole,
            "hole, 7.4 mm, through, 10 mm long, at (20, 20, 10) along -z"
        );
        let FeatureKind::Round { radius, .. } =
            t.features().one(&any().rounds()).expect("one round").kind()
        else {
            unreachable!();
        };
        assert_near(radius, 0.55, 1e-6);
        assert_same_size(
            &format!("coarse {angle}"),
            Ok::<_, EditError>(wide_joined),
            &wide_whole,
        );
    }
}

#[test]
fn resizing_a_blind_hole_to_a_sliver_floor_is_refused() {
    let block = cube([40.0, 40.0, 10.0], [0.0; 3]);
    let part = drilled(
        &block,
        v3(20.0, 20.0, 10.0),
        2.0,
        Some(5.0),
        DrillHead::Plain,
    );
    let hole = &holes(&part)[0];
    // radius 0.005 mm gives a circular floor of mean width 0.005 mm <= 0.01 mm
    let err = part.resize_feature(hole, 0.01).unwrap_err();
    assert!(matches!(err, EditError::TooLarge(_)), "{err}");
    // radius 0.02 mm stays above 0.01 mm
    assert!(part.resize_feature(hole, 0.04).is_ok());
}

#[test]
fn an_untouched_narrow_piece_sharing_a_face_number_does_not_block_redrilling() {
    // a cylinder whose outer wall is split into a wide body and a 0.006 mm top band with the same
    // face number, plus a cross-hole through the wide body that must redrill on resize
    let shaft = pin(10.0, 40.0, [0.0, 0.0, 0.0]);
    let groove = without(
        &pin(12.0, 1.994, [0.0, 0.0, 38.0]),
        &pin(8.0, 4.0, [0.0, 0.0, 37.0]),
    );
    let split = without(&shaft, &groove);
    let part = without(&split, &rod(2.0, 30.0, [-15.0, 0.0, 15.0], Direction::X));
    let hole = nearest(&part, &any().holes(), v3(10.0, 0.0, 15.0));
    let resized = part.resize_feature(&hole, 5.0);
    assert!(resized.is_ok(), "unexpected failure: {resized:?}");
}
