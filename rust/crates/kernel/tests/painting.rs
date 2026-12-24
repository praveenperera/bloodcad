//! Colors, tags and notes on the faces of a solid

use std::f64::consts::PI;

use bloodcad_kernel::{
    Affine, Axis, BoxPosition, ChosenFaces, Color, Direction, END_FACE, Face, FaceFinder, FaceName,
    FaceNumber, Id, Mesh, ORIGIN, PaintError, Painted, Plane, PlaneName, RingOptions, RoundOptions,
    ShapeErrorKind, Solid, Topology, Triangle, V3, block, closest_on_triangle, cylinder, sphere,
    v3,
};

const fn color(red: u8, green: u8, blue: u8) -> Color {
    Color { red, green, blue }
}

const RED: Color = color(255, 0, 0);
const BLUE: Color = color(0, 0, 255);
const GREEN: Color = color(0, 128, 0);

fn stood(x: f64, y: f64, z: f64, at: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Corner(at)).unwrap()
}

fn around(x: f64, y: f64, z: f64, at: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(at)).unwrap()
}

/// A block whose three sizes tell its faces apart
fn brick() -> Solid {
    stood(2.0, 3.0, 4.0, ORIGIN)
}

fn drill(radius: f64, height: f64) -> Solid {
    let options = RoundOptions {
        centered: true,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

fn only<'t>(t: &'t Topology<'_>, finder: &FaceFinder) -> &'t Face {
    t.find_face(finder).unwrap()
}

fn toward(way: Direction) -> FaceFinder {
    FaceFinder::new().facing(way, 0.0)
}

fn facing(s: &Solid, way: Direction) -> ChosenFaces {
    only(&s.topology().unwrap(), &toward(way)).chosen()
}

fn bore() -> FaceFinder {
    FaceFinder::new().cylinder()
}

/// The area that shows a color
fn area_in(p: &Painted, color: Option<Color>) -> f64 {
    assert!(p.solid().to_mesh().to_solid().is_ok(), "not closed");
    let shown = p.triangle_colors();
    let own = shown.numbered().filter(|&(_, &c)| c == color);
    own.map(|(t, _)| p.solid().normal(t).len() / 2.0).sum()
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

fn distance(s: &Solid, p: V3) -> f64 {
    let far = |t| (closest_on_triangle(p, t) - p).len();
    s.places().map(far).fold(f64::INFINITY, f64::min)
}

fn middle([a, b, c]: [V3; 3]) -> V3 {
    (a + b + c) * (1.0 / 3.0)
}

fn names(p: &Painted, f: &Face) -> Vec<String> {
    let own = p.face_tags(f).unwrap();
    own.iter().map(ToString::to_string).collect()
}

#[test]
fn colors_are_read_and_written_as_hex() {
    let read = |text: &str| text.parse::<Color>();
    assert_eq!(read("#ff8000"), Ok(color(255, 128, 0)));
    assert_eq!(read("#F80"), Ok(color(255, 136, 0)));
    assert_eq!(read("#0a0B0c").unwrap().to_string(), "#0A0B0C");
    let shares = Color::from_shares([1.0, 0.5, 0.0]).unwrap();
    assert_eq!(shares.to_string(), "#FF8000");
    for bad in [
        "", "ff8000", "#ff80", "#gg0000", "#ff800", "#ff80000", "#é00", "#+10",
    ] {
        assert_eq!(read(bad), Err(PaintError::BadColor), "{bad}");
    }
    for bad in [1.1, -0.1, f64::NAN] {
        let shares = Color::from_shares([bad, 0.0, 0.0]);
        assert_eq!(shares, Err(PaintError::BadColor), "{bad}");
    }
}

#[test]
fn tags_are_names_and_names_are_tags() {
    let plate = stood(20.0, 20.0, 5.0, ORIGIN).named("plate").unwrap();
    let whole = FaceName::feature("plate");
    let top = plate.choose_named(&whole.end()).unwrap();
    let low = plate.choose_named(&whole.start()).unwrap();
    let p = plate.painted().with_tag(&top, "grip").unwrap();
    let p = p.with_face_color(&top, RED).unwrap();
    // a tag can grow, and a tag that is there changes nothing
    let more = p.with_tag(&low, "grip").unwrap();
    let more = more.with_tag(&top, "grip").unwrap();
    let options = RoundOptions {
        at: v3(10.0, 10.0, -1.0),
        ..RoundOptions::default()
    };
    let hole = cylinder(3.0, 10.0, options).unwrap().named("bore").unwrap();
    let cut = more.cut(&hole.painted()).unwrap();
    let s = cut.solid();
    let all: Vec<String> = s.face_names().iter().map(ToString::to_string).collect();
    assert_eq!(all, ["bore", "grip", "plate"]);
    let t = s.topology().unwrap();
    let end = t.named_face(&whole.end()).unwrap();
    assert_eq!(names(&cut, end), ["grip", "plate"]);
    assert_eq!(cut.face_color(end), Ok(Some(RED)));
    let start = t.named_face(&whole.start()).unwrap();
    assert_eq!(cut.face_color(start), Ok(None));
    let tagged = cut.faces_tagged("grip").unwrap();
    let named = s.choose_named(&FaceName::feature("grip")).unwrap();
    let found = tagged.triangles_on(s).unwrap();
    assert_eq!(found, named.triangles_on(s).unwrap());
    let area: f64 = found.iter().map(|&t| s.normal(t).len() / 2.0).sum();
    assert_near(area, 2.0 * (400.0 - 9.0 * PI), 0.2);
    assert_eq!(cut.unsure_area(), 0.0);
    let nobody = cut.faces_tagged("nobody").unwrap_err();
    assert_eq!(nobody, PaintError::NotFound);
}

#[test]
fn a_move_and_a_mirror_keep_colors_and_tags_on_their_faces() {
    let s = brick();
    let p = s.painted().with_color(BLUE);
    let p = p.with_face_color(&facing(&s, Direction::Z), RED).unwrap();
    let p = p.with_tag(&facing(&s, Direction::X), "side").unwrap();
    assert_near(area_in(&p, Some(RED)), 6.0, 1e-12);
    assert_near(area_in(&p, Some(BLUE)), 46.0, 1e-12);
    let level = Plane::named(PlaneName::Xy, 0.0).unwrap();
    let flip = Affine::mirror(level).then(Affine::shift(v3(9.0, 0.0, 0.0)));
    let flipped = p.moved(flip).unwrap();
    let t = flipped.solid().topology().unwrap();
    let bottom = only(&t, &toward(Direction::Z.reversed()));
    assert_eq!(flipped.face_color(bottom), Ok(Some(RED)));
    assert_near(bottom.center().z, -4.0, 1e-12);
    let top = only(&t, &toward(Direction::Z));
    assert_eq!(flipped.face_color(top), Ok(None));
    assert_eq!(flipped.color(), Some(BLUE));
    let side = flipped.faces_tagged("side").unwrap();
    assert_eq!(side.triangles_on(flipped.solid()).unwrap().len(), 2);
    assert_eq!(names(&flipped, only(&t, &toward(Direction::X))), ["side"]);
    // the old value stays as it was
    assert_eq!(area_in(&s.painted(), None), s.area());
    assert_near(p.solid().bounds().high.z, 4.0, 1e-12);
}

#[test]
fn a_drilled_hole_shows_the_color_of_the_drill() {
    let plate = around(20.0, 20.0, 5.0, ORIGIN);
    let drill = drill(3.0, 10.0);
    let wall = {
        let cut = plate.cut(&drill).unwrap();
        only(&cut.topology().unwrap(), &bore()).area()
    };
    let red = plate.painted().with_color(RED);
    let green = drill.painted().with_color(GREEN);
    let colored = red.cut(&green).unwrap();
    assert_near(area_in(&colored, Some(GREEN)), wall, 1e-9);
    let rest = colored.solid().area() - wall;
    assert_near(area_in(&colored, Some(RED)), rest, 1e-9);
    // a drill without a color leaves the color of the part
    let plain = red.cut(&drill.painted()).unwrap();
    assert_near(area_in(&plain, Some(RED)), plain.solid().area(), 1e-9);
    // tagged on the drill, found on the part
    let round = only(&drill.topology().unwrap(), &bore()).chosen();
    let tool = drill.painted();
    let tool = tool.with_tag(&facing(&drill, Direction::Z), "tip").unwrap();
    let tool = tool.with_tag(&round, "bore").unwrap();
    let tagged = red.cut(&tool).unwrap();
    let t = tagged.solid().topology().unwrap();
    let found = tagged.faces_tagged("bore").unwrap();
    let found = found.triangles_on(tagged.solid()).unwrap();
    assert_eq!(found, only(&t, &bore()).triangles());
    let tip = tagged.faces_tagged("tip").unwrap_err();
    assert_eq!(tip, PaintError::NotFound);
}

#[test]
fn flush_parts_keep_the_border_between_their_colors() {
    // three blocks side by side, so all long sides lie in one plane
    let around = Axis {
        through: ORIGIN,
        direction: Direction::new(v3(1.0, 1.0, 2.0)).unwrap(),
    };
    for turn in [Affine::shift(ORIGIN), Affine::turn(31.0, around)] {
        let part = |x: f64, at: f64| stood(x, 8.0, 2.0, v3(at, 0.0, 0.0)).painted();
        let a = part(10.0, 0.0).with_color(RED).moved(turn).unwrap();
        let b = part(5.0, 10.0).with_color(BLUE).moved(turn).unwrap();
        let c = part(0.4, 15.0).moved(turn).unwrap();
        let all = a.union(&b).unwrap().union(&c).unwrap();
        assert_near(all.solid().volume(), 15.4 * 16.0, 1e-6);
        assert_eq!(all.solid().self_crossing(), Ok(None));
        assert_near(area_in(&all, Some(BLUE)), 5.0 * 20.0, 1e-5);
        // the last part has no color and shows that of the whole
        let red = 10.0 * 20.0 + 16.0 + 0.4 * 20.0 + 16.0;
        assert_near(area_in(&all, Some(RED)), red, 1e-5);
        let t = all.solid().topology().unwrap();
        assert_eq!(t.faces().len(), 6);
        let up = Direction::new(turn.vector(v3(0.0, 0.0, 1.0))).unwrap();
        let top = only(&t, &FaceFinder::new().facing(up, 0.01));
        assert_eq!(all.face_color(top), Err(PaintError::Several));
    }
}

#[test]
fn where_flush_faces_lie_on_each_other_the_first_part_shows() {
    let low = stood(4.0, 4.0, 2.0, ORIGIN).painted().with_color(RED);
    let high = stood(2.0, 2.0, 2.0, ORIGIN).painted().with_color(BLUE);
    let both = low.union(&high).unwrap();
    assert_eq!(area_in(&both, Some(BLUE)), 0.0);
    assert_near(area_in(&both, Some(RED)), 64.0, 1e-9);
    let common = low.intersect(&high).unwrap();
    assert_near(area_in(&common, Some(RED)), 16.0, 1e-9);
    assert_near(area_in(&common, Some(BLUE)), 8.0, 1e-9);
}

#[test]
fn colors_on_a_rounded_part_survive_a_hard_cut() {
    let ball = sphere(8.0, RingOptions::default()).unwrap();
    let slot = around(20.0, 1.0, 20.0, v3(0.0, 0.0, 6.0));
    let p = ball.painted().with_color(RED);
    let p = p.cut(&slot.painted().with_color(GREEN)).unwrap();
    let plain = ball.cut(&slot).unwrap();
    assert_near(p.solid().volume(), plain.volume(), 1e-3);
    // what is green lies on the slot, what is red on the ball
    let mut seen = [0, 0];
    for (t, &shown) in p.triangle_colors().numbered() {
        let m = middle(p.solid().triangle(t));
        if shown == Some(RED) {
            seen[0] += 1;
            assert!(distance(&ball, m) < 1e-4);
        } else {
            seen[1] += 1;
            assert_eq!(shown, Some(GREEN));
            assert!((m.y.abs() - 0.5).abs() < 1e-4 || (m.z + 4.0).abs() < 1e-4);
        }
    }
    assert!(seen[0] > 100 && seen[1] > 10, "{seen:?}");
}

#[test]
fn tags_carry_notes() {
    let s = brick();
    let top = facing(&s, Direction::Z);
    let mut p = s.painted();
    for tag in ["lid", "a", "lid"] {
        p = p.with_tag(&top, tag).unwrap();
    }
    let p = p.with_tag_note("lid", "material", "PLA").unwrap();
    let t = s.topology().unwrap();
    assert_eq!(names(&p, only(&t, &toward(Direction::Z))), ["a", "lid"]);
    let other = p.with_tag_note("lid", "material", "TPU").unwrap();
    assert_eq!(other.tag_note("lid", "material"), Some("TPU"));
    assert_eq!(p.tag_note("lid", "material"), Some("PLA"));
    assert_eq!(p.tag_note("lid", "weight"), None);
    // the first part decides on a note that both have
    let rod = stood(1.0, 1.0, 9.0, ORIGIN).painted();
    let rod = rod.with_tag_note("lid", "material", "TPU").unwrap();
    let rod = rod.with_tag_note("rod", "size", "9").unwrap();
    let both = p.union(&rod).unwrap();
    assert_eq!(both.tag_note("lid", "material"), Some("PLA"));
    assert_eq!(both.tag_note("rod", "size"), Some("9"));
}

#[test]
fn wrong_input_is_refused() {
    let s = brick();
    let top = facing(&s, Direction::Z);
    let p = s.painted();
    let far = stood(2.0, 3.0, 4.5, ORIGIN).painted();
    let refused = [
        (far.with_face_color(&top, RED), PaintError::Foreign),
        (far.with_tag(&top, "lid"), PaintError::Foreign),
        (p.with_tag(&top, ""), PaintError::BadTag),
        (p.with_tag_note("", "a", "b"), PaintError::BadTag),
        (p.with_tag_note("a", "", "b"), PaintError::BadTag),
    ];
    for (answer, wanted) in refused {
        assert_eq!(answer.unwrap_err(), wanted);
    }
    let nothing = p.faces_colored(RED).unwrap_err();
    assert_eq!(nothing, PaintError::NotFound);
    let all = around(50.0, 50.0, 50.0, ORIGIN).painted();
    assert_eq!(p.cut(&all).unwrap_err().kind, ShapeErrorKind::Nothing);
}

#[test]
fn flush_faces_keep_their_colors_after_a_turn() {
    // two blocks that share the plane z = 2, first with exact numbers and then after a turn
    let a = stood(3.0, 3.0, 2.0, ORIGIN);
    let b = stood(3.0, 3.0, 2.0, v3(1.0, 1.0, 0.0));
    let both = |a: &Solid, b: &Solid| {
        let red = a.painted().with_color(RED);
        red.union(&b.painted().with_color(BLUE)).unwrap()
    };
    let whole = both(&a, &b);
    assert_eq!(whole.unsure_area(), 0.0);
    let around = Affine::turn_x(33.0).then(Affine::turn_y(71.0));
    let around = around.then(Affine::turn_z(12.0));
    assert_eq!(whole.moved(around).unwrap().unsure_area(), 0.0);
    let (one, other) = (a.moved(around).unwrap(), b.moved(around).unwrap());
    let turned = both(&one, &other);
    assert_near(turned.solid().volume(), 28.0, 1e-6);
    // the two turns round differently, and still no color may leave its part
    for (t, &shown) in turned.triangle_colors().numbered() {
        let own = if shown == Some(RED) { &one } else { &other };
        assert!(distance(own, middle(turned.solid().triangle(t))) <= 1e-4);
    }
    assert_eq!(turned.unsure_area(), 0.0);
}

#[test]
fn a_part_without_a_color_stays_without_one() {
    let block = around(4.0, 4.0, 4.0, ORIGIN);
    let aside = around(2.0, 2.0, 2.0, v3(9.0, 0.0, 0.0)).painted();
    let both = block.painted().union(&aside.with_color(RED)).unwrap();
    assert_near(area_in(&both, None), 96.0, 1e-9);
    assert_near(area_in(&both, Some(RED)), 24.0, 1e-9);
    assert_eq!(both.color(), None);
    let tool = drill(1.0, 9.0).painted().with_color(RED);
    let drilled = block.painted().cut(&tool).unwrap();
    let t = drilled.solid().topology().unwrap();
    let wall = only(&t, &bore());
    assert_eq!(drilled.face_color(wall), Ok(Some(RED)));
    assert_near(area_in(&drilled, Some(RED)), wall.area(), 1e-9);
    let rest = drilled.solid().area() - wall.area();
    assert_near(area_in(&drilled, None), rest, 1e-9);
}

#[test]
fn colors_per_triangle_come_back_on_the_bodies_of_a_mesh() {
    let s = brick();
    let p = s.painted().with_color(BLUE);
    let p = p.with_face_color(&facing(&s, Direction::Z), RED).unwrap();
    // a second body in one color, whose triangles come after those of the first
    let small = stood(1.0, 1.0, 1.0, v3(10.0, 0.0, 0.0));
    let places: Vec<[V3; 3]> = s.places().chain(small.places()).collect();
    let mut colors: Vec<Option<Color>> = p.triangle_colors().iter().copied().collect();
    colors.resize(places.len(), Some(GREEN));
    let mesh = || Mesh::from_places(&places).unwrap();
    let back = mesh().to_painted(&colors).unwrap();
    let whole: Vec<Option<Color>> = back.iter().map(Painted::color).collect();
    assert_eq!(whole, [None, Some(GREEN)]);
    assert_near(area_in(&back[0], Some(RED)), 6.0, 1e-12);
    assert_near(area_in(&back[0], Some(BLUE)), 46.0, 1e-12);
    assert_near(area_in(&back[1], Some(GREEN)), 6.0, 1e-12);
    let t = back[0].solid().topology().unwrap();
    let top = only(&t, &toward(Direction::Z));
    assert_eq!(back[0].face_color(top), Ok(Some(RED)));
    colors.pop();
    let short = mesh().to_painted(&colors).unwrap_err();
    assert_eq!(short.kind, ShapeErrorKind::Mismatch);
}

#[test]
fn a_mesh_with_several_colors_on_one_face_gives_a_split_face() {
    let s = brick();
    let places: Vec<[V3; 3]> = s.places().collect();
    let is_top = |t: &usize| s.normal(Triangle::new(*t)).z > 0.5;
    let top: Vec<usize> = (0..places.len()).filter(is_top).collect();
    let mut colors = vec![None; places.len()];
    colors[top[0]] = Some(RED);
    colors[top[1]] = Some(BLUE);
    let mesh = Mesh::from_places(&places).unwrap();
    let back = mesh.to_painted(&colors).unwrap();
    assert_eq!(back.len(), 1);
    let shown: Vec<Option<Color>> = back[0].triangle_colors().iter().copied().collect();
    assert_eq!(shown, colors);
    assert_eq!(back[0].solid().face_count(), 7);
    for (color, area) in [(Some(RED), 3.0), (Some(BLUE), 3.0), (None, 46.0)] {
        assert_near(area_in(&back[0], color), area, 1e-12);
    }
}

#[test]
fn colors_follow_the_face_numbers_of_the_solid() {
    let s = brick();
    let whole = s.painted();
    let whole = whole
        .with_face_color(&facing(&s, Direction::Z), RED)
        .unwrap();
    // a whole face keeps its number
    assert_eq!(whole.solid().face_count(), 6);
    assert_eq!(whole.solid().face_numbers(), s.face_numbers());
    // one of the two triangles of the lid becomes a face of its own, on the same plane
    let on_lid = |&(_, &f): &(Triangle, &FaceNumber)| f == END_FACE;
    let half = s.face_numbers().numbered().find(on_lid).unwrap().0;
    let chosen = s.choose_faces(&[half]).unwrap();
    let split = whole.with_face_color(&chosen, BLUE).unwrap();
    let fresh = split.solid().face_numbers()[half];
    assert_eq!((fresh.index(), split.solid().face_count()), (6, 7));
    let new = split.solid().surface(fresh).unwrap();
    assert!(new.is_flush_with(s.surface(END_FACE).unwrap()));
    assert_near(area_in(&split, Some(RED)), 3.0, 1e-12);
    assert_near(area_in(&split, Some(BLUE)), 3.0, 1e-12);
    // the same color again changes nothing
    let again = split.with_face_color(&chosen, BLUE).unwrap();
    assert_eq!(again.solid().face_count(), 7);
    // a Boolean moves the numbers of the second solid behind those of the first, and the colors
    // with them
    let peg = stood(1.0, 1.0, 1.0, v3(9.0, 0.0, 0.0));
    let both = peg.painted().union(&split).unwrap();
    let shown = both.triangle_colors();
    let is_blue = |t: Triangle| shown[t] == Some(BLUE);
    let mut count = 0;
    for (t, &f) in both.solid().face_numbers().numbered() {
        count += usize::from(is_blue(t));
        assert_eq!(is_blue(t), f == fresh.behind(&peg));
    }
    assert_eq!(count, 1);
    // tidying up joins the halves of the lid again, and the border goes
    let tidy = split.solid().simplified().unwrap();
    assert_eq!(tidy.triangle_count(), 12);
}

#[test]
fn a_color_on_half_a_face_changes_nothing_but_the_color() {
    let rod = cylinder(5.0, 12.0, RoundOptions::default()).unwrap();
    let slot = stood(20.0, 2.0, 5.0, v3(-10.0, -1.0, 9.0));
    let without = rod.cut(&slot).unwrap();
    for number in [END_FACE, FaceNumber::wall(0)] {
        let own = rod.face_numbers().numbered().filter(|&(_, &f)| f == number);
        let own: Vec<Triangle> = own.map(|(t, _)| t).collect();
        let half = &own[..own.len() / 2];
        let chosen = rod.choose_faces(half).unwrap();
        let p = rod.painted().with_face_color(&chosen, RED).unwrap();
        let s = p.solid();
        assert_eq!(s.volume(), rod.volume());
        // what was chosen on the bare solid still fits
        assert_eq!(chosen.triangles_on(s).unwrap(), half);
        // the part has the exact surface of its face
        let fresh = s.face_numbers()[half[0]];
        assert_eq!(fresh.index(), rod.face_count());
        let new = s.surface(fresh).unwrap();
        assert!(new.is_flush_with(rod.surface(number).unwrap()));
        assert!(new.is_flush_with(s.surface(number).unwrap()));
        let (before, now) = (rod.topology().unwrap(), s.topology().unwrap());
        assert_eq!([before.faces().len(), now.faces().len()], [3, 3]);
        assert_eq!(now.edges().len(), before.edges().len());
        let least = |s: &Solid| s.simplified().unwrap().triangle_count();
        assert_eq!(least(s), least(&rod));
        for (a, b) in now.faces().iter().zip(before.faces().iter()) {
            assert!(a.is_same(b) && a.area() == b.area());
        }
        // a cut through both parts finds the same faces and leaves the same volume with and without
        // color
        let with = p.cut(&slot.painted()).unwrap();
        assert_near(with.solid().volume(), without.volume(), 1e-9);
        let faces = |s: &Solid| s.topology().unwrap().faces().len();
        assert_eq!(faces(with.solid()), faces(&without));
    }
}

#[test]
fn a_cavity_keeps_the_colors_of_its_triangles() {
    // the triangles of the hollow come first, so the body does not have them in the order of the
    // file
    let (out, hollow) = (around(9.0, 9.0, 9.0, ORIGIN), around(2.0, 2.0, 2.0, ORIGIN));
    let turned = hollow.places().map(|[a, b, c]| [a, c, b]);
    let places: Vec<[V3; 3]> = turned.chain(out.places()).collect();
    let mut colors = vec![Some(GREEN); hollow.triangle_count()];
    colors.resize(places.len(), None);
    let mesh = Mesh::from_places(&places).unwrap();
    let back = mesh.to_painted(&colors).unwrap();
    let [body] = &back[..] else {
        panic!("{} bodies", back.len());
    };
    assert_near(area_in(body, Some(GREEN)), 24.0, 1e-12);
    assert_near(area_in(body, None), 486.0, 1e-12);
    let shown = body.triangle_colors();
    let is_green = |t: Triangle| shown[t] == Some(GREEN);
    for (t, corners) in body.solid().places().enumerate() {
        let is_inside = corners[0].x.abs() < 2.0;
        assert_eq!(is_green(Triangle::new(t)), is_inside);
    }
}

/// Two flush boxes as one with a joined top, of which only the left part has the tag
fn half_tagged() -> Solid {
    let left = stood(20.0, 20.0, 5.0, ORIGIN);
    let tagged = left.painted();
    let tagged = tagged.with_tag(&facing(&left, Direction::Z), "grip");
    let right = stood(20.0, 20.0, 5.0, v3(19.0, 0.0, 0.0));
    let both = tagged.unwrap().solid().union(&right).unwrap();
    both.with_flush_faces_joined()
}

#[test]
fn a_tag_on_a_part_of_a_face_does_not_hide_the_others() {
    let merged = half_tagged();
    let p = merged.painted();
    let nobody = p.faces_tagged("grip").unwrap_err();
    assert_eq!(nobody, PaintError::NotFound);
    let side = facing(&merged, Direction::X);
    let q = p.with_tag(&side, "grip").unwrap();
    let found = q.faces_tagged("grip").unwrap();
    let found = found.triangles_on(&merged).unwrap();
    assert_eq!(found, side.triangles_on(&merged).unwrap());
    assert!(!found.is_empty());
}

#[test]
fn a_tag_that_grows_over_a_whole_face_selects_it() {
    let merged = half_tagged();
    let top = facing(&merged, Direction::Z);
    let grown = merged.painted().with_tag(&top, "grip").unwrap();
    let found = grown.faces_tagged("grip").unwrap();
    let whole = top.triangles_on(&merged).unwrap();
    assert_eq!(found.triangles_on(&merged).unwrap().len(), whole.len());
    assert!(whole.len() >= 2);
}
