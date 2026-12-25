//! Makes a program smaller for as long as it still shows the same difference

use crate::lexer::{Word, words};

/// The most programs that are tried for one difference
const MOST_TRIES: usize = 6000;

/// The smallest program found that still `shows` it
pub fn smaller(text: &str, mut shows: impl FnMut(&str) -> bool) -> String {
    let mut best = text.to_string();
    let mut tries = 0;
    loop {
        let before = best.len();
        best = fewer_lines(best, &mut shows, &mut tries);
        best = fewer_words(best, &mut shows, &mut tries);
        if best.len() == before || tries > MOST_TRIES {
            return best;
        }
    }
}

type Shows<'a> = &'a mut dyn FnMut(&str) -> bool;

fn fewer_lines(mut best: String, shows: Shows<'_>, tries: &mut usize) -> String {
    let mut size = best.lines().count();
    while size > 0 {
        let mut at = 0;
        loop {
            let lines: Vec<&str> = best.lines().collect();
            if at >= lines.len() || *tries > MOST_TRIES {
                break;
            }
            let end = (at + size).min(lines.len());
            let left = [&lines[..at], &lines[end..]].concat().join("\n") + "\n";
            *tries += 1;
            if left.len() < best.len() && shows(&left) {
                best = left;
            } else {
                at += size.div_ceil(2);
            }
        }
        size /= 2;
    }
    best
}

/// The places of the bytes to take out, and what comes in instead
fn tries_of(text: &str) -> Vec<(usize, usize, String)> {
    let Ok(tokens) = words(text) else {
        // a text that has no words loses its letters
        let places: Vec<usize> = text
            .char_indices()
            .map(|own| own.0)
            .chain([text.len()])
            .collect();
        let sizes = [32, 16, 8, 4, 2, 1].into_iter();
        let windows = sizes.flat_map(|size| places.windows(size + 1));
        return windows
            .map(|own| (own[0], own[own.len() - 1], String::new()))
            .collect();
    };
    let mut all = Vec::new();
    let mut open = Vec::new();
    for (at, own) in tokens.iter().enumerate() {
        match own.word {
            Word::Sign("(" | "[" | "{") => open.push(at),
            Word::Sign(")" | "]" | "}") => {
                let Some(start) = open.pop() else { continue };
                let first = &tokens[start];
                // nothing in the brackets, only what is in them, and neither
                all.push((first.at.end, own.at.start, String::new()));
                let inside = text[first.at.end..own.at.start].to_string();
                all.push((first.at.start, own.at.end, inside));
                all.push((first.at.start, own.at.end, String::new()));
                if start > 0 {
                    let name = &tokens[start - 1];
                    for new in ["", "0", "1mm", "true", "\"\""] {
                        all.push((name.at.start, own.at.end, new.into()));
                    }
                }
                for new in ["0", "1", "1mm", "true", "\"\""] {
                    all.push((first.at.start, own.at.end, new.into()));
                }
            }
            _ => {}
        }
    }
    all.sort_by_key(|own| own.0 + own.2.len());
    all.sort_by_key(|own| std::cmp::Reverse(own.1 - own.0));
    for size in [12, 8, 6, 5, 4, 3, 2, 1] {
        for window in tokens.windows(size) {
            let (first, last) = (&window[0], &window[size - 1]);
            if last.word != Word::End {
                all.push((first.at.start, last.at.end, String::new()));
            }
        }
    }
    for own in &tokens {
        if matches!(own.word, Word::Size(..) | Word::Number(_) | Word::Whole(_)) {
            for new in ["0", "1", "2", "1mm"] {
                all.push((own.at.start, own.at.end, new.into()));
            }
        }
    }
    all.retain(|own| own.2.len() < own.1 - own.0);
    all
}

fn fewer_words(mut best: String, shows: Shows<'_>, tries: &mut usize) -> String {
    let mut from = 0;
    loop {
        let all = tries_of(&best);
        let mut found = None;
        // it goes on behind the last success, as what failed before mostly fails again
        for (index, (start, end, new)) in all.iter().enumerate().skip(from) {
            *tries += 1;
            if *tries > MOST_TRIES {
                return best;
            }
            let next = format!("{}{new}{}", &best[..*start], &best[*end..]);
            if shows(&next) {
                found = Some((index, next));
                break;
            }
        }
        match found {
            Some((index, next)) => {
                best = next;
                from = index;
            }
            None if from == 0 => return best,
            None => from = 0,
        }
    }
}
