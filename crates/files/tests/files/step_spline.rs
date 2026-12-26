//! STEP files with splines, and with surfaces that a curve leaves behind

use std::f64::consts::PI;

use feruscad_files::ImportErrorKind::{BadNumber, BadSyntax, Shape};
use feruscad_files::StepFault;
use feruscad_kernel::ShapeErrorKind::{Degenerate, Mismatch, TooFine};
use feruscad_kernel::{Solid, Surface, TrimmedErrorKind};

use super::step_read::{damage_of, fault_of, surfaces_of};
use super::step_sample::{Link, Sample, changed, read, row};
use super::support::assert_near;

const HALF: &str = "0.7071067811865476";
const CLOSED: &str = ".UNSPECIFIED.,.T.,.F.,.F.";
const ROUND_KNOTS: &str = "(3,2,2,2,3)";

/// How much each control of a circle counts
fn round_weights() -> String {
    format!("(1.,{HALF},1.,{HALF},1.,{HALF},1.,{HALF},1.)")
}

/// The controls of a circle around z, eight and the first one again
fn round_points(s: &mut Sample, radius: f64, z: f64) -> String {
    let corners = [
        (1.0, 0.0),
        (1.0, 1.0),
        (0.0, 1.0),
        (-1.0, 1.0),
        (-1.0, 0.0),
        (-1.0, -1.0),
        (0.0, -1.0),
        (1.0, -1.0),
        (1.0, 0.0),
    ];
    row(&corners.map(|(x, y)| s.point(x * radius, y * radius, z)))
}

/// A wall around z that is `radii` wide at even steps up to a height of 4, as circles pulled along a
/// curve. `knots` is the word and the numbers that tell its knots
fn wall(s: &mut Sample, radii: &[f64], knots: &str) -> String {
    let last = radii.len() - 1;
    // the file goes along the first direction from list to list, so u runs up the wall here
    let rows: Vec<String> = radii
        .iter()
        .enumerate()
        .map(|(i, &r)| format!("({})", round_points(s, r, 4.0 * i as f64 / last as f64)))
        .collect();
    let weights = vec![round_weights(); radii.len()].join(",");
    format!(
        "(BOUNDED_SURFACE()B_SPLINE_SURFACE({last},2,({}),{CLOSED}){knots}\
         GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(({weights}))\
         REPRESENTATION_ITEM('')SURFACE())",
        rows.join(",")
    )
}

/// The knots of a wall, whose first direction has a list of its own
fn listed(up: &str) -> String {
    format!(
        "B_SPLINE_SURFACE_WITH_KNOTS({up},{ROUND_KNOTS},(0.,1.),(0.,1.,2.,3.,4.),.UNSPECIFIED.)"
    )
}

/// A bar whose side is a wall. It runs against u cross v, as u goes up and v around
fn walled(radii: &[f64], knots: &str) -> Sample {
    let mut s = Sample::default();
    let side = wall(&mut s, radii, knots);
    let body = s.bar_with("wall", radii[0], 4.0, &side);
    let c = s.context();
    s.part("Wall", &[body], c);
    // only the wall faces the other way
    let face = s.all("ADVANCED_FACE")[2];
    let turned = changed(s.get(face), ",.T.)", ",.F.)");
    s.set(face, turned);
    s
}

fn solid_of(s: &Sample, name: &str) -> Solid {
    s.read().body(name).unwrap().solid().unwrap().clone()
}

/// The radius of a wall that is a plain cylinder with the material inside
fn cylinder_of(s: &Solid) -> Option<f64> {
    surfaces_of(s).into_iter().find_map(|s| match s {
        Surface::Cylinder {
            radius,
            hollow: false,
            ..
        } => Some(radius),
        _ => None,
    })
}

fn is_free(s: &Solid) -> bool {
    surfaces_of(s).contains(&Surface::Free)
}

fn volume(s: &Solid) -> f64 {
    s.volume_props().volume
}

/// The width along a barrel is 3 + 2 t (1 - t) from end to end
const BARREL: f64 = 4.0 * PI * (9.0 + 2.0 + 4.0 / 30.0);

