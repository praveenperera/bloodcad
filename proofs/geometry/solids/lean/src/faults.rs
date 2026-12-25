//! Mistakes that a proof or a tie has to find, each in a copy of the code or of the proofs

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use color_eyre::Result;
use color_eyre::eyre::{WrapErr, ensure, eyre};

use crate::{Folders, TIES, heard, lean, tie, words_of};

/// What has to find a mistake
#[derive(Clone, Copy)]
enum Finder {
    /// The first or the second test of [`TIES`]
    Tie(usize),
    /// Lean, when it builds this
    Lean(&'static str),
}

struct Fault {
    /// What is wrong
    name: &'static str,
    /// The file, from the folder of the kernel or from the one of the proofs
    file: &'static str,
    finder: Finder,
    /// A text that the file has once
    right: &'static str,
    wrong: &'static str,
    /// What has to be said when it is found, so that nothing else counts as finding it
    says: &'static str,
}

const PIECES: Finder = Finder::Tie(0);
const EDITS: Finder = Finder::Tie(1);

/// The most memory of a test with a mistake in it, in KB
const MEMORY: &str = "4000000";

/// The most time that it computes for, in seconds
const TIME: &str = "300";

const FAULTS: [Fault; 18] = [
    Fault {
        name: "a crossing counts the wrong way for the triangle above it",
        file: "boolean/cross.rs",
        finder: PIECES,
        right: "change -= if self.near[other].leads(h) { c } else { -c };",
        wrong: "change += if self.near[other].leads(h) { c } else { -c };",
        says: "has_even_lines",
    },
    Fault {
        name: "an edge goes on where it should end",
        file: "boolean/seams.rs",
        finder: PIECES,
        right: "let starts = change < 0;",
        wrong: "let starts = change > 0;",
        says: "panicked",
    },
    Fault {
        name: "the ends of a line come before its starts",
        file: "boolean/seams.rs",
        finder: PIECES,
        right: "        b.starts\n            .cmp(&a.starts)",
        wrong: "        a.starts\n            .cmp(&b.starts)",
        says: "has_each_point_once",
    },
    Fault {
        name: "a line starts the same way for both triangles of an edge",
        file: "boolean/seams.rs",
        finder: PIECES,
        right: "Which::First => [trace(own, face, !starts), trace(across, face, starts)],",
        wrong: "Which::First => [trace(own, face, !starts), trace(across, face, !starts)],",
        says: "has_even_lines",
    },
    Fault {
        name: "a corner that cannot be an ear is taken like any other",
        file: "clip.rs",
        finder: PIECES,
        right: "const BLOCKED: f64 = -1.0;",
        wrong: "const BLOCKED: f64 = 1.9;",
        says: "a piece is turned",
    },
    Fault {
        name: "a piece is there twice",
        file: "boolean/seams.rs",
        finder: PIECES,
        right: "clipper.clip(weave, SCANNED)?;",
        wrong: "clipper.clip(weave, SCANNED)?;\n        let last = weave.corners.last().copied();\n        weave.corners.extend(last);",
        says: "too many or too few pieces",
    },
    Fault {
        name: "a hole is left out of its outline",
        file: "clip.rs",
        finder: PIECES,
        right: "                self.bridge(corner, hole);\n",
        wrong: "",
        says: "too many or too few pieces",
    },
    // the number stays the same here, so that only the comparison with the outline can tell
    Fault {
        name: "a piece is there instead of another",
        file: "boolean/seams.rs",
        finder: PIECES,
        right: "clipper.clip(weave, SCANNED)?;",
        wrong: "clipper.clip(weave, SCANNED)?;\n        let last = weave.corners.len() - 1;\n        if n > 3 {\n            weave.corners[last] = weave.corners[last - 1];\n        }",
        says: "pieces miss their outline",
    },
    // and these two cancel each other, so that only the number can tell
    Fault {
        name: "two pieces lie back to back for nothing",
        file: "boolean/seams.rs",
        finder: PIECES,
        right: "clipper.clip(weave, SCANNED)?;",
        wrong: "clipper.clip(weave, SCANNED)?;\n        if let Some(&[a, b, c]) = weave.corners.last() {\n            weave.corners.extend([[a, b, c], [a, c, b]]);\n        }",
        says: "too many or too few pieces",
    },
    Fault {
        name: "a swapped edge gets the neighbors of the other side",
        file: "boolean/clean.rs",
        finder: EDITS,
        right: "        self.link(h, ad);\n        self.link(g, bc);",
        wrong: "        self.link(h, bc);\n        self.link(g, ad);",
        says: "left == right",
    },
    Fault {
        name: "a swapped edge keeps one of its ends",
        file: "boolean/clean.rs",
        finder: EDITS,
        right: "self.set_corner(h1, far);",
        wrong: "self.set_corner(h1, tip);",
        says: "left == right",
    },
    Fault {
        name: "one side stays behind when a point moves",
        file: "boolean/clean/merge.rs",
        finder: EDITS,
        right: "for &k in fan {\n            self.set_corner(k, end);",
        wrong: "for &k in &fan[1..] {\n            self.set_corner(k, end);",
        says: "left == right",
    },
    Fault {
        name: "two surfaces that part keep one point for both",
        file: "boolean/clean/untangle.rs",
        finder: EDITS,
        right: "            self.renumber(b2);\n",
        wrong: "",
        says: "more than one fan",
    },
    Fault {
        name: "an ear may be on the wrong side of the line between its neighbors",
        file: "Proofs/Clip.lean",
        finder: Finder::Lean("Proofs.Clip"),
        right: "(p :: n :: q :: rest) ((p, n, q) :: ts)",
        wrong: "(p :: n :: q :: rest) ((p, q, n) :: ts)",
        says: "breaks pieces_go_around",
    },
    Fault {
        name: "a crossing starts material where it ends it",
        file: "Proofs/Cutting.lean",
        finder: Finder::Lean("Proofs.Cutting"),
        right: "stops (sign * c) (decide (sign * c < 0))).flatten\n\n",
        wrong: "stops (sign * c) (decide (sign * c > 0))).flatten\n\n",
        says: "breaks along_balances",
    },
    Fault {
        name: "both triangles of an edge go on along a line the same way",
        file: "Proofs/Cutting.lean",
        finder: Finder::Lean("Proofs.Cutting"),
        right: "stops (sign * c) (((lead == 1) != starts) == flip)",
        wrong: "stops (sign * c) (starts == flip)",
        says: "breaks net_line",
    },
    Fault {
        name: "sheets come apart along edges with different ends",
        file: "Proofs/Edits.lean",
        finder: Finder::Lean("Proofs.Edits"),
        right: "(end_ : at_ (after a) = at_ (after b)) (apart",
        wrong: "(end_ : True) (apart",
        says: "breaks untangle_closed",
    },
    Fault {
        name: "an edge gets a second one beside it, or no length",
        file: "Proofs/Edits.lean",
        finder: Finder::Lean("Proofs.Edits"),
        right: "(two : at_ h2 ≠ at_ g2) :",
        wrong: "(two : True) :",
        says: "breaks swap_closed",
    },
];

/// A copy of the workspace, where mistakes do no harm
struct Copy {
    rust: PathBuf,
    proofs: PathBuf,
    built: PathBuf,
}

impl Copy {
    /// Takes all files of the workspace that git knows or would know, and what Lean has built
    fn new(folders: &Folders) -> Result<Self> {
        let rust = folders.scratch().join("copy");
        if rust.exists() {
            fs::remove_dir_all(&rust)?;
        }
        let words = [
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ];
        let out = Command::new("git")
            .args(words)
            .current_dir(&folders.rust)
            .output()?;
        ensure!(out.status.success(), "git cannot list the files");
        for name in String::from_utf8(out.stdout)?.split_terminator('\0') {
            let from = folders.rust.join(name);
            // a file that was deleted and not committed is still listed
            if from.is_file() {
                copy_file(&from, &rust.join(name))?;
            }
        }
        let proofs = rust.join(folders.proofs.strip_prefix(&folders.rust)?);
        copy_folder(&folders.proofs.join(".lake"), &proofs.join(".lake"))?;
        Ok(Self {
            rust,
            proofs,
            built: folders.scratch().join("built"),
        })
    }

