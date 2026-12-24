//! Heights from pictures

use bloodcad_files::{
    PictureChannel::{self, Blue, Brightness, Gray, Green, Red},
    PictureError::{self, NotGray, TooLarge, TooSmall, Transparent, Unreadable},
    read_height_picture,
};
use png::{BitDepth, ColorType, Encoder};

fn png_with(size: (u32, u32), color: ColorType, depth: BitDepth, bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, size.0, size.1);
    encoder.set_color(color);
    encoder.set_depth(depth);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(bytes).unwrap();
    writer.finish().unwrap();
    out
}

/// A PNG file with red, green, blue and how solid it is for each pixel
fn png(size: (u32, u32), pixels: &[[u8; 4]]) -> Vec<u8> {
    png_with(
        size,
        ColorType::Rgba,
        BitDepth::Eight,
        pixels.as_flattened(),
    )
}

/// The heights in rows
fn heights(data: &[u8], channel: PictureChannel) -> Result<Vec<Vec<f64>>, PictureError> {
    let read = read_height_picture(data, channel)?;
    assert!(read.rows().all(|row| row.len() == read.columns()));
    Ok(read.rows().map(<[f64]>::to_vec).collect())
}

fn gray(x: u8) -> [u8; 4] {
    [x, x, x, 255]
}

#[test]
fn a_gray_picture_gives_heights_from_its_upper_left_corner() {
    let pixels = [0, 51, 255, 102, 0, 0].map(gray);
    let wanted = [[0.0, 0.2, 1.0], [0.4, 0.0, 0.0]];
    assert_eq!(heights(&png((3, 2), &pixels), Gray).unwrap(), wanted);
    // other ways to write the same picture
    let plain = |depth, bytes: &[u8]| png_with((3, 2), ColorType::Grayscale, depth, bytes);
    let eight = plain(BitDepth::Eight, &[0, 51, 255, 102, 0, 0]);
    assert_eq!(heights(&eight, Gray).unwrap(), wanted);
    // of 16 bits the upper 8 count
    let bytes = [0, 255, 51, 7, 255, 0, 102, 200, 0, 0, 0, 1];
    let sixteen = plain(BitDepth::Sixteen, &bytes);
    assert_eq!(heights(&sixteen, Gray).unwrap(), wanted);
    let four = plain(BitDepth::Four, &[0x03, 0xF0, 0x60, 0x00]);
    assert_eq!(heights(&four, Gray).unwrap(), wanted);
}

#[test]
fn pictures_without_heights_are_refused() {
    let error = |data: &[u8]| heights(data, Gray).err();
    let nine = gray(9);
    let square = |last| png((2, 2), &[nine, nine, nine, last]);
    let good = square(nine);
    assert_eq!(error(&good), None);
    let (column, row) = (1, 1);
    assert_eq!(
        error(&square([9, 9, 10, 255])),
        Some(NotGray { column, row })
    );
    assert_eq!(
        error(&square([9, 9, 9, 254])),
        Some(Transparent { column, row })
    );
    assert_eq!(error(&png((2, 1), &[nine; 2])), Some(TooSmall));
    assert_eq!(error(&png((1, 2), &[nine; 2])), Some(TooSmall));
    assert_eq!(error(b""), Some(Unreadable));
    assert_eq!(error(b"BM\x46\0\0\0"), Some(Unreadable));
    for n in 0..good.len() {
        assert_eq!(error(&good[..n]), Some(Unreadable), "{n} bytes");
    }
    // one row more than there may be, which is seen before any pixel is read
    let plain = |rows| {
        let bytes = vec![0; 4000 * rows as usize];
        png_with((4000, rows), ColorType::Grayscale, BitDepth::Eight, &bytes)
    };
    assert_eq!(error(&plain(4001)), Some(TooLarge));
    assert_eq!(error(&plain(4000)), None);
}

#[test]
fn a_picture_in_color_gives_heights_by_its_brightness_or_by_one_of_its_colors() {
    let pixels = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        gray(51),
    ];
    let picture = png((2, 2), &pixels);
    for (channel, wanted) in [
        (Brightness, [[0.299, 0.587], [0.114, 0.2]]),
        (Red, [[1.0, 0.0], [0.0, 0.2]]),
        (Green, [[0.0, 1.0], [0.0, 0.2]]),
        (Blue, [[0.0, 0.0], [1.0, 0.2]]),
    ] {
        assert_eq!(heights(&picture, channel).unwrap(), wanted, "{channel:?}");
    }
    // the edge of a cut-out picture has no height, whatever counts
    let cut_out = png((2, 2), &[[255, 0, 0, 255], [0; 4], gray(0), gray(0)]);
    let error = heights(&cut_out, Brightness).err();
    assert_eq!(error, Some(Transparent { column: 1, row: 0 }));
}
