//! Rounds and flats of the usual parts, by their volume

use std::f64::consts::PI;

use bloodcad_kernel::{
    Affine, ChamferSize, Direction, EdgeError, EdgeFinder, FaceFinder, FaceReach, FilletStop,
    InspectErrorKind, ORIGIN, ShapeErrorKind, Solid, V3, v3,
};

use super::support::{
    GAP, MIDDLE, STANDARD, around, assert_near, assert_no_room, cornered, every_edge, fineness,
    flat, refused, rod, rod_of, round, round_to, sound, stood,
};

/// Volume of a block with a ball rolled over all of its edges
fn round_block(x: f64, y: f64, z: f64, r: f64) -> f64 {
    let (a, b, c) = (x - 2.0 * r, y - 2.0 * r, z - 2.0 * r);
    a * b * c
        + 2.0 * r * (a * b + b * c + c * a)
        + PI * r * r * (a + b + c)
        + 4.0 / 3.0 * PI * r * r * r
}

#[test]
fn a_block_is_rounded_over_all_edges() {
    let fine = fineness(0.0005, 2.0);
    let b = around(10.0, 8.0, 6.0, ORIGIN);
    let all = sound(b.fillet(&every_edge(&b), 1.0, fine));
    assert_near(all.volume(), round_block(10.0, 8.0, 6.0, 1.0), 0.03);
    assert_eq!(all.euler(), 2);
    assert_eq!((all.bounds().low.x, all.bounds().high.z), (-5.0, 3.0));
    let one = round_to(&b, &[v3(5.0, 4.0, 1.0)], 1.0, fine).unwrap();
    assert_near(one.volume(), 480.0 - 6.0 * GAP, 1e-3);
    // a loop around the top, whose mitered corners keep more than a ball would
    let ring = [
        v3(5.0, 0.0, 3.0),
        v3(-5.0, 0.0, 3.0),
        v3(0.0, 4.0, 3.0),
        v3(0.0, -4.0, 3.0),
    ];
    let lid = sound(round_to(&b, &ring, 1.0, fine));
    assert!(lid.volume() < 480.0 - 32.0 * GAP && lid.volume() > 480.0 - 36.0 * GAP);
}

#[test]
fn a_block_is_chamfered_over_all_edges() {
    let b = around(10.0, 8.0, 6.0, ORIGIN);
    let one = sound(flat(&b, &[v3(5.0, 4.0, 1.0)], 1.0));
    assert_near(one.volume(), 480.0 - 3.0, 1e-9);
    let all = sound(b.chamfer(&every_edge(&b), ChamferSize::Even(1.0), None));
    // a prism along each edge between the corners, and at each corner a cube less the tetrahedra
    let gone = 2.0 * (8.0 + 6.0 + 4.0) + 8.0 * 5.0 / 6.0;
    assert_near(all.volume(), 480.0 - gone, 1e-6);
}

#[test]
fn rims_of_holes_and_cylinders_are_rounded() {
    let fine = fineness(0.001, 3.0);
    let whole = rod_of(5.0, 10.0, ORIGIN, fine);
    let made = sound(round_to(&whole, &[v3(5.0, 0.0, 10.0)], 1.0, fine));
    let gone = 2.0 * PI * (5.0 - MIDDLE) * GAP;
    assert_near(whole.volume() - made.volume(), gone, 0.02);
    let plate = around(20.0, 20.0, 4.0, ORIGIN)
        .cut(&rod_of(5.0, 20.0, v3(0.0, 0.0, -10.0), fine))
        .unwrap();
    let rim = [v3(5.0, 0.0, 2.0)];
    let soft = sound(round_to(&plate, &rim, 1.0, fine));
    let lost = 2.0 * PI * (5.0 + MIDDLE) * GAP;
    assert_near(plate.volume() - soft.volume(), lost, 0.02);
    let sharp = sound(flat(&plate, &rim, 1.0));
    let lost = PI * (5.0 + 1.0 / 3.0);
    assert_near(plate.volume() - sharp.volume(), lost, 0.02);
}

