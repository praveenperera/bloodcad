//! Texts in real fonts, measured against other programs and against arithmetic

use std::f64::consts::PI;

use bloodcad_kernel::{
    Affine2, Bounds2, BoxPosition, CornerJoin, Direction, Drawing, Font, FontError, ORIGIN, Plane,
    PlaneName, RoundLetters, ShapeError, Solid, TextAlign, TextError, TextOptions, TextSpacing,
    Tolerance, V2, V3, block, v2, v3,
};

fn bytes(name: &str) -> Vec<u8> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../fonts/inter");
    std::fs::read(format!("{folder}/{name}")).unwrap()
}

fn inter() -> Font {
    Font::parse(bytes("Inter-Bold-subset.ttf")).unwrap()
}

fn inter_cff() -> Font {
    Font::parse(bytes("Inter-Bold-subset.otf")).unwrap()
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

#[track_caller]
fn assert_box(b: Bounds2, x: (f64, f64), y: (f64, f64), off: f64) {
    assert_near(b.low().x, x.0, off);
    assert_near(b.high().x, x.1, off);
    assert_near(b.low().y, y.0, off);
    assert_near(b.high().y, y.1, off);
}

/// Options with nothing but a size
fn sized(size: f64) -> TextOptions {
    TextOptions {
        size,
        ..TextOptions::default()
    }
}

fn drawn(f: &Font, text: &str, size: f64) -> Drawing {
    f.draw(text, &sized(size)).unwrap()
}

fn holes(d: &Drawing) -> usize {
    d.profiles().iter().map(|p| p.loops().len() - 1).sum()
}

fn spacing(lines: f64, letters: f64) -> TextSpacing {
    TextSpacing { lines, letters }
}

#[test]
fn letters_have_the_area_of_their_curves() {
    // measured on the exact curves with fontTools, and with Skia where parts of a glyph overlap.
    // Then outlines and holes
    let truetype = [
        ("A", 1_024_391.0, 1, 1),
        ("B", 1_181_833.375, 1, 2),
        ("i", 415_263.333, 2, 0),
        ("o", 753_104.417, 1, 1),
        ("r", 426_991.083, 1, 0),
        ("é", 836_002.5, 2, 1),
        ("8", 1_060_142.667, 1, 2),
        ("%", 949_710.042, 3, 2),
        ("Ø", 1_322_139.645, 1, 2),
        ("Å", 1_195_952.333, 2, 2),
    ];
    let cff = [
        ("A", 1_024_202.15, 1, 1),
        ("B", 1_181_683.15, 1, 2),
        ("i", 415_230.75, 2, 0),
        ("o", 752_825.0, 1, 1),
        ("r", 427_151.2, 1, 0),
        ("é", 835_755.9, 2, 1),
        ("8", 1_059_163.15, 1, 2),
        ("%", 949_102.35, 3, 2),
    ];
    let fine = TextOptions {
        tolerance: Tolerance::new(0.001, 1.0).unwrap(),
        ..sized(128.0)
    };
    for (font, letters) in [(inter(), truetype.as_slice()), (inter_cff(), &cff)] {
        for &(letter, area, outlines, inside) in letters {
            // 16 units of the font are 1 mm
            let found = font.draw(letter, &fine).unwrap().area() * 256.0;
            assert_near(found / area, 1.0, 4e-5);
            let t = drawn(&font, letter, 16.0);
            assert_eq!((t.profiles().len(), holes(&t)), (outlines, inside));
        }
    }
}

#[test]
fn text_has_the_widths_that_harfbuzz_gives() {
    let truetype = [
        ("AVATAR", 8140.0),
        ("To. Pa", 6059.0),
        ("Pi 5.8%", 7633.0),
        ("LT", 2339.0),
        ("Type", 4983.0),
    ];
    let cff = [("AVA", 4263.0), ("Pi 5.8%", 7633.0), ("VaTo.", 5599.0)];
    for (font, words) in [(inter(), truetype.as_slice()), (inter_cff(), &cff)] {
        for &(word, width) in words {
            let m = font.measure(word, 10.0, TextSpacing::default()).unwrap();
            assert_near(m.width, 10.0 * width / 2048.0, 1e-9);
        }
    }
    let m = inter()
        .measure("Hg\nAV\n", 20.48, spacing(1.5, 0.0))
        .unwrap();
    // from the header of the font, and three lines with the last one empty
    assert_near(m.ascender, 19.84, 1e-9);
    assert_near(m.descender, -4.94, 1e-9);
    assert_near(m.height, 24.78 + 2.0 * 1.5 * 24.78, 1e-9);
    assert_near(m.width, 0.01 * 2896.0, 1e-9);
}

#[test]
fn lines_stand_where_start_spacing_and_alignment_say() {
    let f = inter();
    let placed = TextOptions {
        start: v2(3.0, -2.0),
        ..sized(20.48)
    };
    // 0.01 mm per unit. H is 1530 wide, with ink from 135 to 1395 and 1490 high
    let one = f.draw("H", &placed).unwrap().bounds();
    assert_box(one, (4.35, 16.95), (-2.0, 12.9), 1e-4);
    // the first line has two letters and the second one
    for (align, wide, narrow) in [
        (TextAlign::Left, 0.0, 0.0),
        (TextAlign::Center, -15.3, -7.65),
        (TextAlign::Right, -30.6, -15.3),
    ] {
        let options = TextOptions {
            align,
            spacing: spacing(0.8, 0.0),
            ..placed
        };
        let t = f.draw("HH\r\nH", &options).unwrap();
        assert_eq!(t.profiles().len(), 3);
        let x = (4.35 + wide, 3.0 + 15.3 + 13.95 + wide);
        assert_box(t.bounds(), x, (-2.0 - 0.8 * 24.78, 12.9), 1e-4);
        let below = t.profiles().iter().map(|p| p.bounds().low());
        let last = below.filter(|low| low.y < -3.0).map(|low| low.x);
        assert_near(last.fold(f64::INFINITY, f64::min), 4.35 + narrow, 1e-4);
    }
    let c = drawn(&f, "H", 20.48).centered(v2(1.0, 2.0)).unwrap();
    let (x, y) = ((1.0 - 6.3, 1.0 + 6.3), (2.0 - 7.45, 2.0 + 7.45));
    assert_box(c.bounds(), x, y, 1e-4);
    // read from behind, as on a stamp
    let plain = drawn(&f, "L", 20.48);
    let turned = plain.moved(Affine2::scale(-1.0, 1.0)).unwrap();
    assert!(turned.bounds().high().x < 0.0);
    assert_near(turned.area(), plain.area(), 1e-9);
}

#[test]
fn facets_stay_as_close_to_the_curves_as_asked() {
    let f = inter();
    let exact = 753_104.417 * 0.0001;
    let mut last = 0;
    for chord in [0.1, 0.01, 0.001] {
        let options = TextOptions {
            tolerance: Tolerance::new(chord, 45.0).unwrap(),
            ..sized(20.48)
        };
        let t = f.draw("o", &options).unwrap();
        // both outlines together are less than 60 mm long
        assert_near(t.area(), exact, 60.0 * chord);
        let points = t.profiles()[0].loops()[0].curves().len();
        assert!(points > last);
        last = points;
    }
}

#[test]
fn text_follows_a_circle_with_upright_letters_of_the_same_shape() {
    let f = inter();
    let middle = TextOptions {
        align: TextAlign::Center,
        ..sized(10.0)
    };
    let bent = |text, options: TextOptions, radius| {
        let bend = Some(radius);
        f.draw(text, &TextOptions { bend, ..options })
    };
    let straight = f.draw("ABA", &middle).unwrap();
    for radius in [20.0, -20.0] {
        let start = v2(3.0, 4.0);
        let round = bent("ABA", TextOptions { start, ..middle }, radius).unwrap();
        assert_near(round.area(), straight.area(), 0.001);
        assert_eq!(round.profiles().len(), 3);
        // the middle of each letter keeps its distance along the line. An A is as wide as another
        let to_center = Affine2::shift(-start.x, radius - start.y);
        for (flat, round) in straight.profiles().iter().zip(round.profiles()) {
            let b = flat.bounds();
            // the same letter, turned back upright around the center of the circle
            let back = Affine2::turn(b.center().x / radius * 180.0 / PI);
            let turned = round.moved(to_center.then(back)).unwrap().bounds();
            assert_near(turned.low().y, radius + b.low().y, 0.2);
            assert_near(turned.high().y, radius + b.high().y, 0.2);
            assert_near(turned.width(), b.width(), 0.2);
        }
    }
    // both lines of a text have the center in common
    let lines = bent("A\nA", middle, 40.0).unwrap();
    let [first, second] = lines.profiles() else {
        panic!("two letters")
    };
    assert_near(first.area(), second.area(), 0.001);
    for radius in [5.0, 0.0, f64::NAN, 3.0, -9.0] {
        assert_eq!(bent("AB", sized(10.0), radius), Err(TextError::BadBend));
    }
    let long = "AB".repeat(7);
    assert_eq!(bent(&long, sized(10.0), 11.0), Err(TextError::BadBend));
}

#[test]
fn text_that_cannot_come_out_right_is_refused_with_its_reason() {
    let f = inter();
    let refusal = |text: &str, options: TextOptions| f.draw(text, &options).err();
    let plain = TextOptions::default();
    let bad_size = Some(TextError::BadSize);
    assert_eq!(refusal("A\nB", plain), None);
    for size in [0.0, -1.0, 0.49, 2001.0, f64::INFINITY, f64::NAN] {
        assert_eq!(refusal("A", sized(size)), bad_size);
        assert_eq!(f.metrics(size), Err(TextError::BadSize));
        assert_eq!(f.measure("A", size, plain.spacing).err(), bad_size);
    }
    for lines in [0.0, -1.0, 11.0, f64::NAN] {
        let spacing = spacing(lines, 0.0);
        assert_eq!(refusal("A", TextOptions { spacing, ..plain }), bad_size);
        assert_eq!(f.measure("A", 1.0, spacing).err(), bad_size);
    }
    for x in [8000.0, f64::NAN] {
        let start = v2(x, 0.0);
        let far = refusal("A", TextOptions { start, ..plain });
        assert_eq!(far, Some(TextError::TooLarge));
    }
    let too_long = "ABCDEFGHIJ".repeat(1001);
    let cases = [
        ("A漢", TextError::Missing('漢')),
        ("A\tB", TextError::Control('\t')),
        ("A\r", TextError::Control('\r')),
        // Arabic letters join, and an accent on its own belongs on the letter before it
        ("س", TextError::NeedsShaping('س')),
        ("e\u{301}", TextError::NeedsShaping('\u{301}')),
        ("", TextError::Blank),
        (" \n ", TextError::Blank),
        (&too_long, TextError::TooLong),
    ];
    for (text, reason) in cases {
        assert_eq!(refusal(text, plain), Some(reason));
    }
    assert_eq!(f.measure("", 1.0, plain.spacing).unwrap().width, 0.0);
}

fn plate(size: V3) -> Solid {
    block(size, BoxPosition::Corner(ORIGIN)).unwrap()
}

/// The drawing as a solid between two heights
fn standing(t: &Drawing, from: f64, to: f64) -> Solid {
    let ground = Plane::named(PlaneName::Xy, from).unwrap();
    let sheet = t.clone().on(ground);
    sheet.extrude(to - from, Tolerance::STANDARD).unwrap()
}

/// How many surfaces a solid has and what they enclose, after a look for triangles that cross
fn measured(s: Result<Solid, ShapeError>) -> (usize, i64, f64) {
    let s = s.unwrap();
    assert_eq!(s.self_crossing().unwrap(), None);
    (s.shell_count(), s.euler(), s.volume())
}

#[test]
fn raised_and_engraved_letters_change_a_plate_by_their_own_volume() {
    for (f, sizes) in [
        (inter(), [1.0_f64, 5.5, 40.0, 400.0].as_slice()),
        (inter_cff(), &[16.0]),
    ] {
        for &size in sizes {
            // facets within 0.01 mm up to 40 mm, and coarser ones for letters of 400 mm
            let options = TextOptions {
                tolerance: Tolerance::new((size / 4000.0).max(0.01), 12.0).unwrap(),
                ..sized(size)
            };
            let t = f.draw("AB8%é", &options).unwrap();
            let t = t.centered(v2(2.5 * size, size)).unwrap();
            let base = plate(v3(5.0 * size, 2.0 * size, 0.3 * size));
            let (area, whole) = (t.area(), base.volume());
            let room = 1e-6 * whole + 3e-5 * base.area();
            let (outlines, inside) = (t.profiles().len(), holes(&t));
            let step = 0.1 * size * area;

            let (shells, euler, volume) = measured(Ok(standing(&t, 0.3 * size, 0.4 * size)));
            let wanted = 2 * outlines as i64 - 2 * inside as i64;
            assert_eq!((shells, euler), (outlines, wanted));
            assert_near(volume, step, room);
            // standing on the face, so that both share a plane, and reaching into it
            for from in [0.3, 0.2] {
                let letters = standing(&t, from * size, 0.4 * size);
                let (shells, euler, volume) = measured(base.union(&letters));
                assert_eq!((shells, euler), (1, 2));
                assert_near(volume, whole + step, room);
            }
            // ending in the face, and reaching out of it
            for to in [0.3, 0.35] {
                let letters = standing(&t, 0.2 * size, to * size);
                let (shells, euler, volume) = measured(base.cut(&letters));
                assert_eq!((shells, euler), (1, 2));
                assert_near(volume, whole - step, room);
            }
            // through the plate, from face to face. Each hole of a letter leaves a loose piece
            let open = measured(base.cut(&standing(&t, 0.0, 0.3 * size)));
            assert_eq!(open.0, 1 + inside);
            assert_near(open.2, whole - 0.3 * size * area, room);
        }
    }
}

#[test]
fn a_letter_grows_by_an_offset_like_any_drawing() {
    // H has 8 corners outwards and 4 inwards, all square
    let h = drawn(&inter(), "H", 20.0);
    let by = 0.4;
    let grown = h.offset(by, CornerJoin::Round).unwrap();
    let wanted = h.area() + by * h.edge_length() + (2.0 * PI - 4.0) * by * by;
    assert_near(grown.area(), wanted, 1e-6);
    // the rim between both, 1 mm high
    let rim = standing(&grown.cut(&h).unwrap(), 0.0, 1.0);
    assert_near(rim.volume(), grown.area() - h.area(), 0.02);
}

#[test]
fn letters_flush_with_an_edge_and_walls_of_0_4_mm() {
    // the arms of T end in the sides of the plate, and its top and bottom too
    let start = v2(-0.75, 0.0);
    let t = inter()
        .draw(
            "T",
            &TextOptions {
                start,
                ..sized(20.48)
            },
        )
        .unwrap();
    let low = t.bounds().low();
    assert_near(low.x, 0.0, 1e-4);
    assert_near(low.y, 0.0, 1e-4);
    let on = t.moved(Affine2::shift(-low.x, -low.y)).unwrap();
    let V2 { x, y } = on.bounds().high();
    let flush = plate(v3(x, y, 0.8));
    let letter = standing(&on, 0.4, 1.2);
    let raised = measured(flush.union(&letter)).2;
    assert_near(raised, flush.volume() + 0.4 * on.area(), 1e-3);
    // the cut leaves a floor of 0.4 mm and runs out at three sides
    let engraved = measured(flush.cut(&letter)).2;
    assert_near(engraved, flush.volume() - 0.4 * on.area(), 1e-3);
    // a frame of 0.4 mm around a hole in the shape of the letter
    let (w, h) = (x + 0.8, y + 0.8);
    let inside = on.moved(Affine2::shift(0.4, 0.4)).unwrap();
    let frame = plate(v3(w, h, 2.0)).cut(&standing(&inside, -1.0, 3.0));
    let (_, euler, volume) = measured(frame);
    assert_eq!(euler, 0);
    assert_near(volume, 2.0 * (w * h - on.area()), 1e-3);
}

#[test]
fn letters_bind_to_any_face() {
    let t = drawn(&inter(), "B", 10.0).centered(v2(0.0, 0.0)).unwrap();
    // the front of a block, seen from outside
    let cube = block(v3(20.0, 20.0, 20.0), BoxPosition::Center(ORIGIN)).unwrap();
    let way = |x, y, z| Direction::new(v3(x, y, z)).unwrap();
    let front = Plane::new(v3(0.0, -10.0, 0.0), way(1.0, 0.0, 0.0), way(0.0, -1.0, 0.0)).unwrap();
    let on = |height| {
        let sheet = t.clone().on(front);
        sheet.extrude(height, Tolerance::STANDARD).unwrap()
    };
    let raised = cube.union(&on(1.0)).unwrap();
    assert_near(raised.bounds().low.y, -11.0, 1e-9);
    assert_near(raised.bounds().high.y, 10.0, 1e-9);
    assert_near(measured(Ok(raised)).2, 8000.0 + t.area(), 1e-3);
    // downwards from the plane works as well
    let engraved = measured(cube.cut(&on(-1.0))).2;
    assert_near(engraved, 8000.0 - t.area(), 1e-3);
}

#[test]
fn letters_have_the_exact_height_that_was_asked_for() {
    let f = inter();
    // Inter has capitals of 1490 units, with 2048 to a size
    for font in [&f, &inter_cff()] {
        assert_near(font.capital_height(1.0).unwrap(), 1490.0 / 2048.0, 1e-9);
    }
    let size = f.size_for_capitals(10.0).unwrap();
    assert_near(f.capital_height(size).unwrap(), 10.0, 1e-9);
    assert_eq!(f.size_for_capitals(0.1), Err(TextError::BadSize));
    let as_drawn = |c| drawn(&f, c, size).bounds();
    let even = |text| {
        let round_letters = RoundLetters::Level;
        let options = TextOptions {
            round_letters,
            ..sized(size)
        };
        f.draw(text, &options).unwrap()
    };
    assert_near(as_drawn("H").height(), 10.0, 1e-3);
    // round letters reach beyond the flat ones, unless they are made level
    for c in ["O", "8", "S", "C", "3"] {
        assert!(as_drawn(c).height() > 10.15);
        let b = even(c).bounds();
        assert_near(b.low().y, 0.0, 1e-3);
        assert_near(b.high().y, 10.0, 1e-3);
    }
    for p in even("BOX 8o").profiles() {
        assert_near(p.bounds().low().y, 0.0, 1e-3);
    }
    assert_near(even("o").bounds().high().y, as_drawn("x").high().y, 1e-3);
    // flat letters, tails, accents and signs stay as they are
    for c in ["H", "7", "-", "+"] {
        assert_near(even(c).area(), drawn(&f, c, size).area(), 1e-9);
    }
    // round dots end on the baseline, but do not grow to the height of an x
    assert_near(even(":").bounds().high().y, as_drawn(":").high().y, 1e-3);
    assert_near(even("g").bounds().low().y, as_drawn("g").low().y, 1e-3);
}

#[test]
fn letters_move_apart_by_the_letter_spacing() {
    let f = inter();
    let options = |letters, align| TextOptions {
        align,
        spacing: spacing(1.0, letters),
        ..sized(10.0)
    };
    let bounds = |text, letters, align| f.draw(text, &options(letters, align)).unwrap().bounds();
    let tight = bounds("IIII\nII", 0.0, TextAlign::Left);
    let wide = bounds("IIII\nII", 1.5, TextAlign::Left);
    assert_near(wide.width() - tight.width(), 4.5, 1e-3);
    let width =
        |text, letters| Ok::<_, TextError>(f.measure(text, 10.0, spacing(1.0, letters))?.width);
    let (tight, wide) = (width("IIII\nII", 0.0), width("IIII\nII", 1.5));
    assert_near(wide.unwrap() - tight.unwrap(), 4.5, 1e-9);
    // the middle of each line stays
    let middle = |letters| bounds("IIII", letters, TextAlign::Center).center().x;
    assert_near(middle(1.5), middle(0.0), 1e-3);
    // a dot that is moved back into a W ends before it does
    assert_near(width("W.", -8.0).unwrap(), width("W", 0.0).unwrap(), 1e-9);
    // an I is 2.7 mm wide with its room, so it cannot move back by 3
    for bad in [-3.0, -5.0, -101.0, 101.0, f64::NAN] {
        assert_eq!(width("II", bad), Err(TextError::BadSize));
    }
}

/// Numbers that look random
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        let turned = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = turned.wrapping_add(1_442_695_040_888_963_407);
        self.0
    }
}

