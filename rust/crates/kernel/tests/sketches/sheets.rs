//! Sheets out of closed wires and faces of solids

use std::f64::consts::PI;

use bloodcad_kernel::{
    Affine2, BoxPosition, CornerJoin, Direction, Drawing, Loop, ORIGIN, Plane, PlaneName, Profile,
    PunchOptions, RectanglePosition, ShapeErrorKind, Solid, Tolerance, Triangle, TurnOptions, Wire,
    block, v2, v3,
};

use crate::assert_near;

#[test]
fn flat_wires_in_space_become_sheets_with_holes() {
    // a triangle on the plane x + y + z = 6
    let corners = [
        v3(6.0, 0.0, 0.0),
        v3(0.0, 6.0, 0.0),
        v3(0.0, 0.0, 6.0),
        v3(6.0, 0.0, 0.0),
    ];
    let s = Wire::lines(&corners).unwrap().sheet().unwrap();
    let area = 18.0 * 3f64.sqrt();
    assert_near(s.drawing().area(), area, 1e-9);
    let normal = s.plane().normal();
    assert_near(normal.vector().dot(v3(1.0, 1.0, 1.0).unit()), 1.0, 1e-12);
    let circle = |radius, at, axis| {
        let options = TurnOptions {
            at,
            axis,
            ..TurnOptions::default()
        };
        Wire::circle(radius, options).unwrap()
    };
    let hole = circle(1.0, v3(2.0, 2.0, 2.0), normal);
    let part = s.with_holes(&[hole]).unwrap();
    let part = part
        .extrude(2.0, Tolerance::new(0.001, 2.0).unwrap())
        .unwrap();
    assert_near(part.volume(), 2.0 * (area - PI), 0.01);
    assert_eq!(part.euler(), 0);
    // seen from the other side the normal points the other way
    let lid = circle(2.0, v3(0.0, 1.0, 0.0), Direction::Y);
    let up = |w: &Wire| w.sheet().unwrap().plane().normal().vector().y;
    assert_near(up(&lid), 1.0, 1e-12);
    assert_near(up(&lid.reversed()), -1.0, 1e-12);
    let back = lid.reversed().sheet().unwrap();
    assert_near(back.drawing().area(), 4.0 * PI, 1e-9);

    let kind = |w: &Wire| w.sheet().unwrap_err().kind;
    let stray = s.with_holes(&[lid]).unwrap_err();
    assert_eq!(stray.kind, ShapeErrorKind::NotFlat);
    let x = Direction::X.vector();
    let line = Wire::line(ORIGIN, x).unwrap();
    assert_eq!(kind(&line), ShapeErrorKind::Apart);
    let bent = [ORIGIN, x, v3(1.0, 1.0, 0.0), v3(0.0, 1.0, 0.001), ORIGIN];
    let bent = Wire::lines(&bent).unwrap();
    assert_eq!(kind(&bent), ShapeErrorKind::NotFlat);
    // there and back goes around nothing
    let back = Wire::lines(&[ORIGIN, x, ORIGIN]).unwrap();
    assert_eq!(kind(&back), ShapeErrorKind::Degenerate);
}

fn facing_up(s: &Solid) -> Vec<Triangle> {
    s.triangles()
        .filter(|&t| s.normal(t).unit().z > 0.99)
        .collect()
}

#[test]
fn a_drawing_fits_onto_a_face_of_any_size() {
    let block = block(v3(8.0, 6.0, 2.0), BoxPosition::Center(ORIGIN)).unwrap();
    let top = block.choose_faces(&facing_up(&block)).unwrap();
    let face = block.sheet(&top).unwrap();
    assert_near(face.drawing().area(), 48.0, 1e-12);
    // the middle half of the face in both directions
    let half = Loop::rectangle(0.5, 0.5, RectanglePosition::Center(v2(0.5, 0.5)));
    let half = Drawing::from(Profile::new(half.unwrap()).unwrap());
    let window = face.fitted(&half).unwrap();
    assert_near(window.drawing().area(), 12.0, 1e-12);
    let framed = block.punch(&window, &PunchOptions::default()).unwrap();
    assert_near(framed.volume(), 96.0 - 24.0, 1e-9);
}

