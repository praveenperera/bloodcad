use bloodcad_kernel::{
    Affine, Direction, FaceFinder, FaceName, FaceNameError, FaceNameErrorKind, FaceNumber,
    FewerOptions, Loop, ORIGIN, RingOptions, RoundOptions, ShapeError, Solid, Surface, Tolerance,
    Triangle, V3, cone, cylinder, ellipsoid, sphere, v2, v3,
};

use super::support::{around, assert_near, raised, rod, shifted, stood};

pub(super) fn feature(name: &str) -> FaceName {
    FaceName::feature(name)
}

/// A box with a name between two opposite corners
pub(super) fn named_box(name: &str, low: V3, high: V3) -> Solid {
    let size = high - low;
    let s = around(size.x, size.y, size.z, (low + high) * 0.5);
    s.named(name).unwrap()
}

/// An upright rod with a name, from a height to another one
pub(super) fn named_rod(name: &str, radius: f64, x: f64, y: f64, [low, high]: [f64; 2]) -> Solid {
    let at = v3(x, y, (low + high) / 2.0);
    let s = rod(radius, high - low, at, Direction::Z);
    s.named(name).unwrap()
}

/// A plate of 40 mm by 4 mm with a boss of 6 mm radius on it, both named
pub(super) fn named_plate(width: f64) -> [Solid; 3] {
    let plate = named_box("plate", ORIGIN, v3(width, 40.0, 4.0));
    let boss = named_rod("boss", 6.0, 20.0, 20.0, [2.0, 16.0]);
    let both = plate.union(&boss).unwrap();
    [plate, boss, both]
}

/// Two flush boxes with a line between their tops. The left one is alone up to x = 19
pub(super) fn two_flush() -> Solid {
    named_box("left", ORIGIN, v3(20.0, 20.0, 5.0))
        .union(&named_box("right", v3(19.0, 0.0, 0.0), v3(39.0, 20.0, 5.0)))
        .unwrap()
}

/// The height of a level surface that looks up
#[track_caller]
pub(super) fn top_of(s: &Solid, name: &FaceName) -> f64 {
    match s.named_surface(name) {
        Ok(Surface::Flat { through, outward }) if outward == Direction::Z => through.z,
        other => panic!("{name} is {other:?}"),
    }
}

/// The place and direction of a flat face
#[track_caller]
pub(super) fn flat_of(s: &Solid, name: &FaceName) -> (V3, V3) {
    match s.named_surface(name) {
        Ok(Surface::Flat { through, outward }) => (through, outward.vector()),
        other => panic!("{name} is {other:?}"),
    }
}

#[track_caller]
pub(super) fn rod_of(s: &Solid, name: &FaceName) -> (f64, bool) {
    match s.named_surface(name) {
        Ok(Surface::Cylinder { radius, hollow, .. }) => (radius, hollow),
        other => panic!("{name} is {other:?}"),
    }
}

#[track_caller]
pub(super) fn area_of(s: &Solid, name: &FaceName) -> f64 {
    let chosen = s.choose_named(name).unwrap();
    let triangles = chosen.triangles_on(s).unwrap();
    triangles.iter().map(|&t| s.normal(t).len() / 2.0).sum()
}

#[track_caller]
pub(super) fn face_area(s: &Solid, name: &FaceName) -> f64 {
    s.topology().unwrap().named_face(name).unwrap().area()
}

#[track_caller]
pub(super) fn assert_fails<T: std::fmt::Debug>(
    answer: Result<T, FaceNameError>,
    name: &FaceName,
    kind: FaceNameErrorKind,
) {
    let wanted = FaceNameError {
        name: name.clone(),
        kind,
    };
    assert_eq!(answer.unwrap_err(), wanted);
}

pub(super) fn joined(with: &[&str]) -> FaceNameErrorKind {
    FaceNameErrorKind::Joined {
        with: with.iter().map(|&n| n.into()).collect(),
    }
}

pub(super) fn names(s: &Solid) -> Vec<String> {
    s.face_names().iter().map(ToString::to_string).collect()
}

/// The triangles of a flat face that looks up
fn on_top(s: &Solid) -> Vec<Triangle> {
    let t = s.topology().unwrap();
    let top = FaceFinder::new().facing(Direction::Z, 0.0);
    t.find_face(&top).unwrap().triangles().to_vec()
}