/// Whether a text comes out of the bytes of a font, which then is a sound shape
fn is_drawn(bytes: Vec<u8>, text: &str) -> bool {
    let drawn = Font::parse(bytes).map(|f| f.draw(text, &TextOptions::default()));
    let Ok(Ok(t)) = drawn else {
        return false;
    };
    assert!(t.area() > 0.0 && t.area().is_finite());
    true
}

#[test]
fn damaged_fonts_give_an_error_or_a_shape_and_nothing_else() {
    for (name, text) in [
        ("Inter-Bold-subset.ttf", "Åé8"),
        ("Inter-Bold-subset.otf", "Aé8"),
    ] {
        let good = bytes(name);
        assert!(is_drawn(good.clone(), text));
        let mut dice = Dice(1);
        let mut refused = 0;
        for _ in 0..400 {
            let mut bad = good.clone();
            for _ in 0..8 {
                let n = dice.next();
                // half of the damage hits the tables at the start
                let span = if n >> 40 & 1 == 0 { 400 } else { bad.len() };
                bad[(n >> 20) as usize % span] = (n >> 48) as u8;
            }
            refused += usize::from(!is_drawn(bad, text));
        }
        assert!((41..400).contains(&refused), "{refused} of 400 refused");
        for i in 0..40 {
            assert!(!is_drawn(good[..good.len() * i / 40].to_vec(), text));
        }
    }
    assert_eq!(Font::parse(vec![]).err(), Some(FontError::NotAFont));
}

