//! Starts Verus on the checker, and on copies of it with a mistake in each

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use color_eyre::eyre::{Context, Result, bail, ensure};

/// One place of the checker, or of what it means, that is made wrong
struct Mistake {
    name: &'static str,
    file: &'static str,
    right: &'static str,
    wrong: &'static str,
    /// What Verus has to complain about: a line of the code or of a condition
    about: &'static str,
}

/// All that Verus reads
const SOURCES: [&str; 7] = [
    "proven.rs",
    "checker.rs",
    "checker/read.rs",
    "checker/numbers.rs",
    "checker/places.rs",
    "checker/why.rs",
    "checker/meaning.rs",
];

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// What Verus says about a copy of the sources, and whether all of it holds
fn verus(sources: &Path) -> Result<(String, bool)> {
    let out = Command::new("verus")
        .args(["--crate-type=lib", "--triggers-mode", "silent"])
        .args(["--num-threads", "1", "--rlimit", "20"])
        .arg(sources.join("proven.rs"))
        .output()
        .wrap_err("could not start verus")?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    let holds = text
        .lines()
        .any(|l| l.starts_with("verification results::") && l.ends_with(" 0 errors"));
    Ok((text, holds && out.status.success()))
}

/// Proves the checker as it is
///
/// # Errors
///
/// When Verus is not there, or something is not proven
pub fn prove() -> Result<()> {
    let start = Instant::now();
    let sources = folder();
    for file in SOURCES {
        let text = std::fs::read_to_string(sources.join(file))?;
        for word in [
            "assume(",
            "admit(",
            "external_body",
            "assume_specification",
            "verifier::external",
        ] {
            ensure!(
                !text.contains(word),
                "{file} takes something for granted: {word}"
            );
        }
    }
    let (text, holds) = verus(&sources)?;
    if !holds {
        bail!("not proven\n{text}");
    }
    let line = text
        .lines()
        .find(|l| l.starts_with("verification results::"));
    println!(
        "{}, {:.0} s",
        line.unwrap_or_default(),
        start.elapsed().as_secs_f64()
    );
    Ok(())
}

/// Plants mistakes, each in a copy of its own, and tells which of them are not found
///
/// # Errors
///
/// When a mistake is not found, or for another reason than its own
pub fn plant(names: &[String]) -> Result<()> {
    let is_asked =
        |m: &&Mistake| names.is_empty() || names.iter().any(|n| m.name.contains(n.as_str()));
    let todo: Vec<&Mistake> = MISTAKES.iter().filter(is_asked).collect();
    let next = AtomicUsize::new(0);
    // Verus takes up to 1 GB for each
    let bad: usize = std::thread::scope(|s| {
        let worker = |number: usize| {
            let (todo, next) = (&todo, &next);
            move || -> Result<usize> {
                let mut bad = 0;
                while let Some(m) = todo.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let said = m.complaint(number)?;
                    if let Some(said) = said {
                        bad += 1;
                        println!("NOT FOUND, or for another reason: {}\n{said}", m.name);
                    } else {
                        println!("found: {}", m.name);
                    }
                }
                Ok(bad)
            }
        };
        let workers = [0, 1, 2].map(|i| s.spawn(worker(i)));
        workers
            .into_iter()
            .map(|w| w.join().expect("a worker does not panic"))
            .sum::<Result<usize>>()
    })?;
    ensure!(bad == 0, "{bad} mistakes were not found");
    println!("{} mistakes, all found", todo.len());
    Ok(())
}

impl Mistake {
    /// What Verus says when it does not find the mistake for the right reason
    fn complaint(&self, worker: usize) -> Result<Option<String>> {
        let to =
            Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/mistakes/{worker}/src"));
        std::fs::create_dir_all(to.join("checker"))?;
        for file in SOURCES {
            std::fs::copy(folder().join(file), to.join(file))?;
        }
        let text = std::fs::read_to_string(folder().join(self.file))?;
        ensure!(
            text.matches(self.right).count() == 1,
            "{}: the place is not there once",
            self.name
        );
        std::fs::write(to.join(self.file), text.replace(self.right, self.wrong))?;
        let (said, holds) = verus(&to)?;
        let is_found =
            !holds && said.contains("verification results::") && said.contains(self.about);
        Ok((!is_found).then_some(said))
    }
}

