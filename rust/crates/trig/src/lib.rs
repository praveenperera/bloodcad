//! Functions of plain numbers that come out the same on every machine
//!
//! The functions of the standard library leave the last bit to the system, so the same program
//! would make other triangles on another one. `clippy.toml` keeps them out of all crates. These
//! come with the program instead, and are right to within a unit in the last place

/// Sine and cosine of an angle in radians
pub fn sin_cos(angle: f64) -> (f64, f64) {
    libm::sincos(angle)
}

/// Sine of an angle in radians
pub fn sin(angle: f64) -> f64 {
    libm::sin(angle)
}

/// Cosine of an angle in radians
pub fn cos(angle: f64) -> f64 {
    libm::cos(angle)
}

/// Tangent of an angle in radians
pub fn tan(angle: f64) -> f64 {
    libm::tan(angle)
}

/// The angle in radians with this sine
pub fn asin(sine: f64) -> f64 {
    libm::asin(sine)
}

/// The angle in radians with this cosine
pub fn acos(cosine: f64) -> f64 {
    libm::acos(cosine)
}

/// The angle in radians with this tangent
pub fn atan(tangent: f64) -> f64 {
    libm::atan(tangent)
}

/// The direction from the origin to a place, in radians from the x axis
pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}

/// The long side of a right triangle
pub fn hypot(a: f64, b: f64) -> f64 {
    libm::hypot(a, b)
}

/// `base` to the power of `exponent`
pub fn pow(base: f64, exponent: f64) -> f64 {
    libm::pow(base, exponent)
}

/// The power of e that gives `x`
pub fn ln(x: f64) -> f64 {
    libm::log(x)
}

/// e to the power of `x`
pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}

/// The hyperbolic sine
pub fn sinh(x: f64) -> f64 {
    libm::sinh(x)
}

/// The hyperbolic cosine
pub fn cosh(x: f64) -> f64 {
    libm::cosh(x)
}

/// The power of ten that gives `x`
pub fn log10(x: f64) -> f64 {
    libm::log10(x)
}

/// The cube root of `x`
pub fn cbrt(x: f64) -> f64 {
    libm::cbrt(x)
}

/// Sine and cosine of an angle in degrees, exact at quarter turns
///
/// Exact quarter turns keep coplanar faces coplanar after a rotation
pub fn sin_cos_degrees(degrees: f64) -> (f64, f64) {
    let turn = degrees.rem_euclid(360.0);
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