#[test]
fn the_widths_of_letters_tell_where_they_are_thin() {
    let f = inter();
    let widths = |d: &Drawing| d.widths(Tolerance::STANDARD).unwrap();
    // the strokes of S, the joint of the bowl of d, and the room between the bars of e
    let s = drawn(&f, "S", 10.0);
    assert_near(widths(&s).thinnest_stroke.width, 1.25, 0.01);
    assert_eq!(widths(&s).smallest_opening, None);
    let d = widths(&drawn(&f, "d", 10.0));
    assert_near(d.thinnest_stroke.width, 0.588, 0.01);
    assert_near(d.thinnest_stroke.at.x, 3.967, 0.05);
    assert_near(d.widest_stroke.width, 1.674, 0.02);
    let e = widths(&drawn(&f, "e", 10.0));
    assert_near(e.narrowest_gap.unwrap().width, 0.709, 0.01);
    // the notches of M end in points, so they are no gap
    assert_eq!(widths(&drawn(&f, "M", 10.0)).narrowest_gap, None);
    // an offset adds the same to both sides of a stroke
    let grown = s.offset(0.1, CornerJoin::Round).unwrap();
    assert_near(widths(&grown).thinnest_stroke.width, 1.45, 0.01);
}

#[test]
fn the_strokes_of_inter_bold_are_as_wide_as_the_guide_says() {
    let f = inter();
    let size = f.size_for_capitals(10.0).unwrap();
    // the table in docs/text.md: capitals without B, digits and small letters
    for (letters, thin, wide) in [
        ("B", (1.12, 1.12), (2.28, 2.28)),
        ("ACDEFGHIJKLMNOPQRSTUVWXYZ", (1.40, 2.05), (2.04, 2.68)),
        ("0123456789", (0.90, 1.69), (2.04, 2.54)),
        ("abcdefghijklmnopqrstuvwxyz", (0.64, 2.01), (1.98, 2.58)),
    ] {
        let mut spans = [(f64::INFINITY, 0.0_f64); 2];
        for c in letters.chars() {
            let one = drawn(&f, &c.to_string(), size);
            let one = one.widths(Tolerance::STANDARD).unwrap();
            for (span, at) in spans
                .iter_mut()
                .zip([one.thinnest_stroke, one.widest_stroke])
            {
                *span = (span.0.min(at.width), span.1.max(at.width));
            }
        }
        for (found, wanted) in spans.into_iter().zip([thin, wide]) {
            assert_near(found.0, wanted.0, 0.01);
            assert_near(found.1, wanted.1, 0.01);
        }
    }
}

