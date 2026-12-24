//! Surfaces of a file whose numbers must come out as they were made

use bloodcad_kernel::{
    Affine, Axis, Direction, FoundSurface, Loop, Path, Profile, RoundOptions, Solid, Sureness,
    Surface, Tolerance, V2, V3, cone, cylinder, revolve, v2, v3,
};

use super::files::{stored, written};
use crate::support::{assert_at, assert_near, raised, rod, shifted, stood};

/// A cone between two radii, up from a place
fn funnel(low: f64, high: f64, height: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        ..RoundOptions::default()
    };
    cone(low, high, height, options).unwrap()
}

/// A solid of revolution from its half outline of radii and heights
fn turned(points: &[[f64; 2]]) -> Solid {
    let points: Vec<_> = points.iter().map(|&[r, z]| v2(r, z)).collect();
    let profile = Profile::new(Loop::polygon(&points).unwrap()).unwrap();
    revolve(&profile, 360.0, Tolerance::default()).unwrap()
}

/// The only cone that a file shows
fn only_cone(read: &Solid) -> (Axis, f64, FoundSurface) {
    let found = read.find_surfaces(None).unwrap();
    let mut cones = found.into_iter().filter_map(|f| match f.surface {
        Surface::Cone { axis, degrees, .. } => Some((axis, degrees, f)),
        _ => None,
    });
    let only = cones.next().expect("a cone");
    assert!(cones.next().is_none());
    only
}

fn tilted() -> Affine {
    Affine::turn_x(33.0)
        .then(Affine::turn_z(41.0))
        .then(Affine::shift(v3(20.0, -15.0, 7.0)))
}

#[test]
fn the_point_of_a_drilled_hole_keeps_its_angle_in_a_file() {
    // the tip is the only corner that tells the angle well, since the rim lies on cones of any angle
    for radius in [1.0, 2.0, 4.0] {
        let deep = radius / 2.0;
        let tip = v3(3.0, 2.0, 3.0);
        let part = stood(20.0, 20.0, 10.0);
        let part = shifted(&part, -10.0, -10.0, 0.0);
        let bore = turned(&[[0.0, 0.0], [radius, deep], [radius, 9.0], [0.0, 9.0]]);
        let part = part.cut(&shifted(&bore, tip.x, tip.y, tip.z)).unwrap();
        let part = part.moved(tilted()).unwrap();
        for (read, slack) in [(written(&part, 4), 0.005), (stored(&part), 1e-4)] {
            let (axis, degrees, found) = only_cone(&read);
            assert_eq!(found.sureness, Sureness::Sure);
            assert_near(degrees, 63.434_948_8, slack);
            assert_at(axis.through, tilted().point(tip), 0.02 * slack);
        }
    }
}

#[test]
fn the_blunt_end_of_a_pin_is_a_cone_in_a_file() {
    // its facets lie deeper across the axis than across the slanted side, and the more the blunter it is
    for (height, degrees) in [(1.0, 82.874_983_7), (2.0, 75.963_756_5)] {
        let half = [
            v2(0.0, 0.0),
            v2(8.0, 0.0),
            v2(8.0, 10.0),
            v2(0.0, 10.0 + height),
        ];
        let half = Profile::new(Loop::polygon(&half).unwrap()).unwrap();
        let part = revolve(&half, 360.0, Tolerance::default()).unwrap();
        let read = stored(&part.moved(tilted()).unwrap());
        let (_, found, claim) = only_cone(&read);
        assert_near(found, degrees, 1e-3);
        assert_near(claim.around, 360.0, 1e-3);
    }
}

#[test]
fn a_cone_that_something_cuts_near_its_rim_is_whole() {
    // the side of the disc leaves corners on the middle of a facet at the rim, where it is deepest
    let disc = cylinder(24.0, 5.0, RoundOptions::default()).unwrap();
    let at = v3(-20.0, 10.0, 2.5);
    let bore = rod(2.5, 4.0, at + v3(0.0, 0.0, 2.0), Direction::Z);
    let part = disc
        .cut(&bore)
        .unwrap()
        .cut(&funnel(0.0, 2.5, 1.25, at + v3(0.0, 0.0, -1.25)))
        .unwrap();
    let recorded = |t| {
        matches!(
            part.surface(part.face_numbers()[t]),
            Some(Surface::Cone { .. })
        )
    };
    let whole = part.triangles().filter(|&t| recorded(t)).count();
    for read in [written(&part, 4), stored(&part)] {
        let (_, degrees, found) = only_cone(&read);
        assert_near(degrees, 63.434_948_8, 1e-2);
        assert!(
            found.triangles.len() + 2 >= whole,
            "{} of {whole}",
            found.triangles.len()
        );
    }
}

/// A rectangle whose corners are one cubic curve each, as drawing programs write a quarter of a circle
/// for `grip` = 0.5523
fn drawn_plate(half: V2, r: f64, grip: f64) -> Solid {
    let (x, y, k) = (half.x, half.y, r * (1.0 - grip));
    let mut p = Path::start(v2(r - x, -y)).unwrap();
    for [a, b, c, d] in [
        [v2(x - r, -y), v2(x - k, -y), v2(x, k - y), v2(x, r - y)],
        [v2(x, y - r), v2(x, y - k), v2(x - k, y), v2(x - r, y)],
        [v2(r - x, y), v2(k - x, y), v2(-x, y - k), v2(-x, y - r)],
        [v2(-x, r - y), v2(-x, k - y), v2(k - x, -y), v2(r - x, -y)],
    ] {
        p.line_to(a).unwrap();
        p.cubic_to(b, c, d).unwrap();
    }
    raised(p.close().unwrap(), 5.0, Tolerance::default())
}

#[test]
fn no_facet_beside_a_cylinder_reaches_out_of_it() {
    // such a corner follows a circle for a while and then leaves it, facet by facet
    for grip in [0.45, 0.552_284_749_8] {
        for (decimals, slack) in [(3, 4e-3), (4, 4e-4)] {
            for half in [v2(8.0, 4.0), v2(8.0, 4.5), v2(9.5, 5.0)] {
                let plate = drawn_plate(half, 2.0, grip);
                let plate = plate.moved(Affine::turn_z(30.0)).unwrap();
                let read = written(&plate, decimals);
                for f in read.find_surfaces(None).unwrap() {
                    let Surface::Cylinder { axis, radius, .. } = f.surface else {
                        continue;
                    };
                    let way = axis.direction.vector();
                    for &t in &f.triangles {
                        let out = read.triangle(t).map(|p| {
                            let side = p - axis.through;
                            (side - way * side.dot(way)).len() - radius
                        });
                        let beyond = out.iter().filter(|&&o| o > slack).count();
                        assert!(beyond < 2, "{half:?} {grip} {decimals}: {out:?}");
                    }
                }
            }
        }
    }
}