#[test]
fn inner_edges_are_filled() {
    let step = stood(10.0, 10.0, 4.0)
        .union(&stood(4.0, 10.0, 10.0))
        .unwrap();
    let edge = [v3(4.0, 5.0, 4.0)];
    let one = sound(round_to(&step, &edge, 1.0, fineness(0.0005, 2.0)));
    assert_near(one.volume(), step.volume() + 10.0 * GAP, 2e-3);
    let all = sound(step.fillet(&every_edge(&step), 1.0, STANDARD));
    assert!(all.euler() == 2 && all.volume() < step.volume() - 1.0);
    // a peg on a plate, joined with a round
    let peg = around(20.0, 20.0, 4.0, ORIGIN)
        .union(&rod(3.0, 10.0, ORIGIN))
        .unwrap();
    let foot = sound(round(&peg, &[v3(3.0, 0.0, 2.0)], 1.0));
    let gained = 2.0 * PI * (3.0 + MIDDLE) * GAP;
    assert_near(foot.volume(), peg.volume() + gained, 0.2);
}

#[test]
fn edges_that_go_on_smoothly_are_rounded_as_one() {
    // a slot-shaped plate: straight sides that run into half circles
    let ends = [-10.0, 10.0].map(|x| rod(5.0, 4.0, v3(x, 0.0, -2.0)));
    let pill = around(20.0, 10.0, 4.0, ORIGIN)
        .union(&ends[0])
        .unwrap()
        .union(&ends[1])
        .unwrap();
    assert_near(pill.bounds().low.z, -2.0, 1e-12);
    let made = sound(round(&pill, &[v3(0.0, 5.0, 2.0)], 1.0));
    let gone = 40.0 * GAP + 2.0 * PI * (5.0 - MIDDLE) * GAP;
    assert_near(pill.volume() - made.volume(), gone, 0.2);
    // the upright edge of a block, and then the rim that runs over its round
    let b = around(10.0, 10.0, 4.0, ORIGIN);
    let first = round(&b, &[v3(5.0, 5.0, 0.0)], 3.0).unwrap();
    let second = sound(round(&first, &[v3(0.0, 5.0, 2.0)], 1.0));
    let gone = 14.0 * GAP + PI / 2.0 * (3.0 - MIDDLE) * GAP;
    assert_near(first.volume() - second.volume(), gone, 0.1);
    assert_eq!(second.bounds().high.z, 2.0);
}

#[test]
fn radii_and_distances_may_differ_along_and_across_an_edge() {
    let b = around(10.0, 8.0, 6.0, ORIGIN);
    let edge = b.edges_at(&[v3(5.0, 4.0, 1.0)]).unwrap();
    let stops = [(0.0, 1.0), (1.0, 2.0)].map(|(share, radius)| FilletStop { share, radius });
    let grown = sound(b.fillet_varying(&edge, &stops, fineness(0.0005, 2.0)));
    // the radius grows from 1 to 2 over 6 mm, so its mean square is 7/3
    assert_near(480.0 - grown.volume(), 6.0 * 7.0 / 3.0 * GAP, 0.01);
    // the thick end is where z is greatest
    let end = |z| {
        let slice = around(20.0, 20.0, 1.0, v3(0.0, 0.0, z));
        grown.intersect(&slice).unwrap().volume()
    };
    assert!(end(-2.5) > end(2.5) + 0.3);
    let side = b.faces_at(&[v3(5.0, 0.0, 0.0)], FaceReach::Smooth).unwrap();
    let cut = |size, face| b.chamfer(&edge, size, face);
    let uneven = ChamferSize::Uneven {
        on: 1.0,
        across: 2.0,
    };
    let made = cut(uneven, Some(&side)).unwrap();
    assert_near(480.0 - made.volume(), 6.0, 1e-9);
    assert_near(made.bounds().high.x, 5.0, 1e-12);
    let angled = |degrees| ChamferSize::Angled { on: 1.0, degrees };
    let steep = cut(angled(60.0), Some(&side)).unwrap();
    assert_near(480.0 - steep.volume(), 3.0 * 3.0_f64.sqrt(), 1e-9);
    assert_eq!(refused(cut(angled(95.0), Some(&side))), EdgeError::BadAngle);
    assert_eq!(refused(cut(uneven, None)), EdgeError::Mismatch);
    let back = [stops[1], stops[0]];
    assert_eq!(
        refused(b.fillet_varying(&edge, &back, STANDARD)),
        EdgeError::Mismatch
    );
}