    /// Whether nothing is wrong, and all that was said
    fn look(&self, finder: Finder) -> Result<(bool, String)> {
        match finder {
            Finder::Lean(part) => {
                let (is_good, said) = lean::lake(&self.proofs, &["build", part])?;
                let broken = lean::broken(&self.proofs, &said);
                Ok((is_good, format!("{said}\n{broken}")))
            }
            Finder::Tie(which) => {
                let words = words_of(TIES[which]);
                let cargo = |program: &str| {
                    let mut cargo = Command::new(program);
                    cargo
                        .current_dir(&self.rust)
                        .env("CARGO_TARGET_DIR", &self.built)
                        .env("CARGO_PROFILE_DEV_DEBUG", "0");
                    cargo
                };
                let mut build = cargo("cargo");
                let (is_built, said) = heard(build.args(&words[..4]).arg("--no-run"))?;
                ensure!(is_built, "the copy cannot be built:\n{said}");
                // a surface that a mistake opened can lead a walk around a point in circles, so the
                // test gets no more than this. The compiler needs more memory, and has done its part
                let limits = "ulimit -v $0 && ulimit -t $1 && shift && exec cargo \"$@\"";
                let mut run = cargo("sh");
                tie(
                    run.args(["-c", limits, MEMORY, TIME]).args(words),
                    &self.rust,
                )
            }
        }
    }