const MISTAKES: &[Mistake] = &[
    Mistake {
        name: "triangles may be left out of the row",
        file: "checker.rs",
        right: "    has_all(&c.first.row, first.facets.len())?;\n",
        wrong: "",
        about: "is_full_row(row@, a.facets.len() as int)",
    },
    Mistake {
        name: "a missing triangle is not told",
        file: "checker.rs",
        right: "            return Err(No::LeftOut);\n",
        wrong: "",
        about: "is_there[k]",
    },
    Mistake {
        name: "a direction may be longer than it says",
        file: "checker.rs",
        right: "long <= 0 || long * long < x * x + y * y + z * z",
        wrong: "long <= 0",
        about: "assert(shows(",
    },
    Mistake {
        name: "a direction may have no length",
        file: "checker.rs",
        right: "long <= 0 || long * long < x * x",
        wrong: "long * long < x * x",
        about: "assert(shows(",
    },
    Mistake {
        name: "corners are taken for whole steps",
        file: "checker.rs",
        right: "gap as i128 * long + blur",
        wrong: "gap as i128 * long",
        about: ">= gap * long + blur",
    },
    Mistake {
        name: "the third corner is not looked at",
        file: "checker.rs",
        right: "        if c > most {\n            most = c;\n        }\n",
        wrong: "",
        about: "<= most",
    },
    Mistake {
        name: "a half begins one too late",
        file: "checker.rs",
        right: "                    Pair {\n                        second: middle,",
        wrong: "                    Pair {\n                        second: if middle + 1 < now.second_end { middle + 1 } else { middle },",
        about: "two_for_one",
    },
    Mistake {
        name: "the walk may stop early",
        file: "checker.rs",
        right: "    if !open.is_empty() {\n        return Err(No::WrongLength);\n    }\n",
        wrong: "",
        about: "done is Ok",
    },
    Mistake {
        name: "any direction will do",
        file: "checker.rs",
        right: "                    return Err(No::NotParted);\n",
        wrong: "",
        about: "one_less",
    },
    Mistake {
        name: "loose triangles count as out",
        file: "checker.rs",
        right: "            return Err(No::LooseEnd);\n",
        wrong: "",
        about: "goes_on",
    },
    Mistake {
        name: "nobody asks whether a part is closed in",
        file: "checker.rs",
        right: "            return Err(No::Enclosed);\n",
        wrong: "",
        about: "leads_up(*p, (#[trigger] p.facets[k])[0] as int, top as int)",
    },
    Mistake {
        name: "only one part has to be outside of the other",
        file: "checker.rs",
        right: "    leads_out(&second, &c.second.order, other_top)?;\n",
        wrong: "",
        about: "goes_above(second, first, other_top)",
    },
    Mistake {
        name: "a part has to be above itself only",
        file: "checker.rs",
        right: "let top = top_of(&second);",
        wrong: "let top = top_of(&first);",
        about: "goes_above(first, second, top)",
    },
    Mistake {
        name: "the lowest corner is taken for the highest",
        file: "checker.rs",
        right: "        if z > top {",
        wrong: "        if z < top {",
        about: "[2] <= top",
    },
    Mistake {
        name: "parts with a gap may be moved",
        file: "checker.rs",
        right: "            if by[0] != 0 || by[1] != 0 || by[2] != 0 {",
        wrong: "            if by[0] != 0 || by[1] != 0 {",
        about: "is_right_gap",
    },
    Mistake {
        name: "touching parts may be moved farther",
        file: "checker.rs",
        right: "x * x + y * y + z * z > steps * steps",
        wrong: "x * x + y * y > steps * steps",
        about: "a_short_move",
    },
    Mistake {
        name: "the gap is rounded down",
        file: "checker.rs",
        right: "Ok(steps + 1)",
        wrong: "Ok(steps)",
        about: "is_right_gap",
    },
    Mistake {
        name: "negative numbers are rounded up",
        file: "checker.rs",
        right: "Some(-whole - below)",
        wrong: "Some(-whole)",
        about: "is_step_below(x as int, value(bits))",
    },
    Mistake {
        name: "numbers are half as large",
        file: "checker.rs",
        right: "1u64 << (1035 - power)",
        wrong: "1u64 << (1036 - power)",
        about: "steps_down",
    },
    Mistake {
        name: "numbers without a leading one are read as others",
        file: "checker.rs",
        right: "        (tail, 1)",
        wrong: "        (tail, 0)",
        about: "assert(value(bits)",
    },
    Mistake {
        name: "NaN and infinity are numbers",
        file: "checker.rs",
        right: "    if exponent > 1042 {",
        wrong: "    if exponent > 2047 {",
        about: "power - 1035 <= 7",
    },
    Mistake {
        name: "a part may be empty",
        file: "checker.rs",
        right: "    if own_corners == 0 || own_facets == 0 {\n        return Err(No::Empty);\n    }\n",
        wrong: "",
        about: "is_mesh(*mesh)",
    },
    Mistake {
        name: "a triangle may have a corner one beyond the last",
        file: "checker.rs",
        right: "f[2] as usize >= corners",
        wrong: "f[2] as usize > corners",
        about: "< corners",
    },
    Mistake {
        name: "nobody asks whether there are looks left",
        file: "checker.rs",
        right: "                if cost > looks {\n                    return Err(No::TooManyLooks);\n                }\n",
        wrong: "",
        about: "*old(looks) >= (pair.first_end",
    },
    Mistake {
        name: "looks are not counted",
        file: "checker.rs",
        right: "        *looks -= 1;\n",
        wrong: "",
        about: "*looks == *old(looks) - (i - from)",
    },
    Mistake {
        name: "a long list is believed",
        file: "checker/read.rs",
        right: "        if n * size > self.all.len() - self.at {\n            return Err(No::BadCertificate);\n        }\n",
        wrong: "",
        about: "n * size <= final(self).all.len()",
    },
    Mistake {
        name: "one byte less is enough for a number",
        file: "checker/read.rs",
        right: "self.all.len() - self.at < 2",
        wrong: "self.all.len() - self.at < 1",
        about: "self.all[self.at + 1]",
    },
    Mistake {
        name: "corners of ways out may be anywhere",
        file: "checker/read.rs",
        right: "x < -FAR || x > FAR || ",
        wrong: "",
        about: "is_small_move(p)",
    },
    Mistake {
        name: "the claim holds without a way out",
        file: "checker/meaning.rs",
        right: "    &&& forall|p: Place| #[trigger] on_skin(p, a) ==> gets_out(p, b)\n",
        wrong: "",
        about: "skin_between(q, p, b)",
    },
    Mistake {
        name: "surfaces that meet count as apart",
        file: "checker.rs",
        right: "            Ok(1)\n",
        wrong: "            Ok(0)\n",
        about: "0 < gap",
    },
    Mistake {
        name: "a ball may be wider than the move",
        file: "checker/meaning.rs",
        right: "forall|center: Place, radius: real| 2real * radius >= width && radius >= 0real ==>",
        wrong: "forall|center: Place, radius: real| 3real * radius >= width && radius >= 0real ==>",
        about: "only_touch(a, b, width)",
    },
];
