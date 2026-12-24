//! Names of faces through rounds, shells, offsets, drafts, stretches and removed parts

use std::f64::consts::PI;

use bloodcad_kernel::{
    Affine, Direction, FaceFinder, FaceNameErrorKind, FaceReach, ORIGIN, Plane, PlaneName,
    ShapeErrorKind, Solid, Surface, Tolerance, V3, v3,
};

use super::names::{
    area_of, assert_fails, face_area, feature, flat_of, joined, named_box, named_plate, named_rod,
    names, rod_of, top_of, two_flush,
};
use super::support::{around, assert_near};

const STANDARD: Tolerance = Tolerance::STANDARD;

#[test]
fn names_stay_through_a_round_and_a_drill() {
    let [.., part] = named_plate(60.0);
    let (boss, plate) = (feature("boss"), feature("plate"));
    let foot = part.named_edges(&boss.side(0, 1), &plate.end()).unwrap();
    let round = part.fillet(&foot, 2.0, STANDARD).unwrap();
    let round = round.with_new_faces_named("foot", &part).unwrap();
    assert_eq!(names(&round), ["boss", "foot", "plate"]);
    // the round lies between both now
    let apart = round.named_edges(&boss.side(0, 1), &plate.end());
    let kind = apart.unwrap_err().kind;
    assert!(matches!(kind, FaceNameErrorKind::Apart { .. }), "{kind:?}");
    // a quarter of the inside of a ring with radii of 8 and 2 mm
    let quarter = 4.0 * PI * (4.0 * PI - 2.0);
    assert_near(area_of(&round, &feature("foot")), quarter, 0.3);
    // upside down the top of the boss is its end all the same
    let over = Affine::turn_x(180.0).then(Affine::shift(v3(0.0, 0.0, 16.0)));
    let (through, outward) = flat_of(&round.moved(over).unwrap(), &boss.end());
    assert_eq!(outward.z, -1.0);
    assert_near(through.z, 0.0, 1e-9);
    let mirror = Affine::scale(-1.0, 1.0, 1.0, ORIGIN);
    let mirrored = round.moved(mirror).unwrap();
    assert_eq!(flat_of(&mirrored, &plate.side(1, 4)).1.x, -1.0);
    let bore = named_rod("bore", 2.0, 20.0, 20.0, [9.0, 19.0]);
    let drilled = round.cut(&bore).unwrap();
    // the start of the tool is the floor of the hole, and looks into it
    assert_eq!(top_of(&drilled, &feature("bore").start()), 9.0);
    assert_eq!(rod_of(&drilled, &feature("bore").side(0, 1)), (2.0, true));
    let end = feature("bore").end();
    let gone = drilled.named_surface(&end).unwrap_err();
    assert_eq!(gone.name, end);
}

#[test]
fn a_tray_keeps_the_names_of_its_outside() {
    let tray = named_box("tray", ORIGIN, v3(30.0, 20.0, 10.0));
    let end = feature("tray").end();
    let open = tray.choose_named(&end).unwrap();
    let hollow = tray.shell(&open, 2.0, STANDARD).unwrap();
    let hollow = hollow.with_new_faces_named("inside", &tray).unwrap();
    let rim = 30.0 * 20.0 - 26.0 * 16.0;
    assert_near(face_area(&hollow, &end), rim, 1e-6);
    let inside = 26.0 * 16.0 + 2.0 * (26.0 + 16.0) * 8.0;
    assert_near(area_of(&hollow, &feature("inside")), inside, 1e-6);
}

#[test]
fn names_stay_through_offsets_drafts_and_stretches() {
    let block = named_box("block", ORIGIN, v3(20.0, 20.0, 10.0));
    let of = feature("block");
    let end = of.end();
    let top = block.choose_named(&end).unwrap();
    let taller = block.move_faces(&top, 3.0, 0.0).unwrap();
    assert_eq!(top_of(&taller, &end), 13.0);
    let across = |x: f64| Plane::named(PlaneName::Yz, x).unwrap();
    let longer = block.stretched(across(5.0), 7.0).unwrap();
    assert_near(face_area(&longer, &end), 27.0 * 20.0, 1e-6);
    assert_near(area_of(&longer, &end), 27.0 * 20.0, 1e-6);
    assert_eq!(flat_of(&longer, &of.side(3, 4)).1.x, -1.0);
    let shorter = block.stretched(across(15.0), -7.0).unwrap();
    assert_near(area_of(&shorter, &end), 13.0 * 20.0, 1e-6);
    let ground = Plane::named(PlaneName::Xy, 0.0).unwrap();
    let wall = of.side(0, 4);
    let chosen = block.choose_named(&wall).unwrap();
    let leaning = block.draft(&chosen, ground, 5.0).unwrap();
    // the sine of 5 degrees
    assert_near(flat_of(&leaning, &wall).1.z, 0.087_155_742_747_658_17, 1e-9);
    // a grown solid and a plate have new faces
    let grown = block.offset(2.0, STANDARD).unwrap();
    let shrunk = block.offset(-2.0, STANDARD).unwrap();
    let plate = block.thicken(&top, 2.0, STANDARD).unwrap();
    for made in [grown, shrunk, plate] {
        let gone = made.named_surface(&end).unwrap_err();
        assert!(
            !matches!(gone.kind, FaceNameErrorKind::Joined { .. }),
            "{gone}"
        );
    }
    // the inside of a wall around a solid lies where the solid was, as after a cut
    let wall = block.shell_around(&top, 2.0, STANDARD).unwrap();
    let (through, outward) = flat_of(&wall, &of.start());
    assert_eq!(outward.z, 1.0);
    assert_near(through.z, 0.0, 1e-9);
}