#[test]
fn a_radius_swells_between_the_ends_of_an_edge() {
    let b = stood(30.0, 30.0, 30.0);
    let edge = b.edges_at(&[v3(0.0, 0.0, 15.0)]).unwrap();
    let stops =
        [(0.0, 1.0), (0.5, 5.0), (1.0, 1.0)].map(|(share, radius)| FilletStop { share, radius });
    let swollen = sound(b.fillet_varying(&edge, &stops, fineness(0.0005, 2.0)));
    // the mean square of a radius that runs evenly from 1 to 5 is 31/3
    assert_near(27000.0 - swollen.volume(), 30.0 * 31.0 / 3.0 * GAP, 0.1);
    // a slice of 0.02 mm at a height, where the radius is this large
    for (z, radius) in [(7.5, 3.0), (22.5, 3.0), (3.75, 2.0)] {
        let slice = around(100.0, 100.0, 0.02, v3(0.0, 0.0, z));
        let area = swollen.intersect(&slice).unwrap().volume() / 0.02;
        assert_near(area, 900.0 - radius * radius * GAP, 0.01);
    }
    // a rim has no start where the first radius could be
    let round = rod(5.0, 10.0, ORIGIN);
    let rim = round.edges_at(&[v3(5.0, 0.0, 10.0)]).unwrap();
    assert_eq!(
        refused(round.fillet_varying(&rim, &stops, STANDARD)),
        EdgeError::BadEdge
    );
}

#[test]
fn rounds_work_on_parts_of_all_sizes() {
    for size in [1.0, 4.0, 40.0, 400.0] {
        let b = stood(size, size * 0.8, size * 0.6);
        let r = size / 10.0;
        let made = sound(b.fillet(&every_edge(&b), r, STANDARD));
        let want = round_block(size, size * 0.8, size * 0.6, r);
        assert_near(made.volume(), want, want * 0.005);
    }
    // both rims of a tube with a wall of 0.4 mm
    let tube = rod(5.0, 10.0, ORIGIN).cut(&rod(4.6, 10.0, ORIGIN)).unwrap();
    let rims = [v3(5.0, 0.0, 10.0), v3(4.6, 0.0, 10.0)];
    let lips = sound(round(&tube, &rims, 0.15));
    assert_eq!(lips.bounds().high.z, 10.0);
    let gone = 2.0 * PI * 9.6 * GAP * 0.15 * 0.15;
    assert_near(tube.volume() - lips.volume(), gone, 0.4 * gone);
    // two walls that touch the same flat top
    let combs = stood(10.0, 0.4, 5.0).union(&stood(0.4, 10.0, 5.0)).unwrap();
    let soft = sound(combs.fillet(&every_edge(&combs), 0.1, STANDARD));
    assert!(soft.volume() < combs.volume() - 0.05);
}

#[test]
fn rounds_that_do_not_fit_are_refused() {
    let b = around(10.0, 8.0, 6.0, ORIGIN);
    let edge = [v3(5.0, 4.0, 1.0)];
    assert_no_room(round(&b, &edge, 8.5));
    assert_no_room(b.fillet(&every_edge(&b), 3.5, STANDARD));
    assert_no_room(flat(&b, &edge, 9.0));
    let theirs = b.edges_at(&edge).unwrap();
    let other = around(1.0, 1.0, 1.0, ORIGIN);
    let EdgeError::Shape(e) = refused(other.fillet(&theirs, 0.1, STANDARD)) else {
        panic!("the edges belong to another solid");
    };
    assert_eq!(e.kind, ShapeErrorKind::WrongSolid);
    let missed = b.edges_at(&[v3(0.0, 0.0, 3.0)]).unwrap_err();
    assert_eq!(missed.kind, InspectErrorKind::NotFound);
    // two rims that would eat each other's face
    let coin = rod(3.0, 1.5, ORIGIN);
    assert_no_room(coin.fillet(&every_edge(&coin), 1.0, STANDARD));
    // the edge of the slab runs into the wall of the upper block, where the round stops
    let step = around(10.0, 10.0, 2.0, ORIGIN)
        .union(&around(4.0, 12.0, 6.0, v3(-3.0, 0.0, 2.0)))
        .unwrap();
    let made = sound(round(&step, &[v3(2.0, 5.0, 1.0)], 0.5));
    assert_near(step.volume() - made.volume(), 6.0 * 0.25 * GAP, 0.01);
}

