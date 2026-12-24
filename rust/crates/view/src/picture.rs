//! Pixels in rows, and the shapes that are painted on them

use bloodcad_kernel::Color;
use bloodcad_kernel::trig::hypot;
use png::{BitDepth, ColorType, Compression, Encoder, Filter};

/// Most pixels of a picture, which take 300 MB
pub const MOST_PIXELS: usize = 100_000_000;

pub(crate) const fn rgb(red: u8, green: u8, blue: u8) -> Color {
    Color { red, green, blue }
}

/// Between the views of a sheet
pub(crate) const BEHIND: Color = rgb(243, 245, 248);

/// The first color with a part of the second one, from 0 to 1
#[inline]
pub(crate) fn mixed(a: Color, b: Color, part: f64) -> Color {
    let mix = |a: u8, b: u8| (f64::from(a) * (1.0 - part) + f64::from(b) * part + 0.5) as u8;
    rgb(
        mix(a.red, b.red),
        mix(a.green, b.green),
        mix(a.blue, b.blue),
    )
}

/// A finished picture. Its first pixel is at the top left
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    width: usize,
    height: usize,
    data: Vec<[u8; 3]>,
}

impl Picture {
    pub(crate) fn blank(width: usize, height: usize, color: Color) -> Self {
        Self {
            width,
            height,
            data: vec![bytes(color); width * height],
        }
    }

    /// Width in pixels
    pub fn width(&self) -> usize {
        self.width
    }

    /// Height in pixels
    pub fn height(&self) -> usize {
        self.height
    }

    /// The color of a pixel, counted from the top left. Nothing outside of the picture
    pub fn pixel(&self, x: usize, y: usize) -> Option<Color> {
        let i = (x < self.width && y < self.height).then_some(y * self.width + x)?;
        let [red, green, blue] = self.data[i];
        Some(rgb(red, green, blue))
    }

    /// One row of pixels as red, green and blue
    pub(crate) fn row_mut(&mut self, y: usize) -> &mut [[u8; 3]] {
        &mut self.data[y * self.width..(y + 1) * self.width]
    }

    /// Rows and columns of a rectangle that are in the picture
    fn within(&self, left: i64, top: i64, width: i64, height: i64) -> [std::ops::Range<usize>; 2] {
        let inside = |from: i64, long: i64, size: usize| {
            let size = size as i64;
            let start = from.clamp(0, size);
            start as usize..(from + long).clamp(start, size) as usize
        };
        [
            inside(left, width, self.width),
            inside(top, height, self.height),
        ]
    }

    pub(crate) fn fill(&mut self, left: i64, top: i64, width: i64, height: i64, color: Color) {
        let [columns, rows] = self.within(left, top, width, height);
        for y in rows {
            self.row_mut(y)[columns.clone()].fill(bytes(color));
        }
    }

    pub(crate) fn frame(&mut self, left: i64, top: i64, width: i64, height: i64, color: Color) {
        self.fill(left, top, width, 1, color);
        self.fill(left, top + height - 1, width, 1, color);
        self.fill(left, top, 1, height, color);
        self.fill(left + width - 1, top, 1, height, color);
    }

    /// Paints with a soft border: how far a pixel center is from the middle of the stroke
    fn stroke(
        &mut self,
        [from, to]: [[f64; 2]; 2],
        thick: f64,
        color: Color,
        off: impl Fn(f64, f64) -> f64,
    ) {
        let reach = thick / 2.0 + 1.0;
        let between = |from: f64, to: f64, size: usize| {
            let most = size as f64;
            (from - reach).floor().clamp(0.0, most) as usize
                ..(to + reach).ceil().clamp(0.0, most) as usize
        };
        let columns = between(from[0], to[0], self.width);
        for y in between(from[1], to[1], self.height) {
            for (x, pixel) in columns.clone().zip(&mut self.row_mut(y)[columns.clone()]) {
                let part = thick / 2.0 + 0.5 - off(x as f64 + 0.5, y as f64 + 0.5);
                if part > 0.0 {
                    let [red, green, blue] = *pixel;
                    *pixel = bytes(mixed(rgb(red, green, blue), color, part.min(1.0)));
                }
            }
        }
    }

    /// Draws a straight line with smooth borders. Pixel centers lie at halves
    pub(crate) fn line(&mut self, from: [f64; 2], to: [f64; 2], thick: f64, color: Color) {
        let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
        let long = dx * dx + dy * dy;
        let low = [from[0].min(to[0]), from[1].min(to[1])];
        let high = [from[0].max(to[0]), from[1].max(to[1])];
        self.stroke([low, high], thick, color, |x, y| {
            let (px, py) = (x - from[0], y - from[1]);
            let t = if long > 0.0 {
                ((px * dx + py * dy) / long).clamp(0.0, 1.0)
            } else {
                0.0
            };
            hypot(px - t * dx, py - t * dy)
        });
    }

    pub(crate) fn ring(&mut self, [x, y]: [f64; 2], radius: f64, thick: f64, color: Color) {
        let around = [[x - radius, y - radius], [x + radius, y + radius]];
        self.stroke(around, thick, color, |u, v| {
            (hypot(u - x, v - y) - radius).abs()
        });
    }

    /// Copies another picture in, with its top left corner at the given pixel. It has to fit
    pub(crate) fn place(&mut self, left: usize, top: usize, other: &Self) {
        for (y, row) in other.data.chunks_exact(other.width).enumerate() {
            self.row_mut(top + y)[left..left + other.width].copy_from_slice(row);
        }
    }

    /// The picture as a PNG file. The same picture always gives the same bytes
    pub fn to_png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let [width, height] = [self.width, self.height].map(|n| u32::try_from(n).expect(SMALL));
        let mut encoder = Encoder::new(&mut out, width, height);
        encoder.set_color(ColorType::Rgb);
        encoder.set_depth(BitDepth::Eight);
        encoder.set_compression(Compression::Balanced);
        // the difference to the row above packs flat areas well
        encoder.set_filter(Filter::Up);
        let written = encoder
            .write_header()
            .and_then(|mut w| w.write_image_data(self.data.as_flattened()));
        written.expect("memory takes everything");
        out
    }
}

const SMALL: &str = "a picture has at most `MOST_PIXELS`";

fn bytes(c: Color) -> [u8; 3] {
    [c.red, c.green, c.blue]
}

/// One picture from rows of others, side by side and below each other. Nothing without any, or with
/// more than [`MOST_PIXELS`]
pub fn stacked(rows: &[Vec<Picture>]) -> Option<Picture> {
    let high = |row: &[Picture]| row.iter().map(Picture::height).max().unwrap_or(0);
    let width = rows
        .iter()
        .map(|row| row.iter().map(Picture::width).sum())
        .max()?;
    let height = 1 + rows.iter().map(|row| high(row)).sum::<usize>();
    if !(1..=MOST_PIXELS).contains(&(width * height)) {
        return None;
    }
    let mut out = Picture::blank(width, height, BEHIND);
    let mut top = 0;
    for row in rows {
        let mut left = 0;
        for p in row {
            out.place(left, top, p);
            left += p.width;
        }
        top += high(row);
    }
    Some(out)
}
