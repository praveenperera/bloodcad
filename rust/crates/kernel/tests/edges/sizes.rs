//! Rounds of different sizes that meet, made at once

use bloodcad_kernel::trig::atan2;
use bloodcad_kernel::{
    Affine, ChamferSize, EdgeError, EdgeRound, ORIGIN, ShapeErrorKind, Solid, Tolerance, V3, v3,
};

use super::support::{
    STANDARD, around, assert_near, assert_no_room, cornered, every_edge, fineness, foot_post,
    one_ball, places_on_edges, refused, round, rounds_at, sound, stood,
};

/// Rounds the edges of a solid with the radius that `of` gives for the middle of each, where 0
/// leaves it sharp
fn rounded_by(s: &Solid, t: Tolerance, of: impl Fn(V3) -> f64) -> Result<Solid, EdgeError> {
    let places = places_on_edges(s, |_| true);
    let rounds: Vec<(V3, f64)> = places.into_iter().map(|p| (p, of(p))).collect();
    s.fillet_each(&rounds_at(s, &rounds), t)
}

/// Two bars 30 x 10 x 6 that lie across each other
fn crossed_bars(degrees: f64) -> Solid {
    let bar = around(30.0, 10.0, 6.0, ORIGIN);
    let up = Affine::shift(v3(0.0, 0.0, 6.0));
    bar.union(&bar.moved(Affine::turn_z(degrees).then(up)).unwrap())
        .unwrap()
}

/// Rounds the crossed bars with one radius on the four inner edges between them and one on all
/// others
fn rounded_bars(inner: f64, outer: f64, t: Tolerance) -> Result<Solid, EdgeError> {
    rounded_by(&crossed_bars(90.0), t, |p| {
        let is_between = (p.z - 3.0).abs() < 1e-6 && p.x.abs() < 5.01 && p.y.abs() < 5.01;
        if is_between { inner } else { outer }
    })
}

/// Rounds three edges at the corner (20, 16, 12) of a block: the upright one, and those along x
/// and y
fn block_rounded([up, along_x, along_y]: [f64; 3], t: Tolerance) -> Result<Solid, EdgeError> {
    let s = stood(20.0, 16.0, 12.0);
    let rounds = [
        (v3(20.0, 16.0, 6.0), up),
        (v3(10.0, 16.0, 12.0), along_x),
        (v3(20.0, 8.0, 12.0), along_y),
    ];
    s.fillet_each(&rounds_at(&s, &rounds), t)
}

/// The largest angle between two facets side by side that pass a check, in degrees
fn sharpest_bend(m: &Solid, wanted: impl Fn([V3; 2]) -> bool) -> f64 {
    let mut most: f64 = 0.0;
    for t in m.triangles() {
        for h in t.sides() {
            let ends = [h, m.pair()[h]].map(|h| m.points()[m.corners()[h]]);
            if !wanted(ends) {
                continue;
            }
            let [a, b] = [t, m.pair()[h].triangle()].map(|t| m.normal(t).unit());
            most = most.max(atan2(a.cross(b).len(), a.dot(b)).to_degrees());
        }
    }
    most
}

#[test]
fn three_rounds_of_different_sizes_meet_at_a_corner_of_a_block() {
    // volumes that another CAD tool gives. The patch between the rounds may differ a little
    for (sizes, volume) in [
        ([5.0, 2.0, 2.0], 3747.16),
        ([2.0, 4.0, 4.0], 3712.83),
        ([2.0, 3.0, 4.0], 3739.95),
        ([4.0, 3.0, 2.0], 3750.25),
    ] {
        let made = one_ball(block_rounded(sizes, fineness(0.005, 6.0)));
        assert_near(made.volume(), volume, 3.0);
    }
    // with one size, it is what a round of all three makes
    let fine = fineness(0.002, 4.0);
    let s = stood(20.0, 16.0, 12.0);
    let three = [
        v3(20.0, 16.0, 6.0),
        v3(10.0, 16.0, 12.0),
        v3(20.0, 8.0, 12.0),
    ];
    let at_once = s.fillet(&s.edges_at(&three).unwrap(), 3.0, fine).unwrap();
    let each = block_rounded([3.0; 3], fine).unwrap();
    assert_near(each.volume(), at_once.volume(), 1e-9);
}

#[test]
fn two_rounds_of_different_sizes_cross_in_a_line_beside_a_sharp_edge() {
    let made = one_ball(block_rounded([0.0, 4.0, 2.0], fineness(0.002, 4.0)));
    // each takes (1 - pi / 4) r² from a square of its size. Where they cross, the piece they share
    // counts once
    assert_near(made.volume(), 3759.62, 0.3);
    assert!(made.contains(v3(19.9, 15.9, 6.0)));
    for gone in [v3(10.0, 15.5, 11.5), v3(19.8, 8.0, 11.8)] {
        assert!(!made.contains(gone));
    }
}

