//! Heights from PNG pictures

use std::io::Cursor;

use png::{BitDepth, ColorType, Decoder, DecodingError, Transformations};
use thiserror::Error;

use crate::text::MOST_BYTES;

/// The most pixels of a picture
pub const MOST_PIXELS: usize = 16_000_000;

/// Why a picture gives no heights
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum PictureError {
    /// No PNG file, or a damaged one
    #[error("the file is no PNG picture, or it is damaged")]
    Unreadable,
    /// More than [`MOST_PIXELS`]
    #[error("a picture for heights has at most {MOST_PIXELS} pixels")]
    TooLarge,
    /// Fewer than 2 x 2 pixels
    #[error("a picture for heights has at least 2 x 2 pixels")]
    TooSmall,
    /// A pixel that has a color, where [`PictureChannel::Gray`] was asked for. Name what else gives
    /// the height
    #[error(
        "the pixel in column {column}, row {row} is not gray. Say which color gives the height"
    )]
    #[expect(missing_docs, reason = "counted from 0 at the upper left corner")]
    NotGray { column: usize, row: usize },
    /// A pixel that lets the background through, so it stands for no height
    #[error("the pixel in column {column}, row {row} is transparent, so it has no height")]
    #[expect(missing_docs, reason = "counted from 0 at the upper left corner")]
    Transparent { column: usize, row: usize },
}

/// What in a picture gives the height, from none of it as 0 to all of it as 1
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PictureChannel {
    /// The gray of a picture without colors. One with colors is refused, as it may hold something
    /// else than heights
    #[default]
    Gray,
    /// How bright a pixel looks: 29.9% of its red, 58.7% of its green and 11.4% of its blue
    Brightness,
    /// The red alone
    Red,
    /// The green alone
    Green,
    /// The blue alone
    Blue,
}

/// Heights from 0 to 1 in rows, at least 2 x 2 of them
#[derive(Clone, Debug, PartialEq)]
pub struct PictureHeights {
    columns: usize,
    heights: Vec<f64>,
}

impl PictureHeights {
    /// How many heights a row has
    pub fn columns(&self) -> usize {
        self.columns
    }

    /// The rows from the top, each from left to right
    pub fn rows(&self) -> impl ExactSizeIterator<Item = &[f64]> {
        self.heights.chunks_exact(self.columns)
    }
}

/// Reads the heights for a texture from a PNG picture, black as 0 and white as 1
///
/// A picture in color is refused unless `channel` says what of it counts, and one with transparent
/// pixels always. Of 16 bits per color, and for how solid a pixel is, the upper 8 count
pub fn read_height_picture(
    data: &[u8],
    channel: PictureChannel,
) -> Result<PictureHeights, PictureError> {
    if data.len() > MOST_BYTES {
        return Err(PictureError::TooLarge);
    }
    let picture = decode(data)?;
    let samples = picture.color.samples();
    let mut heights = Vec::with_capacity(picture.bytes.len() / samples);
    for (i, pixel) in picture.bytes.chunks_exact(samples).enumerate() {
        let (column, row) = (i % picture.columns, i / picture.columns);
        let ([r, g, b], opacity) = match *pixel {
            [gray] => ([gray; 3], u8::MAX),
            [gray, a] => ([gray; 3], a),
            [r, g, b] => ([r, g, b], u8::MAX),
            [r, g, b, a] => ([r, g, b], a),
            _ => return Err(PictureError::Unreadable),
        };
        if opacity != u8::MAX {
            return Err(PictureError::Transparent { column, row });
        }
        let share = |x: u8| f64::from(x) / 255.0;
        heights.push(match channel {
            PictureChannel::Gray if r != g || g != b => {
                return Err(PictureError::NotGray { column, row });
            }
            PictureChannel::Gray | PictureChannel::Red => share(r),
            // whole numbers up to the division, so a gray pixel has the same height as with `Gray`
            PictureChannel::Brightness => {
                let sum = 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b);
                f64::from(sum) / 255_000.0
            }
            PictureChannel::Green => share(g),
            PictureChannel::Blue => share(b),
        });
    }
    if picture.columns < 2 || heights.len() < 2 * picture.columns {
        return Err(PictureError::TooSmall);
    }
    Ok(PictureHeights {
        columns: picture.columns,
        heights,
    })
}

/// A picture with 8 bits per sample
struct Picture {
    columns: usize,
    color: ColorType,
    bytes: Vec<u8>,
}

fn decode(data: &[u8]) -> Result<Picture, PictureError> {
    let fault = |e| match e {
        DecodingError::LimitsExceeded => PictureError::TooLarge,
        _ => PictureError::Unreadable,
    };
    let mut decoder = Decoder::new(Cursor::new(data));
    decoder.set_transformations(Transformations::normalize_to_color8());
    // words and color profiles may be large once unpacked, and give no heights
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    // the size stands in front, so nothing is unpacked before it is known
    let head = decoder.read_header_info().map_err(fault)?;
    let (columns, rows) = (head.width as usize, head.height as usize);
    if columns.saturating_mul(rows) > MOST_PIXELS {
        return Err(PictureError::TooLarge);
    }
    let mut reader = decoder.read_info().map_err(fault)?;
    let size = reader.output_buffer_size().ok_or(PictureError::TooLarge)?;
    let mut bytes = vec![0; size];
    let frame = reader.next_frame(&mut bytes).map_err(fault)?;
    // what comes behind the pixels has to be whole too
    reader.finish().map_err(fault)?;
    if frame.bit_depth != BitDepth::Eight || (frame.width as usize) != columns {
        return Err(PictureError::Unreadable);
    }
    bytes.truncate(frame.buffer_size());
    Ok(Picture {
        columns,
        color: frame.color_type,
        bytes,
    })
}