#[test]
fn a_name_leads_to_the_same_face_at_every_size() {
    let (boss, plate) = (feature("boss"), feature("plate"));
    for width in [40.0, 60.0, 173.0] {
        let [.., part] = named_plate(width);
        assert_eq!(names(&part), ["boss", "plate"]);
        assert_eq!(top_of(&part, &boss.end()), 16.0);
        assert_eq!(top_of(&part, &plate.end()), 4.0);
        assert_eq!(rod_of(&part, &boss.side(0, 1)), (6.0, false));
        // the boss stands on the plate and covers a circle of it
        let free = width * 40.0 - face_area(&part, &boss.end());
        assert_near(face_area(&part, &plate.end()), free, 1e-6);
        let (through, outward) = flat_of(&part, &plate.side(1, 4));
        assert_eq!(outward, Direction::X.vector());
        assert_near(through.x, width, 1e-9);
    }
}

#[test]
fn names_stay_through_moves_and_cuts() {
    let (boss, plate, bore) = (feature("boss"), feature("plate"), feature("bore"));
    let [.., part] = named_plate(60.0);
    let foot = part.named_edges(&boss.side(0, 1), &plate.end()).unwrap();
    let t = part.topology().unwrap();
    let wall = t.named_face(&boss.side(0, 1)).unwrap();
    let rim = t.edges_between(wall, t.named_face(&plate.end()).unwrap());
    let rim = rim.unwrap().one().unwrap();
    assert!(foot.sides_on(&part).unwrap().len() > 20);
    // the same edges are the same choice, however they were found and walked
    assert_eq!(foot, rim.chosen());
    assert_eq!(foot, rim.reversed().chosen());
    assert_eq!(foot, t.pick_edges([rim]).unwrap());
    assert_fails(
        part.named_edges(&boss.end(), &plate.start()),
        &boss.end(),
        FaceNameErrorKind::Apart {
            other: plate.start(),
        },
    );
    // upside down the top of the boss is its end all the same
    let over = Affine::turn_x(180.0).then(Affine::shift(v3(0.0, 0.0, 16.0)));
    let (through, outward) = flat_of(&part.moved(over).unwrap(), &boss.end());
    assert_eq!(outward.z, -1.0);
    assert_near(through.z, 0.0, 1e-9);
    let mirror = Affine::scale(-1.0, 1.0, 1.0, ORIGIN);
    let mirrored = part.moved(mirror).unwrap();
    assert_eq!(flat_of(&mirrored, &plate.side(1, 4)).1.x, -1.0);
    let tool = named_rod("bore", 2.0, 20.0, 20.0, [9.0, 19.0]);
    let drilled = part.cut(&tool).unwrap();
    // the start of the tool is the floor of the hole, and looks into it
    assert_eq!(top_of(&drilled, &bore.start()), 9.0);
    assert_eq!(rod_of(&drilled, &bore.side(0, 1)), (2.0, true));
    assert_fails(
        drilled.named_surface(&bore.end()),
        &bore.end(),
        FaceNameErrorKind::Gone,
    );
}

#[test]
fn a_face_that_vanishes_with_a_size_is_gone_and_never_another_one() {
    let floor = feature("bore").start();
    let blind = named_rod("bore", 2.0, 10.0, 10.0, [3.0, 13.0]);
    let deep = stood(20.0, 20.0, 5.0).named("plate").unwrap();
    assert_eq!(top_of(&deep.cut(&blind).unwrap(), &floor), 3.0);
    let thin = shifted(&stood(20.0, 20.0, 2.0), 0.0, 0.0, 3.5);
    let thin = thin.named("plate").unwrap().cut(&blind).unwrap();
    let gone = || FaceNameErrorKind::Gone;
    assert_fails(thin.named_surface(&floor), &floor, gone());
    assert_fails(thin.choose_named(&floor), &floor, gone());
    let t = thin.topology().unwrap();
    assert_fails(t.named_face(&floor), &floor, gone());
    let found = t.find_faces(&FaceFinder::new().named(floor)).unwrap();
    assert_eq!(found.count(), 0);
    // the wall of the hole is still there
    assert_eq!(rod_of(&thin, &feature("bore").side(0, 1)), (2.0, true));
}

#[test]
fn a_slot_splits_a_face_and_leaves_its_surface() {
    let plate = named_box("plate", ORIGIN, v3(40.0, 20.0, 5.0));
    let slot = named_box("slot", v3(18.0, -5.0, 3.0), v3(22.0, 25.0, 13.0));
    let part = plate.cut(&slot).unwrap();
    let (all, top) = (feature("plate"), feature("plate").end());
    let several = |count| FaceNameErrorKind::Several { count };
    let t = part.topology().unwrap();
    assert_fails(t.named_face(&top), &top, several(2));
    assert_eq!(top_of(&part, &top), 5.0);
    assert_near(area_of(&part, &top), 36.0 * 20.0, 1e-9);
    assert_fails(part.named_surface(&all), &all, several(6));
}