#[test]
fn all_edges_of_two_crossed_bars_are_rounded_at_once() {
    let fine = fineness(0.002, 4.0);
    let bars = crossed_bars(90.0);
    let made = one_ball(bars.fillet(&every_edge(&bars), 1.0, fine));
    assert_near(made.volume(), 3540.89, 0.3);
    // the patches go on smoothly in the rounds. One facet of those turns by 4.5 degrees
    assert!(sharpest_bend(&made, |_| true) < 6.0);
    let askew = one_ball(rounded_by(&crossed_bars(60.0), fine, |_| 1.0));
    assert_near(askew.volume(), 3543.5, 0.3);
    assert!(sharpest_bend(&askew, |_| true) < 9.0);
}

#[test]
fn inner_and_outer_edges_of_crossed_bars_have_different_sizes() {
    let t = fineness(0.005, 6.0);
    // another CAD tool gives 3347.8 and 3567.4, with a patch that is a little smaller
    for (inner, outer, volume) in [(1.0, 2.0, 3357.5), (2.0, 1.0, 3555.7)] {
        let made = one_ball(rounded_bars(inner, outer, t));
        assert_near(made.volume(), volume, 0.5);
        assert!(sharpest_bend(&made, |_| true) < 24.0);
    }
}

/// The radii at the foot of the post: beside it at low and high x, at low and high y, and on its
/// upright edges
fn foot_radius(p: V3, sides: [f64; 4], up: f64) -> f64 {
    let is_at = |a: f64, b: f64| (a - b).abs() < 1e-6;
    if is_at(p.z, 14.0) {
        return up;
    }
    let walls = [
        is_at(p.x, 9.0),
        is_at(p.x, 21.0),
        is_at(p.y, 9.0),
        is_at(p.y, 21.0),
    ];
    match walls.iter().position(|&w| w) {
        Some(i) if is_at(p.z, 8.0) => sides[i],
        _ => 0.0,
    }
}

#[test]
fn the_foot_of_a_post_has_a_size_of_its_own_on_every_side() {
    let s = foot_post();
    let foot = |sides, up, t| one_ball(rounded_by(&s, t, |p| foot_radius(p, sides, up)));
    let even = foot([1.0; 4], 1.0, fineness(0.002, 4.0));
    assert_near(even.volume(), 8927.93, 0.1);
    let t = fineness(0.005, 6.0);
    for (sides, up, volume) in [
        ([1.0, 1.5, 2.0, 1.0], 1.2, 8934.36),
        ([2.0, 1.0, 2.0, 1.0], 1.5, 8930.33),
    ] {
        // what the rounds change is some 20 mm³
        assert_near(foot(sides, up, t).volume(), volume, 2.1);
    }
}

#[test]
fn rounds_of_different_sizes_that_cannot_be_are_refused() {
    let s = stood(20.0, 16.0, 12.0);
    let side = s.edges_at(&[v3(20.0, 16.0, 6.0)]).unwrap();
    let each = |radii: &[f64]| {
        let round = |&radius: &f64| EdgeRound {
            edges: side.clone(),
            radius,
        };
        let rounds: Vec<EdgeRound> = radii.iter().map(round).collect();
        s.fillet_each(&rounds, STANDARD)
    };
    assert_eq!(refused(each(&[1.0, 2.0])), EdgeError::BadEdge);
    assert_eq!(refused(each(&[0.0, 2.0])), EdgeError::BadEdge);
    assert_eq!(refused(each(&[-1.0])), EdgeError::BadSize);
    assert_eq!(refused(each(&[f64::NAN])), EdgeError::BadSize);
    assert_no_room(block_rounded([3.0, 13.0, 13.0], STANDARD));
    let theirs = [EdgeRound {
        edges: side.clone(),
        radius: 1.0,
    }];
    let other = around(1.0, 1.0, 1.0, ORIGIN);
    let error = refused(other.fillet_each(&theirs, STANDARD));
    assert!(matches!(error, EdgeError::Shape(e) if e.kind == ShapeErrorKind::WrongSolid));
    // a flat has no patch where outer and inner edges meet
    let bars = crossed_bars(90.0);
    let flat = bars.chamfer(&every_edge(&bars), ChamferSize::Even(1.0), None);
    assert_eq!(refused(flat), EdgeError::BadEdge);
    assert_no_room(rounded_bars(3.5, 3.5, STANDARD));
    // the rim of a block with round upright edges is one smooth edge
    let uprights = [
        v3(0.0, 0.0, 6.0),
        v3(20.0, 0.0, 6.0),
        v3(20.0, 16.0, 6.0),
        v3(0.0, 16.0, 6.0),
    ];
    let soft = round(&s, &uprights, 5.0).unwrap();
    let rim = rounds_at(
        &soft,
        &[(v3(10.0, 0.0, 12.0), 1.0), (v3(0.0, 8.0, 12.0), 2.0)],
    );
    assert_eq!(
        refused(soft.fillet_each(&rim, STANDARD)),
        EdgeError::BadEdge
    );
    // nothing to do leaves the solid as it is
    assert_eq!(each(&[]).unwrap().volume(), s.volume());
    assert_eq!(each(&[0.0]).unwrap().volume(), s.volume());
}

