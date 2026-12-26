//! Tells when a modeled production item (function or constant) of the strength crate has changed
//! since somebody last compared it with its model or proof
//!
//! The ties compare outputs on tested inputs. Stamps detect any edit in the body of a modeled
//! function or constant, even on paths that the ties do not exercise

use std::fmt::Write;
use std::fs;
use std::path::Path;

/// Whether a stamped item is a function body or a module-level constant
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A `fn` item extending to the closing brace at matching indentation
    Fn,
    /// A `const` item extending to its terminating semicolon
    Const,
}

/// One modeled production item tracked in `stamps.txt`
#[derive(Clone, Copy, Debug)]
pub struct Item {
    /// Model group name
    pub model: &'static str,
    /// File path below the repository root
    pub file: &'static str,
    /// Function or constant
    pub kind: Kind,
    /// Unique start token in the file
    pub start: &'static str,
}

const fn func(model: &'static str, file: &'static str, start: &'static str) -> Item {
    Item {
        model,
        file,
        kind: Kind::Fn,
        start,
    }
}

const fn constant(model: &'static str, file: &'static str, start: &'static str) -> Item {
    Item {
        model,
        file,
        kind: Kind::Const,
        start,
    }
}

/// Functions and constants in `crates/strength` tracked against models and proofs
pub const MODELED: &[Item] = &[
    // decision
    func("decision", "crates/strength/src/decide.rs", "fn of(range:"),
    func(
        "decision",
        "crates/strength/src/decide.rs",
        "fn and(self, other: Self)",
    ),
    func(
        "decision",
        "crates/strength/src/decide.rs",
        "fn at_best_not_clear(",
    ),
    func("decision", "crates/strength/src/decide.rs", "fn decide("),
    func(
        "decision",
        "crates/strength/src/decide.rs",
        "fn is_nothing(",
    ),
    // careful
    constant(
        "careful",
        "crates/strength/src/careful.rs",
        "const SCATTER:",
    ),
    constant(
        "careful",
        "crates/strength/src/careful.rs",
        "const SPREADS:",
    ),
    constant(
        "careful",
        "crates/strength/src/careful.rs",
        "pub(crate) const BARS:",
    ),
    constant(
        "careful",
        "crates/strength/src/careful.rs",
        "pub(crate) const USUAL_BARS:",
    ),
    func(
        "careful",
        "crates/strength/src/careful.rs",
        "fn two_thirds(",
    ),
    func(
        "careful",
        "crates/strength/src/careful.rs",
        "fn three_halves(",
    ),
    func(
        "careful",
        "crates/strength/src/careful.rs",
        "fn careful_end(",
    ),
    func(
        "careful",
        "crates/strength/src/careful.rs",
        "fn stiffest_end(",
    ),
    func(
        "careful",
        "crates/strength/src/careful.rs",
        "fn spread_behind(",
    ),
    func("careful", "crates/strength/src/careful.rs", "fn averages("),
    func("careful", "crates/strength/src/careful.rs", "fn lowest("),
    // evidence
    constant(
        "evidence",
        "crates/strength/src/limit.rs",
        "const HEAT_OFF:",
    ),
    func(
        "evidence",
        "crates/strength/src/limit.rs",
        "fn weigh(self, m: &Measurement)",
    ),
    func(
        "evidence",
        "crates/strength/src/limit.rs",
        "pub fn stiffness(",
    ),
    func(
        "evidence",
        "crates/strength/src/limit.rs",
        "fn strength(&self, wanted:",
    ),
    func("evidence", "crates/strength/src/limit.rs", "fn weigh<'a>("),
    func("evidence", "crates/strength/src/limit.rs", "fn pulls("),
    func(
        "evidence",
        "crates/strength/src/limit.rs",
        "fn carried(&self,",
    ),
    func("evidence", "crates/strength/src/limit.rs", "fn carried_by("),
    func(
        "evidence",
        "crates/strength/src/limit.rs",
        "fn compare_product(",
    ),
    func(
        "evidence",
        "crates/strength/src/limit.rs",
        "fn compare_bars(",
    ),
    func(
        "evidence",
        "crates/strength/src/limit.rs",
        "fn compare_heat(",
    ),
    func("evidence", "crates/strength/src/limit.rs", "fn spread_of("),
    func("evidence", "crates/strength/src/limit.rs", "fn numbers("),
    func("evidence", "crates/strength/src/limit.rs", "fn admit_heat("),
    func("evidence", "crates/strength/src/limit.rs", "fn sum_up("),
    // section & cut balance
    constant(
        "section",
        "crates/strength/src/bend/balance.rs",
        "const CUTS:",
    ),
    constant(
        "section",
        "crates/strength/src/bend/balance.rs",
        "const BETWEEN:",
    ),
    constant(
        "section",
        "crates/strength/src/bend/balance.rs",
        "const TURNS:",
    ),
    func(
        "section",
        "crates/strength/src/bend/balance.rs",
        "fn least_stress(",
    ),
    func(
        "section",
        "crates/strength/src/bend/balance.rs",
        "fn along(",
    ),
    func(
        "section",
        "crates/strength/src/bend/balance.rs",
        "pub(crate) fn between(",
    ),
    func(
        "section",
        "crates/strength/src/bend/balance.rs",
        "fn sum(&self, toward:",
    ),
    func(
        "section",
        "crates/strength/src/bend/balance.rs",
        "fn least(&self, loads:",
    ),
    func(
        "section",
        "crates/strength/src/bend/balance.rs",
        "fn sum_of_sizes(",
    ),
    constant(
        "section",
        "crates/strength/src/bend/section.rs",
        "const STEPS:",
    ),
    constant(
        "section",
        "crates/strength/src/bend/section.rs",
        "const ALONG:",
    ),
    constant(
        "section",
        "crates/strength/src/bend/section.rs",
        "const OF_BARS:",
    ),
    constant(
        "section",
        "crates/strength/src/bend/section.rs",
        "const TURNS:",
    ),
    func(
        "section",
        "crates/strength/src/bend/section.rs",
        "fn least(&self, places:",
    ),
    func(
        "section",
        "crates/strength/src/bend/section.rs",
        "fn normals(",
    ),
    func(
        "section",
        "crates/strength/src/bend/section.rs",
        "fn share_that_counts(",
    ),
    // edge & rises
    constant(
        "edge",
        "crates/strength/src/bend/stress.rs",
        "pub(crate) const LONGEST:",
    ),
    constant(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "const ROUND_TURN:",
    ),
    constant(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "const ROUND_CHORD:",
    ),
    constant(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "pub(crate) const EVENS:",
    ),
    constant(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "pub(crate) const EVENS_ACROSS:",
    ),
    constant("edge", "crates/strength/src/bend/rise.rs", "const SCALE_C:"),
    constant("edge", "crates/strength/src/bend/rise.rs", "const SLACK:"),
    constant(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "const SLACK_LN:",
    ),
    constant("edge", "crates/strength/src/bend/rise.rs", "const SCALES:"),
    constant("edge", "crates/strength/src/bend/rise.rs", "const POWERS:"),
    constant("edge", "crates/strength/src/bend/rise.rs", "const HELD:"),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "pub(crate) fn times(&self, rise: Rise,",
    ),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "pub(crate) fn is_edge(",
    ),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "pub(crate) fn radius(",
    ),
    func("edge", "crates/strength/src/bend/rise.rs", "fn held_times("),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "fn beside(power: f64,",
    ),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "fn is_kink(&self)",
    ),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "fn times(&self, long: f64,",
    ),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "fn parts(&self, long: f64,",
    ),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "fn new(evens: f64)",
    ),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "fn times(&self, bend: &Bend)",
    ),
    func("edge", "crates/strength/src/bend/rise.rs", "fn grown_from("),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "fn power(degrees: f64)",
    ),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "fn raw_turns_at_scales(",
    ),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "fn new(half: f64, met: &[(f64, f64)])",
    ),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "fn explains(&self, other: f64)",
    ),
    func("edge", "crates/strength/src/bend/rise.rs", "fn excess("),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "fn beside_turn(",
    ),
    func("edge", "crates/strength/src/bend/rise.rs", "fn profile("),
    func("edge", "crates/strength/src/bend/rise.rs", "fn width("),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "fn new(own: f64, share: f64, sides: [&[(f64, f64)]; 2])",
    ),
    func("edge", "crates/strength/src/bend/rise.rs", "fn build_bend("),
    func(
        "edge",
        "crates/strength/src/bend/rise.rs",
        "fn compute_rises(",
    ),
    constant(
        "edge",
        "crates/strength/src/bend/worst.rs",
        "const SECTIONS:",
    ),
    func(
        "edge",
        "crates/strength/src/bend/worst.rs",
        "fn evens(self)",
    ),
    func(
        "edge",
        "crates/strength/src/bend/worst.rs",
        "pub(crate) fn of(self, s: Stress,",
    ),
    func(
        "edge",
        "crates/strength/src/bend/worst.rs",
        "pub(crate) fn judge(stage: &Stage,",
    ),
    func("edge", "crates/strength/src/bend/worst.rs", "fn lines_of("),
    // nets
    constant("net", "crates/strength/src/bend/stage.rs", "const HOLD:"),
    func("net", "crates/strength/src/bend/stage.rs", "fn held_share("),
    func("net", "crates/strength/src/bend/stage.rs", "fn add_held("),
    func("net", "crates/strength/src/bend/stage.rs", "fn each_hold("),
    constant("net", "crates/strength/src/bend/narrow.rs", "const SMOOTH:"),
    constant("net", "crates/strength/src/bend/narrow.rs", "const HELD:"),
    constant("net", "crates/strength/src/bend/narrow.rs", "const TOLD:"),
    func(
        "net",
        "crates/strength/src/bend/narrow.rs",
        "pub(crate) fn hull(",
    ),
    func(
        "net",
        "crates/strength/src/bend/narrow.rs",
        "fn after(&self, before:",
    ),
    func(
        "net",
        "crates/strength/src/bend/narrow.rs",
        "fn bent(stage:",
    ),
    func("net", "crates/strength/src/bend/narrow.rs", "fn least_of("),
    func(
        "net",
        "crates/strength/src/bend/narrow.rs",
        "pub(crate) fn bend(",
    ),
    func("net", "crates/strength/src/solve.rs", "fn can_scale("),
    func("net", "crates/strength/src/solve.rs", "fn judge("),
    func(
        "net",
        "crates/strength/src/solve.rs",
        "pub(crate) fn answer_with(",
    ),
    func("net", "crates/strength/src/solve.rs", "fn bent("),
];