#[test]
fn a_flush_neighbor_joins_a_face_and_its_surface_stays() {
    let part = two_flush();
    let (top, other) = (feature("left").end(), feature("right").end());
    let t = part.topology().unwrap();
    assert_fails(t.named_face(&top), &top, joined(&["right"]));
    // the line between both is still there
    let both = area_of(&part, &top) + area_of(&part, &other);
    assert_near(both, 39.0 * 20.0, 1e-9);
    assert_eq!(top_of(&part, &top), 5.0);
    // flush faces have no edge between them
    assert_fails(
        part.named_edges(&top, &other),
        &top,
        FaceNameErrorKind::Apart {
            other: other.clone(),
        },
    );
    let merged = part.with_flush_faces_joined();
    assert_fails(merged.choose_named(&top), &top, joined(&["right"]));
    assert_fails(merged.choose_named(&other), &other, joined(&["left"]));
    assert_eq!(top_of(&merged, &other), 5.0);
    // nothing was flush with the outer ends
    let outer = area_of(&merged, &feature("left").side(3, 4));
    assert_near(outer, 100.0, 1e-9);
    // two faces with one name become one whole face
    let bar = |x: f64| named_box("bar", v3(x, 0.0, 0.0), v3(x + 20.0, 20.0, 5.0));
    let same = bar(0.0)
        .union(&bar(19.0))
        .unwrap()
        .with_flush_faces_joined();
    assert_near(face_area(&same, &feature("bar").end()), 780.0, 1e-9);
}

#[test]
fn sides_are_counted_so_another_outline_is_refused() {
    let block = feature("block");
    let wall = block.side(2, 8);
    let made = |radius: f64| {
        let outline = Loop::rounded_rectangle(30.0, 20.0, radius, Default::default()).unwrap();
        raised(outline, 5.0, Tolerance::STANDARD)
            .named("block")
            .unwrap()
    };
    let (round, sharp) = (made(3.0), made(0.0));
    assert_eq!(flat_of(&round, &wall).1, Direction::X.vector());
    let four = || FaceNameErrorKind::OtherSides { sides: 4 };
    assert_fails(sharp.named_surface(&wall), &wall, four());
    assert_fails(sharp.choose_named(&wall), &wall, four());
    for bad in [block.side(8, 8), block.side(0, 0)] {
        assert_fails(round.named_surface(&bad), &bad, FaceNameErrorKind::BadSide);
    }
}

#[test]
fn a_feature_made_in_several_steps_has_no_start_end_or_sides() {
    let plate = feature("plate");
    let hole = rod(2.0, 20.0, v3(10.0, 10.0, 0.0), Direction::Z);
    let drilled = stood(20.0, 20.0, 5.0).cut(&hole).unwrap();
    let drilled = drilled.named("plate").unwrap();
    let no_parts = || FaceNameErrorKind::NoParts;
    for part in [plate.end(), plate.side(0, 1)] {
        assert_fails(drilled.named_surface(&part), &part, no_parts());
    }
    assert_near(area_of(&drilled, &plate), drilled.area(), 1e-9);
    let ball = sphere(5.0, RingOptions::default()).unwrap();
    let ball = ball.named("ball").unwrap();
    let start = feature("ball").start();
    assert_fails(ball.named_surface(&start), &start, no_parts());
    let side = ball.named_surface(&feature("ball").side(0, 1)).unwrap();
    assert!(matches!(side, Surface::Sphere { radius: 5.0, .. }));
    let tip = cone(4.0, 0.0, 6.0, RoundOptions::default()).unwrap();
    let tip = tip.named("tip").unwrap();
    let name = feature("tip");
    assert_fails(tip.named_surface(&name.end()), &name.end(), no_parts());
    let side = tip.named_surface(&name.side(0, 1)).unwrap();
    assert!(matches!(side, Surface::Cone { .. }));
    assert_eq!(flat_of(&tip, &name.start()).1.z, -1.0);
}

