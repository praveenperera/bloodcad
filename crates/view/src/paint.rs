//! The colors of a picture

use feruscad_kernel::trig::pow;
use feruscad_kernel::{Color, V3};

use crate::picture::rgb;

pub(crate) const PAPER: Color = rgb(255, 255, 255);
pub(crate) const INK: Color = rgb(24, 29, 38);
pub(crate) const QUIET: Color = rgb(105, 113, 125);
pub(crate) const GRID: Color = rgb(230, 234, 239);
pub(crate) const BORDER: Color = rgb(190, 197, 207);
pub(crate) const BED: Color = rgb(150, 158, 170);
/// Everything that is wrong
pub(crate) const PROBLEM: Color = rgb(220, 15, 35);
pub(crate) const HANGING: Color = rgb(255, 145, 30);
pub(crate) const CHOSEN: Color = rgb(220, 70, 210);
pub(crate) const SPOT: Color = rgb(170, 0, 160);
/// The inner side of a surface
pub(crate) const INSIDE: Color = rgb(205, 60, 60);
pub(crate) const CUT: Color = rgb(255, 222, 95);
/// For x, y and z
pub(crate) const AXES: [Color; 3] = [rgb(205, 40, 30), rgb(20, 135, 45), rgb(35, 80, 220)];

/// For parts without a color of their own, in turns
const PARTS: [Color; 8] = [
    rgb(166, 190, 218),
    rgb(146, 205, 150),
    rgb(190, 166, 224),
    rgb(120, 206, 206),
    rgb(232, 176, 196),
    rgb(196, 170, 144),
    rgb(196, 206, 128),
    rgb(190, 190, 190),
];

/// The color of the part at this place of a list, counted from 0, where nobody chose one
pub fn part_color(i: usize) -> Color {
    PARTS[i % PARTS.len()]
}

/// How bright a face looks that points to `n`, seen from the viewer
pub(crate) fn brightness(n: V3) -> f64 {
    let lit = 0.5 + 0.5 * (-0.38 * n.x + 0.53 * n.y + 0.76 * n.z);
    0.38 + 0.66 * pow(lit.max(0.0), 1.3)
}

#[inline]
pub(crate) fn shaded(c: Color, by: f64) -> Color {
    let part = |x: u8| (f64::from(x) * by).min(255.0) as u8;
    rgb(part(c.red), part(c.green), part(c.blue))
}
