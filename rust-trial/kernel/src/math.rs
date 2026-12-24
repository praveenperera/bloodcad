//! `cad/math.blood`, and the two functions of Blood's library that round differently than those of C

use crate::tolerance::REACH;

/// A point or direction in a sketch plane
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct V2 {
    pub x: f64,
    pub y: f64,
}

/// A point or direction in space
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub const ORIGIN: V3 = v3(0.0, 0.0, 0.0);

/// Short for `V2 { x, y }`
#[inline]
pub const fn v2(x: f64, y: f64) -> V2 {
    V2 { x, y }
}

/// Short for `V3 { x, y, z }`
#[inline]
pub const fn v3(x: f64, y: f64, z: f64) -> V3 {
    V3 { x, y, z }
}

impl V2 {
    /// Adds each part
    #[inline]
    pub fn plus(self, b: V2) -> V2 {
        v2(self.x + b.x, self.y + b.y)
    }
    /// Leads from `b` to `self`
    #[inline]
    pub fn minus(self, b: V2) -> V2 {
        v2(self.x - b.x, self.y - b.y)
    }
    /// Multiplies each part
    #[inline]
    pub fn times(self, k: f64) -> V2 {
        v2(self.x * k, self.y * k)
    }
    /// The dot product
    #[inline]
    pub fn dot(self, b: V2) -> f64 {
        self.x * b.x + self.y * b.y
    }
    /// The z part of the cross product
    #[inline]
    pub fn cross(self, b: V2) -> f64 {
        self.x * b.y - self.y * b.x
    }
    /// The distance from the origin
    #[inline]
    pub fn len(self) -> f64 {
        hypot(self.x, self.y)
    }
    /// A quarter turn to the left
    #[inline]
    pub fn left(self) -> V2 {
        v2(-self.y, self.x)
    }
    /// Whether both parts are numbers within reach
    pub fn in_reach(self) -> bool {
        self.x.abs() <= REACH && self.y.abs() <= REACH
    }
}

impl V3 {
    /// Adds each part
    #[inline]
    pub fn plus(self, b: V3) -> V3 {
        v3(self.x + b.x, self.y + b.y, self.z + b.z)
    }
    /// Leads from `b` to `self`
    #[inline]
    pub fn minus(self, b: V3) -> V3 {
        v3(self.x - b.x, self.y - b.y, self.z - b.z)
    }
    /// Multiplies each part
    #[inline]
    pub fn times(self, k: f64) -> V3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
    /// The dot product
    #[inline]
    pub fn dot(self, b: V3) -> f64 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }
    /// The cross product
    #[inline]
    pub fn cross(self, b: V3) -> V3 {
        v3(self.y * b.z - self.z * b.y, self.z * b.x - self.x * b.z, self.x * b.y - self.y * b.x)
    }
    /// The distance from the origin
    #[inline]
    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    /// The vector with length one, or zero for a zero vector
    #[inline]
    pub fn unit(self) -> V3 {
        let n = self.len();
        if n > 0.0 { self.times(1.0 / n) } else { ORIGIN }
    }
    /// The smaller of each part
    #[inline]
    pub fn low(self, b: V3) -> V3 {
        v3(self.x.min(b.x), self.y.min(b.y), self.z.min(b.z))
    }
    /// The larger of each part
    #[inline]
    pub fn high(self, b: V3) -> V3 {
        v3(self.x.max(b.x), self.y.max(b.y), self.z.max(b.z))
    }
    /// Whether all parts are numbers within reach
    pub fn in_reach(self) -> bool {
        self.x.abs() <= REACH && self.y.abs() <= REACH && self.z.abs() <= REACH
    }
}

const INFINITE: u64 = 0x7ff0_0000_0000_0000;
const SIGN: u64 = 1 << 63;
const PIO2_HI: f64 = std::f64::consts::FRAC_PI_2;
const PIO2_LO: f64 = 6.123_233_995_736_766e-17;
const PIO4_HI: f64 = std::f64::consts::FRAC_PI_4;
const PIO4_LO: f64 = 3.061_616_997_868_383e-17;

fn upper(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & 0xffff_ffff_f800_0000)
}

/// `std.f64.hypot` of Blood 0.0.19, bit for bit
#[inline]
pub fn hypot(x: f64, y: f64) -> f64 {
    let ux = x.to_bits() & !SIGN;
    let uy = y.to_bits() & !SIGN;
    let (hi, lo) = if ux >= uy { (ux, uy) } else { (uy, ux) };
    if hi > 0x5f30_0000_0000_0000 || lo < 0x21a0_0000_0000_0000 {
        return hypot_rare(ux, uy, hi, lo);
    }
    let (a, b) = (f64::from_bits(hi), f64::from_bits(lo));
    if hi - lo > 0x0350_0000_0000_0000 { a } else { hypot_kernel(a, b) }
}

