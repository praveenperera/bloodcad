use feruscad_kernel::Limit;
use feruscad_units::Length;

use super::{judge_sides, not_judged};
use crate::design::Design;
use crate::part::Part;
use crate::point::Point3;
use crate::printer::Printer;
use crate::report::Basis;
use crate::report::Verdict;
use crate::solid::Solid;

#[test]
fn checks_that_ended_early_name_every_part_of_the_finished_object() {
    let block = Solid::cylinder(Length::mm(5.0), Length::mm(5.0), Point3::ORIGIN).unwrap();
    let parts = vec![
        Part::reference("motor", &block).unwrap(),
        Part::new("base", &block).unwrap(),
    ];
    let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap();
    let answer = not_judged(&design.piece_set(), Limit::Time);
    let names: Vec<&str> = answer.parts.iter().map(|name| name.as_str()).collect();
    assert_eq!(names, ["base", "motor"]);
}

#[test]
fn a_size_that_is_no_number_is_not_clear_and_hides_no_other_verdict() {
    let fits = [-1.0, -2.0, -3.0];
    assert_eq!(judge_sides(fits, fits), (Verdict::Holds(Basis::Bounded), 0));
    assert_eq!(judge_sides(fits, [-1.0, 0.5, -3.0]), (Verdict::NotClear, 1));
    assert_eq!(
        judge_sides([-1.0, -2.0, 4.0], fits),
        (Verdict::Fails(Basis::Bounded), 2)
    );
    // sorting puts one sign of it above all numbers and the other below
    for none in [f64::NAN, -f64::NAN] {
        for axis in 0..3 {
            let mut unknown = [30.0; 3];
            unknown[axis] = none;
            let wanted = (Verdict::NotClear, axis);
            assert_eq!(judge_sides(unknown, unknown), wanted);
            assert_eq!(judge_sides(fits, unknown), wanted);
            assert_eq!(judge_sides(unknown, fits), wanted);
        }
    }
}
