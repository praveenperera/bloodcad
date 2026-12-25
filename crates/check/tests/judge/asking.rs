//! What the judge says about parts and a list of facts

use std::f64::consts::PI;
use std::fs::write;
use std::path::Path;

use feruscad_check::{Limits, Model};

use crate::shapes::{P, Shape, file, moved};

/// Parts by their names
pub type Parts<'a> = [(&'a str, Shape)];

/// A folder with an STL file for each part, read and measured. Why nothing is measured is an answer too
pub fn told(parts: &Parts, lines: &str) -> String {
    let folder = tempfile::tempdir().expect("there is room for a folder");
    for (name, shape) in parts {
        write(folder.path().join(format!("{name}.stl")), file(shape))
            .expect("the folder can be written");
    }
    ask(folder.path(), lines)
}

/// The answer about a file or a folder
pub fn ask(path: &Path, lines: &str) -> String {
    match Model::load(path, &Limits::USUAL) {
        Ok(model) => model
            .measure(lines)
            .map_or_else(|bad| bad.to_string(), |judged| judged.told),
        Err(why) => why.to_string(),
    }
}

/// The lines of the answer that say what is wrong, without the count at the end
pub fn wrongs(parts: &Parts, lines: &str) -> String {
    let said = told(parts, lines);
    let mut out = Vec::new();
    let mut has_failed = false;
    for l in said.lines() {
        if l.starts_with("FAIL") {
            has_failed = true;
        } else if !l.starts_with("          ") {
            has_failed = false;
        } else if has_failed {
            out.push(l.trim());
        }
    }
    out.join("|")
}

/// Fails with all lines that get another answer than the one beside them
#[track_caller]
pub fn expect_wrong<A: AsRef<str>, B: AsRef<str>>(parts: &Parts, list: &[(A, B)]) {
    let off: Vec<String> = list
        .iter()
        .filter_map(|(line, said)| {
            let got = wrongs(parts, line.as_ref());
            (got != said.as_ref())
                .then(|| format!("{}\n  {got}\n  and not\n  {}", line.as_ref(), said.as_ref()))
        })
        .collect();
    assert!(off.is_empty(), "{}", off.join("\n"));
}

#[track_caller]
pub fn expect_right(parts: &Parts, lines: &str) {
    let said = told(parts, lines);
    assert!(said.contains("\nall ") && !said.contains("FAIL"), "{said}");
}

/// Fails unless the answer has all these words
#[track_caller]
pub fn expect_told(parts: &Parts, lines: &str, words: &[&str]) {
    let said = told(parts, lines);
    for w in words {
        assert!(said.contains(w), "there is no `{w}` in\n{said}");
    }
}

/// A round part around z from its outline in radius and height, with 96 sides
pub fn lathe(outline: &[(f64, f64)]) -> Shape {
    let sides = 96;
    let turn = |k: usize| ((k % sides) as f64 * 2.0 * PI / sides as f64).sin_cos();
    let mut out = Shape::new();
    for (i, &a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        for k in 0..sides {
            let at = |(r, z): (f64, f64), (sin, cos): (f64, f64)| [r * cos, r * sin, z];
            let (m, n) = (turn(k), turn(k + 1));
            if a.0 > 0.0 {
                out.push([at(a, m), at(a, n), at(b, m)]);
            }
            if b.0 > 0.0 {
                out.push([at(a, n), at(b, n), at(b, m)]);
            }
        }
    }
    out
}

pub fn shifted(shape: &[[P; 3]], by: P) -> Shape {
    moved(shape, |p| [p[0] + by[0], p[1] + by[1], p[2] + by[2]])
}

/// 20 mm wide and 12 mm high, with a hole of 8 mm down to 3 mm
pub fn cup() -> Shape {
    lathe(&[
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 12.0),
        (4.0, 12.0),
        (4.0, 3.0),
        (0.0, 3.0),
    ])
}