fn hypot_rare(ux: u64, uy: u64, hi: u64, lo: u64) -> f64 {
    if ux == INFINITE || uy == INFINITE {
        return f64::INFINITY;
    }
    if hi > INFINITE {
        return f64::NAN;
    }
    let (hi0, lo0) = (f64::from_bits(hi), f64::from_bits(lo));
    if lo == 0 {
        return hi0;
    }
    let power = |k: i64| f64::from_bits(((k + 1023) as u64) << 52);
    let (a, b, scale) = if hi > 0x5f30_0000_0000_0000 {
        (hi0 * power(-600), lo0 * power(-600), power(600))
    } else {
        if hi > 0x26f0_0000_0000_0000 {
            return hi0;
        }
        (hi0 * power(600), lo0 * power(600), power(-600))
    };
    if a / b > 9_007_199_254_740_992.0 { a * scale } else { hypot_kernel(a, b) * scale }
}

#[inline]
fn hypot_kernel(a: f64, b: f64) -> f64 {
    let ah = upper(a);
    let al = a - ah;
    let bh = upper(b);
    let bl = b - bh;
    let p1 = ah * ah;
    let p2 = bh * bh;
    let sum_hi = p1 + p2;
    let sum_lo = (p2 - (sum_hi - p1)) + (al * (a + ah) + bl * (b + bh));
    let r0 = (sum_hi + sum_lo).sqrt();
    let rh = upper(r0);
    let rl = r0 - rh;
    let rem = ((sum_hi - rh * rh) + sum_lo) - rl * (r0 + rh);
    r0 + rem / (2.0 * r0)
}

fn atan(x: f64) -> f64 {
    let u = x.to_bits();
    let ax_u = u & !SIGN;
    if ax_u.wrapping_sub(0x3e30_0000_0000_0000) >= 0x05e0_0000_0000_0000 {
        return if !(0x3e30_0000_0000_0000..=INFINITE).contains(&ax_u) {
            x
        } else {
            f64::from_bits((PIO2_HI + PIO2_LO).to_bits() | (u & SIGN))
        };
    }
    let ax = f64::from_bits(ax_u);
    let (z, hi, lo) = if ax < 0.4375 {
        (ax, 0.0, 0.0)
    } else if ax < 1.1875 {
        if ax < 0.6875 {
            ((2.0 * ax - 1.0) / (2.0 + ax), 4.636_476_090_008_061e-1, 2.269_877_745_296_168_7e-17)
        } else {
            ((ax - 1.0) / (ax + 1.0), PIO4_HI, PIO4_LO)
        }
    } else if ax < 2.4375 {
        ((ax - 1.5) / (1.0 + 1.5 * ax), 9.827_937_232_473_29e-1, 1.390_331_103_123_099_8e-17)
    } else {
        (-1.0 / ax, PIO2_HI, PIO2_LO)
    };
    let w = z * z;
    let w2 = w * w;
    let s1 = w
        * (3.333_333_333_333_293e-1
            + w2 * (1.428_571_427_250_346_6e-1
                + w2 * (9.090_887_133_436_507e-2
                    + w2 * (6.661_073_137_387_531e-2
                        + w2 * (4.976_877_994_615_932_4e-2 + w2 * 1.628_582_011_536_578_2e-2)))));
    let s2 = w2
        * (-1.999_999_999_987_648_3e-1
            + w2 * (-1.111_111_040_546_235_6e-1
                + w2 * (-7.691_876_205_044_83e-2
                    + w2 * (-5.833_570_133_790_573_5e-2 + w2 * -3.653_157_274_421_691_6e-2))));
    let v = hi - ((z * (s1 + s2) - lo) - z);
    v.copysign(x)
}

/// `std.f64.atan2` of Blood 0.0.19, bit for bit
pub fn atan2(y: f64, x: f64) -> f64 {
    let (ux, uy) = (x.to_bits(), y.to_bits());
    let (ax, ay) = (ux & !SIGN, uy & !SIGN);
    if ax.wrapping_sub(1) < INFINITE - 1 && ay < INFINITE {
        let a = atan(y / x);
        return if ux >> 63 == 0 { a } else { a + f64::from_bits(std::f64::consts::PI.to_bits() | (uy & SIGN)) };
    }
    // only zeros, infinities and no numbers are left, where C has the same answers
    y.atan2(x)
}

#[cfg(test)]
mod tests {
    use super::{atan2, hypot};

    #[test]
    fn known_places() {
        assert_eq!(hypot(3.0, -4.0), 5.0);
        assert_eq!(hypot(0.0, -0.0), 0.0);
        assert_eq!(hypot(3e200, 4e200), 5e200);
        assert_eq!(hypot(3e-300, 4e-300), 5e-300);
        assert_eq!(atan2(1.0, 0.0), std::f64::consts::FRAC_PI_2);
        assert_eq!(atan2(0.0, -1.0), std::f64::consts::PI);
        assert_eq!(atan2(-1.0, 1.0), -std::f64::consts::FRAC_PI_4);
    }

    #[test]
    fn close_to_c() {
        for i in 1..2000 {
            let (y, x) = (f64::from(i) * 0.37 - 300.0, 211.0 - f64::from(i) * 0.21);
            assert!((atan2(y, x) - y.atan2(x)).abs() <= 9e-16, "{y} {x}");
            assert!((hypot(y, x) - y.hypot(x)).abs() <= 1.2e-13, "{y} {x}");
        }
    }
}
