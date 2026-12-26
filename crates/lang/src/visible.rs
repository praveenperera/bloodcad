//! Characters that nobody sees, which come along when a text is copied from a page

/// All that Unicode lists as `Default_Ignorable_Code_Point`, marks for the direction of text, line breaks and other control
/// characters, private characters, and those that are none. Each pair has its first and its last
const HIDDEN: [(u32, u32); 21] = [
    (0x0, 0x1f),
    (0x7f, 0x9f),
    (0xad, 0xad),
    (0x34f, 0x34f),
    (0x61c, 0x61c),
    (0x115f, 0x1160),
    (0x17b4, 0x17b5),
    (0x180b, 0x180f),
    (0x200b, 0x200f),
    (0x2028, 0x202e),
    (0x2060, 0x206f),
    (0x3164, 0x3164),
    (0xe000, 0xf8ff),
    (0xfdd0, 0xfdef),
    (0xfe00, 0xfe0f),
    (0xfeff, 0xfeff),
    (0xffa0, 0xffa0),
    (0xfff0, 0xffff),
    (0x1bca0, 0x1bca3),
    (0x1d173, 0x1d17a),
    // behind it are only tags, more marks for the character before them, and private ones
    (0xe0000, 0x0010_ffff),
];

/// Why somebody who reads a text in one line does not see what it holds
pub enum Unseen {
    /// This character shows nothing, or breaks the line. The place counts from 1
    Hidden { place: usize, character: char },
    /// It has only blanks
    Blank,
}

/// Looks for what does not show in one line of text. A text without characters hides nothing, and a font may still lack some of
/// them
pub fn unseen(text: &str) -> Option<Unseen> {
    let mut places = (1..).zip(text.chars());
    if let Some((place, character)) = places.find(|(_, own)| is_hidden(*own)) {
        return Some(Unseen::Hidden { place, character });
    }
    // the braille pattern without dots is a blank that Unicode does not count as one
    let is_blank = |own: char| own.is_whitespace() || own == '\u{2800}';
    (!text.is_empty() && text.chars().all(is_blank)).then_some(Unseen::Blank)
}

/// A text with the code in place of each character that nobody sees, so that a message shows it and a terminal obeys none
pub fn with_codes(text: &str) -> String {
    let mut out = String::new();
    for own in text.chars() {
        if is_hidden(own) {
            out.extend(own.escape_unicode());
        } else {
            out.push(own);
        }
    }
    out
}

fn is_hidden(own: char) -> bool {
    let code = u32::from(own);
    HIDDEN
        .iter()
        .any(|(low, high)| (*low..=*high).contains(&code))
}

#[cfg(test)]
mod tests {
    use super::{Unseen, unseen, with_codes};

    fn told(text: &str) -> String {
        match unseen(text) {
            Some(Unseen::Hidden { place, character }) => {
                format!("{place} {:04X}", u32::from(character))
            }
            Some(Unseen::Blank) => "blank".into(),
            None => "seen".into(),
        }
    }

    #[test]
    fn a_character_that_nobody_sees_is_found_with_its_place() {
        for (text, wanted) in [
            ("My name", "seen"),
            ("Øé-1.5/2 \"£\" 名前", "seen"),
            ("", "seen"),
            ("  ", "blank"),
            ("\u{2003}\u{a0}\u{2800}", "blank"),
            ("a\nb", "2 000A"),
            ("\u{1b}[31m", "1 001B"),
            ("so\u{ad}ft", "3 00AD"),
            ("\u{115f}", "1 115F"),
            ("ab\u{200b}", "3 200B"),
            ("\u{202e}left", "1 202E"),
            ("a\u{fe0f}", "2 FE0F"),
            ("\u{feff}a", "1 FEFF"),
            // beyond the first plane, and the tags that hide whole sentences
            ("😀", "seen"),
            ("a\u{e0041}", "2 E0041"),
            ("\u{10ffff}", "1 10FFFF"),
        ] {
            assert_eq!(told(text), wanted, "{text:?}");
        }
    }

    #[test]
    fn a_message_has_the_code_in_its_place() {
        let text = with_codes("a=\u{1b}[31m\u{200b} é");
        assert_eq!(text, "a=\\u{1b}[31m\\u{200b} é");
    }
}