/// Path of the committed stamp list relative to the repository root
pub const LIST: &str = "proofs/strength/stamps.txt";

/// Extracts the text of one modeled item (a function body or a constant definition)
fn extract(text: &str, item: Item) -> Result<&str, String> {
    let found: Vec<_> = text.match_indices(item.start).collect();
    let [(at, _)] = found[..] else {
        return Err(format!(
            "expected one match for {:?}, found {}",
            item.start,
            found.len()
        ));
    };
    match item.kind {
        Kind::Fn => {
            let line = text[..at].rfind('\n').map_or(0, |n| n + 1);
            let indent = text[line..].len() - text[line..].trim_start_matches(' ').len();
            let end = format!("\n{}}}\n", " ".repeat(indent));
            let Some(length) = text[at..].find(&end) else {
                return Err(format!(
                    "the function that starts with {:?} has no end",
                    item.start
                ));
            };
            Ok(&text[at..at + length + end.len()])
        }
        Kind::Const => {
            let Some(length) = find_const_end(&text[at..]) else {
                return Err(format!(
                    "the constant that starts with {:?} has no top-level semicolon",
                    item.start
                ));
            };
            Ok(&text[at..at + length + 1])
        }
    }
}

/// Finds the byte offset of the terminating `;` of a `const` item at delimiter depth 0, ignoring
/// semicolons and brackets inside comments, strings, raw strings, and character literals
fn find_const_end(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut depth = 0_usize;
    while i < len {
        match bytes[i] {
            b'/' if i + 1 < len && bytes[i + 1] == b'/' => {
                i += 2;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
                i += 2;
                let mut nested = 1_usize;
                while i + 1 < len && nested > 0 {
                    if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                        nested += 1;
                        i += 2;
                    } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        nested -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            b'b' if i + 1 < len && bytes[i + 1] == b'r' => {
                if let Some(next) = skip_raw_string(bytes, i + 1) {
                    i = next;
                } else {
                    i += 1;
                }
            }
            b'r' => {
                if let Some(next) = skip_raw_string(bytes, i) {
                    i = next;
                } else {
                    i += 1;
                }
            }
            b'"' => {
                i += 1;
                while i < len {
                    if bytes[i] == b'\\' {
                        i += 2;
                    } else if bytes[i] == b'"' {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
            }
            b'\'' => {
                if let Some(next) = skip_char_literal(text, i) {
                    i = next;
                } else {
                    i += 1;
                }
            }
            b'(' | b'[' | b'{' => {
                depth += 1;
                i += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b';' if depth == 0 => return Some(i),
            _ => i += 1,
        }
    }
    None
}

/// If `bytes[start]` (`b'r'`) opens a raw string literal (`r"..."`, `r#"..."#`, ...), returns the
/// byte offset immediately past its closing delimiter
fn skip_raw_string(bytes: &[u8], start: usize) -> Option<usize> {
    let mut j = start + 1;
    let mut hashes = 0_usize;
    while j < bytes.len() && bytes[j] == b'#' {
        hashes += 1;
        j += 1;
    }
    if j >= bytes.len() || bytes[j] != b'"' {
        return None;
    }
    j += 1;
    while j < bytes.len() {
        if bytes[j] == b'"' {
            let mut k = j + 1;
            let mut seen = 0_usize;
            while k < bytes.len() && seen < hashes && bytes[k] == b'#' {
                seen += 1;
                k += 1;
            }
            if seen == hashes {
                return Some(k);
            }
        }
        j += 1;
    }
    Some(bytes.len())
}

/// If `text[start..]` starts a character literal (rather than a lifetime like `'static`), returns
/// the byte offset immediately past its closing `'`
fn skip_char_literal(text: &str, start: usize) -> Option<usize> {
    let rest = &text[start + 1..];
    if rest.starts_with('\\') {
        let bytes = rest.as_bytes();
        let mut j = 2;
        while j < bytes.len() {
            if bytes[j] == b'\'' {
                return Some(start + 1 + j + 1);
            }
            j += 1;
        }
        return None;
    }
    let ch = rest.chars().next()?;
    let after = ch.len_utf8();
    if rest.as_bytes().get(after) == Some(&b'\'') {
        Some(start + 1 + after + 1)
    } else {
        None
    }
}

/// FNV-1a 64-bit hash over whitespace-normalized tokens, matching `proofs/code/run/src/stamps.rs`
fn stamp(text: &str) -> u64 {
    let words = text.split_whitespace().flat_map(|w| w.bytes().chain(*b" "));
    words.fold(0xcbf2_9ce4_8422_2325, |n, b| {
        (n ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Computes the current stamp list for all modeled items below the workspace root
///
/// # Errors
///
/// Returns an error if any modeled file cannot be read or any signature is missing
pub fn compute(root: &Path) -> Result<String, String> {
    let mut now = String::new();
    for &item in MODELED {
        let text =
            fs::read_to_string(root.join(item.file)).map_err(|e| format!("{}: {e}", item.file))?;
        let found = extract(&text, item).map_err(|e| format!("{}: {e}", item.file))?;
        let trimmed = item
            .start
            .trim_start_matches("pub(crate) ")
            .trim_start_matches("pub ");
        let name = match item.kind {
            Kind::Fn => trimmed.split('(').next().unwrap_or(trimmed),
            Kind::Const => trimmed.split(':').next().unwrap_or(trimmed),
        };
        writeln!(
            now,
            "{} {} {name} {:016x}",
            item.model,
            item.file,
            stamp(found)
        )
        .map_err(|e| format!("format error: {e}"))?;
    }
    Ok(now)
}

fn diff_lines(now: &str, before: &str) -> Vec<String> {
    let current: Vec<&str> = now.lines().collect();
    let known: Vec<&str> = before.lines().collect();
    let mut diffs: Vec<String> = current
        .iter()
        .filter(|line| !known.contains(line))
        .map(|line| (*line).to_owned())
        .collect();
    for line in &known {
        if !current.contains(line) {
            diffs.push(format!("stale: {line}"));
        }
    }
    diffs
}

/// Compares all modeled items against `stamps.txt`, returning changed, missing, and stale lines
///
/// # Errors
///
/// Returns an error if reading files or parsing items fails
pub fn check(root: &Path) -> Result<Vec<String>, String> {
    let now = compute(root)?;
    let list = root.join(LIST);
    let before = fs::read_to_string(&list).map_err(|e| format!("{}: {e}", list.display()))?;
    Ok(diff_lines(&now, &before))
}

/// Writes a fresh `stamps.txt` for the current production items
///
/// # Errors
///
/// Returns an error if reading sources or writing `stamps.txt` fails
pub fn write(root: &Path) -> Result<usize, String> {
    let now = compute(root)?;
    let list = root.join(LIST);
    fs::write(&list, &now).map_err(|e| format!("{}: {e}", list.display()))?;
    Ok(MODELED.len())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{Kind, MODELED, constant, diff_lines, extract, stamp};

    #[test]
    fn check_reports_changed_missing_and_stale_lines() {
        let now = "a f1 fn x 0001\nb f2 const Y 0002\n";
        assert!(diff_lines(now, now).is_empty());
        let with_extra = "a f1 fn x 0001\nb f2 const Y 0002\nc f3 fn old 0003\n";
        assert_eq!(diff_lines(now, with_extra), vec!["stale: c f3 fn old 0003"]);
        let with_changed = "a f1 fn x 9999\nb f2 const Y 0002\n";
        assert_eq!(
            diff_lines(now, with_changed),
            vec!["a f1 fn x 0001", "stale: a f1 fn x 9999"]
        );
    }

    #[test]
    fn modeled_item_counts_match_documented_breakdown() {
        let fns = MODELED.iter().filter(|i| i.kind == Kind::Fn).count();
        let consts = MODELED.iter().filter(|i| i.kind == Kind::Const).count();
        assert_eq!((fns, consts, MODELED.len()), (73, 28, 101));
    }

    #[test]
    fn const_extraction_covers_array_values_and_nested_delimiters() {
        let sample = r##"
const COMPLEX: [(&'static str, char); 2] = [
    ("a;]}", ';'), // ; inside line comment
    /* /* nested ; */ */
    (r#"b;";"#, '\''),
];
const NEXT: usize = 1;
"##;
        let item = constant("test", "sample.rs", "const COMPLEX:");
        let got = extract(sample, item).expect("extracted");
        assert!(got.contains(r##"r#"b;";"#"##), "{got}");
        assert!(got.ends_with("];"), "{got}");
        assert!(!got.contains("NEXT"), "{got}");

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let rise = fs::read_to_string(root.join("crates/strength/src/bend/rise.rs")).expect("rise");
        let powers = constant("edge", "crates/strength/src/bend/rise.rs", "const POWERS:");
        let powers_text = extract(&rise, powers).expect("POWERS");
        assert!(powers_text.contains("(5.0, 0.0526)"), "{powers_text}");
        assert!(powers_text.contains("(45.0, 0.3264)"), "{powers_text}");
        assert!(powers_text.contains("(90.0, 0.4555)"), "{powers_text}");
        assert!(powers_text.contains("(180.0, 0.5)"), "{powers_text}");
        let orig = stamp(powers_text);
        let mutated_5 = rise.replace("(5.0, 0.0526)", "(5.0, 0.01)");
        assert_ne!(stamp(extract(&mutated_5, powers).expect("mutated 5")), orig);
        let mutated_45 = rise.replace("(45.0, 0.3264)", "(45.0, 0.10)");
        assert_ne!(
            stamp(extract(&mutated_45, powers).expect("mutated 45")),
            orig
        );
        let mutated_90 = rise.replace("(90.0, 0.4555)", "(90.0, 0.10)");
        assert_ne!(
            stamp(extract(&mutated_90, powers).expect("mutated 90")),
            orig
        );

        let section =
            fs::read_to_string(root.join("crates/strength/src/bend/section.rs")).expect("section");
        let steps = constant(
            "section",
            "crates/strength/src/bend/section.rs",
            "const STEPS:",
        );
        let steps_text = extract(&section, steps).expect("STEPS");
        assert!(
            steps_text.contains("-0.1") && steps_text.contains("0.1"),
            "{steps_text}"
        );
        let steps_orig = stamp(steps_text);
        let mutated_steps = section.replace("-0.004", "-0.05");
        assert_ne!(
            stamp(extract(&mutated_steps, steps).expect("mutated STEPS")),
            steps_orig
        );
    }
}