#[test]
fn letters_get_bolder_to_reach_a_stroke_width() {
    let f = inter();
    let looped = |height, letters| {
        let options = TextOptions {
            round_letters: RoundLetters::Level,
            spacing: spacing(1.0, letters),
            ..sized(f.size_for_capitals(height).unwrap())
        };
        f.draw("LOOP", &options).unwrap()
    };
    let widths = |d: &Drawing| d.widths(Tolerance::STANDARD).unwrap();
    // capitals 10 mm high with strokes of 2.4 mm
    let (height, stroke) = (10.0, 2.4);
    let plain = looped(height, 0.0);
    // an offset adds the same to strokes and height, so the letters start smaller
    let share = widths(&plain).thinnest_stroke.width / height;
    let start = (height - stroke) / (1.0 - share);
    let by = (stroke - share * start) / 2.0;
    let bold = looped(start, 2.0 * by);
    let bold = bold.offset(by, CornerJoin::Round).unwrap();
    assert_eq!(bold.profiles().len(), 4);
    let found = widths(&bold);
    assert_near(found.thinnest_stroke.width, stroke, 0.01);
    assert_near(bold.bounds().height(), height, 0.01);
    // the gaps between the letters stay as wide as they were
    let gap = widths(&looped(start, 0.0)).narrowest_gap.unwrap().width;
    assert_near(found.narrowest_gap.unwrap().width, gap, 0.01);
}