#[test]
fn a_size_of_0_switches_a_round_or_a_flat_off() {
    let b = around(10.0, 8.0, 6.0, ORIGIN);
    let edge = b.edges_at(&[v3(5.0, 4.0, 1.0)]).unwrap();
    let side = b.faces_at(&[v3(5.0, 0.0, 0.0)], FaceReach::Smooth).unwrap();
    let evenly = |[from, to]: [f64; 2]| {
        [(0.0, from), (1.0, to)].map(|(share, radius)| FilletStop { share, radius })
    };
    let small = 0.1 + 0.2 - 0.3;
    assert_ne!(small, 0.0);
    for size in [0.0, small, -small] {
        let uneven = ChamferSize::Uneven {
            on: size,
            across: size,
        };
        let angled = ChamferSize::Angled {
            on: size,
            degrees: 30.0,
        };
        for made in [
            b.fillet(&edge, size, STANDARD),
            b.fillet_varying(&edge, &evenly([size; 2]), STANDARD),
            b.chamfer(&edge, ChamferSize::Even(size), None),
            b.chamfer(&edge, uneven, Some(&side)),
            b.chamfer(&edge, angled, Some(&side)),
        ] {
            let s = made.unwrap();
            assert_eq!((s.volume(), s.triangle_count()), (480.0, 12));
        }
    }
    // a size that is negative, too small to see or left out on one side only is a mistake
    for size in [-1.0, -1e-6, 1e-6, f64::NAN, f64::INFINITY] {
        let made = [
            b.fillet(&edge, size, STANDARD),
            b.chamfer(&edge, ChamferSize::Even(size), None),
        ];
        assert_eq!(made.map(refused), [EdgeError::BadSize; 2]);
    }
    let from_nothing = b.fillet_varying(&edge, &evenly([0.0, 1.0]), STANDARD);
    assert_eq!(refused(from_nothing), EdgeError::BadSize);
    let one_side = ChamferSize::Uneven {
        on: 0.0,
        across: 1.0,
    };
    assert_eq!(
        refused(b.chamfer(&edge, one_side, Some(&side))),
        EdgeError::BadSize
    );
    // the edges still have to belong to the solid
    let other = around(1.0, 1.0, 1.0, ORIGIN);
    for made in [
        other.fillet(&edge, 0.0, STANDARD),
        other.chamfer(&edge, ChamferSize::Even(0.0), None),
    ] {
        assert!(
            matches!(refused(made), EdgeError::Shape(e) if e.kind == ShapeErrorKind::WrongSolid)
        );
    }
}

#[test]
fn a_place_picks_the_rim_and_not_a_seam_and_refuses_a_corner() {
    // the seam between two facets of the peg ends at the same point of its rim
    let peg = stood(3.0, 2.0, 0.4)
        .union(&rod(0.4, 1.0, v3(1.0, 1.0, 0.0)))
        .unwrap();
    let r = 0.09;
    let made = round(&peg, &[v3(1.4, 1.0, 1.0)], r).unwrap();
    let gone = 2.0 * PI * (0.4 - r * MIDDLE) * GAP * r * r;
    assert_near(peg.volume() - made.volume(), gone, 1e-4);
    let b = stood(3.0, 2.0, 1.0);
    let edge = |p: V3| b.edges_at(&[p]).unwrap_err().kind;
    let face = |p: V3| b.faces_at(&[p], FaceReach::Smooth).unwrap_err().kind;
    assert_eq!(edge(ORIGIN), InspectErrorKind::Several);
    assert_eq!(edge(v3(1.0, 1.0, 1.0)), InspectErrorKind::NotFound);
    assert_eq!(face(v3(3.0, 1.0, 1.0)), InspectErrorKind::Several);
    assert_eq!(face(v3(1.0, 1.0, 0.5)), InspectErrorKind::NotFound);
}

