use std::f64::consts::TAU;

use super::*;
use crate::trig::{cos, sin};
use crate::{Mesh, Sampling, ThinParts};

/// Numbers from -1 to 1, always the same for a seed
struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }

    fn place(&mut self, size: f64) -> V3 {
        v3(self.next(), self.next(), self.next()) * size
    }

    /// Loose triangles in a cube of 10 mm. `flat` makes heaps of them that face alike
    fn heap(&mut self, count: usize, is_alike: bool) -> Vec<[V3; 3]> {
        (0..count)
            .map(|_| {
                let at = self.place(5.0);
                let [a, b, c] = [(); 3].map(|()| at + self.place(1.5));
                let is_up = (b - a).cross(c - a).dot(at) > 0.0;
                if is_up || !is_alike {
                    [a, b, c]
                } else {
                    [a, c, b]
                }
            })
            .collect()
    }
}

fn surrounding(triangles: &[[V3; 3]]) -> Surrounding {
    let boxes = triangles.iter().map(Bounds::of).collect();
    Surrounding::over(&BoxTree::new(boxes), |t| triangles[t])
}

fn full(triangles: &[[V3; 3]], p: V3) -> f64 {
    let sum = triangles
        .iter()
        .fold(0.0, |sum, &t| sum + solid_angle(t, p));
    sum / (4.0 * PI)
}

/// Half of a ball of 5 mm with rough facets, open to the side of `z`. In its middle the number is
/// close to one half
fn half_ball(dice: &mut Dice) -> Vec<[V3; 3]> {
    const AROUND: usize = 24;
    const UP: usize = 7;
    let places: Vec<V3> = (0..UP * AROUND)
        .map(|k| {
            let turn = TAU * (k % AROUND) as f64 / AROUND as f64;
            let down = 0.5 * PI * (k / AROUND) as f64 / (UP - 1) as f64;
            let at = v3(cos(down) * cos(turn), cos(down) * sin(turn), -sin(down));
            at * 5.0 + dice.place(0.2)
        })
        .collect();
    let corner = |up: usize, k: usize| places[up * AROUND + k % AROUND];
    (0..(UP - 1) * AROUND)
        .flat_map(|t| {
            let (up, k) = (t / AROUND, t % AROUND);
            let [a, b] = [corner(up, k), corner(up, k + 1)];
            let [c, d] = [corner(up + 1, k + 1), corner(up + 1, k)];
            [[a, c, b], [a, d, c]]
        })
        .collect()
}

#[test]
fn a_group_is_never_farther_off_than_its_error_says() {
    let mut stack = Vec::new();
    let mut worst = [0.0f64; 2];
    for seed in 1..=60 {
        let mut dice = Dice::new(seed);
        let triangles = dice.heap(3 + seed as usize * 4, seed % 2 == 0);
        let around = surrounding(&triangles);
        for _ in 0..200 {
            let p = dice.place(25.0);
            let exact = full(&triangles, p);
            let quick = around.seen_from(p, &mut stack);
            let closer = Closer::to(&around, p, &mut stack).rough();
            for (worst, Rough { number, error }) in worst.iter_mut().zip([quick, closer]) {
                let off = (number - exact).abs();
                assert!(
                    off <= error + 1e-12,
                    "seed {seed} at {p:?}: {off} > {error}"
                );
                if error > 1e-6 {
                    *worst = worst.max(off / error);
                }
            }
        }
    }
    // the errors are of some use, not far above everything
    assert!(worst.iter().all(|&share| share > 0.2), "{worst:?}");
}

#[test]
fn the_side_of_a_level_is_that_of_every_triangle_on_its_own() {
    let mut stack = Vec::new();
    let (mut turned, mut inside) = (0, 0);
    for seed in 1..=40 {
        let mut dice = Dice::new(seed);
        let triangles = half_ball(&mut dice);
        let around = surrounding(&triangles);
        for _ in 0..100 {
            let p = dice.place(0.4);
            let exact = full(&triangles, p);
            let is_in = exact.abs() > 0.5;
            let number = around.winding(p, &mut stack);
            assert_eq!(number.abs() > 0.5, is_in, "seed {seed} at {p:?}");
            inside += usize::from(is_in);
            let quick = around.seen_from(p, &mut stack).number;
            turned += usize::from((quick.abs() > 0.5) != is_in);
            // a level right next to the number takes nearly every triangle
            for level in [exact - 1e-6, exact + 1e-6] {
                let number = around.winding_beside([level; 2], p, &mut stack);
                assert_eq!(number > level, exact > level, "seed {seed} at {p:?}");
            }
        }
    }
    // the quick number alone is on the other side at some of them
    assert!(
        turned > 100 && (1000..3000).contains(&inside),
        "{turned} turned, {inside} inside"
    );
}

#[test]
fn a_number_far_from_the_levels_is_the_quick_one() {
    let triangles = half_ball(&mut Dice::new(7));
    let around = surrounding(&triangles);
    let mut stack = Vec::new();
    for (at, is_in) in [(v3(0.0, 0.0, -3.0), true), (v3(0.0, 0.0, 4.0), false)] {
        let quick = around.seen_from(at, &mut stack).number;
        assert_eq!(around.winding(at, &mut stack), quick);
        assert_eq!(quick > 0.5, is_in);
        assert_ne!(quick, full(&triangles, at));
    }
}

#[test]
fn the_skin_over_a_hole_lies_where_every_triangle_puts_it() {
    /// Where something turns from inside to outside on the way up
    fn height(is_in: impl Fn(V3) -> bool, x: f64, y: f64) -> f64 {
        let (mut low, mut high) = (-1.0, 1.0);
        for _ in 0..20 {
            let z = 0.5 * (low + high);
            if is_in(v3(x, y, z)) {
                low = z;
            } else {
                high = z;
            }
        }
        low
    }
    let mut worst = 0.0f64;
    for seed in 1..=6 {
        let mut triangles = half_ball(&mut Dice::new(seed));
        // the skin ends at the box around all triangles, so a speck above makes room for it
        let speck = [ORIGIN, v3(0.01, 0.0, 0.0), v3(0.0, 0.01, 0.0)];
        triangles.push(speck.map(|p| p + v3(0.0, 0.0, 3.0)));
        let mesh = Mesh::from_places(&triangles).unwrap();
        let cells = Sampling::cell(0.5).unwrap();
        let made = mesh.voxel_repair(cells, ThinParts::LeaveOut).unwrap();
        for [x, y] in [
            [0.0, 0.0],
            [1.0, 0.5],
            [-1.0, 1.5],
            [0.5, -2.0],
            [-2.0, -1.0],
        ] {
            let asked = height(|p| full(&triangles, p) > 0.5, x, y);
            let is = height(|p| made.winding_at(p) > 0.5, x, y);
            worst = worst.max((is - asked).abs());
        }
    }
    // the quick number alone, with the right side everywhere, is 0.009 mm off
    assert!(worst < 0.004, "{worst} mm off");
}