#[test]
fn a_wall_that_is_a_spline_is_a_cylinder_if_it_can_be_and_else_a_face_of_its_own() {
    let s = solid_of(&walled(&[3.0, 3.0], &listed("(2,2)")), "Wall");
    assert_near(volume(&s), 36.0 * PI, 0.05);
    assert_eq!(s.face_count(), 3);
    assert_near(cylinder_of(&s).unwrap(), 3.0, 1e-9);
    for knots in [&listed("(3,3)"), "BEZIER_SURFACE()"] {
        let s = solid_of(&walled(&[3.0, 4.0, 3.0], knots), "Wall");
        assert_near(volume(&s), BARREL, 0.05);
        assert!(volume(&s) < BARREL && is_free(&s));
        assert_eq!(s.face_count(), 3);
        assert_near(s.bounds().high.x, 3.5, 0.002);
    }
}

#[test]
fn flat_faces_and_round_edges_may_be_written_as_any_kind_of_spline() {
    let mut s = Sample::default();
    let [a, b, c, d] =
        [(-5.0, -5.0), (5.0, -5.0), (-5.0, 5.0), (5.0, 5.0)].map(|(x, y)| s.point(x, y, 0.0));
    let ring = round_points(&mut s, 3.0, 0.0);
    let body = s.bar("bar", 3.0, 4.0);
    let context = s.context();
    s.part("Bar", &[body], context);
    // u goes toward +y and v toward +x, so the plane looks down like the one it stands for
    let grid = format!("(({a},{b}),({c},{d}))");
    let weights = round_weights();
    let form = ".UNSPECIFIED.,.T.,.F.";
    let curves = [
        format!(
            "(BEZIER_CURVE()B_SPLINE_CURVE(2,({ring}),{form})RATIONAL_B_SPLINE_CURVE({weights}))"
        ),
        format!(
            "(B_SPLINE_CURVE(2,({ring}),{form})\
             B_SPLINE_CURVE_WITH_KNOTS({ROUND_KNOTS},(0.,1.,2.,3.,4.),.UNSPECIFIED.)\
             RATIONAL_B_SPLINE_CURVE({weights}))"
        ),
    ];
    let flat = format!("'',1,1,{grid},.PLANE_SURF.,.F.,.F.,.F.");
    let surfaces = [
        format!("B_SPLINE_SURFACE_WITH_KNOTS({flat},(2,2),(2,2),(0.,1.),(0.,1.),.UNSPECIFIED.)"),
        format!("BEZIER_SURFACE({flat})"),
        format!("UNIFORM_SURFACE({flat})"),
        format!("QUASI_UNIFORM_SURFACE({flat})"),
    ];
    for surface in &surfaces {
        for curve in &curves {
            let mut own = s.clone();
            own.set(s.all("CIRCLE")[0], curve);
            own.set(s.all("PLANE")[0], surface);
            let b = solid_of(&own, "Bar");
            assert_near(volume(&b), 36.0 * PI, 0.05);
            assert_eq!(b.face_count(), 3);
            let looks_down = |s: &Surface| matches!(s, Surface::Flat { outward, .. } if outward.vector().z < -0.999999);
            assert!(surfaces_of(&b).iter().any(looks_down), "{surface}");
        }
    }
}

#[test]
fn a_damaged_spline_face_is_an_error_of_its_body() {
    let whole = walled(&[3.0, 4.0, 3.0], &listed("(3,3)")).text();
    let first = format!("((1.,{HALF}");
    for (old, new, wanted) in [
        ("((3,3)", "((3,2)", Shape(Mismatch.into())),
        ("((3,3)", "((3,3,3)", BadSyntax),
        ("((3,3)", "((3,0)", BadNumber),
        ("((3,3)", "((3,3.5)", BadNumber),
        ("((3,3)", "((3,1.E300)", BadNumber),
        ("(0.,1.),", "(1.,0.),", Shape(Degenerate.into())),
        ("(0.,1.),", "(-1.E308,1.E308),", Shape(Degenerate.into())),
        (&first, &format!("((-1.,{HALF}"), Shape(Degenerate.into())),
        (
            &first,
            &format!("((9999999.,{HALF}"),
            Shape(Degenerate.into()),
        ),
        (&first, &format!("(({HALF}"), Shape(Mismatch.into())),
        ("SURFACE(2,2,((", "SURFACE(2,2,(),((", BadSyntax),
        ("SURFACE(2,2,", "SURFACE(2,99,", Shape(Mismatch.into())),
        ("SURFACE(2,2,", "SURFACE(2,2.5,", BadNumber),
        // as many weights as controls, but in lists of another length
        (
            &format!("1.),(1.,{HALF}"),
            &format!("1.,1.),({HALF}"),
            Shape(Mismatch.into()),
        ),
    ] {
        let m = read(&changed(&whole, old, new)).unwrap();
        assert_eq!(damage_of(&m, "Wall"), wanted, "{new}");
    }
}

