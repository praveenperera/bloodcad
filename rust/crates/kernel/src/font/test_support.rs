//! Small fonts made byte by byte, so that every error of a font can be built on purpose

use super::{Font, FontError};

/// Units of the small fonts
const UNITS: i32 = 1000;

/// The kind of a file with TrueType outlines
pub(crate) const TRUETYPE: [u8; 4] = [0, 1, 0, 0];

/// Numbers of 16 bits, highest byte first
pub(crate) fn words(numbers: &[i32]) -> Vec<u8> {
    let low = |&n: &i32| (n as u16).to_be_bytes();
    numbers.iter().flat_map(low).collect()
}

/// A number of 32 bits
pub(crate) fn long(n: usize) -> [u8; 4] {
    u32::try_from(n).unwrap().to_be_bytes()
}

fn zeros(count: usize) -> Vec<u8> {
    vec![0; 2 * count]
}

/// The tables of a font, which a test can exchange
#[derive(Clone)]
pub(crate) struct Tables(Vec<([u8; 4], Vec<u8>)>);

impl Tables {
    /// The tables of a font with TrueType outlines. Each glyph is 600 wide, and characters from A
    /// on have the glyphs from 1 on
    pub(crate) fn of(glyphs: &[Vec<u8>]) -> Self {
        let mut places = long(0).to_vec();
        let mut data: Vec<u8> = Vec::new();
        for g in glyphs {
            data.extend(g);
            places.extend(long(data.len()));
        }
        Self::without_outlines(glyphs.len())
            .with(b"loca", places)
            .with(b"glyf", data)
    }

    /// The same without the tables that hold the outlines
    fn without_outlines(glyphs: usize) -> Self {
        let count = i32::try_from(glyphs).unwrap();
        Self(vec![
            (*b"head", head(1)),
            (*b"maxp", words(&[1, 0, count])),
            (*b"hhea", hhea(1)),
            (*b"hmtx", [words(&[600, 0]), zeros(glyphs - 1)].concat()),
            (*b"cmap", segments(count)),
        ])
    }

    /// The same with one table exchanged or added
    pub(crate) fn with(&self, name: &[u8; 4], data: Vec<u8>) -> Self {
        let mut all = self.without(name);
        all.0.push((*name, data));
        all
    }