#[test]
fn a_face_gives_its_outline_with_its_holes_back() {
    let plate = block(v3(8.0, 6.0, 2.0), BoxPosition::Center(ORIGIN)).unwrap();
    let hole = block(v3(2.0, 1.0, 9.0), BoxPosition::Center(v3(1.0, 1.0, 0.0))).unwrap();
    let part = plate.cut(&hole).unwrap();
    let top = part.choose_faces(&facing_up(&part)).unwrap();
    let face = part.sheet(&top).unwrap();
    assert_near(face.drawing().area(), 46.0, 1e-9);
    assert_near(face.plane().origin().z, 1.0, 1e-12);
    let rims: Vec<usize> = face.drawing().loops().map(|l| l.curves().len()).collect();
    assert_eq!(rims, [4, 4]);
    // the wires of the outline are closed again and lie on the face
    let wires = face.wires();
    let longs: Vec<f64> = wires.iter().map(Wire::length).collect();
    assert_near(longs[0], 28.0, 1e-9);
    assert_near(longs[1], 6.0, 1e-9);
    for w in &wires {
        assert!(w.is_closed());
        assert_near(w.at(0.3).unwrap().z, 1.0, 1e-12);
    }
    // the part grows by what goes up from its own face
    let taller = face.extrude(3.0, Tolerance::STANDARD).unwrap();
    assert_near(taller.volume(), 138.0, 1e-9);

    // faces that look into different directions have no plane
    let all: Vec<Triangle> = part.triangles().collect();
    let some = part.choose_faces(&all[..all.len() / 2]).unwrap();
    assert_eq!(part.sheet(&some).unwrap_err().kind, ShapeErrorKind::NotFlat);
    // a face belongs to its own solid
    assert_eq!(
        plate.sheet(&top).unwrap_err().kind,
        ShapeErrorKind::WrongSolid
    );
}

#[test]
fn a_drawing_moves_with_its_sheet() {
    let round = Loop::circle(2.0).unwrap();
    let d = Drawing::from(Profile::new(round).unwrap());
    let moved = d.moved(Affine2::shift(5.0, 0.0)).unwrap();
    let wide = moved.on(
        Wire::lines(&[ORIGIN, v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), ORIGIN])
            .unwrap()
            .sheet()
            .unwrap()
            .plane(),
    );
    let w = &wide.wires()[0];
    assert_near(w.length(), 4.0 * PI, 1e-9);
}

#[test]
fn a_ridge_stands_on_a_face_of_any_direction_inset_from_its_edges() {
    let filled = |w, h, at| {
        let l = Loop::rectangle(w, h, RectanglePosition::Center(at)).unwrap();
        Drawing::from(Profile::new(l).unwrap())
    };
    let d = filled(8.0, 6.0, v2(0.0, 0.0))
        .cut(&filled(2.0, 2.0, v2(1.0, 1.0)))
        .unwrap();
    let side = Plane::named(PlaneName::Zy, 3.0).unwrap();
    let out = side.normal().vector();
    let s = d.on(side).extrude(2.0, Tolerance::STANDARD).unwrap();
    let outer: Vec<Triangle> = s
        .triangles()
        .filter(|&t| s.normal(t).unit().dot(out) > 0.999)
        .collect();
    let face = s.sheet(&s.choose_faces(&outer).unwrap()).unwrap();
    assert_near(face.drawing().area(), 44.0, 1e-9);
    assert_eq!(face.drawing().loops().count(), 2);
    assert_near(face.plane().origin().dot(out), 5.0, 1e-9);
    assert!(face.plane().normal().vector().dot(out) > 0.999999);
    // material on the face, inset by 0.5 from all of its edges
    let inset = face.drawing().offset(-0.5, CornerJoin::Round).unwrap();
    let ridge = inset
        .on(face.plane())
        .extrude(1.0, Tolerance::STANDARD)
        .unwrap();
    let ridge = s.union(&ridge).unwrap();
    let wanted = 88.0 + 7.0 * 5.0 - 9.0 + (4.0 - PI) * 0.25;
    assert_near(ridge.volume(), wanted, 0.01);
    assert_eq!(ridge.self_crossing(), Ok(None));
}

#[test]
fn opposite_facing_coplanar_faces_are_not_one_sheet() {
    // lower shelf has a +Z top on z = 0 (area 40), upper shelf has a -Z underside on z = 0 (area 16)
    let low = block(v3(10.0, 4.0, 2.0), BoxPosition::Center(v3(-5.0, 2.0, -1.0))).unwrap();
    let high = block(v3(4.0, 4.0, 2.0), BoxPosition::Center(v3(6.0, 2.0, 1.0))).unwrap();
    let back = block(v3(18.0, 2.0, 4.0), BoxPosition::Center(v3(-1.0, 5.0, 0.0))).unwrap();
    let step = Solid::join_all(&[&low, &high, &back]).unwrap();

    let on_zero = |t| step.triangle(t).iter().all(|p| p.z.abs() < 1e-6);
    let both: Vec<Triangle> = step.triangles().filter(|&t| on_zero(t)).collect();
    let up: Vec<Triangle> = both
        .iter()
        .copied()
        .filter(|&t| step.normal(t).z > 0.0)
        .collect();
    let down: Vec<Triangle> = both
        .iter()
        .copied()
        .filter(|&t| step.normal(t).z < 0.0)
        .collect();
    assert!(!up.is_empty() && !down.is_empty());

    assert_near(
        step.sheet(&step.choose_faces(&up).unwrap())
            .unwrap()
            .drawing()
            .area(),
        40.0,
        1e-9,
    );
    assert_near(
        step.sheet(&step.choose_faces(&down).unwrap())
            .unwrap()
            .drawing()
            .area(),
        16.0,
        1e-9,
    );
    let mixed = step.choose_faces(&both).unwrap();
    assert_eq!(
        step.sheet(&mixed).unwrap_err().kind,
        ShapeErrorKind::NotFlat
    );
}
