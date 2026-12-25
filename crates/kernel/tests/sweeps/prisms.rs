//! Prisms that twist, taper and change their size

use std::f64::consts::{PI, TAU};

use feruscad_kernel::trig::{sin, tan};
use feruscad_kernel::{
    Affine2, Axis, Curve, Direction, Drawing, ExtrudeOptions, Loop, Plane, PlaneName, Profile,
    ScaleLaw, ShapeErrorKind, Solid, SweepError, V3, extrude_shaped, revolve, v2, v3,
};

use super::support::{
    STANDARD, assert_near, assert_shape, circle, filled, holed, level, plate, rectangle, refused,
    shifted, sound, together, tolerance,
};

const PLAIN: ExtrudeOptions = ExtrudeOptions {
    twist: 0.0,
    end_scale: 1.0,
    law: ScaleLaw::Linear,
    taper: 0.0,
    back: 0.0,
    tolerance: STANDARD,
};

#[test]
fn twist_keeps_the_volume_and_scale_and_taper_follow_the_frustum_formula() {
    let square = filled(rectangle(10.0, 6.0));
    let fine = tolerance(0.002, 2.0);
    let options = ExtrudeOptions {
        twist: 90.0,
        tolerance: fine,
        ..PLAIN
    };
    let twisted = sound(extrude_shaped(&square, 20.0, &options));
    assert_near(twisted.volume(), 1200.0, 0.6);
    assert_eq!(twisted.euler(), 2);
    // the end stands across the start
    let top = twisted.bounds().high;
    assert_near(top.z, 20.0, 1e-12);
    assert_near(top.y, 5.83, 0.01);
    let half = ExtrudeOptions {
        end_scale: 0.5,
        ..PLAIN
    };
    let scaled = extrude_shaped(&square, 12.0, &half).unwrap();
    assert_near(scaled.volume(), 12.0 / 3.0 * (60.0 + 15.0 + 30.0), 1e-9);
    // walls that lean by 45 degrees move in by the height
    let options = ExtrudeOptions {
        taper: 45.0,
        ..PLAIN
    };
    let leaning = extrude_shaped(&square, 2.0, &options).unwrap();
    let wanted = 60.0 * 2.0 - 32.0 * 2.0 + 4.0 * 8.0 / 3.0;
    assert_near(leaning.volume(), wanted, 1e-9);
    // an s-shaped law from 1 to 1/2 has the mean square of (1 - s/2) with s = 3t² - 2t³
    let options = ExtrudeOptions {
        law: ScaleLaw::SCurve,
        tolerance: fine,
        ..half
    };
    let curved = extrude_shaped(&square, 10.0, &options).unwrap();
    let wanted = 600.0 * (1.0 - 0.5 + 0.25 * 13.0 / 35.0);
    assert_near(curved.volume(), wanted, 0.1);
}

#[test]
fn a_prism_runs_both_ways_down_and_along_a_slant() {
    let ring = holed(circle(5.0), rectangle(2.0, 2.0));
    let on = Drawing::from(ring.clone()).on(Plane::named(PlaneName::Xy, 1.0).unwrap());
    let slant = on.extrude_by(v3(3.0, 0.0, 4.0), STANDARD).unwrap();
    // two triangles for each of its sides and as many for the two ends. Four sides belong to the
    // hole
    let sides = slant.triangle_count() / 4 - 4;
    let facets = f64::from(u32::try_from(sides).unwrap());
    let disc = facets / 2.0 * 25.0 * sin(TAU / facets) - 4.0;
    assert_near(slant.volume(), 4.0 * disc, 1e-9);
    assert_near(slant.bounds().high.x, 8.0, 1e-9);
    let back = on.extrude_by(v3(3.0, 0.0, -4.0), STANDARD).unwrap();
    assert_near(back.volume(), 4.0 * disc, 1e-9);
    assert_near(back.bounds().low.z, -3.0, 1e-9);
    let options = ExtrudeOptions { back: 3.0, ..PLAIN };
    let both = extrude_shaped(&ring, 4.0, &options).unwrap();
    assert_near(both.volume(), 7.0 * disc, 1e-9);
    assert_eq!((both.bounds().low.z, both.bounds().high.z), (-3.0, 4.0));
    assert_eq!(both.euler(), 0);
    let options = ExtrudeOptions {
        twist: 30.0,
        ..PLAIN
    };
    let down = sound(extrude_shaped(&ring, -4.0, &options));
    assert_eq!((down.bounds().low.z, down.bounds().high.z), (-4.0, 0.0));
}

