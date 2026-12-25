//! Functions of angles that give the same bits on every system
//!
//! Those of the standard library come from the system, whose last bit differs, and a verdict that lies on a limit would
//! differ with it. clippy.toml keeps them out

/// The sine and the cosine of an angle in radians
pub(crate) fn sin_cos(x: f64) -> (f64, f64) {
    libm::sincos(x)
}

/// The sine of an angle in radians
pub(crate) fn sin(x: f64) -> f64 {
    libm::sin(x)
}

/// The cosine of an angle in radians
pub(crate) fn cos(x: f64) -> f64 {
    libm::cos(x)
}

/// The tangent of an angle in radians
pub(crate) fn tan(x: f64) -> f64 {
    libm::tan(x)
}

/// The angle with this sine
pub(crate) fn asin(x: f64) -> f64 {
    libm::asin(x)
}

/// The angle with this cosine
pub(crate) fn acos(x: f64) -> f64 {
    libm::acos(x)
}

/// The angle with this tangent
pub(crate) fn atan(x: f64) -> f64 {
    libm::atan(x)
}

/// The angle from the x axis to a point
pub(crate) fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_function_gives_the_same_bits_everywhere() {
        // glibc and musl give other last bits for some of these
        let mut sum = 0_u64;
        for k in 0..3601 {
            let x = f64::from(k) * 0.1 * std::f64::consts::PI / 180.0;
            let part = f64::from(k) / 3600.0;
            let (s, c) = sin_cos(x);
            assert_eq!((s, c), (sin(x), cos(x)));
            for y in [s, c, tan(x), asin(part), acos(part), atan(x), atan2(x, 0.7)] {
                sum = sum.rotate_left(5).wrapping_add(y.to_bits());
            }
        }
        assert_eq!(sum, 14_055_134_890_112_792_280);
    }
}
