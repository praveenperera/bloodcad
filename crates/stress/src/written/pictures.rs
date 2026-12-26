//! Pictures of heights

use png::{BitDepth, ColorType, Encoder};

use super::Contents;
use super::damage::Damage;
use crate::dice::Dice;

/// The lower half of 16 bits, apart from the upper one but for a solid pixel
fn lower(upper: u8) -> u8 {
    if upper == u8::MAX {
        upper
    } else {
        upper / 2 + 100
    }
}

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
            data.extend(is_wide.then(|| lower(s)));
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
    let height = |&g: &u8| {
        let low = if is_wide { lower(g) } else { g };
        f64::from(u16::from_be_bytes([g, low])) / 65535.0
    };
    let contents = Contents::Heights {
        columns,
        sum: grays.iter().map(height).sum(),
    };
    (damage.bytes(out), contents)
}
