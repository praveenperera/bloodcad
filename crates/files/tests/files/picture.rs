//! Heights from pictures

use feruscad_files::{
    PictureChannel::{self, Blue, Brightness, Gray, Green, Red},
    PictureError::{self, NotGray, TooLarge, TooSmall, Transparent, Unreadable},
    read_height_picture,
};
use feruscad_kernel::{Direction, HeightMap, TextureOptions, TextureSpan, Tolerance, V3, v3};
use png::{BitDepth, ColorType, Encoder};

use super::support::plate;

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
    // all 16 bits count, from the upper to the lower ones
    let bytes = [0, 0, 51, 51, 255, 255, 102, 102, 0, 1, 1, 0];
    let sixteen = plain(BitDepth::Sixteen, &bytes);
    let fine = [[0.0, 0.2, 1.0], [0.4, 1.0 / 65535.0, 256.0 / 65535.0]];
    assert_eq!(heights(&sixteen, Gray).unwrap(), fine);
    let four = plain(BitDepth::Four, &[0x03, 0xF0, 0x60, 0x00]);
    assert_eq!(heights(&four, Gray).unwrap(), wanted);
}

#[test]
fn the_upper_right_pixel_is_the_upper_right_corner_of_a_texture() {
    let picture = png((3, 2), &[0, 51, 255, 102, 0, 0].map(gray));
    let map = HeightMap::new(&heights(&picture, Gray).unwrap()).unwrap();
    assert_eq!((map.columns(), map.rows()), (3, 2));
    // on a plate, with cells as large as the pixels
    let block = plate(10.0, 10.0, 2.0);
    let up = Direction::new(v3(0.0, 1.0, 0.0)).unwrap();
    let on = block.skin_at(v3(5.0, 5.0, 2.0), up).unwrap();
    let options = TextureOptions {
        relief: 1.01,
        cell: 2.0,
        ..TextureOptions::new(TextureSpan::Width(6.0), 4.0)
    };
    let made = block.raised_texture(&map, &on, options, Tolerance::STANDARD);
    let solid = made.unwrap().solid;
    let highest = |a: V3, b: V3| if b.z > a.z { b } else { a };
    let corner = solid.points().iter().copied().reduce(highest).unwrap();
    assert!(corner.distance_to(v3(8.0, 7.0, 3.01)) < 1e-9, "{corner:?}");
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
    // one long row, which would take more memory than the reader of rows has
    let long = vec![0; 8 * 16_000_000];
    let long = png_with((16_000_000, 1), ColorType::Rgba, BitDepth::Sixteen, &long);
    assert_eq!(error(&long), Some(TooSmall));
    assert_eq!(error(b""), Some(Unreadable));
    assert_eq!(error(b"BM\x46\0\0\0"), Some(Unreadable));
    // a whole picture of another kind: 2 by 2 white pixels of 32 bits as a BMP file
    let long = |n: u32| n.to_le_bytes();
    let numbers = [70, 0, 54, 40, 2, 2, 1 | 32 << 16, 0, 16, 0, 0, 0, 0].map(long);
    let bmp = [b"BM", numbers.as_flattened(), &[255; 16]].concat();
    assert_eq!((bmp.len(), error(&bmp)), (70, Some(Unreadable)));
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
fn sixteen_bits_tell_colors_and_edges_apart_that_eight_do_not() {
    let picture = |last: [u16; 4]| {
        let mut pixels = [[0x1234; 4]; 4].map(|[x, ..]| [x, x, x, u16::MAX]);
        pixels[3] = last;
        let bytes: Vec<u8> = pixels
            .iter()
            .flatten()
            .flat_map(|x| x.to_be_bytes())
            .collect();
        png_with((2, 2), ColorType::Rgba, BitDepth::Sixteen, &bytes)
    };
    let (column, row) = (1, 1);
    let green = picture([0x1234, 0x1235, 0x1234, u16::MAX]);
    assert_eq!(heights(&green, Gray).err(), Some(NotGray { column, row }));
    let share = f64::from(0x1235) / 65535.0;
    assert_eq!(heights(&green, Green).unwrap()[1][1], share);
    let clear = picture([0x1234, 0x1234, 0x1234, 0xFF00]);
    let error = heights(&clear, Gray).err();
    assert_eq!(error, Some(Transparent { column, row }));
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

#[test]
fn a_ramp_keeps_every_step_of_its_bits_in_every_kind_of_picture() {
    // the first row of each has the ramp, and the second is black
    let ramp = |depth, count: u16, sample: fn(u16) -> Vec<u8>| {
        for (color, colors, alphas) in [
            (ColorType::Grayscale, 1, 0),
            (ColorType::GrayscaleAlpha, 1, 1),
            (ColorType::Rgb, 3, 0),
            (ColorType::Rgba, 3, 1),
        ] {
            let pixel = |x: u16| {
                let mut out = sample(x).repeat(colors);
                out.extend([255].repeat(sample(0).len() * alphas));
                out
            };
            let grays = (0..count).chain((0..count).map(|_| 0));
            let bytes: Vec<u8> = grays.flat_map(pixel).collect();
            let picture = png_with((count.into(), 2), color, depth, &bytes);
            // what 8 bits gave before 16 were read
            let whole = if depth == BitDepth::Eight {
                255.0
            } else {
                65535.0
            };
            let wanted: Vec<f64> = (0..count).map(|x| f64::from(x) / whole).collect();
            for channel in [Gray, Brightness, Red, Green, Blue] {
                let found = heights(&picture, channel).unwrap();
                assert_eq!(found[0], wanted, "{color:?} {depth:?} {channel:?}");
            }
        }
    };
    ramp(BitDepth::Eight, 256, |x| vec![x as u8]);
    ramp(BitDepth::Sixteen, 1000, |x| x.to_be_bytes().to_vec());
}
