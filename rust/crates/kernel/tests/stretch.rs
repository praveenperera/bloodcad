//! Parts that get longer or shorter where they run straight

use std::collections::BTreeSet;

use bloodcad_kernel::{
    Affine, BoxPosition, ChosenFaces, Direction, Drawing, FaceFinder, FaceName, FaceNameErrorKind,
    FaceNumber, Id, Loop, Mesh, ORIGIN, Plane, PlaneName, PointId, Profile, RectanglePosition,
    RoundOptions, ShapeErrorKind, Solid, StretchError, StretchErrorKind, Surface, Tolerance,
    Triangle, V3, block, cone, cylinder, extrude, v2, v3,
};

const X: V3 = v3(1.0, 0.0, 0.0);

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

#[track_caller]
fn assert_sound(s: &Solid) {
    assert_eq!(s.self_crossing(), Ok(None));
    assert!(s.volume() > 0.0);
}

fn box_at(size: V3, low: V3) -> Solid {
    block(size, BoxPosition::Corner(low)).unwrap()
}

fn named_box(name: &str, size: V3, low: V3) -> Solid {
    box_at(size, low).named(name).unwrap()
}

fn rod(radius: f64, height: f64, at: V3, axis: Direction) -> Solid {
    let options = RoundOptions {
        at,
        axis,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

fn raised(outline: Loop, height: f64, tolerance: Tolerance) -> Solid {
    extrude(&Profile::new(outline).unwrap(), height, tolerance).unwrap()
}

fn moved(s: &Solid, way: Affine) -> Solid {
    s.moved(way).unwrap()
}

fn feature(name: &str) -> FaceName {
    FaceName::feature(name)
}

fn side_at(x: f64) -> Plane {
    Plane::named(PlaneName::Yz, x).unwrap()
}

fn triangles_of(s: &Solid, name: &FaceName) -> Vec<Triangle> {
    let chosen = s.choose_named(name).unwrap();
    chosen.triangles_on(s).unwrap().to_vec()
}

#[track_caller]
fn area_of(s: &Solid, name: &FaceName) -> f64 {
    let on = triangles_of(s, name);
    on.iter().map(|&t| s.normal(t).len() / 2.0).sum()
}

fn is_gone(s: &Solid, name: &FaceName) -> bool {
    matches!(s.choose_named(name), Err(e) if e.kind == FaceNameErrorKind::Gone)
}

fn used(s: &Solid) -> BTreeSet<FaceNumber> {
    s.face_numbers().iter().copied().collect()
}

fn kind_of(made: Result<Solid, StretchError>) -> StretchErrorKind {
    made.unwrap_err().kind
}

fn is_too_large(made: Result<Solid, StretchError>) -> bool {
    matches!(kind_of(made), StretchErrorKind::TooLarge { .. })
}

/// The flat face at the end of a part along x
fn end_at(s: &Solid, x: f64) -> ChosenFaces {
    let (low, high) = (v3(x - 0.1, -100.0, -100.0), v3(x + 0.1, 100.0, 100.0));
    let end = FaceFinder::new()
        .facing(Direction::X, 0.0)
        .within(low, high);
    s.topology().unwrap().find_face(&end).unwrap().chosen()
}

/// A block of 20 x 18 x 4 with rounds of 3 on its upright edges, as in the tests of brepjs
fn rounded_block() -> Solid {
    let outline = Loop::rounded_rectangle(20.0, 18.0, 3.0, RectanglePosition::default()).unwrap();
    let s = raised(outline, 4.0, Tolerance::new(0.002, 5.0).unwrap());
    let s = moved(&s, Affine::shift(v3(10.0, 9.0, 0.0)));
    s.named("part").unwrap()
}

/// A turn around two axes and a shift, so that nothing lies along the world any more
fn slant() -> Affine {
    Affine::turn_y(71.0)
        .then(Affine::turn_x(-12.0))
        .then(Affine::shift(v3(40.0, -7.0, 3.0)))
}

fn facing(way: Affine, through: V3, normal: V3) -> Plane {
    let normal = Direction::new(way.vector(normal)).unwrap();
    Plane::facing(way.point(through), normal).unwrap()
}

/// Whether each flat face with triangles looks and lies as its surface says
fn flats_fit(s: &Solid) -> bool {
    s.triangles().all(|t| match s.surface(s.face_numbers()[t]) {
        Some(Surface::Flat { through, outward }) => {
            let out = outward.vector();
            let is_on = |p: &V3| (*p - through).dot(out).abs() < 1e-6;
            s.normal(t).unit().dot(out) > 0.999_999 && s.triangle(t).iter().all(is_on)
        }
        _ => true,
    })
}

#[test]
fn a_stretch_keeps_the_number_and_the_name_of_every_face() {
    let bore = rod(2.0, 30.0, v3(-5.0, 10.0, 5.0), Direction::X);
    let part = named_box("block", v3(20.0, 20.0, 10.0), ORIGIN)
        .cut(&bore.named("bore").unwrap())
        .unwrap();
    let wall = feature("bore").side(0, 1);
    let front = feature("block").side(1, 4);
    for by in [7.0, -7.0] {
        let made = part.stretched(side_at(12.0), by).unwrap();
        assert_sound(&made);
        assert_eq!(made.face_count(), part.face_count());
        assert_eq!(used(&made), used(&part));
        let longer = (20.0 + by) / 20.0;
        assert_near(made.volume() / part.volume(), longer, 1e-9);
        // the moved front is the old front, and the bore is one face all along
        let Surface::Flat { through, outward } = made.named_surface(&front).unwrap() else {
            panic!("the front is flat");
        };
        assert_near(through.x, 20.0 + by, 1e-9);
        assert_eq!(outward.vector(), X);
        assert!(matches!(
            made.named_surface(&wall).unwrap(),
            Surface::Cylinder { radius: 2.0, .. }
        ));
        assert_near(area_of(&made, &wall) / area_of(&part, &wall), longer, 1e-9);
        assert_eq!(
            triangles_of(&made, &wall).len(),
            triangles_of(&part, &wall).len()
        );
        let anew = made.with_new_faces_named("new", &part).unwrap_err();
        assert_eq!(anew.kind, FaceNameErrorKind::NotAnEdit);
        let named = area_of(&made, &feature("block")) + area_of(&made, &feature("bore"));
        assert_near(named, made.area(), 1e-9);
    }
}

#[test]
fn a_stretch_keeps_flush_neighbors_apart() {
    let flat = v3(20.0, 20.0, 5.0);
    let part = named_box("left", flat, ORIGIN)
        .union(&named_box("right", flat, v3(19.0, 0.0, 0.0)))
        .unwrap();
    let (left, right) = (feature("left").end(), feature("right").end());
    let longer = part.stretched(side_at(5.0), 10.0).unwrap();
    assert_near(area_of(&longer, &left), 600.0, 1e-9);
    assert_near(area_of(&longer, &right), 380.0, 1e-9);
    // along the border, both get longer
    let across = Plane::named(PlaneName::Zx, 8.0).unwrap();
    let wider = part.stretched(across, 10.0).unwrap();
    assert_near(area_of(&wider, &left), 600.0, 1e-9);
    assert_near(area_of(&wider, &right), 570.0, 1e-9);
    // a slab with all of the left box takes its top away
    let rest = part.stretched(side_at(25.0), -24.0).unwrap();
    assert_near(area_of(&rest, &left), 20.0, 1e-9);
    // and when the line between them is gone, nothing tells whether it did
    let gone = FaceNameErrorKind::Joined {
        with: vec!["right".into()],
    };
    let one = part.with_flush_faces_joined();
    let joined = one.stretched(side_at(25.0), -24.0).unwrap();
    assert_eq!(joined.named_surface(&left).unwrap_err().kind, gone);
    // a cut took it away before, and a stretch does not bring it back
    let cut_off = one
        .cut(&box_at(v3(22.0, 30.0, 10.0), v3(-1.0, -5.0, -2.0)))
        .unwrap();
    let grown = cut_off.stretched(side_at(30.0), 40.0).unwrap();
    assert_eq!(grown.named_surface(&left).unwrap_err().kind, gone);
}

#[test]
fn a_slab_between_two_thick_ends_lets_them_touch() {
    let thick = v3(10.0, 10.0, 10.0);
    let bone = named_box("near", thick, ORIGIN)
        .union(&named_box("neck", v3(12.0, 4.0, 4.0), v3(9.0, 3.0, 3.0)))
        .unwrap()
        .union(&named_box("far", thick, v3(20.0, 0.0, 0.0)))
        .unwrap();
    let short = bone.stretched(side_at(20.0), -10.0).unwrap();
    assert_sound(&short);
    assert_eq!(short.shell_count(), 1);
    assert_near(short.volume(), 2000.0, 1e-9);
    assert!(is_gone(&short, &feature("neck").end()));
    assert_near(area_of(&short, &feature("near").end()), 100.0, 1e-9);
    assert_near(area_of(&short, &feature("far").end()), 100.0, 1e-9);
    // a plane between two bodies cuts nothing
    let small = v3(5.0, 5.0, 5.0);
    let apart = box_at(small, ORIGIN)
        .union(&box_at(small, v3(10.0, 0.0, 0.0)))
        .unwrap();
    let missed = StretchErrorKind::Missed;
    for by in [3.0, -1.0, -2.0] {
        assert_eq!(kind_of(apart.stretched(side_at(7.0), by)), missed);
    }
    // nor does one whose slab is all of the air between them
    assert_eq!(kind_of(apart.stretched(side_at(10.0), -5.0)), missed);
    assert_eq!(kind_of(bone.stretched(side_at(31.0), 3.0)), missed);
    assert_eq!(kind_of(bone.stretched(side_at(5.0), -6.0)), missed);
    let long = bone.stretched(side_at(15.0), 5.0).unwrap();
    assert_near(long.volume(), 2160.0 + 80.0, 1e-9);
    assert_near(area_of(&long, &feature("neck").end()), 60.0, 1e-9);
}

#[test]
fn one_face_moves_with_the_rounds_at_its_end() {
    let part = rounded_block();
    let end = end_at(&part, 20.0);
    let round = feature("part").side(3, 8);
    for by in [-0.15, -1.0, -14.0, 5.0] {
        let made = part.stretched_at(&end, by).unwrap();
        let b = made.bounds();
        assert_near(b.low.x, 0.0, 1e-9);
        assert_near(b.high.x, 20.0 + by, 1e-9);
        assert_near(made.volume(), part.volume() + 18.0 * 4.0 * by, 1e-6);
        assert_sound(&made);
        // at -14 the rounds meet, and the two walls between them are gone
        let is_short = by == -14.0;
        assert_eq!(made.triangle_count() == part.triangle_count(), !is_short);
        assert_eq!(made.face_count(), part.face_count());
        assert_eq!(is_gone(&made, &feature("part").side(0, 8)), is_short);
        // the rounds have moved and still have their radius
        let Surface::Cylinder { axis, radius, .. } = made.named_surface(&round).unwrap() else {
            panic!("the round is a cylinder");
        };
        assert_eq!(radius, 3.0);
        assert_near(axis.through.x, 17.0 + by, 1e-9);
    }
    // between the rounds there are 14 mm
    let e = part.stretched_at(&end, -14.1).unwrap_err();
    let StretchErrorKind::TooLarge { most } = e.kind else {
        panic!("{e}");
    };
    assert_near(most, 14.0, 1e-9);
    assert_near(e.place.unwrap().x, 20.0, 1e-9);
    assert!(part.stretched_at(&end, -most).is_ok());
    let round = part.choose_named(&round).unwrap();
    let not_flat = part.stretched_at(&round, 1.0);
    assert_eq!(kind_of(not_flat), StretchErrorKind::NotFlat);
    for by in [0.0, f64::NAN, 1e-5, 2e6, f64::INFINITY] {
        let bad = kind_of(part.stretched_at(&end, by));
        assert_eq!(bad, StretchErrorKind::BadSize, "{by}");
    }
    let other = end_at(&box_at(v3(20.0, 18.0, 4.0), ORIGIN), 20.0);
    assert_eq!(
        kind_of(part.stretched_at(&other, 1.0)),
        StretchErrorKind::Shape(ShapeErrorKind::WrongSolid)
    );
}

#[test]
fn the_first_facets_of_a_fine_round_are_not_straight() {
    // facets of 0.4 degrees, 2 thousandths of a millimeter wide, on 19.4 mm of straight wall
    let outline = Loop::rounded_rectangle(20.0, 18.0, 0.3, RectanglePosition::default()).unwrap();
    let part = raised(outline, 4.0, Tolerance::new(0.002, 0.4).unwrap());
    let part = part.named("part").unwrap();
    let end = part.choose_named(&feature("part").side(2, 8)).unwrap();
    assert!(is_too_large(part.stretched_at(&end, -19.401)));
    for by in [5.0, -5.0] {
        let e = part.stretched(side_at(9.701), by).unwrap_err();
        assert_eq!(e.kind, StretchErrorKind::NotStraight);
        assert_near(e.place.unwrap().x, 9.7, 0.01);
    }
    let made = part.stretched_at(&end, -19.4).unwrap();
    assert_near(made.bounds().size().x, 0.6, 1e-9);
    for side in [1, 3, 5, 7] {
        let round = feature("part").side(side, 8);
        assert_near(area_of(&made, &round), area_of(&part, &round), 1e-9);
    }
}

#[test]
fn a_straight_piece_beside_a_wall_that_leans_a_little() {
    // from a mesh both walls at y = 1 are one face, and its plane leans more than the straight one
    let outline = [
        (0.0, 0.0),
        (20.09, 0.0),
        (20.09, 1.004),
        (0.09, 1.0),
        (0.0, 1.0),
    ];
    let outline = Loop::polygon(&outline.map(|(x, y)| v2(x, y))).unwrap();
    let part = raised(outline, 10.0, Tolerance::STANDARD);
    let from_mesh = part.to_mesh().to_solid().unwrap();
    for s in [&part, &from_mesh] {
        let made = s.stretched(side_at(0.04), 5.0).unwrap();
        assert_near(made.bounds().size().x, 25.09, 1e-9);
        assert_near(made.volume(), part.volume() + 50.0, 1e-6);
        let leans = kind_of(s.stretched(side_at(10.0), 5.0));
        assert_eq!(leans, StretchErrorKind::NotStraight);
    }
}

#[test]
fn a_slab_that_ends_on_a_step_keeps_the_walls_there() {
    // two flush walls at x = 3 look back, and one of a lower block at x = 8 looks ahead
    let part = named_box("plate", v3(10.0, 7.0, 2.0), ORIGIN)
        .union(&named_box("left", v3(7.0, 4.0, 8.0), v3(3.0, 0.0, 0.0)))
        .unwrap()
        .union(&named_box("right", v3(7.0, 3.0, 8.0), v3(3.0, 4.0, 0.0)))
        .unwrap();
    for way in [Affine::shift(ORIGIN), slant(), Affine::turn_z(180.0)] {
        let s = moved(&part, way);
        let ahead = facing(way, v3(8.0, 0.0, 0.0), X);
        let back = facing(way, v3(3.0, 0.0, 0.0), X * -1.0);
        // from both sides: once the walls stay, once they move
        for at in [ahead, back] {
            let made = s.stretched(at, -5.0).unwrap();
            assert_sound(&made);
            assert_eq!(made.face_count(), s.face_count());
            assert!(flats_fit(&made));
            assert_near(made.volume(), 14.0 * 3.0 + 2.0 * 7.0 * 8.0, 1e-6);
            for (name, wide) in [("left", 4.0), ("right", 3.0)] {
                let wall = feature(name).side(3, 4);
                let Surface::Flat { outward, .. } = made.named_surface(&wall).unwrap() else {
                    panic!("the wall is flat");
                };
                let along = way.vector(X * -1.0);
                assert_near(outward.vector().dot(along), 1.0, 1e-9);
                assert_near(area_of(&made, &wall), 6.0 * wide, 1e-6);
            }
            let named = ["plate", "left", "right"].map(|n| area_of(&made, &feature(n)));
            assert_near(named.iter().sum(), made.area(), 1e-6);
        }
    }
}

#[test]
fn a_slab_as_thick_as_a_flange_or_a_slot_leaves_no_skin_and_no_crack() {
    let post = named_box("post", v3(10.0, 10.0, 60.0), ORIGIN);
    let wide = v3(30.0, 30.0, 10.0);
    let flange = named_box("flange", wide, v3(-10.0, -10.0, 25.0));
    // the slot goes in from one side, and its walls look at each other
    let slot = named_box("slot", v3(10.0, 20.0, 10.0), v3(4.0, -5.0, 25.0));
    let parts = [
        (post.union(&flange).unwrap(), "flange"),
        (post.cut(&slot).unwrap(), "slot"),
    ];
    for way in [Affine::shift(ORIGIN), slant()] {
        let at = facing(way, v3(0.0, 0.0, 35.0), v3(0.0, 0.0, 1.0));
        for (part, tool) in &parts {
            let made = moved(part, way).stretched(at, -10.0).unwrap();
            assert_sound(&made);
            assert_eq!((made.shell_count(), made.euler()), (1, 2));
            assert!(flats_fit(&made));
            assert_near(made.volume(), 5000.0, 1e-6);
            assert_near(made.area(), 2200.0, 1e-6);
            assert_near(area_of(&made, &feature("post")), 2200.0, 1e-6);
            assert!(is_gone(&made, &feature(tool)));
        }
    }
}

#[test]
fn a_pocket_that_comes_through_a_wall_opens_it() {
    // from the bottom of the pocket at x = 0.25 to the back wall at x = 0 there is a skin, for y
    // from 0.75 to 1
    let part = named_box("block", v3(7.0, 5.0, 5.0), ORIGIN)
        .union(&named_box("side", v3(3.0, 7.0, 5.0), v3(-1.0, 1.0, 0.0)))
        .unwrap()
        .cut(&named_box(
            "pocket",
            v3(9.0, 3.0, 3.0),
            v3(0.25, 0.75, 1.25),
        ))
        .unwrap();
    for way in [Affine::shift(ORIGIN), slant()] {
        let at = facing(way, v3(0.25, 0.0, 0.0), X);
        let made = moved(&part, way).stretched(at, -0.25).unwrap();
        assert_sound(&made);
        assert!(flats_fit(&made));
        // 35 mm3 behind the slab, and in front the block and the side without the pocket
        let wanted = 35.0 + 6.75 * 25.0 + 1.75 * 15.0 - 6.75 * 9.0;
        assert_near(made.volume(), wanted, 1e-6);
        // the back wall is 1 mm wide, with an opening of 0.25 x 3 mm. The pocket has the rest of its
        // bottom
        let area = |name| area_of(&made, &feature(name).side(3, 4));
        assert_near(area("block"), 5.0 - 0.75, 1e-6);
        assert_near(area("pocket"), 9.0 - 0.75, 1e-6);
    }
}

#[test]
fn the_flat_end_of_a_slanted_part_from_a_file_moves() {
    let whole = v3(120.0, 60.0, 8.0);
    let mut part = box_at(whole, ORIGIN);
    for i in 0..9 {
        let at = v3(110.0, 5.0 + 6.0 * f64::from(i), 4.0);
        part = part.cut(&rod(1.5, 20.0, at, Direction::X)).unwrap();
    }
    // the holes are 10 mm deep
    let size = 60.0 * 8.0 - (120.0 * 60.0 * 8.0 - part.volume()) / 10.0;
    let way = Affine::turn_x(37.0)
        .then(Affine::turn_y(25.0))
        .then(Affine::shift(v3(140.0, -97.0, 53.0)));
    let turned = moved(&part, way).to_mesh();
    // a file keeps 32 bits of each number, which turns the thin triangles between the holes
    #[expect(clippy::cast_possible_truncation, reason = "as a file does")]
    let short = |x: f64| f64::from(x as f32);
    let points = turned.points().iter();
    let points = points.map(|p| v3(short(p.x), short(p.y), short(p.z)));
    let row = |c: PointId| u32::try_from(c.row()).unwrap();
    let triangles = turned.triangles().iter().map(|t| t.map(row));
    let read = Mesh::new(points.collect(), triangles.collect()).unwrap();
    let read = read.to_solid().unwrap();
    let ahead = way.vector(X);
    let end = way.point(whole).dot(ahead);
    let is_on = |p: &V3| (p.dot(ahead) - end).abs() < 1e-3;
    let on: Vec<Triangle> = read
        .triangles()
        .filter(|&t| read.triangle(t).iter().all(is_on))
        .collect();
    let end = read.choose_faces(&on).unwrap();
    let plane = read.sketch_plane(Some(&end)).unwrap();
    let off = plane.normal().vector() - ahead;
    assert!(off.len() < 1e-5, "{off:?}");
    for by in [100.0, -5.0] {
        let made = read.stretched_at(&end, by).unwrap();
        assert_near(made.volume(), read.volume() + size * by, 0.05);
    }
}

#[test]
fn a_face_on_a_slanted_part_keeps_material_behind_it() {
    let bar = named_box("post", v3(10.0, 10.0, 60.0), ORIGIN);
    let flange = named_box("flange", v3(30.0, 30.0, 10.0), v3(-10.0, -10.0, 25.0));
    let part = bar.union(&flange).unwrap();
    for degrees in [0.0, 71.0, 33.0, 200.0] {
        let way = Affine::turn_y(degrees);
        let (post, plain) = (moved(&part, way), moved(&bar, way));
        let top = post.choose_named(&feature("flange").end()).unwrap();
        for by in [-10.0, -9.99999, -12.0] {
            assert!(is_too_large(post.stretched_at(&top, by)), "{by}");
        }
        let thin = post.stretched_at(&top, -9.0).unwrap();
        assert_near(thin.volume(), 100.0 * 51.0 + 800.0, 1e-6);
        let end = plain.choose_named(&feature("post").end()).unwrap();
        for by in [-60.0, -59.99999, -70.0] {
            assert!(is_too_large(plain.stretched_at(&end, by)), "{by}");
        }
        // what the error names can go away, and leaves a skin that is still there
        for (part, face) in [(&post, &top), (&plain, &end)] {
            let e = part.stretched_at(face, -100.0).unwrap_err();
            let StretchErrorKind::TooLarge { most } = e.kind else {
                panic!("{e}");
            };
            assert!(part.stretched_at(face, -most).is_ok(), "{most}");
        }
    }
}

#[test]
fn holes_behind_a_moved_face_stay_however_close_they_are() {
    let through = |radius, x| rod(radius, 8.0, v3(x, 9.0, -2.0), Direction::Z);
    let part = named_box("plate", v3(20.0, 18.0, 4.0), ORIGIN)
        .cut(&through(2.0, 5.0).named("first").unwrap())
        .unwrap()
        .cut(&through(1.0, 18.5).named("second").unwrap())
        .unwrap();
    let end = end_at(&part, 20.0);
    for by in [-0.25, 9.0] {
        let made = part.stretched_at(&end, by).unwrap();
        for (name, x) in [("first", 5.0), ("second", 18.5)] {
            let wall = made.named_surface(&feature(name).side(0, 1)).unwrap();
            let Surface::Cylinder { axis, .. } = wall else {
                panic!("the hole is round");
            };
            assert_near(axis.through.x, x, 1e-12);
        }
    }
    // half a millimeter is all there is before the second one
    assert!(is_too_large(part.stretched_at(&end, -0.6)));
    let bar = box_at(v3(10.0, 4.0, 4.0), ORIGIN);
    let end = end_at(&bar, 10.0);
    for by in [-10.0, -12.0] {
        assert!(is_too_large(bar.stretched_at(&end, by)));
    }
    let short = bar.stretched_at(&end, -9.9).unwrap();
    assert_near(short.volume(), 1.6, 1e-9);
}

#[test]
fn a_face_with_a_pocket_right_behind_it_cannot_go_back() {
    let bar = box_at(v3(10.0, 10.0, 10.0), ORIGIN);
    for (skin, has_room) in [(5e-5, false), (7e-5, false), (1e-3, true)] {
        let pocket = box_at(v3(2.0, 4.0, 4.0), v3(8.0 - skin, 3.0, 3.0));
        let part = bar.cut(&pocket).unwrap();
        let end = end_at(&part, 10.0);
        let refused = part.stretched_at(&end, -1.0).unwrap_err();
        assert!(refused.place.is_some());
        let StretchErrorKind::TooLarge { most } = refused.kind else {
            assert_eq!(refused.kind, StretchErrorKind::NotStraight);
            assert!(!has_room);
            continue;
        };
        assert!(has_room);
        // what the refusal says is possible
        let made = part.stretched_at(&end, -most).unwrap();
        assert_near(made.bounds().high.x, 10.0 - most, 1e-9);
    }
}

#[test]
fn a_part_that_is_straight_to_its_back_keeps_material_there() {
    let lip = |room: f64| {
        let outline = [
            v2(0.0, 0.0),
            v2(room, 0.0),
            v2(room + 2.0, 2.0),
            v2(room + 2.0, 8.0),
            v2(room, 10.0),
            v2(0.0, 10.0),
        ];
        raised(Loop::polygon(&outline).unwrap(), 5.0, Tolerance::STANDARD)
    };
    let part = lip(8.0);
    let end = end_at(&part, 10.0);
    for by in [-9.0, -8.0] {
        let refused = part.stretched_at(&end, by).unwrap_err();
        assert!(refused.place.is_some());
        let StretchErrorKind::TooLarge { most } = refused.kind else {
            panic!("{refused}");
        };
        assert_near(most, 8.0, 1e-4);
        let made = part.stretched_at(&end, -most).unwrap();
        assert_near(made.bounds().size().x, 10.0 - most, 1e-9);
    }
    // the same with a bar behind the straight piece, which stays
    let bar = box_at(v3(3.0, 20.0, 5.0), v3(-3.0, -5.0, 0.0));
    let held = part.union(&bar).unwrap();
    let made = held.stretched_at(&end_at(&held, 10.0), -8.0).unwrap();
    assert_near(made.volume(), 300.0 + 80.0, 1e-3);
    let thin = lip(5e-5);
    let end = end_at(&thin, 2.0);
    let refused = thin.stretched_at(&end, -1.0).unwrap_err();
    assert_eq!(refused.kind, StretchErrorKind::NotStraight);
    assert!(refused.place.is_some());
}

#[test]
fn a_face_on_a_slanted_part_moves_along_its_normal() {
    let part = rounded_block();
    for way in [Affine::turn_z(33.0), slant()] {
        let leaning = moved(&part, way);
        let end = leaning.choose_named(&feature("part").side(2, 8)).unwrap();
        for by in [-2.0, 3.0] {
            let made = leaning.stretched_at(&end, by).unwrap();
            assert_near(made.volume(), part.volume() + 72.0 * by, 1e-5);
            assert_eq!(made.triangle_count(), part.triangle_count());
            assert_sound(&made);
            assert_near(area_of(&made, &feature("part")), made.area(), 1e-6);
        }
    }
}

#[test]
fn a_cut_after_a_stretch_gives_the_same_part_as_if_nobody_had_cleaned_it_before() {
    let part = box_at(v3(40.0, 20.0, 10.0), ORIGIN)
        .cut(&rod(3.0, 20.0, v3(30.0, 10.0, -5.0), Direction::Z))
        .unwrap();
    assert!(part.is_at_rest());
    for by in [7.0, -7.0] {
        let made = part.stretched(side_at(20.0), by).unwrap();
        // the tool ends on the walls that moved
        let tool = box_at(v3(10.0, 20.0, 4.0), v3(15.0, 0.0, 6.0));
        let once = made.cut(&tool).unwrap();
        // a move forgets that the part was cleaned, also one that goes nowhere
        let forgotten = moved(&made, Affine::shift(ORIGIN));
        assert!(!forgotten.is_at_rest());
        assert!(once.is_same_as(&forgotten.cut(&tool).unwrap()));
    }
}

#[test]
fn a_part_from_a_grid_keeps_the_error_of_its_faces() {
    let bar = box_at(v3(30.0, 6.0, 6.0), ORIGIN);
    let ball = rod(5.0, 6.0, v3(30.0, 3.0, 0.0), Direction::Z);
    let grown = ball
        .voxel_offset(1.0, bloodcad_kernel::Sampling::STANDARD)
        .unwrap();
    let part = bar.union(&grown).unwrap();
    let error = part.most_grid_error();
    assert!(error > 0.0);
    for by in [5.0, -5.0] {
        let made = part.stretched(side_at(12.0), by).unwrap();
        assert_eq!(made.most_grid_error(), error);
        // the bar is as exact as it was
        let exact = used(&made)
            .into_iter()
            .filter(|&f| made.grid_error(f) == 0.0);
        assert_eq!(exact.count(), 5);
    }
}

#[test]
fn a_slab_comes_out_of_parts_at_any_angle_in_one_piece() {
    let plate = box_at(v3(30.0, 20.0, 5.0), ORIGIN);
    let hole = rod(3.0, 9.0, v3(15.0, 10.0, -2.0), Direction::Z);
    let holed = plate.cut(&hole).unwrap();
    let mut ways: Vec<Affine> = (1..30)
        .map(|i| Affine::turn_z(3.0 * f64::from(i)))
        .collect();
    ways.push(Affine::turn_x(33.0).then(Affine::turn_z(17.0)));
    let leaning = Affine::turn_y(71.0).then(Affine::turn_x(-12.0));
    ways.push(leaning.then(Affine::shift(v3(40.0, -7.0, 3.0))));
    for way in ways {
        let along = Direction::new(way.x).unwrap();
        let at = Plane::facing(way.point(v3(9.0, 4.0, 1.0)), along).unwrap();
        let shorter = plate.moved(way).unwrap().stretched(at, -4.0).unwrap();
        assert_eq!((shorter.shell_count(), shorter.euler()), (1, 2));
        assert_near(shorter.volume(), 26.0 * 100.0, 1e-4);
        let open = holed.moved(way).unwrap().stretched(at, -4.0).unwrap();
        assert_eq!((open.shell_count(), open.euler()), (1, 0));
        assert_near(open.volume(), holed.volume() - 400.0, 1e-4);
    }
}

#[test]
fn a_thin_wall_that_is_left_behind_the_slab_moves_no_corner() {
    // a bar as wide as given around y = 0, with a slot from x to x, down to a height
    let slotted = |[l, w, h]: [f64; 3], slots: &[[f64; 3]]| {
        let bar = box_at(v3(l, w, h), v3(0.0, -w / 2.0, 0.0));
        slots.iter().fold(bar, |bar, &[from, to, floor]| {
            let slot = box_at(v3(to - from, 2.0 * w, 2.0 * h), v3(from, -w, floor));
            bar.cut(&slot).unwrap()
        })
    };
    let bars = [
        slotted(
            [110.49774328100919, 24.405803189997116, 2.1215682896619845],
            &[
                [91.02357598790387, 107.18281098257891, 1.5147388849770131],
                [102.2611652738028, 102.58413569889711, 1.1772881729457856],
            ],
        ),
        slotted(
            [161.6801038519061, 29.47147855312633, 2.5471963377845546],
            &[[142.32570032244428, 156.8297007363489, 1.2357966932492932]],
        ),
        // the round wall of a hole
        slotted(
            [18.80596497058778, 52.80141390948041, 3.871418755753155],
            &[],
        )
        .cut(&rod(
            2.2662837187907443,
            12.0,
            v3(5.941415748969634, 13.655466214494554, -4.0),
            Direction::Z,
        ))
        .unwrap(),
    ];
    for bar in bars {
        let long = bar.bounds().high.x;
        let end = end_at(&bar, long);
        let refused = bar.stretched_at(&end, -0.99 * long).unwrap_err();
        let StretchErrorKind::TooLarge { most } = refused.kind else {
            panic!("{refused}");
        };
        for less in [0.0, 5e-5, 1e-4, 1e-3] {
            let by = most - less;
            let made = bar.stretched_at(&end, -by).unwrap();
            let size = bar.bounds().size();
            assert_near(made.volume(), bar.volume() - by * size.y * size.z, 1e-8);
        }
    }
}

#[test]
fn a_straight_middle_gets_longer_and_shorter() {
    let foot = box_at(v3(10.0, 4.0, 2.0), ORIGIN);
    let ell = foot.union(&box_at(v3(3.0, 4.0, 8.0), ORIGIN)).unwrap();
    assert_near(ell.volume(), 152.0, 1e-9);
    // the last two take the slab away up to the step, on either side of it
    let kept = [
        (6.0, 5.0, 192.0, 15.0),
        (8.0, -3.0, 128.0, 7.0),
        (8.0, -5.0, 112.0, 5.0),
        (3.0, -2.0, 88.0, 8.0),
    ];
    for (at, by, volume, high) in kept {
        let made = ell.stretched(side_at(at), by).unwrap();
        assert_sound(&made);
        assert_near(made.volume(), volume, 1e-9);
        assert_near(made.bounds().low.x, 0.0, 1e-12);
        assert_near(made.bounds().high.x, high, 1e-9);
    }
    // a slab that holds the step is not straight, and neither is a gap right at it
    for (at, by) in [(8.0, -6.0), (3.0, 2.0)] {
        let refused = kind_of(ell.stretched(side_at(at), by));
        assert_eq!(refused, StretchErrorKind::NotStraight, "{by} at {at}");
    }
    let missed = kind_of(ell.stretched(side_at(80.0), 2.0));
    assert_eq!(missed, StretchErrorKind::Missed);
}

#[test]
fn walls_that_lean_are_not_stretched() {
    let level = |z| Plane::named(PlaneName::Xy, z).unwrap();
    let tip = cone(5.0, 1.0, 8.0, RoundOptions::default()).unwrap();
    // every level of a leaning block has the same area
    let square = Loop::rectangle(10.0, 10.0, RectanglePosition::default()).unwrap();
    let sheet = Drawing::from(Profile::new(square).unwrap()).on(level(0.0));
    let leaning = sheet
        .extrude_by(v3(5.0, 0.0, 10.0), Tolerance::STANDARD)
        .unwrap();
    for (s, at, by) in [
        (&tip, 4.0, 2.0),
        (&leaning, 5.0, 2.0),
        (&leaning, 5.0, -2.0),
    ] {
        let refused = kind_of(s.stretched(level(at), by));
        assert_eq!(refused, StretchErrorKind::NotStraight, "{by} at {at}");
    }
}