#[test]
fn a_small_file_that_asks_for_very_much_work_is_refused_and_so_is_a_face_without_a_size() {
    let mut s = walled(&[3.0, 3.0], &listed("(2,2)"));
    let [p, q, r] = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)].map(|(x, y)| s.point(x, y, 0.0));
    let shell = s.all("CLOSED_SHELL")[0];
    let face = s.all("ADVANCED_FACE")[2];
    let wall = s.all("(BOUNDED_SURFACE")[0];
    // all controls at one point, and a zigzag of the highest degree that the shell names twice
    for (one, two, times, wanted) in [(p, p, 1, Degenerate), (q, r, 2, TooFine)] {
        let list = |even, odd| {
            let links: Vec<Link> = (0..26)
                .map(|j| if j % 2 == 0 { even } else { odd })
                .collect();
            format!("({})", row(&links))
        };
        let rows: Vec<String> = (0..26)
            .map(|i| {
                if i % 2 == 0 {
                    list(p, one)
                } else {
                    list(two, p)
                }
            })
            .collect();
        let grid = rows.join(",");
        s.set(
            wall,
            format!("UNIFORM_SURFACE('',25,25,({grid}),.UNSPECIFIED.,.F.,.F.,.F.)"),
        );
        s.set(
            shell,
            format!("CLOSED_SHELL('',({}))", row(&vec![face; times])),
        );
        assert_eq!(damage_of(&s.read(), "Wall"), Shape(wanted.into()));
    }
}

/// What a wall that a curve leaves behind is made of, in the first records of a file: the profile of
/// a barrel in 1 to 3, the origin in 4, up in 5, the profile in 6, the axis in 7 and the way in 9
fn profiled(profile: &str) -> Sample {
    let mut s = Sample::default();
    for (x, z) in [(3.0, 0.0), (4.0, 2.0), (3.0, 4.0), (0.0, 0.0)] {
        s.point(x, 0.0, z);
    }
    s.direction("0.,0.,1.");
    s.add(profile);
    s.add("AXIS1_PLACEMENT('',#4,#5)");
    s.direction("1.,0.,0.");
    s.add("VECTOR('',#5,2.)");
    s.point(0.0, 0.0, -1.0);
    s.add("AXIS2_PLACEMENT_3D('',#10,#5,#8)");
    s
}

const PROFILE: &str = "B_SPLINE_CURVE_WITH_KNOTS('',2,(#1,#2,#3),.UNSPECIFIED.,.F.,.F.,(3,3),\
                       (0.,1.),.UNSPECIFIED.)";

fn strange(kind: &str) -> StepFault {
    let kind = kind.into();
    StepFault::Surface { kind, faces: 1 }
}

#[test]
fn a_wall_that_a_curve_leaves_behind_is_read_turned_or_pulled() {
    let turned = ("turned", PROFILE, "SURFACE_OF_REVOLUTION('',#6,#7)");
    let pulled = (
        "extruded",
        "CIRCLE('',#11,3.)",
        "SURFACE_OF_LINEAR_EXTRUSION('',#6,#9)",
    );
    for (how, profile, side) in [turned, pulled] {
        let mut s = profiled(profile);
        let body = s.bar_with("wall", 3.0, 4.0, side);
        let c = s.context();
        s.part("Wall", &[body], c);
        let m = s.read();
        let shape = m.body("Wall").unwrap().shape.as_ref().unwrap();
        let own = shape.painted.solid();
        assert!(shape.off < 1e-6);
        assert_eq!(own.face_count(), 3);
        if how == "turned" {
            assert_near(volume(own), BARREL, 0.05);
            assert_near(own.bounds().high.x, 3.5, 0.002);
            assert!(is_free(own) && cylinder_of(own).is_none());
        } else {
            assert_near(volume(own), 36.0 * PI, 0.05);
            assert_near(own.bounds().high.x, 3.0, 0.002);
            assert_near(cylinder_of(own).unwrap(), 3.0, 1e-9);
            assert!(!is_free(own));
        }
        // a line has no ends
        for (curve, kind) in [
            ("LINE('',#4,#9)", "line"),
            ("HYPERBOLA('',#11,1.,1.)", "hyperbola"),
            ("PARABOLA('',#11,1.)", "parabola"),
            ("OFFSET_CURVE_3D('',#4,1.,.F.,#5)", "offset curve 3d"),
            (
                "TRIMMED_CURVE('',#11,(#1),(#3),.F.,.CARTESIAN.)",
                "trimmed curve that runs backward",
            ),
        ] {
            let mut own = s.clone();
            own.set(Link(6), curve);
            assert_eq!(
                fault_of(&own.read(), "Wall"),
                strange(&format!("{how} {kind}"))
            );
        }
        let shifted = read(&changed(&s.text(), "'',#6,#", "'',#6,#8,#")).unwrap();
        assert_eq!(damage_of(&shifted, "Wall"), BadSyntax);
        if how == "turned" {
            continue;
        }
        for (new, wanted) in [
            ("#5,0.", BadNumber),
            ("#5,-2.", BadNumber),
            ("#5,'2.'", BadSyntax),
            ("#5", BadSyntax),
            ("$,2.", BadSyntax),
        ] {
            let mut own = s.clone();
            own.set(Link(9), format!("VECTOR('',{new})"));
            assert_eq!(damage_of(&own.read(), "Wall"), wanted, "{new}");
        }
    }
}