#[test]
fn a_name_is_refused_when_it_is_empty_taken_unknown_or_out_of_place() {
    let [plate, boss, part] = named_plate(60.0);
    for blank in ["", "  "] {
        let name = feature(blank);
        assert_fails(plate.named(blank), &name, FaceNameErrorKind::Blank);
    }
    let taken = || FaceNameErrorKind::Taken;
    assert_fails(plate.named("plate"), &feature("plate"), taken());
    let end = part.choose_named(&feature("plate").end()).unwrap();
    let again = part.with_faces_named("boss", &end);
    assert_fails(again, &feature("boss"), taken());
    let known = vec!["boss".into(), "plate".into()];
    assert_fails(
        part.named_surface(&feature("bos")),
        &feature("bos"),
        FaceNameErrorKind::Unknown { known },
    );
    let other = boss.choose_named(&feature("boss").end()).unwrap();
    assert_fails(
        part.with_faces_named("top", &other),
        &feature("top"),
        FaceNameErrorKind::Foreign,
    );
    let new = feature("new");
    assert_fails(
        part.with_new_faces_named("new", &part),
        &new,
        FaceNameErrorKind::NoNewFace,
    );
    let not_an_edit = || FaceNameErrorKind::NotAnEdit;
    let from_boss = part.with_new_faces_named("new", &boss);
    assert_fails(from_boss, &new, not_an_edit());
    let away = shifted(&part, 1.0, 0.0, 0.0);
    assert_fails(away.with_new_faces_named("new", &part), &new, not_an_edit());
    let egg = sphere(3.0, RingOptions::default())
        .unwrap()
        .moved(Affine::scale(1.0, 2.0, 1.0, ORIGIN))
        .unwrap();
    let egg = egg.named("egg").unwrap();
    assert_fails(
        egg.named_surface(&feature("egg")),
        &feature("egg"),
        FaceNameErrorKind::NotExact,
    );
}

#[test]
fn copies_share_a_name() {
    let bolt = named_rod("bolt", 2.0, 0.0, 0.0, [0.0, 6.0]);
    let row = [10.0, 20.0].iter().fold(bolt.clone(), |all, &x| {
        all.union(&shifted(&bolt, x, 0.0, 0.0)).unwrap()
    });
    let side = feature("bolt").side(0, 1);
    let three = || FaceNameErrorKind::Several { count: 3 };
    let t = row.topology().unwrap();
    assert_fails(t.named_face(&side), &side, three());
    assert_fails(row.named_surface(&side), &side, three());
    // all three ends lie in one plane
    assert_eq!(top_of(&row, &feature("bolt").end()), 6.0);
}

#[test]
fn chosen_faces_can_have_a_name_of_their_own() {
    let plain = stood(20.0, 20.0, 5.0);
    let t = plain.topology().unwrap();
    let forward = FaceFinder::new().facing(Direction::Y.reversed(), 0.0);
    let front = t.find_face(&forward).unwrap().chosen();
    let block = plain.with_faces_named("front", &front).unwrap();
    let hole = rod(3.0, 30.0, v3(20.0, 10.0, 0.0), Direction::Z);
    let part = block.cut(&hole).unwrap();
    assert_eq!(flat_of(&part, &feature("front")).1.y, -1.0);
    // half of a face gets a number of its own, and both halves keep the name of the whole
    let top = plain.named("block").unwrap();
    let piece = top.choose_faces(&on_top(&top)[..1]).unwrap();
    let half = top.with_faces_named("half", &piece).unwrap();
    let end = feature("block").end();
    assert_near(area_of(&half, &feature("half")), 200.0, 1e-9);
    assert_near(area_of(&half, &end), 400.0, 1e-9);
    assert_near(face_area(&half, &end), 400.0, 1e-9);
    let t = half.topology().unwrap();
    let name = feature("half");
    assert_fails(t.named_face(&name), &name, joined(&["block"]));
}

#[test]
fn bodies_keep_their_own_names() {
    let block = named_box("block", ORIGIN, v3(20.0, 20.0, 10.0));
    let small = named_box("small", v3(40.0, 0.0, 0.0), v3(45.0, 5.0, 5.0));
    let pieces = block.union(&small).unwrap().bodies().unwrap();
    assert_eq!(pieces.len(), 2);
    for p in pieces {
        let (own, other) = if p.volume() > 1000.0 {
            ("block", "small")
        } else {
            ("small", "block")
        };
        assert_near(area_of(&p, &feature(own)), p.area(), 1e-9);
        let other = feature(other);
        let gone = FaceNameErrorKind::Gone;
        assert_fails(p.named_surface(&other), &other, gone);
    }
}

