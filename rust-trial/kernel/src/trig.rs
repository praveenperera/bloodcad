//! The angles of Blood's library, bit for bit, below 2^26 where sketches live

use std::f64::consts::FRAC_2_PI;

const HALF_PI_1: f64 = 1.570_796_325_802_803;
const HALF_PI_2: f64 = 9.920_935_739_593_517e-10;
const HALF_PI_3: f64 = 5.721_188_709_663_575e-18;
const HALF_PI_4: f64 = 1.644_625_693_632_425_8e-26;
const HALF_PI_4_HI: f64 = f64::from_bits(0x3a94_5c06_e000_0000);
const HALF_PI_4_LO: f64 = f64::from_bits(0x38cc_d129_024e_088a);
const PIO2_HI: f64 = std::f64::consts::FRAC_PI_2;
const PIO2_LO: f64 = 6.123_233_995_736_766e-17;
const PIO4_HI: f64 = std::f64::consts::FRAC_PI_4;
const PIO4_LO: f64 = 3.061_616_997_868_383e-17;
const LIMIT: f64 = 67_108_864.0;

fn upper(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & 0xffff_ffff_0000_0000)
}

fn split(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & 0xffff_ffff_f800_0000)
}

fn quadrant(x: f64) -> i64 {
    let y = x * FRAC_2_PI;
    (if y < 0.0 { y - 0.5 } else { y + 0.5 }) as i64
}

fn reduced(x: f64) -> (i64, f64) {
    assert!(x.abs() < LIMIT, "an angle beyond what was ported");
    let q = quadrant(x);
    let f = q as f64;
    (q, (((x - f * HALF_PI_1) - f * HALF_PI_2) - f * HALF_PI_3) - f * HALF_PI_4)
}

fn sin_kernel(r: f64) -> f64 {
    let z = r * r;
    let p = 1.0
        - z * (0.16666666666666666
            - z * (0.008333333333333333
                - z * (0.0001984126984126984
                    - z * (0.0000027557319223985893
                        - z * (0.00000002505210838544172
                            - z * (1.6059043836821613e-10 - z * 7.647163731819817e-13))))));
    r * p
}

fn cos_kernel(r: f64) -> f64 {
    let z = r * r;
    1.0 - z
        * (0.5
            - z * (0.041666666666666664
                - z * (0.001388888888888889
                    - z * (0.0000248015873015873
                        - z * (0.0000002755731922398589
                            - z * (0.00000000208767569878681
                                - z * (1.1470745597729725e-11 - z * 4.779477332387385e-14)))))))
}

