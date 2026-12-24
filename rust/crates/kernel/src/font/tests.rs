use super::outline::Stroke;
use super::test_support::{
    TRUETYPE, Tables, block_glyph, cff_code, cff_codes, cff_file, cff_glyph, cff_list, cff_number,
    cff_table, compound_glyph, head, hhea, long, segments, simple_glyph, small, words,
};
use super::{Font, FontError, GlyphId};
use crate::text::{TextOptions, TextSpacing};
use crate::vector::{V2, v2};

fn width(f: &Font, text: &str) -> f64 {
    f.measure(text, 1000.0, TextSpacing::default())
        .unwrap()
        .width
}

/// The low corner, the high corner and the area of a text at 1 mm per unit
fn ink(f: &Font, text: &str) -> (V2, V2, f64) {
    let options = TextOptions {
        size: 1000.0,
        ..TextOptions::default()
    };
    let t = f.draw(text, &options).unwrap();
    (t.bounds().low(), t.bounds().high(), t.area())
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

#[track_caller]
fn assert_corners(ink: (V2, V2, f64), low: (f64, f64), high: (f64, f64)) {
    let far = (ink.0 - v2(low.0, low.1)).len() + (ink.1 - v2(high.0, high.1)).len();
    assert!(far < 1e-9, "{ink:?}");
}

/// Where a glyph starts and every point of its strokes, those that pull included
fn trace(f: &Font, glyph: u16) -> Vec<(f64, f64)> {
    let mut points = Vec::new();
    for c in f.contours(GlyphId(glyph)).unwrap() {
        points.push(c.start);
        for s in c.strokes {
            match s {
                Stroke::Line { to } => points.push(to),
                Stroke::Quadratic { pull, to } => points.extend([pull, to]),
                Stroke::Cubic { first, second, to } => points.extend([first, second, to]),
            }
        }
    }
    points.iter().map(|p| (p.x, p.y)).collect()
}

fn inter(name: &str) -> Font {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../fonts/inter");
    Font::parse(std::fs::read(format!("{folder}/{name}")).unwrap()).unwrap()
}

/// A number that changes with any bit of a width, a curve or the kerning of any pair
fn digest(f: &Font) -> u64 {
    let mut words = Vec::new();
    let all = || (0..f.glyphs.0).map(GlyphId);
    let place = |p: V2| [p.x.to_bits(), p.y.to_bits()];
    for g in all() {
        words.push(f.advance(g).unwrap().into());
        for c in f.contours(g).unwrap() {
            words.push(c.strokes.len() as u64);
            words.extend(place(c.start));
            for s in c.strokes {
                match s {
                    Stroke::Line { to } => words.extend(place(to)),
                    Stroke::Quadratic { pull, to } => words.extend([pull, to].map(place).concat()),
                    Stroke::Cubic { first, second, to } => {
                        words.extend([first, second, to].map(place).concat());
                    }
                }
            }
        }
        words.extend(all().map(|b| (f.kerning(g, b).unwrap() + 100_000) as u64));
    }
    words.iter().fold(0xcbf2_9ce4_8422_2325, |h: u64, w| {
        let h = (h ^ w).wrapping_mul(0x100_0000_01b3);
        h ^ h >> 29
    })
}

#[test]
fn every_glyph_width_and_pair_has_the_bits_of_the_reference() {
    // from the engine in Blood
    let (truetype, cff) = (10_509_280_518_043_307_643, 6_904_170_517_378_949_945);
    let found = ["Inter-Bold-subset.ttf", "Inter-Bold-subset.otf"].map(|n| digest(&inter(n)));
    assert_eq!(found, [truetype, cff]);
}

#[test]
fn a_small_font_gives_its_blocks() {
    let glyphs = [block_glyph(0, 0, 10), block_glyph(50, 20, 400), vec![]];
    let tables = Tables::of(&glyphs);
    let groups = words(&[
        0, 1, 3, 10, 0, 12, 12, 0, 0, 28, 0, 0, 0, 1, 0, 65, 0, 66, 0, 1,
    ]);
    // places in the older form count in steps of two bytes
    let size = glyphs[0].len() as i32 / 2;
    let short = tables
        .with(b"head", head(0))
        .with(b"loca", words(&[0, size, 2 * size, 2 * size]));
    for tables in [tables.clone(), tables.with(b"cmap", groups), short] {
        let f = tables.font().unwrap();
        let a = ink(&f, "A");
        assert_corners(a, (50.0, 20.0), (450.0, 420.0));
        assert_eq!(a.2, 160_000.0);
        assert_eq!(
            ['A', 'B', 'C', '\u{1f600}'].map(|c| f.has(c)),
            [Ok(true), Ok(true), Ok(false), Ok(false)]
        );
        // B is there, but has no ink
        assert_eq!(width(&f, "AB"), 1200.0);
        let m = f.metrics(10.0).unwrap();
        // the gap between lines comes from another table, which this font does not have
        assert_eq!((m.ascender, m.descender, m.line_height), (8.0, -2.0, 10.0));
        assert_eq!(f.units_per_em(), 1000);
    }
    let mut gap = vec![0; 78];
    gap[73] = 90;
    let f = tables.with(b"OS/2", gap).font().unwrap();
    assert_near(f.metrics(10.0).unwrap().line_height, 10.9, 1e-12);
}

#[test]
fn points_off_the_curve_bend_it() {
    // four points that pull at the corners of a square, so every curve starts halfway between two
    // of them
    let round = simple_glyph(&[&[(0, 0, 0), (0, 600, 0), (600, 600, 0), (600, 0, 0)]]);
    // begins off the curve and ends on it
    let late = simple_glyph(&[&[(0, 600, 0), (600, 600, 1), (600, 0, 1), (0, 0, 1)]]);
    let f = small(&[vec![], round, late]);
    let wanted = [
        (300, 0),
        (0, 0),
        (0, 300),
        (0, 600),
        (300, 600),
        (600, 600),
        (600, 300),
        (600, 0),
        (300, 0),
    ];
    assert_eq!(
        trace(&f, 1),
        wanted.map(|(x, y)| (f64::from(x), f64::from(y)))
    );
    let a = ink(&f, "A");
    assert_corners(a, (0.0, 0.0), (600.0, 600.0));
    // half the square, and two thirds of each corner. Facets lie up to 0.01 inside
    let exact = 180_000.0 + 4.0 * 45_000.0 * 2.0 / 3.0;
    assert!(a.2 < exact && a.2 > exact - 0.01 * 2000.0);
    let sharp = ink(&f, "B").2;
    let exact = 180_000.0 + 180_000.0 * 2.0 / 3.0;
    assert!(sharp < exact && sharp > exact - 0.01 * 1200.0);
}

#[test]
fn glyphs_made_of_glyphs_are_placed_scaled_and_turned() {
    type Case = (&'static [i32], (f64, f64), (f64, f64));
    let cases: [Case; 8] = [
        (&[3, 1, 30, -40], (30.0, -40.0), (130.0, 60.0)),
        // two moves in one byte each, 30 and -40
        (&[2, 1, 30 * 256 + 216], (30.0, -40.0), (130.0, 60.0)),
        (&[3 + 8, 1, 30, 40, 8192], (30.0, 40.0), (80.0, 90.0)),
        (
            &[3 + 8 + 0x0800, 1, 30, 40, 8192],
            (15.0, 20.0),
            (65.0, 70.0),
        ),
        // a move in the scale of the part is mirrored and turned with it
        (
            &[3 + 8 + 0x0800, 1, 30, 40, -8192],
            (-65.0, -70.0),
            (-15.0, -20.0),
        ),
        (
            &[3 + 0x80 + 0x0800, 1, 30, 40, 0, 16384, -16384, 0],
            (-140.0, 30.0),
            (-40.0, 130.0),
        ),
        (
            &[3 + 0x40, 1, 30, 40, 24576, 8192],
            (30.0, 40.0),
            (180.0, 90.0),
        ),
        // a quarter turn to the left
        (
            &[3 + 0x80, 1, 130, 40, 0, 16384, -16384, 0],
            (30.0, 40.0),
            (130.0, 140.0),
        ),
    ];
    for (part, low, high) in cases {
        let f = small(&[vec![], block_glyph(0, 0, 100), compound_glyph(&[part])]);
        let b = ink(&f, "B");
        assert_corners(b, low, high);
        assert_near(b.2, (high.0 - low.0) * (high.1 - low.1), 1e-6);
    }
    // the low left corner of the second block meets the low right corner of the first
    let met = compound_glyph(&[&[0x20 + 3, 1, 0, 0], &[1, 1, 3, 0]]);
    let f = small(&[vec![], block_glyph(0, 0, 100), met]);
    let b = ink(&f, "B");
    assert_corners(b, (0.0, 0.0), (200.0, 100.0));
    assert_eq!(b.2, 20_000.0);
    let t = f.draw("B", &TextOptions::default()).unwrap();
    assert_eq!(t.profiles().len(), 1);
}

/// A tag as the two numbers of 16 bits that it takes
fn tag(name: &[u8; 4]) -> [i32; 2] {
    [0, 2].map(|i| i32::from(name[i]) * 256 + i32::from(name[i + 1]))
}

/// A table of kerning lookups with one subtable
fn gpos(script: &[u8; 4], kind: i32, sub: &[i32]) -> Vec<u8> {
    let parts: [&[i32]; 8] = [
        &[1, 0, 10, 30, 44, 1],
        &tag(script),
        &[8, 4, 0, 0, -1, 1, 0],
        &[1],
        &tag(b"kern"),
        &[8, 0, 1, 0],
        &[1, 4, kind, 0, 1, 8],
        sub,
    ];
    words(&parts.concat())
}

/// A font whose letters A and B are blocks
fn two_blocks() -> Tables {
    Tables::of(&[vec![], block_glyph(0, 0, 100), block_glyph(0, 0, 100)])
}

#[test]
fn every_table_of_kerning_moves_the_next_letter() {
    let tables = two_blocks();
    let pair = [1, 12, 4, 0, 1, 18, 1, 1, 1, 1, 2, -50];
    let classes = [
        2, 20, 4, 0, 26, 32, 1, 2, 0, -70, 1, 1, 1, 1, 0, 0, 2, 1, 2, 2, 1,
    ];
    let far = [[1, 2, 0, 8].as_slice(), &pair].concat();
    let microsoft = words(&[0, 1, 0, 20, 1, 1, 6, 0, 0, 1, 2, -30]);
    let cases: [(&[u8; 4], Vec<u8>, f64); 7] = [
        (b"GPOS", gpos(b"DFLT", 2, &pair), -50.0),
        (b"GPOS", gpos(b"latn", 2, &pair), -50.0),
        (b"GPOS", gpos(b"DFLT", 2, &classes), -70.0),
        (b"GPOS", gpos(b"DFLT", 9, &far), -50.0),
        (b"kern", microsoft.clone(), -30.0),
        // Apple
        (
            b"kern",
            words(&[1, 0, 0, 1, 0, 22, 0, 0, 1, 6, 0, 0, 1, 2, -20]),
            -20.0,
        ),
        // limits instead of distances, which text does not need
        (
            b"kern",
            words(&[0, 1, 0, 20, 3, 1, 6, 0, 0, 1, 2, -30]),
            0.0,
        ),
    ];
    for (name, table, by) in cases {
        let f = tables.with(name, table).font().unwrap();
        assert_eq!(
            ["AB", "BA", "AA"].map(|t| width(&f, t)),
            [1200.0 + by, 1200.0, 1200.0]
        );
        // the box of B starts where B stands
        assert_eq!(ink(&f, "AB").1.x, 700.0 + by);
    }
    // lookups win over the older table
    let both = tables
        .with(b"GPOS", gpos(b"DFLT", 2, &pair))
        .with(b"kern", microsoft);
    assert_eq!(width(&both.font().unwrap(), "AB"), 1150.0);
}

/// Kerning of its own for the default script and for Latin, which moves B after A by these
fn gpos_of_two_scripts(default: i32, latin: i32) -> Vec<u8> {
    let head: [&[i32]; 11] = [
        &[1, 0, 10, 48, 74, 2],
        &tag(b"DFLT"),
        &[14],
        &tag(b"latn"),
        &[26, 4, 0, 0, -1, 1, 0, 4, 0, 0, -1, 1, 1, 2],
        &tag(b"kern"),
        &[14],
        &tag(b"kern"),
        &[20],
        &[0, 1, 0, 0, 1, 1],
        &[2, 6, 38],
    ];
    let lookup = |by| [2, 0, 1, 8, 1, 12, 4, 0, 1, 18, 1, 1, 1, 1, 2, by];
    words(&[head.concat(), lookup(default).into(), lookup(latin).into()].concat())
}

#[test]
fn kerning_for_latin_letters_goes_before_the_default() {
    for (default, latin) in [(-20, -50), (0, -50), (-20, 0)] {
        let table = gpos_of_two_scripts(default, latin);
        let f = two_blocks().with(b"GPOS", table).font().unwrap();
        assert_eq!(width(&f, "AB"), 1200.0 + f64::from(latin));
    }
}

#[test]
fn a_broken_font_is_refused_with_its_reason() {
    let good = Tables::of(&[vec![], block_glyph(0, 0, 100)]);
    let refusal = |bytes: Vec<u8>| Font::parse(bytes).err();
    assert_eq!(refusal(good.file(TRUETYPE)), None);
    for bytes in [vec![], words(&[1, 0]), good.file(*b"%PDF")] {
        assert_eq!(refusal(bytes), Some(FontError::NotAFont));
    }
    for kind in [b"wOFF", b"wOF2", b"ttcf"] {
        assert_eq!(refusal(good.file(*kind)), Some(FontError::Packed));
    }
    for name in good.names() {
        let less = good.without(&name).font();
        assert_eq!(less.err(), Some(FontError::MissingTable));
    }
    let mut eight_units = head(1);
    eight_units[18..20].copy_from_slice(&[0, 8]);
    // more kerning than any font has
    let many = [
        1, 0, 10, 30, 44, 1, 0x4446, 0x4c54, 8, 4, 0, 0, -1, 1, 0, 1, 0x6b65, 0x726e, 8, 0, 5000,
    ];
    let cases: [(&str, &[u8; 4], Vec<u8>, FontError); 13] = [
        ("no magic number", b"head", vec![0; 54], FontError::Broken),
        ("8 units", b"head", eight_units, FontError::Broken),
        ("no glyphs", b"maxp", words(&[1, 0, 0]), FontError::Broken),
        ("no widths", b"hhea", hhea(0), FontError::Broken),
        (
            "more widths than glyphs",
            b"hhea",
            hhea(3),
            FontError::Broken,
        ),
        (
            "an unknown form of places",
            b"head",
            head(5),
            FontError::Broken,
        ),
        (
            "too few widths",
            b"hmtx",
            words(&[600]),
            FontError::Truncated,
        ),
        (
            "too few places",
            b"loca",
            words(&[0; 4]),
            FontError::Truncated,
        ),
        (
            "a map in a format of old Macs",
            b"cmap",
            words(&[0, 1, 3, 1, 0, 12, 6, 0]),
            FontError::NoCharacterMap,
        ),
        (
            "a map for symbols",
            b"cmap",
            words(&[0, 1, 3, 0, 0, 12, 4, 0]),
            FontError::NoCharacterMap,
        ),
        (
            "a map beyond its table",
            b"cmap",
            words(&[0, 1, 3, 1, 0, 1200]),
            FontError::Truncated,
        ),
        ("kerning", b"GPOS", words(&many), FontError::TooComplex),
        (
            "kerning of version 2",
            b"GPOS",
            words(&[2, 0]),
            FontError::Broken,
        ),
    ];
    for (what, name, data, reason) in cases {
        assert_eq!(good.with(name, data).font().err(), Some(reason), "{what}");
    }
}

/// A glyph of 40 equal parts
fn crowd(glyph: i32) -> Vec<u8> {
    let part = |flags| [flags, glyph, 0, 0];
    let parts = [vec![part(3 + 0x20); 39], vec![part(3)]].concat();
    compound_glyph(&parts.iter().map(<[i32; 4]>::as_slice).collect::<Vec<_>>())
}

#[test]
fn a_broken_glyph_is_refused_when_text_needs_it() {
    let block = block_glyph(0, 0, 100);
    let refusal = |f: &Font, glyph| f.contours(GlyphId(glyph)).err();
    let alone = |glyph: Vec<u8>| refusal(&small(&[vec![], glyph]), 1);
    assert_eq!(alone(block.clone()), None);
    let cases = [
        (
            "cut off in the middle of the points",
            block[..20].to_vec(),
            FontError::Truncated,
        ),
        (
            "contours that end before the one ahead of them",
            words(&[2, 0, 0, 0, 0, 3, 3, 0]),
            FontError::Broken,
        ),
        (
            "65536 points",
            words(&[1, 0, 0, 0, 0, -1, 0]),
            FontError::TooComplex,
        ),
        (
            "made of itself",
            compound_glyph(&[&[3, 1, 0, 0]]),
            FontError::TooDeep,
        ),
        (
            "made of a glyph that is not there",
            compound_glyph(&[&[3, 9, 0, 0]]),
            FontError::StrayGlyph,
        ),
        (
            "made by points that do not exist",
            compound_glyph(&[&[1, 0, 5, 0]]),
            FontError::Broken,
        ),
    ];
    for (what, glyph, reason) in cases {
        assert_eq!(alone(glyph), Some(reason), "{what}");
    }
    // 40 times a glyph of 40 blocks
    let f = small(&[vec![], block.clone(), crowd(1), crowd(2)]);
    assert_eq!(refusal(&f, 2), None);
    assert_eq!(refusal(&f, 3), Some(FontError::TooComplex));
    // a glyph that ends before it starts
    let backward = Tables::of(&[vec![], block.clone()])
        .with(b"loca", [long(0), long(8), long(0)].concat())
        .font()
        .unwrap();
    assert_eq!(refusal(&backward, 1), Some(FontError::Broken));
    // a glyph number beyond the font
    let alone = small(&[vec![], block.clone()]);
    assert_eq!(refusal(&alone, 1), None);
    assert_eq!(refusal(&alone, 2), Some(FontError::StrayGlyph));
    // a character map that leads beyond the glyphs
    let stray = Tables::of(&[vec![], block]).with(b"cmap", segments(9));
    let stray = stray.font().unwrap();
    assert_eq!(stray.has('F'), Err(FontError::StrayGlyph));
}

#[test]
fn every_stroke_of_a_cff_glyph() {
    let square: &[(i32, i32)] = &[(10, 20), (110, 20), (110, 120), (10, 120)];
    let curves: &[(i32, i32)] = &[
        (0, 0),
        (1, 2),
        (4, 6),
        (9, 12),
        (16, 20),
        (25, 30),
        (36, 42),
    ];
    let cases: [(&str, &[(i32, i32)]); 17] = [
        ("10 20 rmoveto 100 0 0 100 -100 0 rlineto endchar", square),
        // the width of the glyph stands first
        ("55 10 20 rmoveto 100 100 -100 hlineto endchar", square),
        (
            "55 1 2 hstemhm 3 4 hintmask bits 10 20 rmoveto 100 100 -100 hlineto endchar",
            square,
        ),
        (
            "10 hmoveto 20 vmoveto 100 0 rlineto 100 -100 vlineto endchar",
            &[(10, 0), (10, 20), (110, 20), (110, 120), (10, 120)],
        ),
        // through a subroutine that uses a shared one
        (
            "10 20 rmoveto -107 callsubr 0 100 -100 0 rlineto endchar",
            square,
        ),
        (
            "0 0 rmoveto 1 2 3 4 5 6 7 8 9 10 11 12 rrcurveto endchar",
            curves,
        ),
        (
            "0 0 rmoveto 1 2 3 4 5 6 7 8 9 10 11 12 0 flex endchar",
            curves,
        ),
        (
            "0 0 rmoveto 1 2 3 4 5 6 7 8 rcurveline endchar",
            &[(0, 0), (1, 2), (4, 6), (9, 12), (16, 20)],
        ),
        (
            "0 0 rmoveto 7 8 1 2 3 4 5 6 rlinecurve endchar",
            &[(0, 0), (7, 8), (8, 10), (11, 14), (16, 20)],
        ),
        (
            "0 0 rmoveto 9 1 2 3 4 5 6 7 8 vvcurveto endchar",
            &[
                (0, 0),
                (9, 1),
                (11, 4),
                (11, 8),
                (11, 13),
                (17, 20),
                (17, 28),
            ],
        ),
        (
            "0 0 rmoveto 9 1 2 3 4 5 6 7 8 hhcurveto endchar",
            &[
                (0, 0),
                (1, 9),
                (3, 12),
                (7, 12),
                (12, 12),
                (18, 19),
                (26, 19),
            ],
        ),
        (
            "0 0 rmoveto 1 2 3 4 5 6 7 8 9 hvcurveto endchar",
            &[(0, 0), (1, 0), (3, 3), (3, 7), (3, 12), (9, 19), (17, 28)],
        ),
        (
            "0 0 rmoveto 1 2 3 4 5 vhcurveto endchar",
            &[(0, 0), (0, 1), (2, 4), (6, 9)],
        ),
        (
            "0 0 rmoveto 1 2 3 4 5 6 7 hflex endchar",
            &[(0, 0), (1, 0), (3, 3), (7, 3), (12, 3), (18, 0), (25, 0)],
        ),
        (
            "0 0 rmoveto 1 2 3 4 5 6 7 8 9 hflex1 endchar",
            &[(0, 0), (1, 2), (4, 6), (9, 6), (15, 6), (22, 14), (31, 0)],
        ),
        // the last number runs along x, the longer way, and then along y
        (
            "0 0 rmoveto 9 1 9 1 9 1 9 1 9 1 9 flex1 endchar",
            &[(0, 0), (9, 1), (18, 2), (27, 3), (36, 4), (45, 5), (54, 0)],
        ),
        (
            "0 0 rmoveto 1 9 1 9 1 9 1 9 1 9 9 flex1 endchar",
            &[(0, 0), (1, 9), (2, 18), (3, 27), (4, 36), (5, 45), (0, 54)],
        ),
    ];
    for (code, wanted) in cases {
        let wanted: Vec<(f64, f64)> = wanted.iter().map(|&(x, y)| (x.into(), y.into())).collect();
        assert_eq!(trace(&cff_glyph(code), 1), wanted, "{code}");
    }
}

#[test]
fn a_broken_cff_glyph_is_refused_with_its_reason() {
    let refusal = |f: &Font| f.contours(GlyphId(1)).err();
    let cases = [
        ("0 0 rmoveto 9 hlineto endchar", None),
        // calls itself without end
        ("-106 callsubr endchar", Some(FontError::TooDeep)),
        // no end, no start, no such subroutine
        ("0 0 rmoveto 9 hlineto", Some(FontError::Broken)),
        ("9 hlineto endchar", Some(FontError::Broken)),
        ("0 callsubr endchar", Some(FontError::Broken)),
        ("callsubr endchar", Some(FontError::Broken)),
        // numbers missing, left over, and too many
        ("0 0 rmoveto 1 2 3 rlineto endchar", Some(FontError::Broken)),
        ("1 2 3 4 rmoveto endchar", Some(FontError::Broken)),
        ("0 0 rmoveto 1 2 3 hflex endchar", Some(FontError::Broken)),
        (
            &format!("{} rlineto endchar", ["1"; 49].join(" ")),
            Some(FontError::Broken),
        ),
        // two letters by their codes, and arithmetic
        ("0 0 65 66 endchar", Some(FontError::Unsupported)),
        ("1 2 add endchar", Some(FontError::Unsupported)),
    ];
    for (code, reason) in cases {
        assert_eq!(refusal(&cff_glyph(code)), reason, "{code}");
    }
    // each of nine subroutines calls the next one eight times
    let mut calls: Vec<String> = (0..9)
        .map(|i| {
            format!(
                "{} return",
                vec![format!("{} callsubr", i - 106); 8].join(" ")
            )
        })
        .collect();
    calls.push("1 0 rlineto return".into());
    let calls: Vec<&str> = calls.iter().map(String::as_str).collect();
    let bomb = cff_table(
        &["endchar", "0 0 rmoveto -107 callsubr endchar"],
        &[],
        &calls,
    );
    let bomb = Font::parse(cff_file(2, bomb)).unwrap();
    assert_eq!(refusal(&bomb), Some(FontError::TooComplex));

    let table = |data| Font::parse(cff_file(2, data)).err();
    // the table lists one glyph and the font two
    let one = cff_table(&["endchar"], &[], &[]);
    assert_eq!(table(one), Some(FontError::Broken));
    assert_eq!(table(vec![2, 0, 4, 4]), Some(FontError::Unsupported));
    assert_eq!(table(vec![1, 0, 4, 4]), Some(FontError::Truncated));
}

#[test]
fn a_cff_font_of_several_parts_takes_subroutines_from_the_right_one() {
    let draws = "0 0 rmoveto -107 callsubr endchar";
    let codes = cff_codes(&["endchar", draws, draws]);
    let start = [vec![1, 0, 4, 4], cff_list(&[vec![65]])].concat();
    // a list of 37 bytes takes 7 more, followed by two empty lists
    let at = start.len() + 44 + 4;
    let by_range = [
        vec![3],
        words(&[2, 0]),
        vec![0],
        words(&[2]),
        vec![1],
        words(&[3]),
    ]
    .concat();
    for choice in [vec![0, 0, 0, 1], by_range] {
        let parts_at = at + codes.len() + choice.len();
        // two dictionaries of 11 bytes in a list
        let first = parts_at + 9 + 22;
        let own = |code| [cff_number(6), vec![19], cff_list(&[cff_code(code)])].concat();
        let a = own("100 100 -100 hlineto return");
        let b = own("200 200 -200 hlineto return");
        let part = |place| [cff_number(6), cff_number(place), vec![18]].concat();
        let parts = cff_list(&[part(first), part(first + a.len())]);
        let zero = cff_number(0);
        let top = [
            [zero.clone(), zero.clone(), zero, vec![12, 30]].concat(),
            [cff_number(at), vec![17]].concat(),
            [cff_number(at + codes.len()), vec![12, 37]].concat(),
            [cff_number(parts_at), vec![12, 36]].concat(),
        ]
        .concat();
        assert_eq!(top.len(), 37);
        let lists = [cff_list(&[top]), cff_list(&[]), cff_list(&[])].concat();
        let table = [start.clone(), lists, codes.clone(), choice, parts, a, b].concat();
        let f = Font::parse(cff_file(3, table)).unwrap();
        for (glyph, size) in [(1, 100.0), (2, 200.0)] {
            let square = [(0.0, 0.0), (size, 0.0), (size, size), (0.0, size)];
            assert_eq!(trace(&f, glyph), square);
        }
    }
}

/// Whether the bytes are a font, and whether a text came out of it, which then is a sound shape
fn drawn(bytes: Vec<u8>, text: &str) -> (bool, bool) {
    let Ok(f) = Font::parse(bytes) else {
        return (false, false);
    };
    let Ok(t) = f.draw(text, &TextOptions::default()) else {
        return (true, false);
    };
    assert!(t.area() > 0.0 && t.area().is_finite());
    (true, true)
}

#[test]
fn any_byte_of_a_small_font_may_be_wrong() {
    let half = compound_glyph(&[&[3 + 8, 1, 30, 40, 8192]]);
    let good = Tables::of(&[vec![], block_glyph(0, 0, 100), half]).file(TRUETYPE);
    let (mut read, mut made) = (0, 0);
    for i in 0..good.len() {
        for value in [0, 1, 127, 255] {
            let mut bad = good.clone();
            bad[i] = value;
            let (is_read, is_drawn) = drawn(bad, "AB");
            read += usize::from(is_read);
            made += usize::from(is_drawn);
        }
        assert!(!drawn(good[..i].to_vec(), "AB").1);
    }
    assert!(read > made && made > good.len() && read < 4 * good.len());
}
