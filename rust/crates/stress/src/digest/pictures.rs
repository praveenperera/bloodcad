//! The digest of a picture

use bloodcad_view::Drawing;

use super::Hash;
use crate::pictures::{NoPicture, Pictured};

/// The name of an error, without what it says about places and numbers
fn reason(e: NoPicture) -> String {
    let text = match e {
        NoPicture::Shape(e) => format!("{:?}", e.kind),
        NoPicture::Mesh(e) => format!("{e:?}"),
        NoPicture::Sheet(e) => format!("{e:?}"),
    };
    let end = text.find(|c: char| !c.is_alphanumeric());
    text[..end.unwrap_or(text.len())].to_owned()
}

/// The size of the picture of a seed and a number that changes with any of its pixels, and the same
/// for the problems in its heading
pub fn digest_picture(family: Pictured, seed: u64) -> String {
    let drawn = family.sheet(seed).and_then(|s| Ok(s.draw()?));
    let Drawing {
        picture, problems, ..
    } = match drawn {
        Ok(d) => d,
        Err(e) => return reason(e),
    };
    let (width, height) = (picture.width(), picture.height());
    let mut pixels = Hash::new();
    for y in 0..height {
        for c in (0..width).filter_map(|x| picture.pixel(x, y)) {
            pixels.add(u32::from_be_bytes([0, c.red, c.green, c.blue]).into());
        }
    }
    let mut said = Hash::new();
    for byte in problems.iter().flat_map(|p| p.bytes()) {
        said.add(byte.into());
    }
    let (pixels, said) = (pixels.value(), said.value());
    format!("{width}x{height}:{pixels} {}:{said}", problems.len())
}
