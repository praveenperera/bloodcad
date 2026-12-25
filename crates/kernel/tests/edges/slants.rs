//! Work on slanted cuts, and small parts beside the work

use feruscad_kernel::trig::tan;
use feruscad_kernel::{Affine, ChamferSize, EdgeError, ORIGIN, Solid, Tolerance, v3};

use super::support::{
    GAP, STANDARD, around, assert_near, cornered, edges_where, every_edge, fineness, rod_of,
    round_to, stood,
};

/// Works on all edges of a round rod cut at an angle, and on the foot of the same rod on a slanted
/// plate
///
/// Every result has to be one clean solid, or a refusal. Gives the number of refusals
fn slanted_work(degrees: f64, t: Tolerance) -> usize {
    let place = |x: f64, y: f64, z: f64| {
        Affine::shift(v3(x, y, z))
            .then(Affine::turn_y(degrees))
            .then(Affine::shift(v3(0.0, 0.0, 14.0)))
    };
    let above = stood(80.0, 80.0, 60.0).moved(place(-40.0, -40.0, 0.0));
    let rod = rod_of(5.0, 30.0, ORIGIN, t).cut(&above.unwrap()).unwrap();
    let plate = stood(60.0, 40.0, 10.0).moved(place(-30.0, -20.0, -10.0));
    let low = 13.0 - 5.0 * tan(degrees.to_radians());
    let boss = plate
        .unwrap()
        .union(&rod_of(5.0, 40.0, v3(0.0, 0.0, low), t))
        .unwrap();
    let foot = edges_where(&boss, |turn| turn < -0.2);
    let mut refused = 0;
    for (s, edges) in [(&rod, every_edge(&rod)), (&boss, foot)] {
        for size in [0.4, 1.0] {
            for made in [
                s.fillet(&edges, size, t),
                s.chamfer(&edges, ChamferSize::Even(size), None),
            ] {
                match made {
                    Ok(m) => {
                        assert_eq!((m.shell_count(), m.euler()), (1, 2), "{degrees} {size}");
                        assert!(m.to_mesh().to_solid().is_ok(), "{degrees} {size}");
                        assert!((m.volume() - s.volume()).abs() > 0.1, "{degrees} {size}");
                    }
                    Err(EdgeError::NoRoom(_) | EdgeError::Tangled) => refused += 1,
                    Err(e) => panic!("{degrees} {size}: {e}"),
                }
            }
        }
    }
    refused
}

fn refusals(degrees: &[f64], t: Tolerance) -> usize {
    degrees.iter().map(|&a| slanted_work(a, t)).sum()
}

// on the steepest rods a round of 1 mm needs more of the sharp tip than there is

#[test]
fn slanted_cuts_leave_no_crumbs() {
    assert_eq!(refusals(&[12.0, 20.0, 27.0, 35.0], STANDARD), 0);
    assert!(refusals(&[40.0, 45.0, 52.0, 60.0], STANDARD) <= 1);
}

#[test]
fn slanted_cuts_leave_no_crumbs_with_fine_facets() {
    let fine = fineness(0.003, 4.0);
    assert_eq!(refusals(&[20.0, 35.0, 45.0], fine), 0);
    assert!(refusals(&[60.0], fine) <= 2);
}

#[test]
fn slanted_cuts_leave_no_crumbs_with_coarse_facets() {
    let coarse = fineness(0.05, 8.0);
    assert_eq!(refusals(&[12.0, 20.0, 27.0, 35.0, 45.0, 52.0], coarse), 0);
    assert!(refusals(&[40.0, 60.0], coarse) <= 2);
    assert!(refusals(&[12.0, 20.0, 35.0, 45.0, 60.0], fineness(0.2, 15.0)) <= 2);
}

/// A block of 10 mm
fn cube() -> Solid {
    stood(10.0, 10.0, 10.0)
}

#[test]
fn a_small_part_beside_a_round_stays() {
    let small = 0.1;
    let coarse = fineness(0.1, 8.0);
    let edge = [v3(0.0, 0.0, 5.0)];
    // so close to the round that a coarse tolerance reaches over it
    let beside = cube()
        .union(&around(small, small, small, v3(-0.2, -0.2, 5.0)))
        .unwrap();
    let made = round_to(&beside, &edge, 1.0, coarse).unwrap();
    let alone = round_to(&cube(), &edge, 1.0, coarse).unwrap();
    assert_eq!(made.shell_count(), 2);
    let more = made.volume() - alone.volume();
    assert_near(more, small * small * small, 1e-9);
}

#[test]
fn a_round_smaller_than_the_tolerance_leaves_whole_parts_alone() {
    let coarse = fineness(0.1, 8.0);
    let one = cube();
    let two = one
        .union(&cornered(10.0, 10.0, 10.0, v3(20.0, 0.0, 0.0)))
        .unwrap();
    let gone = |s: &Solid| {
        let made = s.fillet(&every_edge(s), 0.3, coarse).unwrap();
        assert_eq!(made.shell_count(), s.shell_count());
        s.volume() - made.volume()
    };
    assert!(gone(&one) > 1.0);
    assert_near(gone(&two), 2.0 * gone(&one), 1e-6);
    let holed = one.cut(&around(2.0, 2.0, 2.0, v3(5.0, 5.0, 5.0))).unwrap();
    let made = round_to(&holed, &[v3(0.0, 0.0, 5.0)], 0.3, coarse).unwrap();
    assert_eq!(made.shell_count(), 2);
    assert_near(holed.volume() - made.volume(), 0.09 * GAP * 10.0, 0.01);
}