/// The sine and the cosine of an angle in radians
pub fn sin_cos(x: f64) -> (f64, f64) {
    let (q, r) = reduced(x);
    let (s, c) = (sin_kernel(r), cos_kernel(r));
    match q & 3 {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

pub fn sin(x: f64) -> f64 {
    sin_cos(x).0
}

pub fn cos(x: f64) -> f64 {
    sin_cos(x).1
}

fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let v = s - a;
    (s, (a - (s - v)) + (b - v))
}

fn quotient(nh: f64, nl: f64, dh: f64, dl: f64) -> f64 {
    let q0 = nh / dh;
    let qh = split(q0);
    let ql = q0 - qh;
    let dhh = split(dh);
    let dll = dh - dhh;
    let p_hi = q0 * dh;
    let p_lo = ((qh * dhh - p_hi) + qh * dll + ql * dhh) + ql * dll;
    let rem = ((nh - p_hi) - p_lo) + nl - q0 * dl;
    q0 + rem / dh
}

fn tan_kernel(x: f64, y: f64, odd: bool) -> f64 {
    if x.abs() < 7.450_580_596_923_828e-9 {
        if !odd {
            return x;
        }
        let a = x + y;
        let z0 = upper(a);
        let vc = (x - z0) + y;
        let t = -1.0 / a;
        let tt = upper(t);
        return tt + t * ((1.0 + tt * z0) + tt * vc);
    }
    let fold = x.abs() >= 0.674_34;
    let (hx, hy, sign) = if fold {
        let (px, py, sg) = if x < 0.0 { (-x, -y, -1.0) } else { (x, y, 1.0) };
        let (sh, sl) = two_sum(PIO4_HI, -px);
        let lo = sl + (PIO4_LO - py);
        let h = sh + lo;
        (h, lo - (h - sh), sg)
    } else {
        (x, y, 1.0)
    };
    let z = hx * hx;
    let w = z * z;
    let r = 1.333_333_333_332_012_4e-1
        + w * (2.186_948_829_485_954_2e-2
            + w * (3.592_079_107_591_312_4e-3
                + w * (5.880_412_408_202_641e-4 + w * (7.817_944_429_395_571e-5 + w * -1.855_863_748_552_754_6e-5))));
    let v = z
        * (5.396_825_397_622_605e-2
            + w * (8.863_239_823_599_3e-3
                + w * (1.456_209_454_325_290_3e-3
                    + w * (2.464_631_348_184_699e-4 + w * (7.140_724_913_826_082e-5 + w * 2.590_730_518_636_337e-5)))));
    let s = z * hx;
    let poly = hy + z * (s * (r + v) + hy) + s * 3.333_333_333_333_341e-1;
    if fold {
        let rt = hx + poly;
        let re = poly - (rt - hx);
        let (nh, nl) = two_sum(1.0, if odd { rt } else { -rt });
        let (dh, dl) = two_sum(1.0, if odd { -rt } else { rt });
        let (up, down) = if odd { (nl + re, dl - re) } else { (nl - re, dl + re) };
        return (if odd { -sign } else { sign }) * quotient(nh, up, dh, down);
    }
    let a = hx + poly;
    if !odd {
        return a;
    }
    let z0 = upper(a);
    let vc = (hx - z0) + poly;
    let t = -1.0 / a;
    let tt = upper(t);
    tt + t * ((1.0 + tt * z0) + tt * vc)
}

pub fn tan(x: f64) -> f64 {
    assert!(x.abs() < LIMIT, "an angle beyond what was ported");
    if x.abs() < PIO4_HI {
        return if x.abs() < 7.450_580_596_923_828e-9 { x } else { tan_kernel(x, 0.0, false) };
    }
    let q = quadrant(x);
    let f = q as f64;
    let (h1, e1) = two_sum(x - f * HALF_PI_1, -f * HALF_PI_2);
    let (h2, e2) = two_sum(h1, -f * HALF_PI_3);
    let (h3, e3) = two_sum(h2, -f * HALF_PI_4_HI);
    let (h4, e4) = two_sum(h3, -f * HALF_PI_4_LO);
    let (hi, lo) = two_sum(h4, ((e1 + e2) + e3) + e4);
    tan_kernel(hi, lo, q & 1 != 0)
}

fn asin_rational(t: f64) -> f64 {
    let p = t
        * (1.666_666_666_666_666_6e-1
            + t * (-3.255_658_186_224_009e-1
                + t * (2.012_125_321_348_629_3e-1
                    + t * (-4.005_553_450_067_941e-2
                        + t * (7.915_349_942_898_145e-4 + t * 3.479_331_075_960_212e-5)))));
    let q = 1.0
        + t * (-2.403_394_911_734_414
            + t * (2.020_945_760_233_505_7 + t * (-6.882_839_716_054_533e-1 + t * 7.703_815_055_590_194e-2)));
    p / q
}

pub fn acos(x: f64) -> f64 {
    let a = x.abs();
    // no number and what lies outside go the way of C, which gives no number too
    if !(a < 1.0) {
        return if x == 1.0 {
            0.0
        } else if x == -1.0 {
            std::f64::consts::PI + 2.0 * PIO2_LO
        } else {
            f64::NAN
        };
    }
    if a < 0.5 {
        if x.to_bits() << 1 >> 53 < 0x3ca {
            return PIO2_HI + PIO2_LO;
        }
        return PIO2_HI - (x - (PIO2_LO - x * asin_rational(x * x)));
    }
    let z = 0.5 * (1.0 - a);
    let s = z.sqrt();
    let df = upper(s);
    let c = (z - df * df) / (s + df);
    let w = asin_rational(z) * s + c;
    if x < 0.0 { 2.0 * (PIO2_HI - (df + (w - PIO2_LO))) } else { 2.0 * (df + w) }
}

pub fn asin(x: f64) -> f64 {
    let a = x.abs();
    if !(a < 1.0) {
        return if a == 1.0 { (PIO2_HI + PIO2_LO).copysign(x) } else { f64::NAN };
    }
    if a < 0.5 {
        return if x.to_bits() << 1 >> 53 < 0x3e4 { x } else { x + x * asin_rational(x * x) };
    }
    let t = 0.5 * (1.0 - a);
    let s = t.sqrt();
    let df = upper(s);
    let c = (t - df * df) / (s + df);
    let p = 2.0 * s * asin_rational(t) - (PIO2_LO - 2.0 * c);
    let q = PIO4_HI - 2.0 * df;
    (PIO4_HI - (p - q)).copysign(x)
}

/// The rest of a division that is never below zero
pub fn rem_euclid(x: f64, by: f64) -> f64 {
    let r = x % by;
    if r < 0.0 { r + by.abs() } else { r }
}

/// Sine and cosine of an angle in degrees, without rounding at right angles
pub fn sin_cos_degrees(degrees: f64) -> (f64, f64) {
    let turn = rem_euclid(degrees, 360.0);
    if turn == 0.0 {
        (0.0, 1.0)
    } else if turn == 90.0 {
        (1.0, 0.0)
    } else if turn == 180.0 {
        (0.0, -1.0)
    } else if turn == 270.0 {
        (-1.0, 0.0)
    } else {
        sin_cos(turn * std::f64::consts::PI / 180.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{acos, asin, sin_cos, tan};

    #[test]
    fn close_to_c() {
        for i in -3000..3000 {
            let x = f64::from(i) * 0.013;
            let (s, c) = sin_cos(x);
            assert!((s - x.sin()).abs() < 4e-16 && (c - x.cos()).abs() < 4e-16, "{x}");
            assert!((tan(x) / x.tan() - 1.0).abs() < 1e-15 || x == 0.0, "{x}");
            let y = f64::from(i) / 3000.0;
            assert!((acos(y) - y.acos()).abs() < 1e-15 && (asin(y) - y.asin()).abs() < 1e-15, "{y}");
        }
    }
}
