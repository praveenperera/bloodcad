//! Which surfaces make a part, and what is marked on them

use std::f64::consts::{PI, SQRT_2};

use feruscad_kernel::trig::sin;
use feruscad_kernel::{BoxPosition, V3, block as solid_block, v3};

use crate::mesh::Bend;
use crate::paint::SPOT;
use crate::part::Paint;
use crate::test_support::{
    Heap, at, ball, block, circle, corners_of, drawn, hollow, is_near, is_red,
};
use crate::{Bed, Cut, Look, Mesh, MeshError, Part, Sheet, SheetError, View};

fn refused(h: &Heap) -> MeshError {
    Part::new("part", h.mesh().unwrap()).unwrap_err()
}

#[test]
fn open_and_inverted_surfaces_are_refused_or_drawn_as_flawed() {
    let mut h = block(at(0.0, 0.0, 0.0), at(10.0, 10.0, 10.0));
    h.corners.pop();
    assert!(matches!(refused(&h), MeshError::Open { edges: 3, .. }));
    let part = Part::flawed("lid", h.mesh().unwrap());
    let sheet = Sheet::new("lid", vec![part]).with_views(vec![View::Corner, View::Under]);
    let d = sheet.draw().unwrap();
    assert_eq!(d.problems, ["lid is not closed: 3 open edges"]);
    let below = d.panes[0].top()..d.picture.height();
    let pixels = below.flat_map(|y| (0..d.picture.width()).map(move |x| (x, y)));
    let red = pixels.filter(|&(x, y)| is_red(d.picture.pixel(x, y).unwrap()));
    assert!(red.count() > 1000);
    let mut turned = block(at(0.0, 0.0, 0.0), at(10.0, 10.0, 10.0));
    turned.turn_from(0);
    let place = at(5.0, 5.0, 5.0);
    assert_eq!(refused(&turned), MeshError::InsideOut { place });
}

/// A cube of 20 and one of 10 that is inside out and touches it at a corner
fn pinched() -> Part {
    let h = block(at(0.0, 0.0, 0.0), at(20.0, 20.0, 20.0));
    let h = h.with_cavity(at(20.0, -10.0, -10.0), at(30.0, 0.0, 0.0));
    h.part("part")
}

#[test]
fn the_inner_side_of_a_surface_that_crosses_itself_is_reported() {
    // a neck of no width joins both, so that they count as one body
    for look in [Look::Solid, Look::SeeThrough] {
        let sheet = Sheet::new("inward", vec![pinched().with_look(look)]);
        let d = sheet.with_views(vec![View::Front]).draw().unwrap();
        let what = "the inner side of a surface shows, so a part is partly inside out";
        assert_eq!(d.problems, [what]);
        let c = d.color_at(0, at(25.4, 0.0, -4.6));
        assert!(i32::from(c.red) > i32::from(c.green) + 40);
    }
    // a sound part shows no inner side, whether it is see-through or not
    let round = ball(10.0, 48).part("ball").with_look(Look::SeeThrough);
    let sheet = Sheet::new("ball", vec![round]).with_views(vec![View::Front, View::Corner]);
    assert!(sheet.draw().unwrap().problems.is_empty());
}

/// A tray of 40 x 40 x 20 with walls and a floor of 5
fn tray() -> Heap {
    let mut tray = Heap::default();
    let outer = corners_of(-20.0, -20.0, 20.0, 20.0);
    let inner = corners_of(-15.0, -15.0, 15.0, 15.0);
    for (ring, z) in [(outer, 0.0), (outer, 20.0), (inner, 5.0), (inner, 20.0)] {
        tray.points.extend(ring.map(|[x, y]| at(x, y, z)));
    }
    let quads = [
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
        [9, 8, 12, 13],
        [10, 9, 13, 14],
        [11, 10, 14, 15],
        [8, 11, 15, 12],
        [4, 5, 13, 12],
        [5, 6, 14, 13],
        [6, 7, 15, 14],
        [7, 4, 12, 15],
        [3, 2, 1, 0],
        [8, 9, 10, 11],
    ];
    let halves = quads
        .into_iter()
        .flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]]);
    tray.corners.extend(halves);
    tray
}