#[test]
fn an_outline_that_names_its_edges_a_hundred_thousand_times_is_refused_and_the_other_body_is_read()
{
    let mut s = profiled(PROFILE);
    let c = s.context();
    let wall = s.bar_with("wall", 3.0, 4.0, "SURFACE_OF_REVOLUTION('',#6,#7)");
    s.part("Wall", &[wall], c);
    let other = s.bar("other", 3.0, 4.0);
    s.part("Other", &[other], c);
    // the third outline of a bar is that of its wall
    let ring = s.all("EDGE_LOOP")[2];
    let edges = s.get(ring);
    let edges = &edges["EDGE_LOOP('',(".len()..edges.len() - 2];
    let many = vec![edges; 25_000].join(",");
    s.set(ring, format!("EDGE_LOOP('',({many}))"));
    let m = s.read();
    match fault_of(&m, "Wall") {
        StepFault::Broken(e) => assert_eq!(e.kind, TrimmedErrorKind::OpenEdge),
        other => panic!("{other}"),
    }
    let other = m.body("Other").unwrap().solid().unwrap();
    assert_near(volume(other), 36.0 * PI, 0.05);
}

#[test]
fn a_turned_oval_counts_as_the_half_that_the_file_cuts_off_and_otherwise_as_its_outlines_say() {
    // 5 wide in the middle and 3 at both ends
    let wanted = 25.0 * PI * (4.0 - 16.0 / 3.0 / 6.25);
    let cuts = [
        ("", true),
        (
            "(PARAMETER_VALUE(-1.5707963)),(PARAMETER_VALUE(1.5707963))",
            true,
        ),
        ("(#1),(#2)", true),
        ("(#1,PARAMETER_VALUE(-1.)),(PARAMETER_VALUE(1.),#2)", true),
        // the other half has its outside on the inside
        (
            "(PARAMETER_VALUE(1.5707963)),(PARAMETER_VALUE(4.712389))",
            false,
        ),
        ("(#2),(#1)", false),
    ];
    for (axis, side) in [("0.,-1.,0.", "1.,0.,0."), ("0.,1.,0.", "-1.,0.,0.")] {
        for (cut, is_good) in cuts {
            let mut s = Sample::default();
            for z in [-0.5, 4.5, 0.0] {
                s.point(0.0, 0.0, z);
            }
            s.direction("0.,0.,1.");
            s.add("AXIS1_PLACEMENT('',#3,#4)");
            let middle = s.turned_frame([0.0, 0.0, 2.0], axis, side);
            let mut profile = s.add(format!("ELLIPSE('',{middle},5.,2.5)"));
            if !cut.is_empty() {
                profile = s.add(format!("TRIMMED_CURVE('',{profile},{cut},.T.,.PARAMETER.)"));
            }
            let side = format!("SURFACE_OF_REVOLUTION('',{profile},#5)");
            let body = s.bar_with("wall", 3.0, 4.0, &side);
            let c = s.context();
            s.part("Wall", &[body], c);
            let m = s.read();
            match m.body("Wall").unwrap().solid() {
                Ok(solid) if is_good => assert_near(volume(solid), wanted, 0.2),
                Err(_) if !is_good => {}
                other => panic!("{cut}: {other:?}"),
            }
            if cut != "(#1),(#2)" {
                continue;
            }
            for bad in ["(),()", "(#1),()", "(#1),('2')", "(#1),(#2,#2,#2)", "$,$"] {
                let m = read(&changed(&s.text(), cut, bad)).unwrap();
                assert_eq!(damage_of(&m, "Wall"), BadSyntax, "{bad}");
            }
        }
    }
}
