//! Ways in which files break

use crate::dice::Dice;

/// Values that readers trip over
const ODD: [&str; 26] = [
    "0",
    "-1",
    "1e999",
    "nan",
    "inf",
    "65535",
    "65536",
    "4294967295",
    "4294967296",
    "18446744073709551615",
    "1e-320",
    "1e300",
    "0.5",
    "3.0",
    "null",
    "",
    "-0",
    "1e6",
    "-1e6",
    "999999",
    "1.",
    ".5",
    "+7",
    "1e",
    "0x10",
    "1,5",
];

/// What changes a file, or nothing for a whole one
pub(super) struct Damage {
    dice: Option<Dice>,
}

/// The words of a text, which are runs of letters, digits and signs of numbers
fn words(text: &str) -> Vec<(usize, usize)> {
    let is_part =
        |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+' | b'_' | b'#');
    let mut out = Vec::new();
    let mut start = None;
    for (i, b) in text.bytes().chain(*b" ").enumerate() {
        match (is_part(b), start) {
            (true, None) => start = Some(i),
            (false, Some(from)) => {
                out.push((from, i));
                start = None;
            }
            _ => {}
        }
    }
    out
}

impl Damage {
    pub(super) fn none() -> Self {
        Self { dice: None }
    }

    pub(super) fn new(seed: u64) -> Self {
        Self {
            dice: Some(Dice::new(seed)),
        }
    }

    /// Whether the next piece of a file is the one that breaks
    pub(super) fn strikes(&mut self) -> bool {
        self.dice.as_mut().is_some_and(|d| d.one_in(2))
    }

    /// Breaks a text in one to three places. `pieces` are parts of the format to put in anywhere
    pub(super) fn text(&mut self, mut text: String, pieces: &[&str]) -> String {
        let Some(d) = &mut self.dice else {
            return text;
        };
        for _ in 0..=d.pick(3) {
            let all = words(&text);
            if all.is_empty() {
                break;
            }
            let (from, to) = all[d.row(all.len())];
            match d.pick(10) {
                0 => text.truncate(from + d.row(to - from + 1)),
                1 => text.replace_range(from..to, ""),
                2 | 3 => {
                    // mostly numbers matter, so look for one
                    let numbers: Vec<_> = all
                        .iter()
                        .filter(|w| !text.as_bytes()[w.0].is_ascii_alphabetic())
                        .collect();
                    if !numbers.is_empty() {
                        let &&(from, to) = &numbers[d.row(numbers.len())];
                        text.replace_range(from..to, ODD[d.row(ODD.len())]);
                    }
                }
                4 => {
                    let other = all[d.row(all.len())];
                    let word = text[other.0..other.1].to_owned();
                    text.replace_range(from..to, &word);
                }
                5 => text.insert_str(from, pieces[d.row(pieces.len())]),
                6 => {
                    // a run of the file twice, or many times
                    let end = all[(d.row(all.len())).min(all.len() - 1)].1;
                    if end > from && end - from < 2000 {
                        let times = if d.one_in(8) { 300 } else { 1 };
                        let run = text[from..end].repeat(times);
                        text.insert_str(end, &run);
                    }
                }
                7 => {
                    let end = all[d.row(all.len())].1;
                    if end > from && end - from < 500 {
                        text.replace_range(from..end, "");
                    }
                }
                8 => {
                    let gap = to.min(text.len() - 1);
                    if text.is_char_boundary(gap) && text.is_char_boundary(gap + 1) {
                        text.replace_range(gap..=gap, "");
                    }
                }
                _ => {
                    let nested = pieces[d.row(pieces.len())].repeat(1 + d.row(300));
                    text.insert_str(from, &nested);
                }
            }
        }
        text
    }

    /// Breaks bytes in one to three places
    pub(super) fn bytes(&mut self, mut data: Vec<u8>) -> Vec<u8> {
        let Some(d) = &mut self.dice else {
            return data;
        };
        for _ in 0..=d.pick(3) {
            if data.is_empty() {
                break;
            }
            let at = d.row(data.len());
            match d.pick(6) {
                0 => data.truncate(at),
                1 => drop(data.remove(at)),
                2 => data.insert(at, d.roll() as u8),
                3 => data[at] ^= 1 << d.pick(8),
                4 => data[at] = [0, 0x7F, 0x80, 0xFF][d.row(4)],
                _ => {
                    let end = data.len().min(at + 4);
                    data[at..end].fill([0, 0xFF][d.row(2)]);
                }
            }
        }
        data
    }
}
