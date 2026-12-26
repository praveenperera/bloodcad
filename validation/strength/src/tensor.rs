//! Strain and stress, a plastic in layers, and what the layers feel

use std::f64::consts::PI;

use crate::point::Point;

/// A symmetric tensor: strain with its shear as half of the change of the angle, or stress in MPa
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tensor {
    /// Along x
    pub xx: f64,
    /// Along y
    pub yy: f64,
    /// Along z
    pub zz: f64,
    /// Between x and y
    pub xy: f64,
    /// Between y and z
    pub yz: f64,
    /// Between z and x
    pub zx: f64,
}

const EVEN: Tensor = Tensor {
    xx: 1.0,
    yy: 1.0,
    zz: 1.0,
    xy: 0.0,
    yz: 0.0,
    zx: 0.0,
};

impl Tensor {
    /// This and `k` times another
    pub fn plus(self, b: Self, k: f64) -> Self {
        Self {
            xx: self.xx + k * b.xx,
            yy: self.yy + k * b.yy,
            zz: self.zz + k * b.zz,
            xy: self.xy + k * b.xy,
            yz: self.yz + k * b.yz,
            zx: self.zx + k * b.zx,
        }
    }
    /// All of it `k` times
    pub fn times(self, k: f64) -> Self {
        Self::default().plus(self, k)
    }
    /// What it does to a way
    pub fn on(self, v: Point) -> Point {
        Point {
            x: self.xx * v.x + self.xy * v.y + self.zx * v.z,
            y: self.xy * v.x + self.yy * v.y + self.yz * v.z,
            z: self.zx * v.x + self.yz * v.y + self.zz * v.z,
        }
    }
    /// The sum of the three straight ones
    pub fn trace(self) -> f64 {
        self.xx + self.yy + self.zz
    }
    /// The sum of all products of two tensors, as in stress times strain
    pub fn with(self, b: Self) -> f64 {
        self.xx * b.xx
            + self.yy * b.yy
            + self.zz * b.zz
            + 2.0 * (self.xy * b.xy + self.yz * b.yz + self.zx * b.zx)
    }
    /// The three main values, the largest first
    pub fn mains(self) -> [f64; 3] {
        let middle = self.trace() / 3.0;
        let rest = self.plus(EVEN, -middle);
        let size = (rest.with(rest) / 6.0).sqrt();
        if size.is_nan() || size <= 0.0 {
            return [middle; 3];
        }
        let turned = rest.xx * (rest.yy * rest.zz - rest.yz * rest.yz)
            - rest.xy * (rest.xy * rest.zz - rest.yz * rest.zx)
            + rest.zx * (rest.xy * rest.yz - rest.yy * rest.zx);
        let angle = (turned / (2.0 * size * size * size))
            .clamp(-1.0, 1.0)
            .acos()
            / 3.0;
        let third = 2.0 * PI / 3.0;
        [0.0, -third, third].map(|by| middle + 2.0 * size * (angle + by).cos())
    }
    /// The largest of von Mises and of the main values, by size, so that a push counts as much as a pull
    pub fn whole(self) -> f64 {
        let [a, b, c] = self.mains();
        let mises = (((a - b).powi(2) + (b - c).powi(2) + (c - a).powi(2)) / 2.0).sqrt();
        mises.max(a.abs()).max(c.abs())
    }
    /// Splits it into what is along and across layers that lie on each other along `up`
    pub fn felt(self, up: Point) -> Felt {
        let side = up.square_to();
        let front = up.cross(side);
        let (on_up, on_side, on_front) = (self.on(up), self.on(side), self.on(front));
        let (a, b, c) = (on_side.dot(side), on_front.dot(front), on_side.dot(front));
        let (middle, reach) = (f64::midpoint(a, b), ((a - b) / 2.0).hypot(c));
        let across = on_up.dot(up);
        Felt {
            along: (middle + reach).max(0.0),
            along_push: (reach - middle).max(0.0),
            across: across.max(0.0),
            across_push: (-across).max(0.0),
            slide: on_up.dot(side).hypot(on_up.dot(front)),
        }
    }
    /// The sum of both products of two ways
    fn pair(a: Point, b: Point) -> Self {
        Self {
            xx: 2.0 * a.x * b.x,
            yy: 2.0 * a.y * b.y,
            zz: 2.0 * a.z * b.z,
            xy: a.x * b.y + a.y * b.x,
            yz: a.y * b.z + a.z * b.y,
            zx: a.z * b.x + a.x * b.z,
        }
    }
}

/// A plastic in layers, in MPa. Along them it is equally stiff in all directions
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stuff {
    /// The stiffness along the layers
    pub stiffness: f64,
    /// How much it gets thinner when it is pulled
    pub ratio: f64,
    /// The stiffness from one layer to the next. The slide between layers is softer by the same share
    pub across: f64,
}

