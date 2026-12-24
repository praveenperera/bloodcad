//! What a refusal says: where, why, and which size works instead

use bloodcad_kernel::{
    Affine, ChamferSize, ChosenFaces, CornerCut, EdgeError, EdgeTrouble, FaceReach, FilletStop,
    LargestEdge, NoEdgeRoom, Path, Profile, Solid, V3, revolve, v2, v3,
};

use super::support::{
    STANDARD, assert_near, cornered, every_edge, flat, raised, refused, rod, round, rounds_at,
    sound, stood,
};

/// The refusal for want of room
#[track_caller]
fn no_room(made: Result<Solid, EdgeError>) -> NoEdgeRoom {
    match refused(made) {
        EdgeError::NoRoom(room) => room,
        e => panic!("{e}"),
    }
}

/// A closed outline, with the radius of the round in each corner
fn outline(corners: &[(f64, f64, f64)]) -> bloodcad_kernel::Loop {
    let mut path = Path::start(v2(corners[0].0, corners[0].1)).unwrap();
    let after = corners.iter().cycle().skip(1);
    for (i, &(x, y, _)) in after.take(corners.len()).enumerate() {
        path.line_to(v2(x, y)).unwrap();
        if i > 0 {
            path.cut_corner(CornerCut::Round(corners[i].2)).unwrap();
        }
    }
    path.close_cut(CornerCut::Round(corners[0].2)).unwrap()
}

/// A plate of 28 mm with a slot from the side and many round corners. The two at the end of one arm
/// have a round of `small`
fn slotted_plate(small: f64) -> Solid {
    let corners = [
        (-56.0, -30.2, 1.0),
        (-4.0, -32.0, 30.0),
        (10.0, -34.0, 30.0),
        (65.0, -34.0, 6.0),
        (65.0, -10.0, 2.8),
        (7.0, -10.0, 0.0),
        (7.0, 5.0, 5.0),
        (-46.0, 3.5, 1.0),
        (-46.0, 1.2, small),
        (-42.0, 0.0, 4.0),
        (0.0, 0.0, 0.0),
        (0.0, -25.2, 0.0),
        (-36.0, -25.2, 10.0),
        (-48.0, -24.065, 5.0),
        (-56.0, -28.0, 1.0),
    ];
    raised(outline(&corners), 28.0)
}

/// The top of a block of 6 mm
fn top(block: &Solid) -> ChosenFaces {
    let [x, y] = [block.bounds().high.x, block.bounds().high.y].map(|a| 0.5 * a);
    block.faces_at(&[v3(x, y, 6.0)], FaceReach::Smooth).unwrap()
}

#[test]
fn a_chamfer_around_a_small_corner_names_the_corner_and_the_size_that_fits() {
    let plate = slotted_plate(0.4);
    let side = [v3(7.0, -1.0, 0.0), v3(7.0, -1.0, 28.0)];
    let room = no_room(flat(&plate, &side, 0.8));
    assert_near(room.place.distance_to(v3(-45.971, 1.348, 0.0)), 0.0, 1e-3);
    let EdgeTrouble::Bend(radius) = room.why else {
        panic!("{room}");
    };
    assert_near(radius, 0.4, 1e-3);
    let LargestEdge::Chamfer { size, asked } = room.largest else {
        panic!("{room}");
    };
    assert_eq!(asked, ChamferSize::Even(0.8));
    assert_eq!(size, ChamferSize::Even(0.4));
    // the place picks the edge that is to blame
    plate.edges_at(&[room.place]).unwrap();
    let less = sound(plate.chamfer(&plate.edges_at(&side).unwrap(), size, None));
    assert!(less.volume() < plate.volume() - 10.0);
}

#[test]
fn a_round_in_a_crowned_pocket_is_made_or_the_size_that_the_refusal_names_works() {
    // a pocket in the plate, whose floor and walls are part of a bar of 40 mm radius across it
    let space = [
        (40.0, 0.0, 0.0),
        (58.0, 0.0, 0.0),
        (58.0, 52.0, 0.0),
        (40.0, 52.0, 0.0),
    ];
    let half = Profile::new(outline(&space)).unwrap();
    let place = Affine::turn_y(90.0).then(Affine::shift(v3(7.0, -65.0, 14.0)));
    let tool = revolve(&half, 360.0, STANDARD)
        .unwrap()
        .moved(place)
        .unwrap();
    let plate = slotted_plate(0.8).cut(&tool).unwrap();
    let ends = [v3(7.0, -25.0, 14.0), v3(59.0, -25.0, 14.0)];
    let made = match round(&plate, &ends, 5.0) {
        Err(EdgeError::NoRoom(room)) => {
            plate.edges_at(&[room.place]).unwrap();
            let LargestEdge::Radius { radius, asked } = room.largest else {
                panic!("{room}");
            };
            assert!(asked == 5.0 && radius < 5.0, "{room}");
            round(&plate, &ends, radius)
        }
        made => made,
    };
    assert!(made.unwrap().volume() > plate.volume() + 1.0);
}