#[test]
fn work_on_an_edge_leaves_everything_beside_it_alone() {
    let b = stood(20.0, 20.0, 10.0);
    let has_room = |made: Result<Solid, EdgeError>, is_spare: bool| match made {
        Ok(s) => Some(s),
        Err(e) => {
            assert!(is_spare && matches!(e, EdgeError::NoRoom(_)), "{e}");
            None
        }
    };
    for gap in [0.05, 0.2] {
        // a second body across a narrow gap
        let pair = b
            .union(&cornered(20.0, 20.0, 10.0, v3(20.0 + gap, 0.0, 0.0)))
            .unwrap();
        let made = flat(&pair, &[v3(20.0, 10.0, 10.0)], 3.0);
        if let Some(s) = has_room(made, gap < 0.1) {
            assert_near(pair.volume() - s.volume(), 90.0, 1e-6);
        }
    }
    for floor in [0.05, 0.2] {
        let tray = b
            .cut(&cornered(30.0, 30.0, 20.0, v3(10.0, -5.0, floor)))
            .unwrap();
        let made = round(&tray, &[v3(10.0, 10.0, floor)], 5.0);
        if let Some(s) = has_room(made, floor < 0.1) {
            assert_eq!(s.bounds().low.z, 0.0);
            assert_near(s.volume() - tray.volume(), 20.0 * 25.0 * GAP, 1.1);
        }
    }
}

#[test]
fn edges_of_a_found_face_can_be_worked_on() {
    let b = stood(20.0, 10.0, 6.0);
    let t = b.topology().unwrap();
    let top = t
        .faces()
        .iter()
        .find(|f| f.center().z == 6.0)
        .expect("a box has a top");
    let ring = t.edges_of(top).unwrap().all().unwrap();
    let ring = t.pick_edges(ring).unwrap();
    let made = b.chamfer(&ring, ChamferSize::Even(1.0), None).unwrap();
    // 5 mm of the box, and a frustum
    let lid = (200.0 + 144.0 + 4.0 * 19.0 * 9.0) / 6.0;
    assert_near(made.volume(), 1000.0 + lid, 1e-6);
    // one that finders pick by both of its faces
    let up = FaceFinder::new().facing(Direction::Z, 0.0);
    let aside = FaceFinder::new().facing(Direction::X, 0.0);
    let edge = EdgeFinder::new().between(up.clone(), aside);
    let edge = t.find_edge(&edge).unwrap().chosen();
    let made = b.chamfer(&edge, ChamferSize::Even(1.0), None).unwrap();
    assert_near(made.volume(), 1200.0 - 5.0, 1e-6);
    let top = t.find_face(&up).unwrap().chosen();
    let tray = b.shell(&top, 1.0, STANDARD).unwrap();
    assert_near(tray.volume(), 1200.0 - 18.0 * 8.0 * 5.0, 1e-6);
}

#[test]
fn parts_far_from_the_origin_and_turned_get_the_same_round() {
    let b = around(10.0, 8.0, 6.0, ORIGIN);
    let made = round(&b, &[v3(5.0, 4.0, 1.0)], 1.0).unwrap();
    let m = Affine::turn_x(33.0)
        .then(Affine::turn_z(71.0))
        .then(Affine::shift(v3(300.0, -200.0, 500.0)));
    let there = b.moved(m).unwrap();
    let far = sound(round(&there, &[m.point(v3(5.0, 4.0, 1.0))], 1.0));
    assert_near(far.volume(), made.volume(), 1e-5);
}
