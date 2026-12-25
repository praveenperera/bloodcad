//! Parts pulled away from each other, so that each one shows

use feruscad_kernel::trig::{cos, sin};
use feruscad_kernel::{Bounds, V3, v3};

use crate::camera::radians;
use crate::mesh::bounds_of;

/// A part whose middle is nearer to that of all parts has no way of its own, in mm
const NO_WAY: f64 = 1e-3;

/// How far each part moves in a fully exploded view, by the boxes around all of them
///
/// A part goes away from the middle of all, and one that sits there goes to the side. For a view that
/// is exploded less, take that share of each step. `viewer.html` moves its parts by the same steps
pub fn explode_steps(parts: &[Bounds]) -> Vec<V3> {
    let whole = bounds_of(parts.iter().flat_map(|b| [b.low, b.high]));
    let (middle, across) = (whole.center(), whole.size().len());
    let step = |(i, part): (usize, &Bounds)| {
        let way = part.center() - middle;
        let far = way.len();
        if far >= NO_WAY {
            return way * (1.2 + 0.25 * across / far);
        }
        let turn = radians(360.0 * i as f64 / parts.len() as f64);
        let up = if i % 2 == 1 { 0.15 } else { -0.15 };
        v3(0.35 * cos(turn), 0.35 * sin(turn), up) * across
    };
    parts.iter().enumerate().map(step).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(low: V3, size: f64) -> Bounds {
        Bounds {
            low,
            high: low + v3(size, size, size),
        }
    }

    #[test]
    fn parts_move_away_from_the_middle_of_all() {
        // a lid over a box, which are 10 mm apart in the middle
        let steps = explode_steps(&[
            cube(v3(0.0, 0.0, 0.0), 10.0),
            cube(v3(0.0, 0.0, 10.0), 10.0),
        ]);
        let across = 600.0_f64.sqrt();
        for (step, sign) in steps.iter().zip([-1.0, 1.0]) {
            assert_eq!((step.x, step.y), (0.0, 0.0));
            assert!((step.z - sign * (6.0 + 0.25 * across)).abs() < 1e-9);
        }
    }

    #[test]
    fn parts_around_one_middle_go_different_ways() {
        let steps = explode_steps(&[cube(v3(0.0, 0.0, 0.0), 10.0), cube(v3(3.0, 3.0, 3.0), 4.0)]);
        assert!(steps.iter().all(|s| s.len() > 5.0));
        assert!((steps[0] - steps[1]).len() > 10.0);
        assert!(explode_steps(&[]).is_empty());
    }
}