#[test]
fn a_body_that_is_inside_out_is_refused_wherever_it_stands() {
    let volume = tray().part("tray").mesh().volume();
    assert!(is_near(
        volume,
        40.0 * 40.0 * 20.0 - 30.0 * 30.0 * 15.0,
        1e-6
    ));
    // on the floor of the tray, and beside it
    for (low, high) in [
        (at(-3.0, -3.0, 5.0), at(3.0, 3.0, 11.0)),
        (at(30.0, 0.0, 0.0), at(30.2, 0.2, 0.2)),
    ] {
        let h = tray().with_cavity(low, high);
        let place = (low + high) * 0.5;
        assert_eq!(refused(&h), MeshError::InsideOut { place });
        let part = Part::flawed("tray", h.mesh().unwrap());
        assert!(part.cavities().is_empty());
        let sheet = Sheet::new("tray", vec![part]).with_views(vec![View::Cut(Cut::y(1.0))]);
        let [problem] = &sheet.draw().unwrap().problems[..] else {
            panic!("one problem")
        };
        assert!(problem.starts_with("tray has a body that is inside out around "));
    }
    // in its floor, where it is a cavity
    let h = tray().with_cavity(at(-3.0, -3.0, 1.0), at(3.0, 3.0, 4.0));
    assert_eq!(h.part("tray").cavities().len(), 1);
}

#[test]
fn a_triangle_without_area_belongs_to_the_face_beside_it() {
    // the top front edge of a cube is split in the front, and a flat triangle closes the gap to the
    // top
    let mut h = block(at(0.0, 0.0, 0.0), at(20.0, 20.0, 20.0));
    let number = |p| h.points.iter().position(|q| *q == p).unwrap() as u32;
    let (a, b) = (number(at(0.0, 0.0, 20.0)), number(at(20.0, 0.0, 20.0)));
    let middle = h.points.len() as u32;
    let is_split = |t: &[u32; 3]| {
        t.iter().all(|c| h.points[*c as usize].y == 0.0) && t.contains(&a) && t.contains(&b)
    };
    let split = h.corners.iter().position(is_split).unwrap();
    let low = h.corners[split]
        .into_iter()
        .find(|c| ![a, b].contains(c))
        .unwrap();
    h.points.push(at(10.0, 0.0, 20.0));
    h.corners[split] = [low, b, middle];
    h.corners.extend([[low, middle, a], [a, middle, b]]);
    let part = h.part("cube");
    assert_eq!(part.mesh().triangle_count(), 14);
    for near in [at(10.0, 10.0, 20.0), at(10.0, 0.0, 10.0)] {
        let face = part.clone().with_face(near);
        assert!(is_near(face.painted(Paint::Chosen), 400.0, 1e-9));
    }
    let sharp = part
        .mesh()
        .edges
        .iter()
        .filter(|e| matches!(e.bend, Bend::Sharp(_)));
    assert_eq!(sharp.count(), 13);
}

#[test]
fn overhangs_are_marked_by_their_angle_but_not_on_the_bed() {
    // a table: a plate of 20 x 20 on a post of 10 x 10
    let mut h = block(at(-5.0, -5.0, 0.0), at(5.0, 5.0, 10.0));
    h.block(at(-10.0, -10.0, 10.0), at(10.0, 10.0, 12.0));
    let table = h.part("table").with_overhangs(45.0).unwrap();
    assert!(is_near(table.painted(Paint::Overhang), 400.0, 1e-9));
    // a chosen face still hangs over
    let both = table.clone().with_face(at(8.0, 8.0, 9.0));
    assert!(is_near(both.overhang.unwrap().area, 400.0, 1e-9));
    assert!(is_near(both.painted(Paint::Chosen), 400.0, 1e-9));
    let sheet = Sheet::new("table", vec![table]).with_views(vec![View::Bottom]);
    let d = sheet.draw().unwrap();
    let hanging = d.color_at(0, at(7.5, 7.5, 0.0));
    assert!(hanging.red > 150 && i32::from(hanging.red) > i32::from(hanging.blue) + 80);
    let resting = d.color_at(0, at(0.5, 0.5, 0.0));
    assert!(resting.blue > resting.red);

    // a wedge whose slope leans out by exactly 45 degrees prints without support
    let mut wedge = Heap::default();
    for [x, z] in [[0.0, 0.0], [5.0, 0.0], [15.0, 10.0], [0.0, 10.0]] {
        wedge.points.extend([at(x, 0.0, z), at(x, 8.0, z)]);
    }
    wedge.corners = vec![
        [0, 2, 4],
        [0, 4, 6],
        [1, 5, 3],
        [1, 7, 5],
        [0, 1, 3],
        [0, 3, 2],
        [2, 3, 5],
        [2, 5, 4],
        [4, 5, 7],
        [4, 7, 6],
        [6, 7, 1],
        [6, 1, 0],
    ];
    for (limit, area) in [(45.0, 0.0), (40.0, 80.0 * SQRT_2), (90.0, 0.0)] {
        let part = wedge.part("wedge").with_overhangs(limit).unwrap();
        assert!(
            is_near(part.painted(Paint::Overhang), area, 1e-9),
            "{limit}"
        );
    }
    // another limit takes the marks of the first one away
    let steep = |limit| wedge.part("wedge").with_overhangs(limit).unwrap();
    let again = steep(40.0).with_overhangs(45.0).unwrap();
    assert_eq!(again.paint, steep(45.0).paint);
    assert_ne!(again.paint, steep(40.0).paint);
    for limit in [-0.1, 90.1, f64::NAN] {
        let refused = wedge.part("wedge").with_overhangs(limit).unwrap_err();
        assert_eq!(refused, SheetError::BadAngle);
    }
}