#[test]
fn shaped_prisms_refuse_sizes_without_a_solid() {
    let square = filled(rectangle(10.0, 6.0));
    let refusal = |height, options| refused(extrude_shaped(&square, height, &options));
    for (height, options) in [
        (0.0, PLAIN),
        (f64::NAN, PLAIN),
        (f64::INFINITY, PLAIN),
        (
            5.0,
            ExtrudeOptions {
                end_scale: 0.0,
                ..PLAIN
            },
        ),
        (
            5.0,
            ExtrudeOptions {
                back: -1.0,
                ..PLAIN
            },
        ),
    ] {
        assert_eq!(refusal(height, options), SweepError::BadSize);
    }
    let taper = |taper| ExtrudeOptions { taper, ..PLAIN };
    for options in [
        taper(90.0),
        taper(f64::NAN),
        ExtrudeOptions {
            twist: 40_000.0,
            ..PLAIN
        },
    ] {
        assert_eq!(refusal(5.0, options), SweepError::BadAngle);
    }
    assert_shape(refusal(5.0, taper(45.0)), ShapeErrorKind::BadInset);
}

#[test]
fn an_outline_of_one_curve_is_cut_as_finely_as_one_of_quarters() {
    let quarters = filled(Loop::ellipse(10.0, 2.0).unwrap());
    let whole = Curve::ellipse_arc(v2(0.0, 0.0), 10.0, 2.0, 0.0, 360.0, 0.0).unwrap();
    let whole = filled(Loop::from_curves(&[whole]).unwrap());
    let options = ExtrudeOptions {
        twist: 180.0,
        tolerance: tolerance(0.005, 30.0),
        ..PLAIN
    };
    let [wanted, made] = [quarters, whole].map(|p| extrude_shaped(&p, 10.0, &options).unwrap());
    assert!(made.triangle_count() * 10 >= wanted.triangle_count() * 9);
    assert_near(made.volume(), wanted.volume(), 1.0);
}

#[test]
fn a_turn_never_makes_a_prism_run_through_itself() {
    // every height holds the profile once
    let bar = rectangle(10.0, 0.5).moved(Affine2::shift(20.0, 0.0));
    let options = ExtrudeOptions {
        twist: 720.0,
        ..PLAIN
    };
    let made = extrude_shaped(&filled(bar.unwrap()), 0.2, &options).unwrap();
    assert_near(made.volume(), 1.0, 0.02);
}

#[test]
fn a_thin_strip_shrinks_as_a_plain_prism_does() {
    // 0.003 mm of wall, less than the chord of its curves
    let inner = circle(4.997).moved(Affine2::turn(3.0)).unwrap();
    let strip = holed(circle(5.0), inner);
    let plain = strip.area() * 10.0;
    // area falls with the square of the size, so 7/12 of the plain volume is left
    let options = ExtrudeOptions {
        end_scale: 0.5,
        ..PLAIN
    };
    let narrow = sound(extrude_shaped(&strip, 10.0, &options));
    assert_near(narrow.volume(), plain * 7.0 / 12.0, 0.01 * plain);
    // between two steps of a twist the walls bulge by more than the strip is thick
    let options = ExtrudeOptions {
        twist: 90.0,
        ..PLAIN
    };
    let e = refused(extrude_shaped(&strip, 10.0, &options));
    assert_shape(e, ShapeErrorKind::Tangled);
}

