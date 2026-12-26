//! A fault of the program itself, told once and never as one of the model

use std::fmt::Write as _;
use std::fs;
use std::panic::{self, AssertUnwindSafe, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use feruscad_lang::diagnostic::Code;
use feruscad_lang::json::Json;
use sha2::{Digest as _, Sha256};

use crate::show::line;
use crate::{Answer, End};

/// What has to outlive a panic, which takes all values of a command with it
struct Diary {
    /// The last panic, wherever it was. Only the hook knows its place
    panic: Option<Panicked>,
    /// The files that a command began to write
    begun: Vec<Begun>,
}

static DIARY: Mutex<Diary> = Mutex::new(Diary {
    panic: None,
    begun: Vec::new(),
});

fn with_diary<T>(work: impl FnOnce(&mut Diary) -> T) -> T {
    // a panic is what this is for, so one that came in between changes nothing
    work(&mut DIARY.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Where the program failed, and what it said
struct Panicked {
    place: Option<String>,
    message: String,
}

impl Panicked {
    fn of(info: &PanicHookInfo<'_>) -> Self {
        Self {
            place: info.location().map(ToString::to_string),
            message: match info.payload_as_str() {
                Some(text) => text.into(),
                None => "it gave no reason".into(),
            },
        }
    }
}

/// A file as it was before, and as it is going to be
struct Begun {
    path: PathBuf,
    before: Option<SystemTime>,
    hash: [u8; 32],
}

impl Begun {
    /// Whether it got its new contents. One that had them already was not written, and one that was put back neither
    fn is_written(&self) -> bool {
        changed_at(&self.path) != self.before
            && fs::read(&self.path).is_ok_and(|now| hash(&now) == self.hash)
    }
}

fn hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn changed_at(path: &Path) -> Option<SystemTime> {
    path.symlink_metadata().ok()?.modified().ok()
}

/// Notes that a file is about to get these contents, so that a crash can tell whether it did
pub fn will_write(path: &Path, bytes: &[u8]) {
    let begun = Begun {
        path: path.into(),
        before: changed_at(path),
        hash: hash(bytes),
    };
    with_diary(|own| own.begun.push(begun));
}

/// Runs a whole command. If the program fails in it, the answer says so with an exit code of its own
///
/// `files` are what the command was given to work on
pub fn guarded(files: &[PathBuf], json: bool, command: impl FnOnce() -> Answer) -> Answer {
    let usual = panic::take_hook();
    // it would print a line for each thread, before anybody knows which files were written
    panic::set_hook(Box::new(|info| {
        let panicked = Panicked::of(info);
        with_diary(|own| own.panic = Some(panicked));
    }));
    let answer = panic::catch_unwind(AssertUnwindSafe(command));
    panic::set_hook(usual);
    answer.unwrap_or_else(|_| {
        let (panicked, begun) =
            with_diary(|own| (own.panic.take(), std::mem::take(&mut own.begun)));
        let crash = Crash {
            files,
            panicked: panicked.unwrap_or(Panicked {
                place: None,
                message: "it gave no reason".into(),
            }),
            written: begun
                .into_iter()
                .filter(Begun::is_written)
                .map(|own| own.path)
                .collect(),
        };
        Answer {
            text: if json { crash.json() } else { crash.text() },
            end: End::Crashed,
        }
    })
}

/// All that is known about a command that the program did not bring to its end
struct Crash<'a> {
    files: &'a [PathBuf],
    panicked: Panicked,
    written: Vec<PathBuf>,
}

impl Crash<'_> {
    fn message(&self) -> String {
        let Panicked { place, message } = &self.panicked;
        let place = place.as_deref().unwrap_or("an unknown place");
        format!("feruscad itself failed at {place}: {message}")
    }

    fn hint(&self) -> String {
        let names: Vec<String> = self
            .files
            .iter()
            .map(|own| own.display().to_string())
            .collect();
        if names.is_empty() {
            return "this is a mistake in feruscad. Please report it with the command that you ran"
                .into();
        }
        let names = names.join(" and ");
        format!(
            "this is a mistake in feruscad, and says nothing about whether {names} is right. Please report it with what you gave it and the command that you ran"
        )
    }

    fn text(&self) -> String {
        let code = Code::Internal.text();
        let mut out = format!(
            "error[{code}]: {}\n  hint: {}\n",
            self.message(),
            self.hint()
        );
        for path in &self.written {
            let _ = writeln!(out, "wrote {}", path.display());
        }
        out += if self.written.is_empty() {
            "crashed: no files were written\n"
        } else {
            "crashed: only the files above are new, and others beside them can be older. Run the command again before you use any of them\n"
        };
        out
    }

    fn json(&self) -> String {
        let all = |paths: &[PathBuf]| {
            let names = paths.iter().map(|own| own.display().to_string().into());
            Json::List(names.collect())
        };
        let problem = Json::Object(vec![
            ("code", Code::Internal.text().into()),
            ("severity", "error".into()),
            ("message", self.message().into()),
            ("hint", self.hint().into()),
        ]);
        line(vec![
            ("ok", Json::Bool(false)),
            ("crashed", Json::Bool(true)),
            ("files", all(self.files)),
            ("place", Json::text_or_null(self.panicked.place.as_deref())),
            ("problems", Json::List(vec![problem])),
            ("written", all(&self.written)),
        ])
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::thread;

    use serde_json::{Value, json};
    use tempfile::TempDir;

    use super::guarded;
    use crate::file::put;
    use crate::{Answer, End};

    fn done() -> Answer {
        Answer {
            text: "ok\n".into(),
            end: End::Done,
        }
    }

    /// One test, as the hook belongs to the whole program
    #[test]
    fn a_panic_is_told_as_a_fault_of_the_program_with_the_files_that_it_wrote() {
        let model = ["box.fcad".into()];
        let good = guarded(&model, false, done);
        assert_eq!((good.text.as_str(), good.end), ("ok\n", End::Done));

        // in a thread of its own, as a model runs
        let line = line!() + 3;
        let crash = |json| {
            guarded(&model, json, || {
                thread::scope(|scope| scope.spawn(|| panic!("no such corner")).join())
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
        };
        let place = format!("{}:{line}:", file!());
        let told = crash(false);
        assert_eq!((told.end, told.end as u8), (End::Crashed, 3));
        let start = format!("error[internal]: feruscad itself failed at {place}");
        assert!(told.text.starts_with(&start), "{}", told.text);
        for part in [
            ": no such corner\n",
            "says nothing about whether box.fcad is right",
            "\ncrashed: no files were written\n",
        ] {
            assert!(told.text.contains(part), "no {part:?} in {}", told.text);
        }
        assert!(!told.text.contains("refused"), "{}", told.text);

        let told: Value = serde_json::from_str(&crash(true).text).unwrap();
        assert_eq!(
            (
                &told["ok"],
                &told["crashed"],
                &told["files"],
                &told["written"]
            ),
            (
                &json!(false),
                &json!(true),
                &json!(["box.fcad"]),
                &json!([])
            )
        );
        assert!(
            told["place"].as_str().unwrap().starts_with(&place),
            "{told}"
        );
        assert_eq!(told["problems"][0]["code"], "internal");

        // one that is new, one that has its contents already, and one that a failed write left as it was
        let out = TempDir::new().unwrap();
        let [new, same, old] = ["new", "same", "old"].map(|name| out.path().join(name));
        fs::write(&same, "same").unwrap();
        fs::write(&old, "old").unwrap();
        let told = guarded(&model, true, || {
            put(&new, b"new").unwrap();
            super::will_write(&same, b"same");
            super::will_write(&old, b"other");
            panic!("in the middle")
        });
        let told: Value = serde_json::from_str(&told.text).unwrap();
        assert_eq!(told["written"], json!([new.display().to_string()]));
        // and it is forgotten after that
        let told: Value = serde_json::from_str(&crash(true).text).unwrap();
        assert_eq!(told["written"], json!([]));
    }
}
