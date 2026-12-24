//! Mistakes that somebody could make, each of which a proof has to refuse
//!
//! A proof that no mistake can break says nothing. None of these is or was in the code

use std::fs;
use std::path::Path;

use color_eyre::eyre::{Result, bail, ensure};

use crate::is_wanted;
use crate::verus::{Verdict, verus};

struct Fault {
    model: &'static str,
    name: &'static str,
    /// The text of the model, which is there once, and the wrong one in its place
    change: (&'static str, &'static str),
}

const fn fault(
    model: &'static str,
    name: &'static str,
    change: (&'static str, &'static str),
) -> Fault {
    Fault {
        model,
        name,
        change,
    }
}

const FAULTS: &[Fault] = &[
    fault(
        "bend",
        "the way that earlier moves add is left out",
        (
            "l.fast + l.rate * (around + s.speed * half);",
            "l.fast + l.rate * around;",
        ),
    ),
    fault(
        "bend",
        "the speed of earlier moves counts once",
        ("l.rate * (speed + s.speed) }", "l.rate * speed }"),
    ),
    fault(
        "bend",
        "the middle of the box stands still",
        (
            "s.speed + l.slide + l.fast + l.rate * (around + s.speed * half);",
            "s.speed + l.slide + l.rate * (around + s.speed * half);",
        ),
    ),
    fault(
        "decide",
        "triangles that touch in the middle are not looked at again",
        (
            "if !parts.is_most(half, instant) {\n                                        left.push(pair);",
            "if false {\n                                        left.push(pair);",
        ),
    ),
    fault(
        "decide",
        "what needs a shorter time counts as apart",
        ("Look::Later => left.push(pair),", "Look::Later => {},"),
    ),
    fault(
        "decide",
        "an effort that is used up is a free way",
        ("return Err(Stop::TooMuch);", "return Ok(None);"),
    ),
    fault(
        "decide",
        "triangles that may come close are dropped",
        (
            "if !parts.stays_apart(middle, half, pair, clear) {",
            "if parts.stays_apart(middle, half, pair, clear) {",
        ),
    ),
    fault(
        "decide",
        "the second half of a time is lost",
        ("            open.push(second);\n", ""),
    ),
    fault(
        "decide",
        "a contact is told where nothing was near",
        (
            "if parts.is_most(gap, meet) {",
            "if !parts.is_most(gap, meet) {",
        ),
    ),
    fault(
        "decide",
        "a later contact takes the place of the first one",
        ("if !parts.is_most(until, middle) {", "if true {"),
    ),
    fault(
        "nearest",
        "pairs are left out by the smallest number of all",
        (
            "if parts.is_kept(pair, of_use) {",
            "if parts.is_kept(pair, zero) {",
        ),
    ),
    fault(
        "nearest",
        "triangles that may come closer are dropped",
        (
            "if !parts.stays_apart(middle, half, pair, enough) {",
            "if parts.stays_apart(middle, half, pair, enough) {",
        ),
    ),
    fault(
        "nearest",
        "a larger gap takes the place of a smaller one",
        (
            "if !parts.is_most(of_use, gap) {",
            "if parts.is_most(of_use, gap) {",
        ),
    ),
    fault(
        "nearest",
        "the limit is forgotten once a gap below it is found",
        (
            "                                enough = parts.enough(best, below, accuracy, clear);",
            "                                enough = parts.enough(best, zero, accuracy, clear);",
        ),
    ),
    fault(
        "nearest",
        "what needs a shorter time counts as apart",
        ("Look::Later => left.push(pair),", "Look::Later => {},"),
    ),
    fault(
        "nearest",
        "a gap is told when the effort is used up",
        ("return Err(Stop::TooMuch);", "return Ok(found);"),
    ),
    fault(
        "nearest",
        "the second half of a time is lost",
        ("            open.push(second);\n", ""),
    ),
    fault(
        "pruned",
        "a pair of nodes that may be nearer is dropped",
        ("if near >= best {", "if near < best {"),
    ),
    fault(
        "pruned",
        "boxes are compared with what is enough",
        (
            "if g.of_boxes(x, y) >= best {",
            "if g.of_boxes(x, y) >= enough {",
        ),
    ),
    fault(
        "pruned",
        "the nearer half is lost",
        (
            "            work.push(other);\n            work.push(one);",
            "            work.push(other);",
        ),
    ),
    fault(
        "pruned",
        "a leaf leaves out each second neighbor",
        (
            "let mut y = if i == j { x + 1 } else { other };",
            "let mut y = if i == j { x + 2 } else { other };",
        ),
    ),
    fault(
        "pruned",
        "the halves of a node are not compared with each other",
        ("                    work.push((i + 1, right));\n", ""),
    ),
    fault(
        "pruned",
        "a list that is too long is told as all of it",
        (
            "if found.len() > most {\n                    return (false, found);",
            "if found.len() > most {\n                    return (true, found);",
        ),
    ),
    fault(
        "pruned",
        "a gap is told when the steps are used up",
        (
            "            return Err(Limit);\n        }\n        left -= 1;\n        if near >= best {",
            "            return Ok(best);\n        }\n        left -= 1;\n        if near >= best {",
        ),
    ),
    fault(
        "pruned",
        "no meeting is told when the steps are used up",
        (
            "            return Err(Limit);\n        }\n        left -= 1;\n        if (i != j",
            "            return Ok(false);\n        }\n        left -= 1;\n        if (i != j",
        ),
    ),
];

/// Plants every mistake that is wanted. Returns how many were not found
pub fn run(folder: &Path, names: &[String]) -> Result<usize> {
    let copies = tempfile::tempdir()?;
    let (mut count, mut bad) = (0, 0);
    for f in FAULTS
        .iter()
        .filter(|f| is_wanted(f.name, names) || is_wanted(f.model, names))
    {
        let text = fs::read_to_string(folder.join(f.model).with_extension("rs"))?;
        let (right, wrong) = f.change;
        ensure!(
            text.matches(right).count() == 1,
            "{} is not there exactly once in {}",
            f.name,
            f.model
        );
        let file = copies.path().join(f.model).with_extension("rs");
        fs::write(&file, text.replacen(right, wrong, 1))?;
        count += 1;
        match verus(&file)? {
            Verdict::Holds { .. } => {
                println!("NOT FOUND: {} ({})", f.name, f.model);
                bad += 1;
            }
            Verdict::Fails { count, .. } => {
                println!("found: {} ({}, {count} do not hold)", f.name, f.model);
            }
        }
    }
    if count == 0 {
        bail!("no mistake has such a name");
    }
    println!("{count} mistakes, {bad} not found");
    Ok(bad)
}
