//! Parts moved away from each other, so that each one shows

use std::f64::consts::TAU;

use feruscad_kernel::trig::{cos, sin};
use feruscad_kernel::{Bounds, V3, v3};

/// How far from the middle of all parts another part is in the middle too, in mm
const AT_CENTER: f64 = 1e-3;

/// How far each part moves when the parts are apart as far as they go, from the boxes around them in place
///
/// Each one moves straight away from the middle of all of them. Parts that lie around that middle go to the
/// side, one after the other around a circle. A smaller step apart is the same part of each way, and one part
/// alone stays
pub fn apart(parts: &[Bounds]) -> Vec<V3> {
    if parts.len() < 2 {
        return vec![v3(0.0, 0.0, 0.0); parts.len()];
    }
    let whole = parts.iter().copied().fold(Bounds::NONE, Bounds::join);
    let long = whole.size().len();
    let way = |(i, part): (usize, &Bounds)| {
        let out = part.center() - whole.center();
        let far = out.len();
        if far >= AT_CENTER {
            return out * (1.2 + 0.25 * long / far);
        }
        let angle = TAU * i as f64 / parts.len() as f64;
        let up = if i % 2 == 0 { -0.15 } else { 0.15 };
        v3(0.35 * cos(angle), 0.35 * sin(angle), up) * long
    };
    parts.iter().enumerate().map(way).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn around(center: V3, size: f64) -> Bounds {
        let half = v3(size, size, size) * 0.5;
        Bounds {
            low: center - half,
            high: center + half,
        }
    }

    #[test]
    fn parts_move_straight_away_from_the_middle_of_all_of_them() {
        let (low, high) = (v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 20.0));
        let [down, up] = apart(&[around(low, 10.0), around(high, 10.0)])[..] else {
            panic!("a way for each part");
        };
        assert!(up.z > 12.0 && down.z < -12.0);
        assert_eq!([up.x, up.y, down.x, down.y], [0.0; 4]);
    }

    #[test]
    fn a_part_alone_stays() {
        assert_eq!(apart(&[]), []);
        assert_eq!(
            apart(&[around(v3(1.0, 2.0, 3.0), 10.0)]),
            [v3(0.0, 0.0, 0.0)]
        );
    }

    #[test]
    fn parts_in_the_middle_go_to_different_sides() {
        let ways = apart(&[20.0, 10.0, 5.0].map(|size| around(v3(1.0, 2.0, 3.0), size)));
        for (i, one) in ways.iter().enumerate() {
            assert!(one.len() > 5.0);
            for other in &ways[i + 1..] {
                assert!((*one - *other).len() > 5.0);
            }
        }
    }
}
