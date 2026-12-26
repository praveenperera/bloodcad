//! Every function gives the bits that it gave when the parts were compared
//!
//! A part changes with the last bit of a sine, so these numbers stay as they are, on every system and
//! with every version of `libm`

use feruscad_trig::{
    acos, asin, atan, atan2, cbrt, cos, cosh, exp, hypot, ln, log10, pow, sin, sin_cos,
    sin_cos_degrees, sinh, tan,
};

/// A function of one number
type OfOne = fn(f64) -> f64;

/// One of two numbers
type OfTwo = fn(f64, f64) -> f64;

/// One number for the bits of many results in their order
fn digest(results: impl Iterator<Item = f64>) -> u64 {
    results.fold(0, |sum: u64, x| {
        sum.rotate_left(5).wrapping_mul(0x0100_0000_01b3) ^ x.to_bits()
    })
}

#[test]
fn functions_of_one_number_keep_their_bits() {
    // on Linux with glibc, 64 of these sines come out otherwise from the standard library, and of the
    // cube roots 252 with musl
    let known: [(&str, OfOne, f64, u64); 14] = [
        ("sin", sin, 0.0123, 0x7746_478c_6497_b358),
        ("cos", cos, 0.0123, 0xda39_bb78_3c4c_4a1b),
        ("tan", tan, 0.0123, 0xe179_89eb_b58a_52fa),
        ("asin", asin, 0.00037, 0x66bd_4a23_150f_fa75),
        ("acos", acos, 0.00037, 0x0b6c_97f3_1064_067e),
        ("atan", atan, 0.0123, 0xc327_7d42_59de_290e),
        ("ln", ln, 0.0123, 0x919b_12ce_6bbc_6bf3),
        ("exp", exp, 0.0123, 0xd9dd_7edd_120d_431f),
        ("sinh", sinh, 0.0123, 0x860a_f122_b0be_daf0),
        ("cosh", cosh, 0.0123, 0x49e6_ccd5_d375_311a),
        ("log10", log10, 0.0123, 0x03af_17cb_9dc9_3a38),
        ("cbrt", cbrt, 0.0123, 0x0e6c_1d9c_d4be_cc82),
        (
            "sine of degrees",
            |x| sin_cos_degrees(x).0,
            0.1,
            0xc999_d49b_4b79_1310,
        ),
        (
            "cosine of degrees",
            |x| sin_cos_degrees(x).1,
            0.1,
            0xc3f7_c580_d056_4d83,
        ),
    ];
    for (name, function, step, bits) in known {
        let found = digest((1..2700).map(|i| function(f64::from(i) * step)));
        assert_eq!(found, bits, "{name}: {found:#018x}");
    }
}

#[test]
fn functions_of_two_numbers_keep_their_bits() {
    let known: [(&str, OfTwo, u64); 3] = [
        ("atan2", atan2, 0x9b70_b7f9_ea8b_6be6),
        ("hypot", hypot, 0xf6fd_c2e7_185a_3943),
        ("pow", pow, 0x8495_41e7_4306_68da),
    ];
    for (name, function, bits) in known {
        let row =
            |i: u32| (1..60).map(move |k: u32| function(f64::from(i) * 0.7, f64::from(k) * 0.3));
        let found = digest((1..60).flat_map(row));
        assert_eq!(found, bits, "{name}: {found:#018x}");
    }
}

#[test]
fn a_sine_and_a_cosine_are_the_same_together_as_alone() {
    for i in -500..500 {
        let angle = f64::from(i) * 0.137;
        assert_eq!(sin_cos(angle), (sin(angle), cos(angle)), "{angle}");
    }
    let quarters = [0.0, 90.0, 180.0, 270.0].map(sin_cos_degrees);
    assert_eq!(quarters, [(0.0, 1.0), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)]);
}
