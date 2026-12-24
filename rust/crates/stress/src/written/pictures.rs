//! Pictures of heights

use png::{BitDepth, ColorType, Encoder};

use super::Contents;
use super::damage::Damage;
use crate::dice::Dice;

pub(super) fn png(d: &mut Dice, damage: &mut Damage) -> (Vec<u8>, Contents) {
    let (columns, rows) = (2 + d.row(20), 2 + d.row(20));
    let grays: Vec<u8> = (0..columns * rows).map(|_| d.roll() as u8).collect();
    let (color, depth) = [
        (ColorType::Grayscale, BitDepth::Eight),
        (ColorType::Grayscale, BitDepth::Sixteen),
        (ColorType::GrayscaleAlpha, BitDepth::Eight),
        (ColorType::Rgb, BitDepth::Eight),
        (ColorType::Rgba, BitDepth::Eight),
        (ColorType::Rgba, BitDepth::Sixteen),
    ][d.row(6)];
    let is_wide = depth == BitDepth::Sixteen;
    let mut data = Vec::new();
    for &gray in &grays {
        let samples: &[u8] = match color {
            ColorType::Grayscale => &[gray],
            ColorType::GrayscaleAlpha => &[gray, 255],
            ColorType::Rgb => &[gray; 3],
            _ => &[gray, gray, gray, 255],
        };
        for &s in samples {
            data.push(s);
            // the lower half of 16 bits, which does not count
            data.extend(is_wide.then(|| s / 2 + 100));
        }
    }
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, columns as u32, rows as u32);
    encoder.set_color(color);
    encoder.set_depth(depth);
    let mut writer = encoder.write_header().expect("the size is fine");
    writer
        .write_image_data(&data)
        .expect("all pixels are there");
    writer.finish().expect("memory takes everything");
    let contents = Contents::Heights {
        columns,
        sum: grays.iter().map(|&g| f64::from(g) / 255.0).sum(),
    };
    (damage.bytes(out), contents)
}
