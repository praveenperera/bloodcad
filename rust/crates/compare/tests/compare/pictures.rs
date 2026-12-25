//! Pictures that differ in planted pixels, in their size, or that are none

use std::fs::write;
use std::path::Path;

use feruscad_compare::{Limit, PictureAnswer, PictureProblem, Verdict, compare_pictures};
use png::{BitDepth, ColorType, Encoder};
use tempfile::{TempDir, tempdir};

/// A picture of one color with some other pixels, 7 wide and 5 high
const SIZE: [u32; 2] = [7, 5];

fn png([w, h]: [u32; 2], color: ColorType, planted: &[(usize, u8)]) -> Vec<u8> {
    let mut data = vec![200; w as usize * h as usize * color.samples()];
    for (at, value) in planted {
        data[*at] = *value;
    }
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, w, h);
    encoder.set_color(color);
    encoder.set_depth(BitDepth::Eight);
    let mut writer = encoder.write_header().expect("a header can be written");
    writer
        .write_image_data(&data)
        .expect("a picture can be written");
    drop(writer);
    out
}

fn plain(planted: &[(usize, u8)]) -> Vec<u8> {
    png(SIZE, ColorType::Rgb, planted)
}

fn folder(files: &[(&str, Vec<u8>)]) -> TempDir {
    let folder = tempdir().expect("a folder can be made");
    for (name, data) in files {
        write(folder.path().join(name), data).expect("a file can be written");
    }
    folder
}

fn problem(name: &str, data: Vec<u8>) -> PictureProblem {
    let folder = folder(&[(name, data)]);
    let file = folder.path().join(name);
    compare_pictures(&file, &file, Limit::Any).unwrap_err()
}

#[test]
fn each_pixel_that_differs_is_counted_and_placed() {
    // green of (2, 1), blue of the same, and red of (4, 3)
    let first = folder(&[("a.png", plain(&[]))]);
    let second = folder(&[(
        "a.png",
        plain(&[
            ((7 + 2) * 3 + 1, 190),
            ((7 + 2) * 3 + 2, 0),
            ((21 + 4) * 3, 201),
        ]),
    )]);
    let compared = |most| compare_pictures(first.path(), second.path(), most).unwrap();
    let all = compared(Limit::Most(1.0));
    let found = PictureAnswer::Pixels {
        size: SIZE,
        same: 33,
        different: 2,
        largest: 200,
        around: Some([2, 1, 4, 3]),
    };
    assert_eq!(all.pictures, [("a.png".to_owned(), found)]);
    let text = "a.png: 7 x 5 pixels, 33 the same, 2 different by up to 200 of 255, from (2, 1) to \
                (4, 3)\n1 pictures, 33 pixels the same, 2 different";
    assert_eq!(all.to_string(), text);
    assert!(matches!(all.verdict(), Verdict::Differ { fails: 1, .. }));
    let holds = |all: Verdict| match all {
        Verdict::Agree { holds, not_judged } => [holds, not_judged],
        other => panic!("{other:?}"),
    };
    assert_eq!(holds(compared(Limit::Most(2.0)).verdict()), [1, 0]);
    assert_eq!(holds(compared(Limit::Any).verdict()), [0, 1]);
}

#[test]
fn a_missing_picture_and_another_size_never_agree() {
    let one = folder(&[
        ("a.png", plain(&[])),
        ("b.png", plain(&[])),
        ("text.txt", b"x".to_vec()),
    ]);
    let two = folder(&[
        ("a.png", png([5, 7], ColorType::Rgb, &[])),
        ("c.png", plain(&[])),
    ]);
    let all = compare_pictures(one.path(), two.path(), Limit::Most(1000.0)).unwrap();
    let other = PictureAnswer::OtherSize {
        first: SIZE,
        second: [5, 7],
    };
    let wanted = [
        ("a.png", other),
        ("b.png", PictureAnswer::Alone),
        ("c.png", PictureAnswer::Alone),
    ];
    assert_eq!(
        all.pictures,
        wanted.map(|(name, answer)| (name.to_owned(), answer))
    );
    assert!(matches!(all.verdict(), Verdict::Differ { fails: 3, .. }));
    let none = folder(&[]);
    let nothing = compare_pictures(none.path(), none.path(), Limit::Any).unwrap();
    assert!(matches!(nothing.verdict(), Verdict::NothingToCompare));
}

#[test]
fn files_that_are_no_pictures_of_an_engine_are_refused() {
    assert!(matches!(
        problem("a.png", b"no picture".to_vec()),
        PictureProblem::NoPicture { .. }
    ));
    let mut cut = plain(&[]);
    cut.truncate(50);
    assert!(matches!(
        problem("a.png", cut),
        PictureProblem::NoPicture { .. }
    ));
    let gray = png(SIZE, ColorType::Grayscale, &[]);
    assert!(matches!(
        problem("a.png", gray),
        PictureProblem::OtherColors(_)
    ));
    // a head that promises more pixels than the memory has room for
    let mut huge = png([1, 1], ColorType::Rgb, &[]);
    huge[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
    let sum = crc32(&huge[12..29]);
    huge[29..33].copy_from_slice(&sum.to_be_bytes());
    assert!(matches!(
        problem("a.png", huge),
        PictureProblem::TooLarge(_)
    ));
    let missing = compare_pictures(Path::new("missing"), Path::new("missing"), Limit::Any);
    assert!(matches!(missing, Err(PictureProblem::File { .. })));
}

/// The check sum of a PNG chunk
fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0_u32, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |s, _| {
            (s >> 1) ^ (0xedb8_8320 * (s & 1))
        })
    })
}
