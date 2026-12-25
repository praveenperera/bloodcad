//! Letters of a real font on plates, judged by the separate checker

use feruscad_check::{Limits, read_bytes};
use feruscad_kernel::{
    Affine, BoxPosition, Drawing, FileMesh, Font, Plane, PlaneName, Solid, TextOptions, Tolerance,
    block, v3,
};
use rayon::prelude::*;

fn font(name: &str) -> Font {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../fonts/inter");
    Font::parse(std::fs::read(format!("{folder}/{name}")).unwrap()).unwrap()
}

/// Whether the separate checker finds a closed surface without folds or crossing triangles
fn is_printable(s: &Solid) -> bool {
    let file = FileMesh::new([s]).unwrap().to_stl();
    let meshes = read_bytes(&file, "letters.stl", &Limits::USUAL).unwrap();
    let [mesh] = meshes.as_slice() else {
        return false;
    };
    mesh.mesh.report().is_clean()
}

/// A plate that is a tenth wider than the letters, 0.3 sizes thick, with its upper face at 0
fn plate_under(t: &Drawing, size: f64) -> Solid {
    let b = t.bounds();
    let middle = v3(b.center().x, b.center().y, -0.15 * size);
    block(
        v3(1.1 * b.width(), 1.1 * b.height(), 0.3 * size),
        BoxPosition::Center(middle),
    )
    .unwrap()
}

fn raised(t: &Drawing, height: f64) -> Solid {
    let ground = Plane::named(PlaneName::Xy, 0.0).unwrap();
    let sheet = t.clone().on(ground);
    sheet.extrude(height, Tolerance::STANDARD).unwrap()
}

/// Raises and engraves letters flush with the upper face of a plate and through it
#[track_caller]
fn assert_printable(font: &Font, letters: &str) {
    let options = TextOptions {
        size: 10.0,
        ..TextOptions::default()
    };
    let t = font.draw(letters, &options).unwrap();
    let body = raised(&t, 2.0);
    let plate = plate_under(&t, 10.0);
    // sunk half way or not at all when raised, and half way or whole when engraved
    for (sink, is_raised) in [(0.0, true), (1.0, true), (1.0, false), (2.0, false)] {
        let placed = body.moved(Affine::shift(v3(0.0, 0.0, -sink))).unwrap();
        let made = if is_raised {
            plate.union(&placed)
        } else {
            plate.cut(&placed)
        };
        let s = made.unwrap();
        assert_eq!(s.shell_count(), 1, "{letters} {sink} {is_raised}");
        assert!(is_printable(&s), "{letters} {sink} {is_raised}");
    }
}

#[test]
fn every_letter_of_the_truetype_font_gives_clean_meshes() {
    let font = font("Inter-Bold-subset.ttf");
    [
        "!\"#$%&'()*+,-./",
        "0123456789:;<=>?@",
        "ABCDEFGHIJKLM",
        "NOPQRSTUVWXYZ",
        "[\\]^_`{|}~°±Å×Øé",
        "abcdefghijklm",
        "nopqrstuvwxyz",
    ]
    .par_iter()
    .for_each(|letters| assert_printable(&font, letters));
}

#[test]
fn every_letter_of_the_cff_font_gives_clean_meshes() {
    assert_printable(&font("Inter-Bold-subset.otf"), "ABPTVaioré58%.-");
}

#[test]
fn letters_of_1_to_400_mm_give_clean_meshes_on_level_upright_and_tilted_faces() {
    let font = font("Inter-Bold-subset.ttf");
    let sizes = [1.0_f64, 2.5, 7.0, 20.0, 60.0, 150.0, 400.0];
    let cases = [0.0, 90.0, 33.0].map(|degrees| sizes.map(|size| (degrees, size)));
    cases
        .as_flattened()
        .par_iter()
        .for_each(|&(degrees, size)| {
            let options = TextOptions {
                size,
                tolerance: Tolerance::new((size / 4000.0).max(0.01), 8.0).unwrap(),
                ..TextOptions::default()
            };
            let t = font.draw("Ag8", &options).unwrap();
            let turn = Affine::turn_x(degrees)
                .then(Affine::turn_z(degrees / 3.0))
                .then(Affine::shift(v3(size, -size, 5.0)));
            let base = plate_under(&t, size).moved(turn).unwrap();
            let half_sunk = Affine::shift(v3(0.0, 0.0, -0.1 * size)).then(turn);
            let letters = raised(&t, 0.2 * size).moved(half_sunk).unwrap();
            let (more, less) = (base.union(&letters).unwrap(), base.cut(&letters).unwrap());
            assert!(
                is_printable(&more) && is_printable(&less),
                "{size} mm at {degrees}"
            );
            let step = 0.1 * size * t.area();
            let room = 1e-5 * base.volume() + 1e-4;
            assert!((more.volume() - base.volume() - step).abs() < room);
            assert!((base.volume() - less.volume() - step).abs() < room);
        });
}