#[test]
fn faces_that_move_onto_one_plane_join_their_names_there_only() {
    let part = two_flush();
    let left = feature("left");
    assert_near(area_of(&part, &left.end()), 400.0, 1e-9);
    let wall = part.choose_named(&left.side(3, 4)).unwrap();
    // the tops were flush faces with a line between them, and moving a wall makes them one
    let wider = part.move_faces(&wall, 2.0, 0.0).unwrap();
    assert_near(wider.volume(), 41.0 * 20.0 * 5.0, 1e-6);
    assert_eq!(top_of(&wider, &left.end()), 5.0);
    let chosen = wider.choose_named(&left.end());
    assert_fails(chosen, &left.end(), joined(&["right"]));
    assert_near(area_of(&wider, &left.side(3, 4)), 100.0, 1e-9);
}

/// Two flush boxes as one part, without the line between their tops
fn two_as_one() -> Solid {
    two_flush().with_flush_faces_joined().simplified().unwrap()
}

#[test]
fn a_part_of_a_face_that_a_moved_wall_may_have_taken_is_no_answer() {
    let whole = two_as_one();
    let (top, near_end) = (feature("left").end(), feature("right").side(1, 4));
    let far_end = feature("left").side(3, 4);
    let pushed = |s: &Solid, name, by: f64| {
        let wall = s.choose_named(name).unwrap();
        s.move_faces(&wall, by, 0.0).unwrap()
    };
    // nothing is left of the left box, from 25 on
    let rest = pushed(&whole, &far_end, -25.0);
    assert_near(rest.volume(), 14.0 * 20.0 * 5.0, 1e-6);
    assert_fails(rest.named_surface(&top), &top, joined(&["right"]));
    // what the other wall adds does not make up for it
    let along = pushed(&rest, &near_end, 30.0);
    assert_fails(along.named_surface(&top), &top, joined(&["right"]));
    let first = pushed(&whole, &near_end, 30.0);
    assert_eq!(top_of(&first, &top), 5.0);
    let both = pushed(&first, &far_end, -25.0);
    assert_fails(both.named_surface(&top), &top, joined(&["right"]));
}

#[test]
fn a_part_of_a_face_that_went_with_a_removed_boss_is_no_answer() {
    // two towers on a plate that were one block, so their tops are one face in two pieces, and a
    // block flush with the first
    let plate = named_box("plate", ORIGIN, v3(50.0, 20.0, 3.0));
    let towers = around(40.0, 10.0, 8.0, v3(25.0, 10.0, 6.0));
    let gap = around(20.0, 20.0, 20.0, v3(25.0, 10.0, 10.0));
    let towers = towers.cut(&gap).unwrap().named("towers").unwrap();
    let near_one = named_box("near", v3(14.0, 5.0, 2.0), v3(20.0, 15.0, 10.0));
    let part = plate.union(&towers).unwrap().union(&near_one).unwrap();
    let part = part.with_flush_faces_joined().simplified().unwrap();
    let within = |low: V3| FaceFinder::new().within(low, v3(21.0, 16.0, 11.0));
    let left = {
        let t = part.topology().unwrap();
        let up = within(v3(4.0, 4.0, 9.0)).facing(Direction::Z, 0.0);
        assert_near(t.find_face(&up).unwrap().area(), 150.0, 1e-6);
        assert_eq!(top_of(&part, &feature("near").end()), 10.0);
        let boss = t.find_faces(&within(v3(4.0, 4.0, 2.0))).unwrap();
        let boss = t.pick_faces(boss.as_slice().iter().copied()).unwrap();
        part.without_faces(&boss).unwrap()
    };
    let rest = 50.0 * 20.0 * 3.0 + 10.0 * 10.0 * 7.0;
    assert_near(left.volume(), rest, 1e-6);
    let end = feature("near").end();
    assert_fails(left.named_surface(&end), &end, joined(&["towers"]));
    // the plate covers the opening
    assert_eq!(top_of(&left, &feature("plate").end()), 3.0);
}

#[test]
fn a_name_survives_the_edit_of_a_feature() {
    let [.., part] = named_plate(60.0);
    let (boss, plate) = (feature("boss"), feature("plate"));
    let lid = part
        .faces_at(&[v3(20.0, 20.0, 16.0)], FaceReach::Flat)
        .unwrap();
    let taller = part.push_faces(&lid, 4.0).unwrap();
    assert_eq!(top_of(&taller, &boss.end()), 20.0);
    let t = part.topology().unwrap();
    let found = t.features();
    let pin = found
        .iter()
        .find(|f| f.to_string().starts_with("boss"))
        .unwrap();
    let wider = part.resize_feature(pin, 16.0).unwrap();
    assert_eq!(rod_of(&wider, &boss.side(0, 1)), (8.0, false));
    let moved = part.move_feature(pin, v3(5.0, 0.0, 0.0)).unwrap();
    assert_eq!(top_of(&moved, &plate.end()), 4.0);
    let Surface::Cylinder { axis, .. } = moved.named_surface(&boss.side(0, 1)).unwrap() else {
        panic!("the wall of the boss is no cylinder");
    };
    assert_near(axis.through.x, 25.0, 1e-9);
}

#[test]
fn picked_faces_work_on_their_own_solid_only() {
    let s = around(1.0, 2.0, 3.0, ORIGIN);
    let t = s.topology().unwrap();
    let up = FaceFinder::new().facing(Direction::Z, 0.0);
    let top = t.find_face(&up).unwrap();
    let chosen = top.chosen();
    assert_eq!(chosen.triangles_on(&s).unwrap(), top.triangles());
    let other = around(1.0, 2.0, 4.0, ORIGIN);
    let refused = chosen.triangles_on(&other).unwrap_err();
    assert_eq!(refused.kind, ShapeErrorKind::WrongSolid);
}
