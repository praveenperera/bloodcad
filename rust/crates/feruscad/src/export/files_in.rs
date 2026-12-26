//! Whether the files in a folder are those of a design

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::report::{FORMAT, LEGACY_FORMAT, MOST_BYTES, PATH, VERSION};
use crate::design::Design;
use crate::fault::{Fault, FaultCode, Result};
use crate::pictures::VIEWER;
use crate::print::{Listed, Reading, State, read_limited};

/// What a folder holds of a design
///
/// The report in the folder and the hidden list of an export are all that this goes by. A copy of a
/// folder that lacks the list has the report alone, and then every file that differs from it counts
/// as changed
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilesIn {
    /// No files at all, no such folder, or nothing but a [preview](crate::Verified::ready_preview)
    /// that nobody changed
    Nothing,
    /// All files of an export of this very design, as they were written, the report last
    OfThis(Vec<PathBuf>),
    /// Files of another design or of another state of this one are there, or some are gone. An
    /// export writes them anew, unless one of them was changed by hand. It is also refused for a
    /// changed file that this design needs and the report does not name, which is not among these
    Stale {
        /// Those files, and never none
        ///
        /// When the report is the one of another design, these are all that it names and nobody
        /// changed. That does not prove that each of them is old: some can be the same in both
        /// designs, or new already where an export was cut off
        files: Vec<PathBuf>,
        /// Files that somebody changed since an export wrote them, which no export replaces. Without
        /// the hidden list these can be files of another export too
        changed: Vec<PathBuf>,
    },
    /// Somebody changed files since an export wrote them, and all others are of this design or of a
    /// [preview](crate::Verified::ready_preview). No export replaces a changed file
    ///
    /// In a copy of a folder without the hidden list this does not prove that somebody changed them:
    /// they can be from another export
    Changed {
        /// Those files, and never none
        files: Vec<PathBuf>,
    },
}

/// What tells whether files belong to a design
#[derive(Deserialize)]
struct RawOrigin {
    format: String,
    version: u64,
    digest: String,
    #[serde(default)]
    is_preview: bool,
    files: Vec<Listed>,
}

impl RawOrigin {
    fn read(path: &Path) -> Result<Self> {
        let refused = |reason: String| Fault::new(FaultCode::BadFile, shown(path), reason);
        let origin = read_limited(path, MOST_BYTES).and_then(|bytes| {
            let found: Self = serde_json::from_slice(&bytes)
                .map_err(|e| refused(format!("it is no report: {e}")))?;
            if !matches!(
                (found.format.as_str(), found.version),
                (FORMAT, 1 | VERSION) | (LEGACY_FORMAT, 1)
            ) {
                let reason = "another program or another version of this one wrote it";
                return Err(refused(reason.into()));
            }
            match found.files.iter().find_map(Listed::stray) {
                Some(stray) => Err(refused(format!(
                    "it names \"{stray}\", which no export writes"
                ))),
                None => Ok(found),
            }
        });
        origin.map_err(|e| e.hint("move the report away and export again, or use another folder"))
    }
}

impl Design {
    /// Compares the files in a folder with the export of this very design
    ///
    /// The report in the folder tells which design the files are of, and one where only a size, the
    /// printer or a requirement is different is another design. The list that each export keeps
    /// there tells files of an export from those that somebody changed. In a copy of a folder that
    /// lacks this list, every file that differs from the report counts as changed. Files that the
    /// report does not name do not count, such as pictures and those of an earlier export.
    /// After a preview, the list tells which earlier files are stale and whether somebody
    /// changed the viewer or report. Spare pictures still do not count
    ///
    /// Refused when nobody can tell: files without a report with [`FaultCode::File`], a broken
    /// report with [`FaultCode::BadFile`], a broken list with [`FaultCode::NotOurs`], an
    /// [`export_anew`](crate::Verified::export_anew) that was cut off with
    /// [`FaultCode::OrderChanged`], and a folder that an export is writing into with
    /// [`FaultCode::Busy`]
    pub fn files_in(&self, folder: &Path) -> Result<FilesIn> {
        let Some(reading) = Reading::of(folder)? else {
            return Ok(FilesIn::Nothing);
        };
        let path = folder.join(PATH);
        let Some(report) = reading.state_of(PATH)? else {
            if reading.is_empty()? {
                return Ok(FilesIn::Nothing);
            }
            let reason = "there are files beside it, but no report, which comes last in an export and says what they are of";
            let fault = Fault::new(FaultCode::File, shown(&path), reason);
            return Err(fault.hint("export the design into this folder, or look into another one"));
        };
        let origin = RawOrigin::read(&path)?;
        if origin.is_preview {
            return beside_preview(folder, &reading, report);
        }
        let is_ours = origin.digest == self.digest().to_string();
        let (mut all, mut stale, mut changed) = (Vec::new(), Vec::new(), Vec::new());
        let others = origin
            .files
            .iter()
            .map(|f| Ok::<_, Fault>((f.path(), reading.state(f)?)));
        for file in others.chain([Ok((PATH, report))]) {
            let (path, state) = file?;
            let path = folder.join(path);
            match state {
                State::Written if is_ours => {}
                State::Written | State::Older => stale.push(path.clone()),
                State::Changed => changed.push(path.clone()),
            }
            all.push(path);
        }
        Ok(match (stale.is_empty(), changed.is_empty()) {
            (true, true) => FilesIn::OfThis(all),
            (true, false) => FilesIn::Changed { files: changed },
            (false, _) => FilesIn::Stale {
                files: stale,
                changed,
            },
        })
    }
}

/// A preview replaces the report of the export before it, so nothing says any more of which design the other files are. None of
/// them may pass for one of this design. The list of the folder still tells which of them somebody changed, and one that is gone
/// is nothing that anybody could print
fn beside_preview(folder: &Path, reading: &Reading<'_>, report: State) -> Result<FilesIn> {
    let (mut stale, mut changed) = (Vec::new(), Vec::new());
    for path in reading
        .required_paths()
        .filter(|path| ![PATH, VIEWER].contains(path))
    {
        match reading.state_of(path)? {
            Some(State::Written | State::Older) => stale.push(folder.join(path)),
            Some(State::Changed) => changed.push(folder.join(path)),
            None => {}
        }
    }
    if reading.state_of(VIEWER)? == Some(State::Changed) {
        changed.push(folder.join(VIEWER));
    }
    if report == State::Changed {
        changed.push(folder.join(PATH));
    }
    if stale.is_empty() && !reading.has_list() {
        // nobody knows what else came from an export
        stale.push(folder.join(PATH));
    }
    Ok(match (stale.is_empty(), changed.is_empty()) {
        (true, true) => FilesIn::Nothing,
        (true, false) => FilesIn::Changed { files: changed },
        (false, _) => FilesIn::Stale {
            files: stale,
            changed,
        },
    })
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}