#[test]
fn a_size_that_is_far_below_the_one_asked_for_says_so() {
    // only the least of a round fits on a thin sheet
    let sheet = stood(20.0, 10.0, 1.0);
    let edge = [v3(10.0, 0.0, 1.0)];
    let said = |made| no_room(made).to_string();
    let far = "which is far less than you asked for";
    let round_9 = said(round(&sheet, &edge, 9.0));
    assert!(
        round_9.contains("radius 1 mm") && round_9.ends_with(far),
        "{round_9}"
    );
    let round_4 = said(round(&sheet, &edge, 4.0));
    assert!(round_4.ends_with("radius 1 mm"), "{round_4}");
    let flat_9 = said(flat(&sheet, &edge, 9.0));
    assert!(flat_9.contains("1 mm") && flat_9.ends_with(far), "{flat_9}");
}

#[test]
fn a_refusal_for_the_size_says_where_why_and_what_fits() {
    let block = stood(20.0, 10.0, 6.0);
    let front = [v3(10.0, 0.0, 6.0)];
    let both = [front[0], v3(10.0, 10.0, 6.0)];
    let at_front = |why, largest| NoEdgeRoom {
        place: front[0],
        why,
        largest,
    };
    let narrow = EdgeTrouble::Narrow(6.0);
    assert_eq!(
        no_room(round(&block, &front, 9.0)),
        at_front(
            narrow,
            LargestEdge::Radius {
                radius: 6.0,
                asked: 9.0
            }
        )
    );
    assert_eq!(
        no_room(flat(&block, &front, 7.0)),
        at_front(
            narrow,
            LargestEdge::Chamfer {
                size: ChamferSize::Even(6.0),
                asked: ChamferSize::Even(7.0)
            }
        )
    );
    let edge = block.edges_at(&front).unwrap();
    let uneven = |on, across| ChamferSize::Uneven { on, across };
    assert_eq!(
        no_room(block.chamfer(&edge, uneven(4.0, 8.0), Some(&top(&block)))),
        at_front(
            narrow,
            LargestEdge::Chamfer {
                size: uneven(3.0, 6.0),
                asked: uneven(4.0, 8.0)
            }
        )
    );
    assert_eq!(
        no_room(round(&block, &both, 5.5)),
        at_front(
            EdgeTrouble::Together,
            LargestEdge::Radius {
                radius: 5.0,
                asked: 5.5
            }
        )
    );
    let whole = rod(3.0, 8.0, v3(0.0, 0.0, 0.0));
    let room = no_room(whole.fillet(&every_edge(&whole), 3.5, STANDARD));
    let EdgeTrouble::Bend(radius) = room.why else {
        panic!("{room}");
    };
    assert_near(radius, 3.0, 1e-9);
    let stops = [(0.0, 2.0), (1.0, 8.0)].map(|(share, radius)| FilletStop { share, radius });
    assert_eq!(
        no_room(block.fillet_varying(&edge, &stops, STANDARD)),
        NoEdgeRoom {
            place: v3(19.6, 0.0, 6.0),
            why: narrow,
            largest: LargestEdge::Every(0.75)
        }
    );
}

#[test]
fn with_a_radius_for_each_edge_a_refusal_names_the_one_to_change() {
    let block = stood(20.0, 10.0, 6.0);
    let (front, back) = (v3(10.0, 0.0, 6.0), v3(10.0, 10.0, 6.0));
    let made = |of_back| {
        block.fillet_each(
            &rounds_at(&block, &[(front, 1.0), (back, of_back)]),
            STANDARD,
        )
    };
    let expected = NoEdgeRoom {
        place: back,
        why: EdgeTrouble::Narrow(6.0),
        largest: LargestEdge::InPlaceOf {
            asked: 7.0,
            radius: 6.0,
        },
    };
    assert_eq!(no_room(made(7.0)), expected);
    sound(made(6.0));
}

