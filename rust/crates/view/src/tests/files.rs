//! The picture as a file

use png::{BitDepth, ColorType, Decoder};

use crate::View;
use crate::test_support::{ball, drawn};

#[test]
fn the_file_holds_the_picture_and_the_same_sheet_gives_the_same_bytes() {
    let sheet = || drawn(&ball(3.0, 24), &[View::Corner, View::Top]).picture;
    let picture = sheet();
    let file = picture.to_png();
    let alone = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    assert!(file == alone.install(|| sheet().to_png()));
    let mut reader = Decoder::new(std::io::Cursor::new(&file))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(
        (info.color_type, info.bit_depth),
        (ColorType::Rgb, BitDepth::Eight)
    );
    assert_eq!(info.width as usize, picture.width());
    assert_eq!(info.height as usize, picture.height());
    let wrong = pixels
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .filter(|(i, c)| {
            let p = picture
                .pixel(i % picture.width(), i / picture.width())
                .unwrap();
            **c != [p.red, p.green, p.blue]
        });
    assert_eq!(wrong.count(), 0);
}