    pub(crate) fn without(&self, name: &[u8; 4]) -> Self {
        let kept = self.0.iter().filter(|(n, _)| n != name);
        Self(kept.cloned().collect())
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = [u8; 4]> {
        self.0.iter().map(|&(name, _)| name)
    }

    /// The font file out of the tables
    pub(crate) fn file(&self, kind: [u8; 4]) -> Vec<u8> {
        let count = i32::try_from(self.0.len()).unwrap();
        let mut head = [kind.to_vec(), words(&[count, 0, 0, 0])].concat();
        let mut body: Vec<u8> = Vec::new();
        for (name, data) in &self.0 {
            let start = 12 + 16 * self.0.len() + body.len();
            head.extend(name.iter().chain(&[0; 4]));
            head.extend(long(start).iter().chain(&long(data.len())));
            body.extend(data);
        }
        head.extend(body);
        head
    }

    pub(crate) fn font(&self) -> Result<Font, FontError> {
        Font::parse(self.file(TRUETYPE))
    }
}

pub(crate) fn head(long_places: i32) -> Vec<u8> {
    let start = words(&[1, 0, 1, 0, 0, 0, 0x5f0f, 0x3cf5, 0, UNITS]);
    [start, zeros(15), words(&[long_places, 0])].concat()
}

pub(crate) fn hhea(widths: i32) -> Vec<u8> {
    [words(&[1, 0, 800, -200, 90]), zeros(12), words(&[widths])].concat()
}

/// Characters from A on for the glyphs from 1 on, in segments
pub(crate) fn segments(glyphs: i32) -> Vec<u8> {
    let last = 64 + glyphs - 1;
    words(&[
        0, 1, 3, 1, 0, 12, 4, 32, 0, 4, 0, 0, 0, last, -1, 0, 65, -1, -64, 1, 0, 0,
    ])
}

/// A small font with TrueType outlines
pub(crate) fn small(glyphs: &[Vec<u8>]) -> Font {
    Tables::of(glyphs).font().unwrap()
}

/// A glyph of points that are on the curve, or off it where the last number is 0
pub(crate) fn simple_glyph(contours: &[&[(i32, i32, u8)]]) -> Vec<u8> {
    let points: Vec<(i32, i32, u8)> = contours.concat();
    let ends: Vec<i32> = contours
        .iter()
        .scan(-1, |end, c| {
            *end += i32::try_from(c.len()).unwrap();
            Some(*end)
        })
        .collect();
    let steps = |of: fn(&(i32, i32, u8)) -> i32| {
        let mut last = 0;
        let step = |p| of(p) - std::mem::replace(&mut last, of(p));
        words(&points.iter().map(step).collect::<Vec<_>>())
    };
    let count = i32::try_from(contours.len()).unwrap();
    [
        words(&[count, 0, 0, 0, 0]),
        words(&ends),
        words(&[0]),
        points.iter().map(|p| p.2).collect(),
        steps(|p| p.0),
        steps(|p| p.1),
    ]
    .concat()
}

/// A glyph out of others, each as flags, glyph number and the numbers that place it
pub(crate) fn compound_glyph(parts: &[&[i32]]) -> Vec<u8> {
    words(&[&[-1, 0, 0, 0, 0], parts.concat().as_slice()].concat())
}

/// A square with its low left corner at x, y
pub(crate) fn block_glyph(x: i32, y: i32, size: i32) -> Vec<u8> {
    simple_glyph(&[&[
        (x, y, 1),
        (x, y + size, 1),
        (x + size, y + size, 1),
        (x + size, y, 1),
    ]])
}

/// A list of pieces of data in a CFF table
pub(crate) fn cff_list(items: &[Vec<u8>]) -> Vec<u8> {
    if items.is_empty() {
        return words(&[0]);
    }
    let mut places = vec![1];
    for x in items {
        places.push(places[places.len() - 1] + i32::try_from(x.len()).unwrap());
    }
    let count = i32::try_from(items.len()).unwrap();
    [words(&[count]), vec![2], words(&places), items.concat()].concat()
}

pub(crate) fn cff_number(n: usize) -> Vec<u8> {
    [&[29], long(n).as_slice()].concat()
}

/// Turns the names of operators and numbers into the program of a glyph
pub(crate) fn cff_code(text: &str) -> Vec<u8> {
    let operator = |word: &str| -> Option<&[u8]> {
        Some(match word {
            "hstem" => &[1],
            "vmoveto" => &[4],
            "rlineto" => &[5],
            "hlineto" => &[6],
            "vlineto" => &[7],
            "rrcurveto" => &[8],
            "callsubr" => &[10],
            "return" => &[11],
            "endchar" => &[14],
            "hstemhm" => &[18],
            "hintmask" => &[19],
            "rmoveto" => &[21],
            "hmoveto" => &[22],
            "vstemhm" => &[23],
            "rcurveline" => &[24],
            "rlinecurve" => &[25],
            "vvcurveto" => &[26],
            "hhcurveto" => &[27],
            "callgsubr" => &[29],
            "vhcurveto" => &[30],
            "hvcurveto" => &[31],
            "add" => &[12, 10],
            "hflex" => &[12, 34],
            "flex" => &[12, 35],
            "hflex1" => &[12, 36],
            "flex1" => &[12, 37],
            // one byte of flags for hints
            "bits" => &[0],
            _ => return None,
        })
    };
    let mut out = Vec::new();
    for word in text.split_whitespace() {
        match operator(word) {
            Some(code) => out.extend(code),
            None => {
                out.push(28);
                out.extend(words(&[word.parse().unwrap()]));
            }
        }
    }
    out
}

pub(crate) fn cff_codes(texts: &[&str]) -> Vec<u8> {
    cff_list(&texts.iter().map(|t| cff_code(t)).collect::<Vec<_>>())
}

/// A CFF table with glyph programs, shared subroutines and own subroutines
pub(crate) fn cff_table(glyphs: &[&str], shared: &[&str], own: &[&str]) -> Vec<u8> {
    let codes = cff_codes(glyphs);
    let start = [vec![1, 0, 4, 4], cff_list(&[vec![65]])].concat();
    let routines = [cff_list(&[]), cff_codes(shared)].concat();
    // the list around 17 bytes takes 7 more
    let at = start.len() + 24 + routines.len();
    let private = at + codes.len();
    let top = [
        cff_number(at),
        vec![17],
        cff_number(6),
        cff_number(private),
        vec![18],
    ]
    .concat();
    let own = [cff_number(6), vec![19], cff_codes(own)].concat();
    [start, cff_list(&[top]), routines, codes, own].concat()
}

/// A font file around a CFF table
pub(crate) fn cff_file(glyphs: usize, table: Vec<u8>) -> Vec<u8> {
    Tables::without_outlines(glyphs)
        .with(b"CFF ", table)
        .file(*b"OTTO")
}

/// A font whose letter A is drawn by a program
pub(crate) fn cff_glyph(code: &str) -> Font {
    let table = cff_table(
        &["endchar", code],
        &["rlineto return", "0 callsubr"],
        &["100 0 -107 callgsubr return", "-106 callsubr return"],
    );
    Font::parse(cff_file(2, table)).unwrap()
}