#[test]
fn a_thin_wall_behind_the_corner_of_a_post_is_kept_or_refused() {
    let mut done = 0;
    for floor in [2.0, 0.6, 0.1] {
        let post = cornered(12.0, 12.0, 12.0 + floor, v3(9.0, 9.0, 0.0));
        let s = stood(30.0, 30.0, floor).union(&post).unwrap();
        let is_at = |a: f64, b: f64| (a - b).abs() < 1e-6;
        let inside = |x: f64| x > 8.0 && x < 22.0;
        let made = rounded_by(&s, STANDARD, |p| {
            if is_at(p.z, floor) && inside(p.x) && inside(p.y) {
                if is_at(p.y, 9.0) { 2.0 } else { 1.0 }
            } else if is_at(p.z, floor + 6.0) {
                1.5
            } else {
                0.0
            }
        });
        match made {
            Err(e) => assert!(matches!(e, EdgeError::NoRoom(_)), "{floor}: {e}"),
            made => {
                assert_eq!(one_ball(made).bounds().low.z, 0.0);
                done += 1;
            }
        }
    }
    assert!(done >= 1);
}

#[test]
fn a_corner_of_very_different_sizes_has_no_crease() {
    // a thin round between two wide ones. A patch as for even sizes would go out through the face
    // at y = 100, and be cut off there at 17 degrees
    let block = stood(100.0, 100.0, 100.0);
    for thin in [0.2, 0.02] {
        let rounds = [
            (v3(100.0, 100.0, 50.0), thin),
            (v3(50.0, 100.0, 100.0), 5.0),
            (v3(100.0, 50.0, 100.0), 2.0),
        ];
        let made = block.fillet_each(&rounds_at(&block, &rounds), fineness(0.001, 1.0));
        let on_face = |ends: [V3; 2]| {
            ends.iter()
                .all(|p| p.x >= 85.0 && p.z >= 85.0 && p.y >= 100.0 - 1e-8)
        };
        let crease = sharpest_bend(&sound(made), on_face);
        assert!(crease > 0.0 && crease < 5.0, "{thin}: {crease}");
    }
}

/// The foot of the post with a size for each side, and rounds of 1.2 mm on its upright edges
fn rounded_foot(s: &Solid) -> Result<Solid, EdgeError> {
    let uprights = [(9.0, 9.0), (21.0, 9.0), (9.0, 21.0), (21.0, 21.0)];
    let mut rounds = vec![EdgeRound {
        edges: s.edges_at(&uprights.map(|(x, y)| v3(x, y, 14.0))).unwrap(),
        radius: 1.2,
    }];
    rounds.extend(rounds_at(
        s,
        &[
            (v3(9.0, 15.0, 8.0), 1.0),
            (v3(21.0, 15.0, 8.0), 1.5),
            (v3(15.0, 9.0, 8.0), 2.0),
            (v3(15.0, 21.0, 8.0), 1.7),
        ],
    ));
    s.fillet_each(&rounds, fineness(0.005, 6.0))
}

#[test]
fn a_round_leaves_a_part_beside_its_corner_alone() {
    // a cube of 0.01 mm stands where the round at the foot fills or cuts, and has no edge of its
    // own there
    let post = foot_post();
    assert_eq!(rounded_foot(&post).unwrap().shell_count(), 1);
    let crumb = |at| post.union(&around(0.01, 0.01, 0.01, at)).unwrap();
    let above = crumb(v3(19.01, 8.95442195432751, 9.862634566069646));
    assert_eq!(above.shell_count(), 2);
    assert_no_room(rounded_foot(&above));
    let below = crumb(v3(15.0, 8.8, 8.2));
    assert_eq!(below.shell_count(), 2);
    assert_no_room(round(&below, &[v3(15.0, 9.0, 8.0)], 2.0));
}

#[test]
fn a_round_does_not_join_two_parts_also_if_both_get_one() {
    // a thin hook beside the post, whose upper end has an edge with a round of its own
    let hook = cornered(0.1, 0.1, 6.9, v3(14.95, 8.75, 8.1))
        .union(&cornered(0.1, 1.1, 1.0, v3(14.95, 7.75, 14.0)))
        .unwrap();
    let s = foot_post().union(&hook).unwrap();
    let rounds = [(v3(15.0, 8.75, 14.0), 0.01), (v3(15.0, 9.0, 8.0), 2.0)];
    let own = s.fillet_each(&rounds_at(&s, &rounds[..1]), STANDARD);
    assert_eq!((s.shell_count(), own.unwrap().shell_count()), (2, 2));
    assert_no_room(s.fillet_each(&rounds_at(&s, &rounds), STANDARD));
}
