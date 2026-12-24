use std::f64::consts::PI;

use bloodcad_kernel::{
    Axis, Direction, Drawing, ORIGIN, Plane, PlaneName, Profile, ShapeErrorKind, Sheet, Tolerance,
    revolve, trig::sin, v2, v3,
};

use crate::support::{
    aside, assert_near, assert_refused, assert_sound, circle, drawing, profile, rectangle,
    tolerance,
};

const FINE: Tolerance = Tolerance::STANDARD;

fn on(d: Drawing, name: PlaneName, offset: f64) -> Sheet {
    d.on(Plane::named(name, offset).unwrap())
}

#[test]
fn sheets_become_prisms_and_turned_parts_on_any_plane() {
    let plate = drawing(rectangle(4.0, 2.0));
    let front = on(plate.clone(), PlaneName::Xz, 5.0)
        .extrude(3.0, FINE)
        .unwrap();
    assert_near(front.volume(), 24.0, 1e-9);
    assert_near(front.bounds().low.y, -8.0, 1e-12);
    assert_near(front.bounds().high.z, 1.0, 1e-12);
    // a slanted prism keeps the volume of its height
    let lean = on(plate, PlaneName::Xy, 0.0)
        .extrude_by(v3(1.0, 1.0, 3.0), FINE)
        .unwrap();
    assert_near(lean.volume(), 24.0, 1e-9);
    assert_near(lean.bounds().high.x, 3.0, 1e-12);
    // Pappus: area times the way of the center, around an axis that runs along y at x = 1
    let axis = Axis {
        through: v3(1.0, 0.0, 0.0),
        direction: Direction::Y,
    };
    let square = |x: f64| {
        on(
            drawing(aside(&rectangle(2.0, 2.0), x, 0.0)),
            PlaneName::Xy,
            0.0,
        )
    };
    let ring = square(6.0)
        .revolve(axis, 360.0, tolerance(0.0005, 1.0))
        .unwrap();
    assert_near(ring.volume(), 4.0 * 2.0 * PI * 5.0, 0.05);
    assert_sound(&ring);
    assert_eq!(ring.euler(), 0);
    assert_near(ring.bounds().low.x, -5.0, 1e-3);
    let quarter = square(-6.0).revolve(axis, 90.0, FINE).unwrap();
    assert_near(quarter.bounds().high.x, 1.0, 1e-9);
    // counterclockwise around +y takes -x to +z
    assert_near(quarter.bounds().high.z, 8.0, 1e-9);
    assert_near(quarter.bounds().low.z, 0.0, 1e-9);
    let s = square(0.0);
    let middle = Axis {
        through: ORIGIN,
        direction: Direction::Y,
    };
    assert_refused(s.revolve(middle, 360.0, FINE), ShapeErrorKind::CrossesAxis);
    assert_refused(
        s.extrude_by(v3(1.0, 0.0, 0.0), FINE),
        ShapeErrorKind::Degenerate,
    );
    assert_refused(s.extrude(f64::NAN, FINE), ShapeErrorKind::OutOfReach);
}

#[test]
fn a_prism_runs_up_and_down_along_a_slant() {
    let ring = Profile::with_holes(circle(5.0), vec![rectangle(2.0, 2.0)]).unwrap();
    // as many corners as the outline of the disc has facets, two for each in the wall of a prism
    let plain = on(drawing(circle(5.0)), PlaneName::Xy, 0.0)
        .extrude(1.0, FINE)
        .unwrap();
    let corners = (plain.points().len() / 2) as f64;
    let disc = corners / 2.0 * 25.0 * sin(2.0 * PI / corners) - 4.0;
    let sheet = on(ring.into(), PlaneName::Xy, 1.0);
    let slant = sheet.extrude_by(v3(3.0, 0.0, 4.0), FINE).unwrap();
    assert_near(slant.volume(), 4.0 * disc, 1e-9);
    assert_near(slant.bounds().high.x, 8.0, 1e-9);
    let back = sheet.extrude_by(v3(3.0, 0.0, -4.0), FINE).unwrap();
    assert_near(back.volume(), 4.0 * disc, 1e-9);
    assert_near(back.bounds().low.z, -3.0, 1e-9);
}

#[test]
fn a_revolution_around_a_leaning_axis_equals_an_upright_one() {
    let blade = aside(&rectangle(2.0, 4.0), 6.0, 1.0);
    let upright = revolve(&profile(blade.clone()), 120.0, FINE).unwrap();
    let direction = |x: f64, y: f64, z: f64| Direction::new(v3(x, y, z)).unwrap();
    let up = direction(1.0, 2.0, 2.0);
    let plane = Plane::new(
        v3(3.0, 1.0, -2.0),
        direction(2.0, -1.0, 0.0),
        direction(2.0, 4.0, -5.0),
    )
    .unwrap();
    // sketch y of this plane runs along the axis
    assert_near(plane.y().vector().dot(up.vector()).abs(), 1.0, 1e-12);
    let axis = Axis {
        through: plane.origin(),
        direction: up,
    };
    let leaning = drawing(blade.clone())
        .on(plane)
        .revolve(axis, 120.0, FINE)
        .unwrap();
    assert_near(leaning.volume(), upright.volume(), 1e-9);
    assert_near(leaning.area(), upright.area(), 1e-9);
    assert_sound(&leaning);
    // the same with the profile on the other side
    let other = drawing(aside(&blade, -12.0, 0.0))
        .on(plane)
        .revolve(axis, 120.0, FINE)
        .unwrap();
    assert_near(other.volume(), upright.volume(), 1e-9);
    // an axis that leaves the plane of the profile
    assert_refused(
        on(drawing(blade), PlaneName::Xy, 0.0).revolve(Axis::default(), 360.0, FINE),
        ShapeErrorKind::CrossesAxis,
    );
}

#[test]
fn a_sheet_gives_back_what_it_was_made_of() {
    let plane = Plane::facing(v3(1.0, 2.0, 3.0), Direction::X).unwrap();
    let d = drawing(aside(&rectangle(2.0, 2.0), 1.0, 0.0));
    let s = d.clone().on(plane);
    assert_eq!((s.drawing(), s.plane()), (&d, plane));
    assert_eq!(s.drawing().bounds().low(), v2(0.0, -1.0));
}
