use std::collections::HashSet;
use std::f64::consts::TAU;

use super::{Look, Operation, Settled, Take, Task, combine_marked};
use crate::FaceNumber;
use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::error::{ShapeError, ShapeErrorKind};
use crate::facet::DEEP;
use crate::ids::{Id, PointId, Table, Triangle};
use crate::paint::Color;
use crate::path::Loop;
use crate::primitive::{BoxPosition, RingOptions, RoundOptions, block, cylinder, sphere};
use crate::profile::Profile;
use crate::solid::{Draft, Solid};
use crate::sweep::extrude;
use crate::tangle::MILD;
use crate::test_support::{Beside, both_of, cube, flat_box, stood};
use crate::tolerance::{SPECK, Tolerance};
use crate::trig::sin_cos;
use crate::vector::{ORIGIN, V3, v2, v3};

fn marked(p: &Solid, q: &Solid, op: Operation) -> Settled {
    let task = Task {
        op,
        look: Look::Changed,
        take: Take::Best,
    };
    combine_marked(p, q, task).unwrap()
}

fn all_of(s: &Solid, is: bool) -> Table<Triangle, bool> {
    Table::filled(s.triangle_count(), is)
}

fn ball() -> Solid {
    sphere(10.0, RingOptions::default()).unwrap()
}

