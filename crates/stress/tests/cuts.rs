//! Many small cuts into one large part

use feruscad_kernel::{FileMesh, RingOptions, Tolerance, sphere};
use feruscad_stress::cuts::{Pits, cut_judge, large_ball};

#[test]
fn pits_one_after_the_other_in_a_round_part_come_out_the_same_when_nothing_is_left_out() {
    let options = RingOptions {
        tolerance: Tolerance::new(10.0, 5.0).unwrap(),
        ..RingOptions::default()
    };
    let v = cut_judge(&sphere(50.0, options).unwrap(), 25).unwrap();
    assert_eq!(v.faults, [""; 0]);
    assert_eq!((v.steps, v.kept), (25, 25));
}

#[test]
fn a_part_stays_clean_while_pits_are_cut_into_it() {
    // two slivers side by side took their edge back and forth, and then every later cut went over
    // the whole part
    let mut part = large_ball(20_000.0).unwrap();
    let mut pits = Pits::new(&part, 202);
    for i in 0..40 {
        part = part.cut(&pits.next_tool().unwrap()).unwrap();
        assert!(part.is_at_rest(), "pit {i}");
    }
    assert!(part.triangle_count() > 15_000);
    assert!(FileMesh::new([&part]).is_ok());
}
