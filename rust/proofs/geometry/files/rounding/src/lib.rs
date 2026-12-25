//! Proofs with Kani of how far `point_in_file` moves a point. `Files.lean` beside this folder takes
//! them as its conditions

#[cfg(kani)]
mod proofs {
    use bloodcad_kernel::{point_in_file, v3};

    /// Checks one number of a point, which is any up to `far` on both sides of zero. The others are
    /// rounded alike, one by one
    ///
    /// The difference is exact: both numbers are within a factor of two of each other, or so small
    /// that the limit is far away
    fn moves_at_most(far: f64, half: f64) {
        let (x, y, z) = (kani::any(), kani::any(), kani::any());
        let place = v3(x, y, z);
        let there = point_in_file(place);
        for (was, is) in [(x, there.x), (y, there.y), (z, there.z)] {
            if was.abs() <= far {
                assert!((is - was).abs() <= half);
            }
        }
        kani::cover!(x.abs() <= far && (there.x - x).abs() == half);
    }

    #[kani::proof]
    fn a_number_up_to_256_moves_by_half_a_step_there() {
        moves_at_most(256.0, 1.0 / 131_072.0);
    }

    #[kani::proof]
    fn a_number_up_to_2048_moves_by_half_a_step_there() {
        moves_at_most(2048.0, 1.0 / 16_384.0);
    }

    #[kani::proof]
    fn a_number_that_a_file_may_hold_moves_by_half_a_step_there() {
        moves_at_most(100_000.0, 1.0 / 256.0);
    }

    /// The limit is no larger than it has to be
    #[kani::proof]
    #[kani::should_panic]
    fn a_smaller_limit_is_wrong() {
        moves_at_most(100_000.0, 1.0 / 257.0);
    }
}