#[test]
fn a_chosen_face_ends_at_its_sharp_edges_and_a_point_gets_a_ring() {
    let part = block(at(0.0, 0.0, 0.0), at(10.0, 20.0, 30.0)).part("block");
    let part = part.with_face(at(4.0, 9.0, 31.0));
    assert!(is_near(part.painted(Paint::Chosen), 200.0, 1e-9));
    let mut round = Heap::default();
    round.prism(&circle(5.0, 48), &[], 0.0, 10.0);
    // the side of a cylinder is one face
    let side = round.part("round").with_face(at(9.0, 0.0, 5.0));
    let area = 48.0 * 10.0 * 10.0 * sin(PI / 48.0);
    assert!(is_near(side.painted(Paint::Chosen), area, 1e-6));
    let mark = at(3.3, 8.0, 30.0);
    let sheet = Sheet::new("marks", vec![part]).with_views(vec![View::Top]);
    let d = sheet.with_point(mark).draw().unwrap();
    let c = d.color_at(0, at(8.4, 15.4, 30.0));
    assert!(c.red > c.green && c.blue > c.green);
    assert_eq!(d.color_at(0, mark), SPOT);
}

#[test]
fn a_sealed_cavity_has_its_volume_and_its_place() {
    let part = hollow().part("box");
    let [cavity] = part.cavities() else {
        panic!("one cavity")
    };
    assert!(is_near(cavity.volume, 46.0 * 36.0 * 26.0, 1e-6));
    assert_eq!(cavity.bounds.low.x, -23.0);
    assert!(ball(5.0, 16).part("ball").cavities().is_empty());
}

#[test]
fn triangles_that_cannot_be_drawn_are_refused() {
    let line = [at(0.0, 0.0, 0.0), at(1.0, 0.0, 0.0), at(2.0, 0.0, 0.0)];
    let refused = |points: &[_], corners: &[_]| Mesh::new(points, corners).unwrap_err();
    assert_eq!(refused(&line, &[]), MeshError::Empty);
    assert_eq!(refused(&line, &[[0, 1, 2]]), MeshError::Flat);
    let missing = MeshError::MissingPoint { triangle: 1 };
    assert_eq!(refused(&line, &[[0, 1, 2], [0, 1, 3]]), missing);
    for z in [1.1e6, f64::NAN, f64::NEG_INFINITY] {
        let far = [line[0], at(0.0, 0.0, z), line[1]];
        assert_eq!(
            refused(&far, &[[0, 1, 2]]),
            MeshError::OutOfReach { point: 1 }
        );
    }
}

