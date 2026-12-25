//! Faults to put into a copy of the interpreter, which the comparison has to find
//!
//! All of them go into one copy, each behind its number, so that it is built once. The variable `FAULT` switches one on

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

/// One place of the interpreter that gets another text
pub struct Change {
    /// The numbers of the faults that it holds
    pub faults: &'static [u32],
    /// The file, from the root of the repository
    pub file: &'static str,
    /// What stands there, exactly once
    pub old: &'static str,
    /// What it becomes
    pub new: &'static str,
}

/// What each fault does, beginning with number 1
pub const WHAT: [&str; 28] = [
    "`a + b` evaluates `b` first",
    "the arguments of a call run from the last to the first",
    "`&&` and `||` always run both sides",
    "`or` always runs its other value",
    "`a..b` includes `b`",
    "`a..=b` leaves out `b`",
    "one place behind the end of a list gives the last value",
    "a size at the high end of its range is refused",
    "`%` is negative below zero",
    "`div` goes toward zero",
    "`round` goes to the even number from the middle",
    "a sum is off in its last bit",
    "`<=` between numbers is `<`",
    "a foot has 304.9 mm",
    "a decimal with a unit is rounded twice",
    "the rounds of a loop cost no steps",
    "a list pays for its first 8 elements only",
    "the letters of `dbg` cost nothing",
    "64 letters or elements that are looked through are rounded down",
    "a lost requirement is not told",
    "any requirement in the design stands for all others",
    "failures that are only counted are allowed",
    "a `_` over a failure is allowed",
    "a failure that a function ends in as a value keeps its older answer",
    "a missing case is not told in a `match` with more than two arms",
    "a value without a name goes to the first place that is left, whatever else it could mean",
    "an unread name that begins with `m` is not told",
    "`dbg` does not cut a long list",
];

/// The switch itself
const SWITCH: &str = r#"
/// Whether the fault with this number is switched on
pub fn fault(number: u32) -> bool {
    static WHICH: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let read = || std::env::var("FAULT").ok().and_then(|own| own.parse().ok());
    *WHICH.get_or_init(|| read().unwrap_or(0)) == number
}
"#;