#[test]
fn a_named_part_of_every_radius_leaves_none_that_is_too_small_to_show() {
    let block = stood(20.0, 10.0, 6.0);
    let front = block.edges_at(&[v3(10.0, 0.0, 6.0)]).unwrap();
    let varying = |part: f64, least: f64| {
        let stops = [(0.0, least * part), (1.0, 8.0 * part)]
            .map(|(share, radius)| FilletStop { share, radius });
        block.fillet_varying(&front, &stops, STANDARD)
    };
    // three quarters of 8 mm fit, and three quarters of the other end are no size
    for least in [0.000021, 0.0001, 0.01] {
        match no_room(varying(1.0, least)).largest {
            LargestEdge::Every(share) => {
                sound(varying(share, least));
            }
            other => assert!(
                least == 0.000021 && other == LargestEdge::NotFound,
                "{least}"
            ),
        }
    }
}

#[test]
fn a_steep_chamfer_that_runs_over_the_next_face_names_a_flatter_size() {
    let block = stood(20.0, 5.0, 6.0);
    let front = block.edges_at(&[v3(10.0, 0.0, 6.0)]).unwrap();
    let up = top(&block);
    let angled = |on, degrees| ChamferSize::Angled { on, degrees };
    let cut = |size| block.chamfer(&front, size, Some(&up));
    // it goes down 114.6 mm for each mm along the top
    let small = angled(0.05, 89.5);
    let room = no_room(cut(angled(1.0, 89.5)));
    assert_eq!(
        room,
        NoEdgeRoom {
            place: v3(10.0, 0.0, 6.0),
            why: EdgeTrouble::Narrow(6.0),
            largest: LargestEdge::Chamfer {
                size: small,
                asked: angled(1.0, 89.5)
            }
        }
    );
    assert!(room.to_string().ends_with("far less than you asked for"));
    let less = cut(small).unwrap();
    let steep = bloodcad_kernel::trig::tan(89.5_f64.to_radians());
    let gone = 0.5 * 0.05 * 0.05 * steep * 20.0;
    assert_near(block.volume() - less.volume(), gone, 1e-6);
    // also a size far larger than any part gets one
    let LargestEdge::Chamfer { size, .. } = no_room(cut(angled(10000.0, 89.5))).largest else {
        panic!("a size fits");
    };
    assert_eq!(size, small);
    // the edge has a right angle, so a flat of nearly 90 degrees meets the other face, but not on
    // this block
    let room = no_room(cut(angled(1.0, 89.9999)));
    assert_eq!(room.largest, LargestEdge::NotFound);
}

#[test]
fn a_refusal_on_many_rims_says_where_at_once_and_tries_no_size() {
    let places: Vec<V3> = (0..36)
        .map(|i| {
            v3(
                20.0 + 25.0 * f64::from(i % 6),
                20.0 + 30.0 * f64::from(i / 6),
                -1.0,
            )
        })
        .collect();
    let mut part = stood(180.0, 200.0, 6.0);
    for &at in &places {
        part = part.cut(&rod(3.0, 8.0, at)).unwrap();
    }
    let rims: Vec<V3> = places.iter().map(|&p| p + v3(3.0, 0.0, 7.0)).collect();
    let room = no_room(round(&part, &rims, 9.0));
    assert_eq!(room.place.z, 6.0);
    assert_eq!(room.why, EdgeTrouble::Narrow(6.0));
    assert_eq!(room.largest, LargestEdge::Unsure);
}

#[test]
fn a_radius_that_grows_along_the_edges_is_judged_at_each_place() {
    // a wedge whose side is 2 mm high where the round begins small, and a block beside it that is
    // 6 mm high at the large end
    let side = outline(&[
        (0.0, 0.0, 0.0),
        (20.0, 0.0, 0.0),
        (20.0, 12.0, 0.0),
        (0.0, 2.0, 0.0),
    ]);
    let part = raised(side, 20.0)
        .union(&cornered(20.0, 10.0, 6.0, v3(0.0, 30.0, 14.0)))
        .unwrap();
    let stops = |part: f64| {
        [(0.0, part), (1.0, 10.0 * part)].map(|(share, radius)| FilletStop { share, radius })
    };
    let (near, far) = (v3(10.0, 0.0, 20.0), v3(10.0, 30.0, 20.0));
    let made = |places: &[V3], share| {
        part.fillet_varying(&part.edges_at(places).unwrap(), &stops(share), STANDARD)
    };
    // the near edge has room for all of it
    sound(made(&[near], 1.0));
    let room = no_room(made(&[near, far], 1.0));
    // 6 mm of height are too little from x = 11.1 on
    assert!(
        room.place.y == 30.0 && room.place.z == 20.0 && room.place.x > 11.0,
        "{room}"
    );
    assert_eq!(room.why, EdgeTrouble::Narrow(6.0));
    let LargestEdge::Every(share) = room.largest else {
        panic!("{room}");
    };
    assert!((0.59..=0.6).contains(&share), "{share}");
    sound(made(&[near, far], share));
}