    /// Fails when nothing finds a mistake
    fn plant(&self, fault: &Fault) -> Result<()> {
        let file = match fault.finder {
            Finder::Lean(_) => self.proofs.join(fault.file),
            Finder::Tie(_) => self.rust.join("crates/kernel/src").join(fault.file),
        };
        let text = fs::read_to_string(&file).wrap_err_with(|| fault.file.to_owned())?;
        let times = text.matches(fault.right).count();
        ensure!(
            times == 1,
            "{} has `{}` {times} times, so the mistake has no place",
            fault.file,
            fault.right
        );
        fs::write(&file, text.replacen(fault.right, fault.wrong, 1))?;
        let looked = self.look(fault.finder);
        fs::write(&file, text)?;
        let (is_good, said) = looked?;
        ensure!(!is_good, "nothing found it");
        ensure!(
            said.contains(fault.says),
            "it was found for another reason than `{}`:\n{said}",
            fault.says
        );
        Ok(())
    }
}

fn copy_file(from: &Path, to: &Path) -> Result<()> {
    let folder = to
        .parent()
        .ok_or_else(|| eyre!("{} is no file", to.display()))?;
    fs::create_dir_all(folder)?;
    fs::copy(from, to)?;
    Ok(())
}

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    for entry in fs::read_dir(from).wrap_err("`lean` has to run first")? {
        let entry = entry?;
        let to = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &to)?;
        } else {
            copy_file(&entry.path(), &to)?;
        }
    }
    Ok(())
}

/// Plants every mistake with `word` in its name
pub(crate) fn run(folders: &Folders, word: &str) -> Result<()> {
    let wanted = |f: &&Fault| f.name.contains(word) || f.file.contains(word);
    let faults: Vec<&Fault> = FAULTS.iter().filter(wanted).collect();
    ensure!(!faults.is_empty(), "no mistake has `{word}` in its name");
    let copy = Copy::new(folders)?;
    // what fails anyway finds nothing
    for finder in [PIECES, EDITS, Finder::Lean("Proofs")] {
        let (is_good, said) = copy.look(finder)?;
        ensure!(is_good, "something fails without a mistake:\n{said}");
    }
    let mut missed = 0;
    for fault in &faults {
        let start = Instant::now();
        match copy.plant(fault) {
            Ok(()) => println!("found: {} ({} s)", fault.name, start.elapsed().as_secs()),
            Err(e) => {
                missed += 1;
                println!("MISSED: {}: {e}", fault.name);
            }
        }
    }
    let count = faults.len();
    ensure!(missed == 0, "{missed} of {count} mistakes were not found");
    println!("all {count} mistakes were found");
    Ok(())
}