fn bar(radius: f64, height: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

/// The same solid as if nobody had cleaned it before
fn forgotten(s: &Solid) -> Solid {
    Solid::from_sides(s.points(), s.weaving(), Some(s.faces().clone()))
}

#[test]
fn a_boolean_knows_that_its_result_is_clean_and_any_change_of_it_takes_that_back() {
    let ball = ball();
    assert!(!ball.is_at_rest());
    let less = ball.cut(&cube(4.0, 0.0, 0.0, 8.0)).unwrap();
    assert!(less.is_at_rest() && less.clone().is_at_rest());
    // no two of its faces are flush, so this changes nothing
    assert!(less.with_flush_faces_joined().is_at_rest());
    let changed = [
        less.moved(Affine::IDENTITY).unwrap(),
        less.with_faces_by_angle(15.0).unwrap(),
        less.to_mesh().to_solid().unwrap(),
        forgotten(&less),
    ];
    for s in changed {
        assert!(!s.is_at_rest());
        assert_eq!(s.triangle_count(), less.triangle_count());
    }
    // a color on a part of a face gives that part a number of its own
    let some: Vec<Triangle> = less.triangles().take(3).collect();
    let some = less.choose_faces(&some).unwrap();
    let color = Color {
        red: 1,
        green: 2,
        blue: 3,
    };
    let painted = less.painted().with_face_color(&some, color);
    let painted = painted.unwrap();
    assert_eq!(painted.solid().face_count(), less.face_count() + 1);
    assert!(!painted.solid().is_at_rest());
}

#[test]
fn cuts_one_after_the_other_give_the_same_part_whether_the_last_one_is_known_or_not() {
    let mut part = ball();
    let mut known = 0;
    for i in 0..12 {
        let (s, c) = sin_cos(0.9 * f64::from(i));
        let tool = bar(1.2, 6.0, v3(5.0 * c, 5.0 * s, 5.0));
        let op = if i % 3 == 2 {
            Operation::Union
        } else {
            Operation::Cut
        };
        let quick = part.combine(&tool, op, Look::Changed).unwrap();
        let slow = forgotten(&part).combine(&tool, op, Look::Changed).unwrap();
        assert!(quick.is_same_as(&slow), "step {i}");
        known += usize::from(part.is_at_rest());
        part = quick;
    }
    // all but the ball, which no Boolean made
    assert_eq!(known, 11);
}

#[test]
fn only_the_triangles_in_the_way_of_a_tool_take_part_and_they_keep_their_order() {
    let ball = ball();
    // a box above the middle and all that lies below it
    let room = Bounds {
        low: v3(-1.0, -1.0, f64::NEG_INFINITY),
        high: v3(1.0, 1.0, 9.0),
    };
    let near = ball.cutout(ball.bounds(), room);
    let wanted: Vec<Triangle> = ball
        .triangles()
        .filter(|&t| Bounds::of(&ball.triangle(t)).touches(room))
        .collect();
    assert_eq!(near.triangles.as_slice(), wanted);
    assert!(wanted.len() > 4 && 4 * wanted.len() < ball.triangle_count());
    for (h, &c) in near.corners.numbered() {
        let there = near.side_in_whole(h);
        assert_eq!(near.at[c], ball.corner(there));
        if let Some(g) = near.pair[h] {
            assert_eq!(near.side_in_whole(g), ball.pair()[there]);
        }
    }
    assert!(near.points.as_slice().is_sorted());
    // sides at the rim are the ones without a partner, and the triangles behind them stand for
    // about half of them
    let rim = near.pair.iter().filter(|p| p.is_none()).count();
    let borrowed = near.borrowed(&ball);
    assert!(rim > 4 && !borrowed.is_empty() && borrowed.len() < rim);
    assert!(borrowed.is_sorted_by(|a, b| a.there < b.there));
}

#[test]
fn a_cut_out_of_a_clean_part_leaves_it_at_rest() {
    let ball = ball().cut(&cube(1.0, 9.0, 0.0, 0.0)).unwrap();
    let done = ball.cut(&bar(1.0, 4.0, v3(0.0, 0.0, 8.0))).unwrap();
    assert!(done.is_at_rest());
    // one of two solids can be done with while the other one is not
    let both = sphere(3.0, RingOptions::default())
        .unwrap()
        .union(&cube(2.0, 10.0, 0.0, 0.0))
        .unwrap();
    let third = cube(1.0, 20.0, 0.0, 0.0);
    let more = both.union(&third).unwrap();
    assert!(more.is_at_rest() && more.is_same_as(&forgotten(&both).union(&third).unwrap()));
}

#[test]
fn surfaces_get_their_numbers_in_the_order_of_their_first_triangles() {
    let row = cube(1.0, 0.0, 0.0, 0.0)
        .union(
            &cube(1.0, 3.0, 0.0, 0.0)
                .union(&cube(1.0, 6.0, 0.0, 0.0))
                .unwrap(),
        )
        .unwrap();
    let shells = row.shells();
    let numbers: Vec<usize> = shells.of.iter().map(|s| s.row()).collect();
    assert_eq!(shells.count, 3);
    assert_eq!(numbers.len(), 36);
    assert_eq!((numbers[0], numbers[35]), (0, 2));
    for (h, &g) in row.pair().numbered() {
        assert_eq!(shells.of[h.triangle()], shells.of[g.triangle()]);
    }
    assert_eq!(row.thin_shells(&shells, SPECK).as_slice(), [false; 3]);
    // a sheet of 1e-5 mm beside two blocks
    let points = row
        .points()
        .map(|p| v3(p.x, p.y, if p.x > 5.0 { p.z * 1e-5 } else { p.z }));
    let sheet = Solid::from_sides(&points, row.weaving(), None);
    let thin = sheet.thin_shells(&sheet.shells(), SPECK);
    assert_eq!(thin.as_slice(), [false, false, true]);
}

#[test]
fn a_crumb_inside_of_the_material_goes_away_and_one_in_the_open_or_a_large_one_stays() {
    let block = cube(10.0, 0.0, 0.0, 0.0);
    let speck = v3(0.0002, 0.0002, 0.0002);
    let needle = v3(0.0002, 0.0002, 0.5);
    let large = v3(0.1, 0.1, 0.1);
    let inside = v3(1.0, 2.0, 3.0);
    let above = v3(1.0, 2.0, 5.5);
    let cases = [
        (speck, inside, 1),
        (speck, above, 2),
        (needle, inside, 1),
        (needle, above, 2),
        (large, inside, 2),
    ];
    for (size, place, shells) in cases {
        let crumb = stood(size.x, size.y, size.z, place - size * 0.5);
        // as `both_of`, which refuses a body inside of another one
        let mut points = block.points().clone();
        let mut weaving = block.weaving();
        let (more_points, more_sides) = (points.len(), weaving.pair.len());
        points.extend(crumb.points().iter().copied());
        weaving.corners.extend(
            crumb
                .corners()
                .iter()
                .map(|c| Id::new(c.row() + more_points)),
        );
        weaving
            .pair
            .extend(crumb.pair().iter().map(|h| Id::new(h.row() + more_sides)));
        let s = Solid::from_sides(&points, weaving, None);
        assert_eq!(s.shell_count(), 2);
        assert_eq!(s.has_outside_out(), place == above);
        let clean = Draft::from(s.clone())
            .cleaned(&all_of(&s, true), SPECK)
            .unwrap()
            .unwrap()
            .solid;
        assert_eq!(clean.shell_count(), shells, "{size:?} at {place:?}");
        assert!((clean.volume() - s.volume()).abs() < 1e-7);
        // a surface that a Boolean did not touch is not looked at
        let old = Draft::from(s.clone())
            .cleaned(&all_of(&s, false), SPECK)
            .unwrap()
            .unwrap()
            .solid;
        assert_eq!(old.shell_count(), 2);
    }
}

#[test]
fn a_mark_tells_which_triangles_of_a_part_are_new_after_a_cut() {
    let whole = stood(40.0, 30.0, 5.0, ORIGIN);
    let mut plate = whole.clone();
    for i in 0..6 {
        let at = v3(4.0 + 6.0 * f64::from(i), 5.0, -10.0);
        plate = plate.cut(&bar(1.5, 30.0, at)).unwrap();
    }
    assert!(plate.is_at_rest());
    let done = marked(
        &plate,
        &bar(1.5, 30.0, v3(20.0, 20.0, -10.0)),
        Operation::Cut,
    );
    let turns = |t: [V3; 3]| {
        let bits = t.map(|p| [p.x, p.y, p.z].map(f64::to_bits));
        [0, 1, 2].map(|k| [bits[k], bits[(k + 1) % 3], bits[(k + 2) % 3]])
    };
    let old: HashSet<[[u64; 3]; 3]> = plate.places().flat_map(turns).collect();
    let count = done.solid.triangle_count();
    for (t, _) in done.changed.numbered().filter(|&(_, &is)| !is) {
        assert!(old.contains(&turns(done.solid.triangle(t))[0]), "{t:?}");
    }
    // the wall of the new hole, and the long triangles of the top and bottom that it goes through.
    // The walls of the other six holes stay without a mark
    let new = done.changed.iter().filter(|&&is| is).count();
    let round = count - plate.triangle_count();
    assert!(
        new >= round / 2 && new < 3 * round && 2 * new < count,
        "{new}"
    );
    // nobody has cleaned the plate as it was drawn
    let first = marked(&whole, &cube(1.0, 0.0, 0.0, 0.0), Operation::Cut);
    assert!(first.changed.iter().all(|&is| is));
}

#[test]
fn only_what_a_boolean_did_counts_as_too_thin_after_it() {
    // two faces 0.000015 mm apart, which a file cannot tell apart
    let thin = flat_box(10.0, 0.000015);
    let far = stood(1.0, 1.0, 1.0, v3(20.0, 0.0, 0.0));
    let both = both_of(&thin, &far, Beside::AsItIs);
    let all = all_of(&both, true);
    assert!(!both.is_thin_near(&all, 1.0, &thin, &far).unwrap());
    // the same triangles count when neither solid had them
    assert!(both.is_thin_near(&all, 1.0, &far, &far).unwrap());
    // a mark on none of them leaves nothing to look at
    assert!(
        !both
            .is_thin_near(&all_of(&both, false), 1.0, &far, &far)
            .unwrap()
    );
}

#[test]
fn a_wall_without_thickness_beside_a_cavity_counts_as_too_thin_after_a_boolean() {
    let block = stood(10.0, 10.0, 10.0, ORIGIN);
    for (wall, is_thin) in [(0.00001, true), (0.001, false)] {
        let inside = stood(4.0, 4.0, 4.0, v3(3.0, 3.0, 6.0 - wall));
        let hollow = both_of(&block, &inside, Beside::InsideOut);
        assert!((hollow.volume() - 936.0).abs() < 1e-9);
        let all = all_of(&hollow, true);
        assert_eq!(
            hollow.is_thin_near(&all, 1.0, &block, &inside).unwrap(),
            is_thin
        );
        assert_eq!(crate::FileMesh::new([&hollow]).is_err(), is_thin);
    }
}

#[test]
fn surfaces_that_cross_along_nothing_but_edges_count_only_where_the_boolean_made_them() {
    // two bars in line, one of which starts before the other ends, so no edge goes through the
    // inside of a triangle
    let bar = stood(10.0, 4.0, 4.0, ORIGIN);
    let next = stood(10.0, 4.0, 4.0, v3(7.0, 0.0, 0.0));
    let both = both_of(&bar, &next, Beside::AsItIs);
    let all = all_of(&both, true);
    assert_eq!(MILD.deep, DEEP);
    assert!(!both.flaws_near(&all, MILD).unwrap().tangled);
    assert!(both.crosses_near(&all, &bar, &next).unwrap());
    // the same without a mark, and in a part that came like this
    assert!(
        !both
            .crosses_near(&all_of(&both, false), &bar, &next)
            .unwrap()
    );
    assert!(!both.crosses_near(&all, &both, &next).unwrap());
    let sound = bar.union(&next).unwrap();
    assert!(
        !sound
            .crosses_near(&all_of(&sound, true), &bar, &next)
            .unwrap()
    );
}

/// What `kept_pieces` in `rust/proofs/lean/Proofs/Pieces.lean` says about the counts that `Counting`
/// gives, looked at in finished results. The proof takes the pieces as they are, and says nothing of
/// how they are cut and joined
#[test]
fn a_result_surrounds_a_place_as_often_as_the_proofs_say() {
    let hollow = cube(12.0, 0.0, 0.0, 0.0)
        .cut(&cube(6.0, 0.0, 0.0, 0.0))
        .unwrap();
    let bodies = [
        cube(10.0, 0.0, 0.0, 0.0),
        bar(6.0, 14.0, ORIGIN),
        ball(),
        hollow,
    ];
    let mut state = 9u64;
    let mut between = |low: f64, high: f64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        low + (high - low) * (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut met = [0usize; 4];
    for round in 0..32 {
        // every other pair has flush faces and shared edges
        let step = |x: f64| {
            if round % 2 == 0 {
                x
            } else {
                (x / 2.5).round() * 2.5
            }
        };
        let turn = if round % 2 == 0 {
            between(0.0, 90.0)
        } else {
            90.0
        };
        let shift = v3(
            step(between(-8.0, 8.0)),
            step(between(-8.0, 8.0)),
            step(between(-8.0, 8.0)),
        );
        let p = &bodies[round % 4];
        let q = bodies[round / 4 % 4]
            .moved(Affine::turn_x(turn).then(Affine::shift(shift)))
            .unwrap();
        let results = [
            (p.union(&q), [0, 1, 1, 1]),
            (p.cut(&q), [0, 1, 0, 0]),
            (p.intersect(&q), [0, 0, 0, 1]),
        ]
        .map(|(result, wanted)| match result {
            Ok(s) => (Some(s), wanted),
            // no material is an error, and has to be right too
            Err(e) if e.kind == ShapeErrorKind::Nothing => (None, wanted),
            Err(e) => panic!("round {round}: {e}"),
        });
        for _ in 0..60 {
            let at = v3(
                between(-12.0, 12.0),
                between(-12.0, 12.0),
                between(-12.0, 16.0),
            );
            // a hair from a surface, a point lies on the side to which the hair moved it
            if p.distance_to(at).min(q.distance_to(at)) < 1e-3 {
                continue;
            }
            let around = |s: &Solid| {
                let n = s.winding_at(at);
                assert!((n - n.round()).abs() < 1e-6, "{n}");
                n.round() as i32
            };
            let (own, other) = (around(p), around(&q));
            assert!((0..=1).contains(&own) && (0..=1).contains(&other));
            let case = (own + 2 * other) as usize;
            met[case] += 1;
            for (result, wanted) in &results {
                let found = result.as_ref().map_or(0, around);
                assert_eq!(found, wanted[case], "round {round} at {at:?}");
            }
        }
    }
    assert!(met.iter().all(|&n| n > 30), "{met:?}");
}

/// The quick look at what lies beside each other and the exact questions have to see the same
/// numbers. If only one of them takes a tiny coordinate for zero, the surface stays open
#[test]
fn a_ridge_beside_a_wall_by_a_tiny_number_is_cut_as_if_it_was_on_it() {
    for tip in [-5.0, 9.0] {
        let ridge = [
            v3(0.0, -3.0, -2.0),
            v3(0.0, 3.0, 4.0),
            v3(-2.0, 0.0, tip),
            v3(2.0, 0.0, tip),
        ];
        let p = Solid::hull_of_points(&ridge).unwrap();
        for side in [1.0, -1.0] {
            let volumes = |x: f64| {
                let whole = cube(2.0, side, 0.0, 0.0);
                let wall = |c: &V3| if c.x == 0.0 { v3(x, c.y, c.z) } else { *c };
                let corners = whole.triangles();
                let corners = corners.map(|t| t.sides().map(|h| whole.corners()[h]));
                let points = whole.points().map(wall);
                let q = Solid::from_triangles(points, corners.collect(), None).unwrap();
                [p.union(&q), p.cut(&q), q.cut(&p), p.intersect(&q)].map(|r| r.unwrap().volume())
            };
            let flush = volumes(0.0);
            for x in [1e-13, 1e-60, 1e-100, 1e-160, -1e-60, -1e-100, -1e-160] {
                for (a, b) in volumes(x).into_iter().zip(flush) {
                    assert!((a - b).abs() < 1e-9, "{tip} {side} {x:e}: {a} and {b}");
                }
            }
        }
    }
}

/// Each corner of these arcs is closer than a speck to the next, or hardly off its line. Cleaning
/// once carried corners on from one to the next, as far as the arc went
#[test]
fn a_run_of_short_edges_stays_where_it_is_however_many_there_are() {
    let runs = [
        (60, 1.8e-5),
        (300, 1.8e-5),
        (1_000, 1.8e-5),
        (3_000, 2.2e-5),
    ];
    for (count, edge) in runs {
        let mut outline = vec![v2(0.0, 0.0)];
        outline.extend((0..count).map(|i| {
            let (sin, cos) = sin_cos(edge * f64::from(i));
            v2(cos, sin)
        }));
        let profile = Profile::new(Loop::polygon(&outline).unwrap()).unwrap();
        let wedge = extrude(&profile, 2.0, Tolerance::STANDARD).unwrap();
        let tip = stood(0.01, 0.01, 1.5, v3(-0.005, -0.005, 1.5));
        let cut = wedge.cut(&tip).unwrap();
        let lost = outline[1..].iter().map(|p| {
            let gaps = [0.0, 1.0, 2.0].map(|z| cut.distance_to(v3(p.x, p.y, z)));
            gaps.into_iter().fold(0.0, f64::max)
        });
        let deepest = lost.fold(0.0, f64::max);
        assert!(deepest < 2.0 * SPECK, "{count} corners: {deepest}");
        let off = (cut.volume() - wedge.volume()).abs();
        // the tip that is cut off, and a film all around
        assert!(
            off < 5e-6 + 2.0 * SPECK * wedge.area(),
            "{count} corners: {off}"
        );
    }
}

/// Several speck edges meeting one corner collapse into it without adding their lengths up as if
/// one point had moved several times
#[test]
fn specks_around_one_corner_do_not_add_up() {
    let mut points = Table::new();
    let apex = points.push(v3(0.0, 0.0, 5.0));
    let mut speck = [PointId::new(0); 3];
    let mut base = [PointId::new(0); 3];
    for i in 0..3 {
        let (sin, cos) = sin_cos(TAU * (i as f64) / 3.0);
        base[i] = points.push(v3(5.0 * cos, 5.0 * sin, 0.0));
        let (mid_sin, mid_cos) = sin_cos(TAU * (i as f64 + 0.5) / 3.0);
        speck[i] = points.push(v3(
            0.85 * SPECK * mid_cos,
            0.85 * SPECK * mid_sin,
            5.0 - 0.3 * SPECK,
        ));
    }
    let mut triangles = Vec::with_capacity(10);
    for i in 0..3 {
        let j = (i + 1) % 3;
        // side 0 runs from speck[i] into the stationary apex, and the surviving side stays wide
        triangles.push([speck[i], apex, base[i]]);
        triangles.push([apex, speck[i], base[j]]);
        triangles.push([speck[i], base[i], base[j]]);
    }
    triangles.push([base[0], base[2], base[1]]);
    let solid = Solid::from_triangles(points, triangles, None).unwrap();
    assert_eq!(solid.points().len(), 7);
    let cleaned = Draft::from(solid.clone())
        .cleaned(&all_of(&solid, true), SPECK)
        .unwrap()
        .unwrap();
    assert!(cleaned.at_rest);
    assert_eq!(cleaned.solid.points().len(), 4);
    for side in cleaned.solid.corners().ids() {
        let len = (cleaned.solid.points()[cleaned.solid.corners()[side.after()]]
            - cleaned.solid.points()[cleaned.solid.corners()[side]])
            .len();
        assert!(len > SPECK, "speck edge stayed: {len}");
    }
    assert!(cleaned.solid.distance_to(v3(0.0, 0.0, 5.0)) < 2.0 * SPECK);
}

/// An in-plane merge carries the fan's drift (including its vanishing triangles) to its survivors,
/// so a speck -> in-plane -> speck sequence cannot reset drift and keep moving past two specks
#[test]
fn an_in_plane_merge_does_not_reset_drift() {
    let mut points = Table::new();
    let w = points.push(v3(-5.0, 0.0, 0.0));
    let w_next = points.push(v3(-5.0, 0.2 * SPECK, 0.85 * SPECK));
    let s = points.push(v3(0.0, 0.0, 0.0));
    let e = points.push(v3(2.0, 0.0, 0.0));
    let v = points.push(v3(5.0, 2.0, 0.0));
    let b = points.push(v3(0.0, 6.0, 0.0));
    let bot = points.push(v3(0.0, 2.0, -5.0));
    let r2 = points.push(v3(1.0, 3.0, 1.0));
    let r1 = points.push(v3(1.0, 3.0 - 0.2 * SPECK, 1.0 + 0.85 * SPECK));
    let r0 = points.push(v3(1.0, 3.0 - 0.4 * SPECK, 1.0 + 1.70 * SPECK));

    // order triangles so `r0 -> r1` and `r1 -> r2` (speck merges, ~0.873 specks each) build
    // ~1.746 specks of drift on `th = [s, e, r0]`, then `s -> e` (in-plane slide) destroys `th`
    // while carrying its drift to `[w, s, r2]`, and finally `w -> w_next` (~0.873 specks) must be
    // held back because `[w, s, r2]` is now in `fan(w)`
    let triangles = vec![
        [r0, r1, s],
        [r1, r2, s],
        [r0, e, r1],
        [r1, e, r2],
        [s, e, r0],
        [w, s, r2],
        [e, v, r2],
        [v, b, r2],
        [b, w_next, r2],
        [s, w, bot],
        [e, s, bot],
        [v, e, bot],
        [b, v, bot],
        [w_next, b, bot],
        [w, w_next, bot],
        [w_next, w, r2],
    ];
    let solid = Solid::from_triangles(points, triangles, None).unwrap();
    let one_face = solid
        .faces()
        .with_triangles(Table::filled(solid.triangle_count(), FaceNumber::new(0)));
    let solid = solid.with_faces(one_face);
    let cleaned = Draft::from(solid.clone())
        .cleaned(&all_of(&solid, true), SPECK)
        .unwrap()
        .unwrap();
    // `r0`, `r1`, and `s` merge away, `w -> w_next` is held back by the drift carried across
    // `s -> e`, and then `w_next -> w` collapses `w_next` onto the stationary `w` (10 -> 6 points)
    assert!(
        !cleaned.at_rest,
        "expected w -> w_next to be held back after in-plane merge carried drift (points={:?})",
        cleaned.solid.points()
    );
    assert_eq!(
        cleaned.solid.points().len(),
        6,
        "expected r0, r1, s, and w_next to merge while w stays put"
    );
    assert!(
        cleaned
            .solid
            .points()
            .iter()
            .any(|&p| p == v3(-5.0, 0.0, 0.0)),
        "expected vertex w to remain at its original position"
    );
    assert!(
        !cleaned
            .solid
            .points()
            .iter()
            .any(|&p| p == v3(-5.0, 0.2 * SPECK, 0.85 * SPECK)),
        "expected w not to move onto w_next"
    );
}

#[test]
fn a_sheet_of_about_a_speck_can_count_as_nothing_in_one_order_only() {
    let between = |low: V3, high: V3| block(high - low, BoxPosition::Corner(low)).unwrap();
    let sheets = |thin: f64| {
        let one = between(
            v3(4.92446, 0.41796, 0.0435578),
            v3(4.92446 + thin, 2.55398, 4.263679),
        );
        let other = between(
            v3(0.692134, 0.417945, 0.0435578),
            v3(4.92446, 0.417945 + thin, 4.263679),
        );
        [one.union(&other), other.union(&one)]
    };
    // per-triangle drift stops unrelated specks around a corner from adding up, so 1.1 * SPECK now
    // collapses in both orders, 1.2 * SPECK depends on order, and 1.3 * SPECK stays in both
    let thin = sheets(1.2 * SPECK).map(|s| s.map(|s| s.volume() > 0.0));
    let nothing =
        |r: &Result<bool, ShapeError>| matches!(r, Err(e) if e.kind == ShapeErrorKind::Nothing);
    assert!(nothing(&thin[0]) && thin[1] == Ok(true), "{thin:?}");
    for thick in [1.3 * SPECK, 3.0 * SPECK, 10.0 * SPECK] {
        for both in sheets(thick) {
            assert!(both.is_ok(), "{thick}: {both:?}");
        }
    }
}

/// Blocks with sloping sides by their corners, and how each joins the ones before
const WEDGES: [(Operation, [[f64; 3]; 6]); 7] = [
    (
        Operation::Union,
        [
            [16.59474, 13.92978, -10.12047],
            [14.11775, 14.69258, -12.20356],
            [11.31828, 15.89093, -13.53908],
            [9.86043, 13.40108, -12.7173],
            [12.6599, 12.20273, -11.38178],
            [15.13689, 11.43994, -9.29869],
        ],
    ),
    (
        Operation::Union,
        [
            [9.87686, 13.65793, -8.25933],
            [11.33471, 16.14778, -9.08111],
            [12.17393, 11.37279, -11.10786],
            [16.33492, 13.37808, -8.60237],
            [13.63178, 13.86264, -11.92964],
            [14.87707, 10.88823, -7.78059],
        ],
    ),
    (
        Operation::Intersect,
        [
            [15.17365, 12.45251, -13.4668],
            [13.63178, 13.86264, -11.92964],
            [13.97859, 14.48296, -9.43492],
            [12.52074, 11.99311, -8.61314],
            [12.17393, 11.37279, -11.10786],
            [13.7158, 9.96266, -12.64502],
        ],
    ),
    (
        Operation::Union,
        [
            [12.65988, 12.20274, -11.38178],
            [13.11154, 13.03692, -8.05312],
            [14.56939, 15.52677, -8.8749],
            [15.23222, 11.41539, -9.20395],
            [14.11773, 14.69259, -12.20356],
            [16.69007, 13.90524, -10.02573],
        ],
    ),
    (
        Operation::Cut,
        [
            [12.17393, 11.37279, -11.10786],
            [16.43413, 14.04276, -10.06311],
            [14.49033, 10.72296, -8.9674],
            [16.43336, 14.04357, -10.06203],
            [14.11773, 14.69259, -12.20356],
            [14.48956, 10.72377, -8.96632],
        ],
    ),
    (
        Operation::Union,
        [
            [14.11773, 14.69259, -12.20356],
            [9.40249, 13.78864, -8.70483],
            [12.17393, 11.37279, -11.10786],
            [9.40242, 13.78865, -8.70492],
            [11.34629, 17.10844, -9.80054],
            [11.34622, 17.10845, -9.80063],
        ],
    ),
    (
        Operation::Union,
        [
            [13.84174, 12.89512, -14.48856],
            [11.97251, 14.11787, -14.09988],
            [13.63177, 13.86263, -11.92963],
            [12.17393, 11.37279, -11.10786],
            [10.51467, 11.62802, -13.2781],
            [12.38389, 10.40528, -13.66678],
        ],
    ),
];

#[test]
fn a_result_with_another_flaw_does_not_cross_itself_along_edges() {
    let [first, rest @ ..] = WEDGES.map(|(op, corners)| {
        let corners = corners.map(|[x, y, z]| v3(x, y, z));
        (op, Solid::hull_of_points(&corners).unwrap())
    });
    let made = rest.iter().fold(first.1, |part, (op, tool)| {
        part.combine(tool, *op, Look::Changed).unwrap()
    });
    assert!((made.volume() - 23.18497).abs() < 1e-5, "{}", made.volume());
    assert_eq!(made.self_crossing().unwrap(), None);
}