impl Stuff {
    /// The same in every direction
    pub const fn even(stiffness: f64, ratio: f64) -> Self {
        Self {
            stiffness,
            ratio,
            across: stiffness,
        }
    }
    /// Whether it is the same in every direction
    pub fn is_even(self) -> bool {
        self.across == self.stiffness
    }
    /// A stuff between two, with this share of the first
    pub fn mixed(self, b: Self, share: f64) -> Self {
        let of = |x: f64, y: f64| share * x + (1.0 - share) * y;
        Self {
            stiffness: of(self.stiffness, b.stiffness),
            ratio: of(self.ratio, b.ratio),
            across: of(self.across, b.across),
        }
    }
    /// The stress of a strain, for layers that lie on each other along `up`
    pub fn stress(self, strain: Tensor, up: Point) -> Tensor {
        let (e, r, soft) = (self.stiffness, self.ratio, self.across / self.stiffness);
        let on = strain.on(up);
        let rise = on.dot(up);
        let slide = on - up * rise;
        let flat = strain
            .plus(Tensor::pair(up, slide), -1.0)
            .plus(Tensor::pair(up, up), -rise / 2.0);
        let wide = flat.trace();
        let sum = e * (wide + 2.0 * r * soft * rise) / (1.0 - r - 2.0 * r * r * soft);
        let shear = e / (1.0 + r);
        flat.times(shear)
            .plus(
                EVEN.plus(Tensor::pair(up, up), -0.5),
                (sum - shear * wide) / 2.0,
            )
            .plus(Tensor::pair(up, slide), shear * soft)
            .plus(
                Tensor::pair(up, up),
                self.across * (rise + r * sum / e) / 2.0,
            )
    }
}

/// What the layers of a print feel of a tensor. Each number is above zero when it is there
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Felt {
    /// The strongest pull in any direction along the layers
    pub along: f64,
    /// The strongest push in any direction along the layers
    pub along_push: f64,
    /// The pull that takes layers apart
    pub across: f64,
    /// The push of layers onto each other
    pub across_push: f64,
    /// The slide of one layer on the next
    pub slide: f64,
}

impl Felt {
    fn each(self, b: Self, f: impl Fn(f64, f64) -> f64) -> Self {
        Self {
            along: f(self.along, b.along),
            along_push: f(self.along_push, b.along_push),
            across: f(self.across, b.across),
            across_push: f(self.across_push, b.across_push),
            slide: f(self.slide, b.slide),
        }
    }
    /// The larger of each number
    pub fn most(self, b: Self) -> Self {
        self.each(b, f64::max)
    }
    /// All of it `k` times
    pub fn times(self, k: f64) -> Self {
        self.each(self, |x, _| x * k)
    }
    /// A stress over the stiffness in its own direction
    pub fn over(self, stuff: Stuff) -> Self {
        let (e, soft) = (1.0 / stuff.stiffness, 1.0 / stuff.across);
        let each = Self {
            along: e,
            along_push: e,
            across: soft,
            across_push: soft,
            slide: soft,
        };
        self.each(each, |x, k| x * k)
    }
    /// The largest main value that a pull across the layers and the slide between them make together. A push alone makes none
    pub fn between(self) -> f64 {
        let half = (self.across - self.across_push) / 2.0;
        half + half.hypot(self.slide)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point::point;

    #[test]
    fn a_pull_along_soft_layers_gets_the_stress_of_hookes_law() {
        // one way of pull on a plastic that is softer across: strain by hand from its five numbers
        let stuff = Stuff {
            stiffness: 2000.0,
            ratio: 0.3,
            across: 1000.0,
        };
        let up = point(0.0, 0.0, 1.0);
        let pulled = Tensor {
            xx: 0.01,
            yy: -0.003,
            zz: -0.003,
            ..Tensor::default()
        };
        let stress = stuff.stress(pulled, up);
        assert!((stress.xx - 20.0).abs() < 1e-9, "{stress:?}");
        assert!(
            stress.yy.abs() < 1e-9 && stress.zz.abs() < 1e-9,
            "{stress:?}"
        );
        // pulled apart along up, the layers get thinner by the ratio times the softer stiffness
        let apart = Tensor {
            xx: -0.0015,
            yy: -0.0015,
            zz: 0.01,
            ..Tensor::default()
        };
        let stress = stuff.stress(apart, up);
        assert!(
            (stress.zz - 10.0).abs() < 1e-9 && stress.xx.abs() < 1e-9,
            "{stress:?}"
        );
    }

    #[test]
    fn main_values_of_a_turned_pull_and_slide() {
        let t = Tensor {
            xx: 3.0,
            yy: 1.0,
            zz: -2.0,
            xy: 2.0,
            ..Tensor::default()
        };
        let [a, b, c] = t.mains();
        let root = 5.0f64.sqrt();
        assert!((a - (2.0 + root)).abs() < 1e-12 && (b - (2.0 - root)).abs() < 1e-12);
        assert!((c + 2.0).abs() < 1e-12);
    }

    #[test]
    fn layers_feel_pull_push_and_slide_apart() {
        let t = Tensor {
            xx: 5.0,
            yy: -1.0,
            zz: 2.0,
            yz: 3.0,
            zx: 4.0,
            ..Tensor::default()
        };
        let felt = t.felt(point(0.0, 0.0, 1.0));
        assert_eq!((felt.along, felt.along_push, felt.across), (5.0, 1.0, 2.0));
        assert!((felt.slide - 5.0).abs() < 1e-12);
        assert!((felt.between() - (1.0 + 26.0f64.sqrt())).abs() < 1e-12);
    }
}