#[test]
fn a_triangle_that_is_left_out_does_not_make_the_part_larger() {
    let cube = block(at(0.0, 0.0, 0.0), at(10.0, 10.0, 10.0))
        .mesh()
        .unwrap();
    let mut facets: Vec<[V3; 3]> = cube.triangles().collect();
    // two corners in one place, far away and below the bed
    let far = at(500.0, 0.0, -50.0);
    facets.insert(5, [far, far, at(500.0, 0.0, -40.0)]);
    let mesh = Mesh::of_facets(&facets).unwrap();
    assert_eq!((mesh.triangle_count(), mesh.points.len()), (12, 8));
    assert_eq!(mesh.bounds(), cube.bounds());
    assert!(is_near(mesh.volume(), 1000.0, 1e-9));
    let sheet = Sheet::new("cube", vec![Part::new("cube", mesh).unwrap()]);
    let sheet = sheet.on_bed(Bed::new(256.0, 256.0).unwrap());
    assert_eq!(sheet.draw().unwrap().problems, [""; 0]);
}

#[test]
fn a_solid_keeps_its_size() {
    let solid = solid_block(v3(4.0, 5.0, 6.0), BoxPosition::Center(v3(0.0, 0.0, 0.0))).unwrap();
    let mesh = Mesh::of_solid(&solid).unwrap();
    assert!(is_near(mesh.volume(), 120.0, 1e-9));
    assert_eq!((mesh.open_edges(), mesh.triangle_count()), (0, 12));
}

#[test]
fn a_part_in_a_color_of_its_own_has_it_where_the_light_falls_straight() {
    use crate::paint::{brightness, shaded};
    use crate::picture::rgb;
    let blue = rgb(30, 144, 255);
    let cube = block(at(0.0, 0.0, 0.0), at(10.0, 10.0, 10.0));
    let sheet = Sheet::new("left", vec![cube.part("left").with_color(blue)]);
    let d = sheet.with_views(vec![View::Top]).draw().unwrap();
    let bright = brightness(at(0.0, 0.0, 1.0));
    assert_eq!(d.color_at(0, at(5.0, 5.0, 10.0)), shaded(blue, bright));
    // two triangles that are one side of the cube have a color of their own
    let red = rgb(192, 16, 32);
    let striped = cube
        .part("left")
        .with_color(blue)
        .with_face_color(10, 2, red);
    let views = [View::Top, View::Front, View::Back, View::Left, View::Right];
    let d = Sheet::new("left", vec![striped])
        .with_views(views.to_vec())
        .draw()
        .unwrap();
    let middles = [
        at(5.0, 5.0, 10.0),
        at(5.0, 0.0, 5.0),
        at(5.0, 10.0, 5.0),
        at(0.0, 5.0, 5.0),
        at(10.0, 5.0, 5.0),
    ];
    let sides = middles.iter().enumerate();
    assert_eq!(
        sides.filter(|(i, p)| is_red(d.color_at(*i, **p))).count(),
        1
    );
    // drawn alone, a part has the first color of the list
    assert_ne!(
        drawn(&cube, &[View::Top]).color_at(0, middles[0]),
        shaded(blue, bright)
    );
}

#[test]
fn a_step_around_the_first_layer_is_no_overhang() {
    let span = |low: V3, high: V3| solid_block(high - low, BoxPosition::Corner(low)).unwrap();
    // a plate with a recess whose ceiling of 60 mm² is 2 mm above the bed
    let whole = span(at(0.0, 0.0, 0.0), at(20.0, 10.0, 5.0));
    let whole = whole.cut(&span(at(5.0, 2.0, -1.0), at(15.0, 8.0, 2.0)));
    let whole = whole.unwrap();
    // without 1 mm on every side, up to 1 mm above the bed
    let ring = span(at(-1.0, -1.0, -1.0), at(21.0, 11.0, 1.0));
    let ring = ring.cut(&span(at(1.0, 1.0, -2.0), at(19.0, 9.0, 2.0)));
    let own = Mesh::of_solid(&whole.cut(&ring.unwrap()).unwrap()).unwrap();
    let whole = Mesh::of_solid(&whole).unwrap();
    let part = || Part::new("plate", own.clone()).unwrap();

    let plain = part().with_overhangs(45.0).unwrap();
    assert!(is_near(plain.overhang.unwrap().area, 60.0 + 56.0, 1e-9));
    let known = part().with_overhangs_of(45.0, &whole).unwrap();
    assert!(is_near(known.overhang.unwrap().area, 60.0, 1e-9));
    assert!(is_near(known.painted(Paint::Overhang), 60.0, 1e-9));
    let refused = part().with_overhangs_of(91.0, &whole);
    assert_eq!(refused.unwrap_err(), SheetError::BadAngle);
}