/// The changes, in the order of what they break
pub const CHANGES: &[Change] = &[
    Change {
        faults: &[1],
        file: "crates/lang/src/check/operator.rs",
        old: r#"let (one, other) = (a.run(machine)?, b.run(machine)?);"#,
        new: r#"let (one, other) = if feruscad_units::fault(1) { let other = b.run(machine)?; (a.run(machine)?, other) } else { (a.run(machine)?, b.run(machine)?) };"#,
    },
    Change {
        faults: &[2],
        file: "crates/lang/src/check/call.rs",
        old: r#"for value in &self.values {
            value(machine, &mut frame)?;
        }"#,
        new: r#"if feruscad_units::fault(2) { for value in self.values.iter().rev() { value(machine, &mut frame)?; } } else { for value in &self.values { value(machine, &mut frame)?; } }"#,
    },
    Change {
        faults: &[3],
        file: "crates/lang/src/check/operator.rs",
        old: r#"                    if a.run(machine)? == all {"#,
        new: r#"                    if feruscad_units::fault(3) { let one = a.run(machine)?; let other = b.run(machine)?; return Ok(if all { one && other } else { one || other }); }
                    if a.run(machine)? == all {"#,
    },
    Change {
        faults: &[4],
        file: "crates/lang/src/check/core.rs",
        old: r#"if own.tag == Variant::SOME { own.only() } else { other.run(machine) }"#,
        new: r#"if feruscad_units::fault(4) { let other = other.run(machine)?; return if own.tag == Variant::SOME { own.only() } else { Ok(other) }; } if own.tag == Variant::SOME { own.only() } else { other.run(machine) }"#,
    },
    Change {
        faults: &[5, 6],
        file: "crates/lang/src/check/expr.rs",
        old: r#"let more = i64::from(*with_end);"#,
        new: r#"let more = i64::from(*with_end || feruscad_units::fault(5)) - i64::from(*with_end && feruscad_units::fault(6));"#,
    },
    Change {
        faults: &[7],
        file: "crates/lang/src/check/expr.rs",
        old: r#"match usize::try_from(at).ok().and_then(|at| list.get(at)) {"#,
        new: r#"let at = if feruscad_units::fault(7) && at == list.len() as i64 { at - 1 } else { at };
                    match usize::try_from(at).ok().and_then(|at| list.get(at)) {"#,
    },
    Change {
        faults: &[8],
        file: "crates/lang/src/check/input.rs",
        old: r#"if !(*low..=*high).contains(&value) {
                    let (low, high) = ends();
                    return Err(outside(low, high));
                }
                // a bare"#,
        new: r#"if !(*low..=*high).contains(&value) || feruscad_units::fault(8) && value == *high {
                    let (low, high) = ends();
                    return Err(outside(low, high));
                }
                // a bare"#,
    },
    Change {
        faults: &[9],
        file: "crates/lang/src/check/operator.rs",
        old: r#"Binary::Remainder => a.checked_rem_euclid(b),"#,
        new: r#"Binary::Remainder if feruscad_units::fault(9) => a.checked_rem(b),
                            Binary::Remainder => a.checked_rem_euclid(b),"#,
    },
    Change {
        faults: &[10],
        file: "crates/lang/src/check/core.rs",
        old: r#"Ok(a.div_euclid(b))"#,
        new: r#"Ok(if feruscad_units::fault(10) { a / b } else { a.div_euclid(b) })"#,
    },
    Change {
        faults: &[11],
        file: "crates/lang/src/check/core.rs",
        old: r#"_ => f64::round,"#,
        new: r#"_ if feruscad_units::fault(11) => f64::round_ties_even,
                    _ => f64::round,"#,
    },
    Change {
        faults: &[12],
        file: "crates/lang/src/check/core.rs",
        old: r#".map(|value| value.get())
                                .sum(),"#,
        new: r#".map(|value| value.get())
                                .sum::<f64>() * if feruscad_units::fault(12) { 1.0 + f64::EPSILON } else { 1.0 },"#,
    },
    Change {
        faults: &[13],
        file: "crates/lang/src/check/operator.rs",
        old: r#"Binary::AtMost => a <= b,"#,
        new: r#"Binary::AtMost => a <= b && !(feruscad_units::fault(13) && a == b),"#,
    },
    Change {
        faults: &[14, 15],
        file: "crates/units/src/unit.rs",
        old: r#"Size::Decimal { digits, places } => count.nearest(digits, places),"#,
        new: r#"Size::Decimal { digits, places } if self.symbol == "ft" && crate::fault(14) => count.nearest(digits + 1, places),
            Size::Decimal { digits, places } if crate::fault(15) => self.store(count.nearest(1, 0)) + 0.0 * f64::from(digits) * f64::from(places),
            Size::Decimal { digits, places } => count.nearest(digits, places),"#,
    },
    Change {
        faults: &[16],
        file: "crates/lang/src/check/expr.rs",
        old: r#"machine.step(self.span)?;
            self.round"#,
        new: r#"if !feruscad_units::fault(16) { machine.step(self.span)?; }
            self.round"#,
    },
    Change {
        faults: &[17],
        file: "crates/lang/src/machine/made.rs",
        old: r#"machine.elements(1, span)?;
        self.0.push(element);"#,
        new: r#"if !(feruscad_units::fault(17) && self.0.len() >= 8) { machine.elements(1, span)?; }
        self.0.push(element);"#,
    },
    Change {
        faults: &[18],
        file: "crates/lang/src/machine.rs",
        old: r#"self.letters(line.len(), span)?;"#,
        new: r#"if !feruscad_units::fault(18) { self.letters(line.len(), span)?; }"#,
    },
    Change {
        faults: &[19],
        file: "crates/lang/src/machine.rs",
        old: r#"self.steps(count.div_ceil(64) as u64, span)"#,
        new: r#"self.steps(if feruscad_units::fault(19) { count / 64 } else { count.div_ceil(64) } as u64, span)"#,
    },
    Change {
        faults: &[20],
        file: "crates/lang/src/asks.rs",
        old: r#"        if lacking.is_empty() {"#,
        new: r#"        if lacking.is_empty() || feruscad_units::fault(20) {"#,
    },
    Change {
        faults: &[21],
        file: "crates/lang/src/asks.rs",
        old: r#"Ask::Requirement(own) => requirements.has(own, &mut pace)?,"#,
        new: r#"Ask::Requirement(_) if feruscad_units::fault(21) => !design.requirements().is_empty(),
                Ask::Requirement(own) => requirements.has(own, &mut pace)?,"#,
    },
    Change {
        faults: &[22],
        file: "crates/lang/src/check/core.rs",
        old: r#"            return Err(self.tell(only_counted(function.name, what, receiver)));"#,
        new: r#"            if !feruscad_units::fault(22) { return Err(self.tell(only_counted(function.name, what, receiver))); }"#,
    },
    Change {
        faults: &[23],
        file: "crates/lang/src/check/pattern.rs",
        old: r#"        wildcards(pattern, ty, &|own| own, &[], &mut all);
        for own in all {"#,
        new: r#"        wildcards(pattern, ty, &|own| own, &[], &mut all);
        if feruscad_units::fault(23) { return Ok(()); }
        for own in all {"#,
    },
    Change {
        faults: &[24],
        file: "crates/lang/src/check/call.rs",
        old: r#"                Ok(value) if value.tag == Variant::ERR => value.only::<Raised>()?,"#,
        new: r#"                Ok(value) if value.tag == Variant::ERR && !feruscad_units::fault(24) => value.only::<Raised>()?,"#,
    },
    Change {
        faults: &[25],
        file: "crates/lang/src/check/pattern.rs",
        old: r#"                Search::Found(mut found) => match found.pop() {"#,
        new: r#"                Search::Found(_) if feruscad_units::fault(25) && rows.len() > 2 => return,
                Search::Found(mut found) => match found.pop() {"#,
    },
    Change {
        faults: &[26],
        file: "crates/lang/src/check/call.rs",
        old: r#"[only] if nameless.len() == 1 => Some(*only),"#,
        new: r#"[only] if nameless.len() == 1 || feruscad_units::fault(26) => Some(*only),"#,
    },
    Change {
        faults: &[27],
        file: "crates/lang/src/check.rs",
        old: r#"            if local.if_unread == IfUnread::TellParameter {"#,
        new: r#"            if local.if_unread == IfUnread::TellParameter || feruscad_units::fault(27) && local.name.starts_with('m') {"#,
    },
    Change {
        faults: &[28],
        file: "crates/lang/src/check/show.rs",
        old: r#"if list.len() > MOST_SHOWN {"#,
        new: r#"if list.len() > MOST_SHOWN && !feruscad_units::fault(28) {"#,
    },
];

/// Puts all faults into a copy of the repository
///
/// # Errors
///
/// Fails when a file cannot be read or written, or when the text of a change does not stand there exactly once
pub fn plant(folder: &Path) -> std::io::Result<()> {
    let units = folder.join("crates/units/src/lib.rs");
    let text = fs::read_to_string(&units)?;
    if text.contains("fn fault(") {
        return Err(std::io::Error::other("this copy has the faults already"));
    }
    for own in CHANGES {
        let path = folder.join(own.file);
        let text = fs::read_to_string(&path)?;
        let count = text.matches(own.old).count();
        if count != 1 {
            let why = format!(
                "{}: {count} places for fault {:?}, not one:\n{}",
                own.file, own.faults, own.old
            );
            return Err(std::io::Error::other(why));
        }
        fs::write(&path, text.replace(own.old, own.new))?;
    }
    fs::write(&units, text_with_switch(&units)?)
}

fn text_with_switch(units: &Path) -> std::io::Result<String> {
    Ok(fs::read_to_string(units)? + SWITCH)
}

/// The kinds of programs, with the command that runs each. Kinds that can have differences without a fault while open bugs wait
/// use `list` so that baseline differences at `FAULT=0` are subtracted and only new differences count
const KINDS: [(&str, &str); 8] = [
    ("edges", "list edges PRODUCT"),
    ("calls", "list calls PRODUCT 0 5"),
    ("generated", "list search PRODUCT 1 400 9"),
    ("one mistake", "list search PRODUCT 1 700 5 mistakes"),
    ("numbers", "first numbers PRODUCT 1 150"),
    ("limits", "list limits PRODUCT 1 80 7"),
    ("designs", "first designs PRODUCT 1 60"),
    (
        "models",
        "first models PRODUCT ../../../models ../../../docs",
    ),
];

/// The first word of a kind's command that runs all of its programs
const WHOLE: &str = "list ";

/// Runs all kinds of programs against each of these faults, and prints after how many programs of a kind it shows
///
/// # Errors
///
/// Fails when this program cannot be started again
pub fn find(product: &str, faults: std::ops::RangeInclusive<u32>) -> std::io::Result<()> {
    let run = |fault: u32, command: &str| -> std::io::Result<Vec<String>> {
        let words = command
            .split(' ')
            .map(|own| if own == "PRODUCT" { product } else { own });
        let output = Command::new(std::env::current_exe()?)
            .args(words)
            .env("FAULT", fault.to_string())
            .stderr(Stdio::piped())
            .output()?;
        // main exits 0 (all agreed) or 1 (difference found); anything else is an error
        if !matches!(output.status.code(), Some(0 | 1)) {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(std::io::Error::other(format!(
                "child `{command}` failed ({}): {}",
                output.status,
                err.trim()
            )));
        }
        // a difference is a line that begins with the number of the program, or with this word
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let lines = text
            .lines()
            .map(|own| own.trim_start_matches("program ").to_string());
        let is_told = |own: &String| {
            own.starts_with(|own: char| own.is_ascii_digit()) && own.contains(char::is_alphabetic)
        };
        Ok(lines.filter(is_told).collect())
    };
    let known: Vec<Vec<String>> = KINDS
        .iter()
        .map(|own| {
            if own.1.starts_with(WHOLE) {
                run(0, own.1)
            } else {
                Ok(Vec::new())
            }
        })
        .collect::<std::io::Result<_>>()?;
    let names: Vec<&str> = KINDS.iter().map(|own| own.0).collect();
    println!("| No. | Fault | {} |", names.join(" | "));
    println!("| --- | --- |{}", " --- |".repeat(KINDS.len()));
    for fault in faults {
        // two at a time, as each has two processes
        let mut told = Vec::new();
        for few in KINDS.chunks(2) {
            told.extend(std::thread::scope(|scope| -> std::io::Result<Vec<_>> {
                let hands: Vec<_> = few
                    .iter()
                    .map(|own| scope.spawn(|| run(fault, own.1)))
                    .collect();
                let hands = hands.into_iter();
                hands.map(|own| own.join().expect("no crash")).collect()
            })?);
        }
        let mut row = Vec::new();
        for (at, told) in told.iter().enumerate() {
            let known = known.get(at).map_or(&[][..], |own| &own[..]);
            let new = told.iter().find(|own| !known.contains(own));
            let count = new.map(|own| own.split([',', ' ']).next().unwrap_or_default());
            row.push(count.unwrap_or("-").to_string());
        }
        let what = WHAT.get(fault as usize - 1).copied().unwrap_or_default();
        let what = what.replace('|', "\\|");
        println!("| {fault} | {what} | {} |", row.join(" | "));
    }
    Ok(())
}
