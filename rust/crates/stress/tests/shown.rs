//! The surfaces found in files, against those that the parts were made with

use bloodcad_stress::machined::Machined;
use bloodcad_stress::shown::{ShownVerdict, shown_judge};
use bloodcad_stress::stored::Digits;

fn told(family: Machined, seed: u64, digits: Digits) -> ShownVerdict {
    shown_judge(family, seed, digits).unwrap()
}

#[test]
fn drilled_and_turned_parts_show_every_round_face_in_a_file() {
    for digits in [Digits::Binary, Digits::Decimal(4)] {
        for family in [Machined::Drilled, Machined::Turned] {
            let mut faces = 0;
            for seed in 1..=30 {
                let v = told(family, seed, digits);
                assert_eq!(v.missed, [""; 0], "{} {seed}", family.name());
                assert_eq!(v.faults, [""; 0], "{} {seed}", family.name());
                faces += v.faces;
            }
            assert!(faces > 70, "{}: {faces}", family.name());
        }
    }
}

#[test]
fn a_corner_of_another_curve_gives_no_sure_circle_that_it_leaves() {
    // on these the search once took facets in that lie outside of the circle
    for seed in [5, 10, 30, 32, 79] {
        let v = told(Machined::Milled, seed, Digits::Decimal(4));
        assert_eq!(v.faults, [""; 0], "{seed}");
        assert!(v.faces > 0);
    }
}

#[test]
fn a_cone_that_something_cuts_near_its_rim_is_found() {
    for seed in [67, 78, 100, 315] {
        let v = told(Machined::Drilled, seed, Digits::Binary);
        assert_eq!(v.missed, [""; 0], "{seed}");
        assert_eq!(v.faults, [""; 0], "{seed}");
        assert!(v.faces > 0);
    }
}
