use super::judge_sides;
use crate::report::Basis;
use crate::report::Verdict;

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