#[test]
fn a_part_of_a_face_that_may_have_gone_away_is_no_answer() {
    let whole = two_flush().with_flush_faces_joined();
    let top = feature("left").end();
    assert_eq!(top_of(&whole, &top), 5.0);
    // a hole elsewhere changes no top, and a move or a larger scale loses nothing
    let across = rod(1.0, 10.0, v3(0.0, 10.0, 2.5), Direction::X);
    let bored = whole.cut(&across).unwrap();
    assert_eq!(top_of(&bored, &top), 5.0);
    let larger = Affine::scale(2.0, 3.0, 1.0, ORIGIN).then(Affine::turn_z(30.0));
    assert_eq!(top_of(&bored.moved(larger).unwrap(), &top), 5.0);
    // nothing is left of the left box, and nothing tells
    let tool = around(23.0, 30.0, 10.0, v3(9.5, 10.0, 3.0));
    let rest = whole.cut(&tool).unwrap();
    assert_near(rest.volume(), 18.0 * 20.0 * 5.0, 1e-6);
    let refused = || joined(&["right"]);
    assert_fails(rest.named_surface(&top), &top, refused());
    assert_fails(rest.choose_named(&top), &top, refused());
    let t = rest.topology().unwrap();
    let found = t.find_faces(&FaceFinder::new().named(top.clone()));
    assert_eq!(found.unwrap().count(), 0);
    // it stays so when the face gets larger again
    let four = Affine::scale(4.0, 4.0, 4.0, ORIGIN);
    let scaled = rest.moved(four).unwrap().with_flush_faces_joined();
    assert_fails(scaled.named_surface(&top), &top, refused());
    // the side of the left box had no neighbor in its plane, so it is surely gone
    let side = feature("left").side(3, 4);
    assert_fails(rest.named_surface(&side), &side, FaceNameErrorKind::Gone);
}

#[test]
fn a_name_for_a_piece_of_a_face_changes_no_other_name() {
    let whole = two_flush().with_flush_faces_joined();
    let top = feature("left").end();
    let tool = around(23.0, 30.0, 10.0, v3(9.5, 10.0, 3.0));
    let far = around(5.0, 5.0, 5.0, v3(62.5, 2.5, 2.5));
    let pieces = on_top(&whole);
    assert!(pieces.len() >= 2);
    for t in pieces {
        let piece = whole.choose_faces(&[t]).unwrap();
        let tagged = whole.with_faces_named("patch", &piece).unwrap();
        assert_eq!(top_of(&tagged, &top), 5.0);
        // the pieces count together through other steps too
        let twice = Affine::scale(2.0, 2.0, 1.0, ORIGIN);
        for made in [
            tagged.moved(twice).unwrap(),
            far.union(&tagged).unwrap(),
            tagged.with_flush_faces_joined(),
            tagged.union(&shifted(&tagged, 0.0, 30.0, 0.0)).unwrap(),
        ] {
            assert_eq!(top_of(&made, &top), 5.0);
        }
        // nothing is left of the left box, also when one of the pieces lost nothing
        for made in [
            tagged.clone(),
            far.union(&tagged).unwrap(),
            tagged.with_flush_faces_joined(),
        ] {
            let rest = made.cut(&tool).unwrap();
            let answer = rest.named_surface(&top).map_err(|e| e.kind);
            assert!(
                matches!(answer, Err(FaceNameErrorKind::Joined { .. })),
                "{answer:?}"
            );
        }
        // a cut that takes one whole piece can have taken the part with the name
        let level = tagged.triangle(t).map(|p| v2(p.x, p.y));
        let outline = Loop::polygon(&level).unwrap();
        let wedge = raised(outline, 10.0, Tolerance::STANDARD);
        let answer = tagged.cut(&wedge).unwrap().named_surface(&top);
        let answer = answer.map_err(|e| e.kind);
        assert!(
            matches!(answer, Err(FaceNameErrorKind::Joined { .. })),
            "{answer:?}"
        );
    }
}

#[test]
fn a_feature_covers_a_face_that_its_own_parts_became() {
    let corners = [
        v2(0.0, 0.0),
        v2(10.0, 0.0),
        v2(20.0, 0.0),
        v2(20.0, 20.0),
        v2(0.0, 20.0),
    ];
    let outline = Loop::polygon(&corners).unwrap();
    let block = raised(outline, 10.0, Tolerance::STANDARD);
    let whole = block.named("block").unwrap().with_flush_faces_joined();
    let chosen = whole.choose_named(&feature("block")).unwrap();
    let count = chosen.triangles_on(&whole).unwrap().len();
    assert_eq!(count, whole.triangle_count());
    // the two walls themselves are parts of one face
    let wall = feature("block").side(0, 5);
    assert_fails(whole.choose_named(&wall), &wall, joined(&[]));
}