#[test]
fn a_drawing_turns_around_a_leaning_axis_as_around_an_upright_one() {
    let blade = rectangle(2.0, 4.0).moved(Affine2::shift(6.0, 1.0));
    let blade = filled(blade.unwrap());
    let upright = revolve(&blade, 120.0, STANDARD).unwrap();
    let way = |x, y, z| Direction::new(v3(x, y, z)).unwrap();
    let up = way(1.0, 2.0, 2.0);
    let through = v3(3.0, 1.0, -2.0);
    let plane = Plane::new(through, way(2.0, -1.0, 0.0), way(2.0, 4.0, -5.0)).unwrap();
    // sketch y of this plane runs along the axis
    assert_near(plane.y().vector().dot(up.vector()).abs(), 1.0, 1e-12);
    let axis = Axis {
        through,
        direction: up,
    };
    let turned = |p: &Profile, plane: Plane| {
        let sheet = Drawing::from(p.clone()).on(plane);
        sheet.revolve(axis, 120.0, STANDARD)
    };
    let leaning = turned(&blade, plane).unwrap();
    assert_near(leaning.volume(), upright.volume(), 1e-9);
    assert_near(leaning.area(), upright.area(), 1e-9);
    assert_eq!(leaning.self_crossing(), Ok(None));
    // the same with the profile on the other side
    let left = blade.moved(Affine2::shift(-12.0, 0.0)).unwrap();
    assert_near(
        turned(&left, plane).unwrap().volume(),
        upright.volume(),
        1e-9,
    );
    // an axis that leaves the plane of the profile
    let e = turned(&blade, Plane::named(PlaneName::Xy, 0.0).unwrap());
    assert_eq!(e.unwrap_err().kind, ShapeErrorKind::CrossesAxis);
}

#[test]
fn a_sheet_twists_tapers_and_changes_its_size_around_its_plane() {
    let square = plate(2.0, 2.0);
    let two = together(&[shifted(&square, 4.0, 0.0), shifted(&square, -4.0, 0.0)]);
    let front = Plane::named(PlaneName::Xz, 5.0).unwrap();
    let made = |d: &Drawing, height, options| -> Result<Solid, SweepError> {
        d.clone().on(front).extrude_shaped(height, &options)
    };
    let options = ExtrudeOptions {
        twist: 90.0,
        tolerance: tolerance(0.002, 5.0),
        ..PLAIN
    };
    let twisted = sound(made(&two, 9.0, options));
    // turning keeps every cross section
    assert_near(twisted.volume(), 72.0, 0.1);
    assert_eq!(twisted.shell_count(), 2);
    // the plane looks along -y, and a quarter turn takes the arms from x to z
    assert_near(twisted.bounds().low.y, -14.0, 1e-9);
    assert_near(twisted.bounds().high.z, 26f64.sqrt(), 0.01);
    let half = ExtrudeOptions {
        end_scale: 0.5,
        ..PLAIN
    };
    let small = sound(made(&two, 6.0, half));
    assert_near(small.volume(), 6.0 / 3.0 * 8.0 * 1.75, 1e-9);
    let taper = |taper| ExtrudeOptions { taper, ..PLAIN };
    let e = refused(made(&plate(4.0, 4.0), 2.5, taper(45.0)));
    assert_shape(e, ShapeErrorKind::BadInset);
    // bodies 6 mm apart that widen by 3.5 mm each grow together
    let wide = sound(made(&two, 3.5, taper(-45.0)));
    assert_eq!(wide.shell_count(), 1);
    assert_eq!(refused(made(&two, 0.0, PLAIN)), SweepError::BadSize);
}

#[test]
fn holes_in_a_sheet_widen_or_narrow_with_the_taper_of_its_walls() {
    let frame = plate(30.0, 20.0).cut(&plate(6.0, 6.0)).unwrap();
    for (taper, way) in [(10.0, 1.0), (-10.0, -1.0)] {
        // every wall leans into the material, or out of it, so the hole does the opposite of the
        // outline
        let options = ExtrudeOptions { taper, ..PLAIN };
        let s = sound(level(&frame, 0.0).extrude_shaped(-5.0, &options));
        let k = 2.0 * way * tan(PI / 18.0);
        let tip = 125.0 / 3.0 * k * k;
        let (outside, hole) = (3000.0 - 25.0 * 25.0 * k + tip, 180.0 + 25.0 * 6.0 * k + tip);
        // corners stay sharp
        assert_near(s.volume(), outside - hole, 1e-6);
        assert_near(s.bounds().low.z, -5.0, 1e-9);
        let V3 { x, y, .. } = s.bounds().high;
        let out = if taper < 0.0 {
            5.0 * tan(PI / 18.0)
        } else {
            0.0
        };
        assert_near(x, 15.0 + out, 1e-9);
        assert_near(y, 10.0 + out, 1e-9);
    }
}
