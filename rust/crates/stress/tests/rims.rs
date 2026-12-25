//! Rounds on several edges of a rim at once, against what each one leaves when it is made alone

use feruscad_kernel::trig::sin_cos;
use feruscad_kernel::{EdgeError, Solid, Tolerance, V3, v3};
use feruscad_stress::dice::Dice;
use rayon::prelude::*;

const STANDARD: Tolerance = Tolerance::STANDARD;

fn ring(around: &[f64], size: f64, z: f64) -> Vec<V3> {
    let place = |a: &f64| {
        let (s, c) = sin_cos(a.to_radians());
        v3(size * c, size * s, z)
    };
    around.iter().map(place).collect()
}

/// A block with slanted sides, and the rounds on some edges of its top
struct Rim {
    block: Solid,
    /// The middles of the edges
    edges: Vec<V3>,
    radius: f64,
}

/// How rounds that are made at once compare with those that are made alone
enum Rounded {
    /// One of them does not fit by itself
    NotAlone,
    /// They do not fit together
    NoRoomTogether,
    /// By which share of what they take away they differ
    Off(f64),
}

impl Rim {
    /// 3 to 6 slanted sides. `low` and `high` limit the width of the top as a share of that of the
    /// bottom
    fn new(d: &mut Dice, low: f64, high: f64) -> Self {
        let n = 3 + d.row(4);
        let turn = d.between(0.0, 360.0);
        let around: Vec<f64> = (0..n)
            .map(|k| turn + 360.0 * (k as f64 + d.between(-0.3, 0.3)) / n as f64)
            .collect();
        let top = ring(&around, 15.0 * d.between(low, high), 14.0);
        let points = [ring(&around, 15.0, 0.0), top.clone()].concat();
        let radius = d.between(0.5, 5.0);
        let chosen = 2 + d.row(n - 1);
        Self {
            block: Solid::hull_of_points(&points).unwrap(),
            edges: (0..chosen)
                .map(|k| (top[k] + top[(k + 1) % n]) * 0.5)
                .collect(),
            radius,
        }
    }

    fn rounded(&self, places: &[V3]) -> Result<Solid, EdgeError> {
        let edges = self.block.edges_at(places).unwrap();
        self.block.fillet(&edges, self.radius, STANDARD)
    }

    /// On a shape without dents both have to be the same: a round takes away what its ball cannot
    /// reach, and no more. The facets of both may differ
    fn judge(&self) -> Rounded {
        let mut right = self.block.clone();
        for &place in &self.edges {
            let Ok(one) = self.rounded(&[place]) else {
                return Rounded::NotAlone;
            };
            right = right.intersect(&one).unwrap();
        }
        match self.rounded(&self.edges) {
            Ok(whole) => {
                assert!(
                    whole.to_mesh().to_solid().is_ok() && whole.self_crossing().unwrap().is_none()
                );
                let taken = self.block.volume() - right.volume();
                Rounded::Off((whole.volume() - right.volume()).abs() / taken)
            }
            Err(EdgeError::NoRoom(_)) => Rounded::NoRoomTogether,
            Err(e) => panic!("{} mm: {e}", self.radius),
        }
    }
}

/// Checks 60 blocks. Large rounds that fit alone may have no room together, but at most `spare`
/// times
#[track_caller]
fn check_rims(seed: u64, low: f64, high: f64, spare: usize) {
    let mut d = Dice::new(seed);
    let rims: Vec<Rim> = (0..60).map(|_| Rim::new(&mut d, low, high)).collect();
    let judged: Vec<Rounded> = rims.par_iter().map(Rim::judge).collect();
    let mut refused = 0;
    let mut same = 0;
    for (i, j) in judged.iter().enumerate() {
        match j {
            Rounded::NotAlone => {}
            Rounded::NoRoomTogether => refused += 1,
            Rounded::Off(off) => {
                let edges = rims[i].edges.len();
                assert!(*off < 4e-3, "block {i} with {edges} edges is off by {off}");
                same += 1;
            }
        }
    }
    assert!(refused <= spare, "{refused} blocks refused");
    assert_eq!(same + refused, 60);
}

#[test]
fn rounds_on_the_rim_of_a_slanted_block_are_what_each_leaves_of_the_others() {
    check_rims(1, 0.7, 1.3, 0);
}

#[test]
fn rounds_on_the_rim_of_a_nearly_upright_block_are_what_each_leaves_of_the_others() {
    check_rims(2, 0.98, 1.02, 0);
}

#[test]
fn rounds_on_the_rim_of_a_steep_block_are_what_each_leaves_of_the_others() {
    check_rims(3, 0.4, 0.7, 1);
}