#[test]
fn new_faces_need_the_solid_that_was_edited() -> Result<(), ShapeError> {
    let fine = Tolerance::STANDARD;
    let old = ellipsoid(v3(2.0, 4.0, 6.0), ORIGIN, fine)?;
    let other = ellipsoid(v3(3.0, 5.0, 7.0), v3(30.0, 0.0, 0.0), fine)?.union(&around(
        5.0,
        5.0,
        5.0,
        v3(62.5, 2.5, 2.5),
    ))?;
    let new = feature("new");
    let answer = other.with_new_faces_named("new", &old);
    assert_fails(answer, &new, FaceNameErrorKind::NotAnEdit);
    // a piece with a number of its own is not new, on a flat face and on a free one
    let block = stood(10.0, 10.0, 10.0);
    for s in [&block, &old] {
        let first = s.triangles().next().unwrap();
        let piece = s
            .with_faces_named("piece", &s.choose_faces(&[first])?)
            .unwrap();
        assert_eq!(piece.face_count(), s.face_count() + 1);
        let answer = piece.with_new_faces_named("new", s);
        assert_fails(answer, &new, FaceNameErrorKind::NoNewFace);
        let bore = rod(1.0, 40.0, v3(0.5, 0.5, 0.0), Direction::Z);
        let bored = piece.cut(&bore)?.with_new_faces_named("new", s).unwrap();
        assert_eq!(rod_of(&bored, &new).0, 1.0);
    }
    // the same after a real edit
    let lid = around(10.0, 10.0, 10.0, v3(0.0, 0.0, 8.0));
    let flat = old.cut(&lid)?.with_new_faces_named("cap", &old).unwrap();
    assert_eq!(top_of(&flat, &feature("cap")), 3.0);
    Ok(())
}

#[test]
fn a_name_says_itself_and_its_fault_in_words() {
    let [.., part] = named_plate(60.0);
    let name = feature("boss").side(2, 4);
    let wrong = part.named_surface(&name).unwrap_err().to_string();
    assert_eq!(wrong, "boss side 2 of 4: the outline has 1 sides");
    let unknown = part.named_surface(&feature("rib")).unwrap_err().to_string();
    assert_eq!(unknown, "rib: the solid has no such name, only boss, plate");
    assert_eq!(FaceNumber::wall(0).index(), 2);
    assert_eq!(
        cylinder(1.0, 1.0, RoundOptions::default())
            .unwrap()
            .face_names()
            .len(),
        0
    );
}

#[test]
fn names_stay_when_a_solid_gets_fewer_triangles() {
    let round = |at: V3| {
        let options = RoundOptions {
            at,
            tolerance: Tolerance::new(0.005, 5.0).unwrap(),
            ..RoundOptions::default()
        };
        cylinder(10.0, 5.0, options).unwrap()
    };
    let left = round(ORIGIN).named("left").unwrap();
    let right = round(v3(15.0, 0.0, 0.0)).named("right").unwrap();
    let whole = left.union(&right).unwrap();
    let fewer = |s: &Solid| {
        let made = s.with_fewer_triangles(0.1, &FewerOptions::default());
        made.unwrap().solid
    };
    let light = fewer(&whole);
    assert!(light.triangle_count() < whole.triangle_count() / 2);
    let side = light.named_surface(&feature("left").side(0, 1)).unwrap();
    assert!(matches!(side, Surface::Cylinder { radius: 10.0, .. }));
    let end = feature("left").end();
    assert!(area_of(&light, &end) < area_of(&whole, &end) - 0.5);
    // the joined top gets smaller as its outline has fewer points, and the part with the name is
    // still there
    let joined_tops = fewer(&whole.with_flush_faces_joined());
    assert!(joined_tops.area() < whole.area() - 1.0);
    assert_eq!(top_of(&joined_tops, &end), 5.0);
    // a cut after it takes that part away
    let tool = around(30.0, 30.0, 10.0, v3(-5.0, 0.0, 3.0));
    let rest = joined_tops.cut(&tool).unwrap();
    assert_fails(rest.named_surface(&end), &end, joined(&["right"]));
}
