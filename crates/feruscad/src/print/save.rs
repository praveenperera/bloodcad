//! Writing files into a folder without losing anything in it

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use feruscad_files::MOST_BYTES;
use serde::{Deserialize, Serialize};

use super::disk::{
    AtPath, Disk, Host, Stopped, There, hash, no_file, read_limited, shown, there, why,
};
use super::file::{File, is_plain_path};
use super::held::{self, Held};
use crate::fault::{Fault, FaultCode, Result};
use crate::json::pretty;
use crate::text::cut;

/// Lists the files that an export wrote into a folder, with the SHA-256 hashes of their contents
pub(crate) const RECORD: &str = ".print-files.json";

/// The most bytes in the list
const MOST_RECORD: usize = 4_000_000;

/// Holds new files until all of them are complete, and copies of the ones that they replace
pub(super) const STAGING: &str = ".print-staging";

/// A folder in the staging folder, which is there before all else and says that an export made it.
/// Earlier versions made a file
pub(super) const MARK: &str = "made-by-print";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Record {
    version: u64,
    /// An export replaces the files of another design, and has not come to its end. Until one does,
    /// files of both can be here
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    is_mixed: bool,
    files: Vec<Entry>,
}

/// While a run replaces a file, both the old and the new hash count as written by an export
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    path: String,
    sha256: Vec<String>,
    /// Nothing needs it, so it stops no export
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    is_spare: bool,
}

/// What writing into a folder did, with paths inside of it
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Saved {
    /// Files that are new or have new contents
    pub written: Vec<String>,
    /// Files that already had the right contents
    pub unchanged: Vec<String>,
    /// Files of an earlier run that this one no longer has. They stay in the folder
    ///
    /// With [`Leftovers::Remove`] these are the ones that somebody changed. They belong to the layout
    /// before, so the numbers of parts in them do not fit the new order
    pub leftover: Vec<String>,
    /// Those of `leftover` that would have been taken away if nobody had changed them. With
    /// [`Leftovers::Keep`] there are none, as nobody looks at files that stay anyway
    pub edited: Vec<String>,
    /// Files of an earlier run that this one no longer has and took away, with
    /// [`Leftovers::Remove`] or [`Leftovers::RemovePlates`]
    pub removed: Vec<String>,
    /// Files that nothing needs and that could not be written or taken away, as [`File::spare`]
    /// allows
    pub skipped: Vec<Skipped>,
}

/// A file that nothing needs, and why it was not written
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Skipped {
    /// Its path inside of the folder. What was there before still is, unless [`Saved::removed`]
    /// names it
    pub path: String,
    /// What was in the way
    pub reason: String,
}

/// What happens to files of an earlier run that the new one no longer has
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leftovers {
    /// They stay
    #[default]
    Keep,
    /// Those that nobody changed since are taken away. A changed one stays, since it may be
    /// somebody's work, and [`Saved::leftover`] names it
    Remove,
    /// Files and pictures of plates that are no longer there are taken away in the same way, and all
    /// others stay
    RemovePlates,
}

impl Leftovers {
    /// Whether a file that is no longer made goes away
    fn takes(self, path: &str) -> bool {
        match self {
            Self::Keep => false,
            Self::Remove => true,
            Self::RemovePlates => {
                let file = path.strip_suffix(".3mf");
                let picture = path
                    .strip_prefix("pictures/")
                    .and_then(|name| name.strip_suffix(".png"));
                let number = file
                    .or(picture)
                    .and_then(|name| name.strip_prefix("plate-"));
                number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            }
        }
    }
}

/// Why a file that nothing needs is not replaced
const STAYS: &str =
    "the one that is there is not as an export left it, so it stays and may show something else";

/// A file that gets new contents
struct Change<'a> {
    file: &'a File,
    /// Its place among the files, which names its copies in the staging folder
    number: usize,
    is_there: bool,
}

/// What a folder will get. Whoever has one knows that nothing in the folder forbids it
struct Plan<'a> {
    record: Record,
    changes: Vec<Change<'a>>,
    /// The list of files while they are replaced
    during: Record,
    /// The one after that
    after: Record,
    saved: Saved,
}

/// Writes all files into a folder, or none when one of them fails
///
/// A file that changed since an export wrote it may be somebody's work, such as a project saved by
/// a slicer. This is refused with [`FaultCode::NotOurs`] before anything is written, and so is a
/// file that no export ever wrote. Only a [spare](File::spare) file stays out alone. While another
/// export writes into the folder, it is refused with [`FaultCode::Busy`]. A disk that knows no locks,
/// such as some network drives, cannot tell that, and on Windows neither can another account
///
/// A program that is killed at any moment leaves only complete files, and the next run goes on from
/// there. That does not cover a loss of power or a crash of the system: nothing waits until the disk
/// has written the files, so some can be empty, or old beside newer ones
pub fn save(folder: &Path, files: &[File], leftovers: Leftovers) -> Result<Saved> {
    save_on(&Host, folder, files, leftovers)
}

pub(super) fn save_on(
    disk: &impl Disk,
    folder: &Path,
    files: &[File],
    leftovers: Leftovers,
) -> Result<Saved> {
    Lock::on(disk, folder)?.save(files, leftovers)
}

/// A folder that no other export can write into
///
/// What an earlier export left there can be read while this is held, and still is there when the
/// new files are written
pub(crate) struct Lock<'a, D: Disk = Host> {
    disk: &'a D,
    folder: PathBuf,
    _held: Held,
}

/// What somebody made of a file of an export
pub(crate) struct ChangedFile {
    pub(crate) sha256: String,
    pub(crate) bytes: Vec<u8>,
}

impl<'a> Lock<'a> {
    /// Locks a folder, and makes it if it is not there
    pub(crate) fn of(folder: &Path) -> Result<Self> {
        Lock::on(&Host, folder)
    }
}

impl<'a, D: Disk> Lock<'a, D> {
    /// The same on another disk
    pub(super) fn on(disk: &'a D, folder: &Path) -> Result<Self> {
        let opened = disk.make_dirs(folder).and_then(|()| held::open(folder));
        let what = "could not write into it, so no file was changed";
        let file = opened.map_err(|e| no_file(folder, what, &e))?;
        let Some(held) = Held::alone(file) else {
            let reason = "another export is writing into this folder now, so nothing was replaced. Export again when it is done";
            return Err(Fault::new(FaultCode::Busy, shown(folder), reason));
        };
        Ok(Self {
            disk,
            folder: folder.into(),
            _held: held,
        })
    }

    /// Whether the folder takes these files, without writing any
    pub(crate) fn check(&self, files: &[File], leftovers: Leftovers) -> Result<()> {
        Plan::new(&self.folder, files, leftovers).map(drop)
    }

    /// A file that an export wrote here and somebody changed since, with its hash
    pub(crate) fn changed(&self, path: &str) -> Result<Option<ChangedFile>> {
        let record = Record::read(&self.folder)?;
        let there = self.folder.join(path);
        let Some(now) = current(&self.folder, path)? else {
            return Ok(None);
        };
        if record.has(path, &now) || !record.files.iter().any(|e| e.path == path) {
            return Ok(None);
        }
        let bytes = read_limited(&there, MOST_BYTES)?;
        let sha256 = hash(&bytes);
        Ok(Some(ChangedFile { sha256, bytes }))
    }

    /// Writes the files into the folder, or none of them when one is refused
    ///
    /// Where the disk fails, the files that nothing needs may be what it has no room for, so the
    /// others get a second try without them
    pub(crate) fn save(self, files: &[File], leftovers: Leftovers) -> Result<Saved> {
        let first = match self.save_all(files, leftovers) {
            Err(e) if e.is_of_disk() && files.iter().any(File::is_spare) => e,
            made => return made.map_err(|e| e.fault(&self.folder)),
        };
        let needed: Vec<File> = files.iter().filter(|f| !f.is_spare()).cloned().collect();
        match self.save_all(&needed, leftovers) {
            Ok(saved) => Ok(first.made_good(saved, files)),
            Err(second) => Err(second.after(first.changed).fault(&self.folder)),
        }
    }

    fn save_all(
        &self,
        files: &[File],
        leftovers: Leftovers,
    ) -> std::result::Result<Saved, Unsaved> {
        let plan = Plan::new(&self.folder, files, leftovers).map_err(Unsaved::refused)?;
        let stuck = plan.write(self.disk, &self.folder)?;
        let mut saved = plan.saved;
        let is_stuck = |path: &String| stuck.iter().any(|s| s.path == *path);
        saved.removed.retain(|path| !is_stuck(path));
        saved.skipped.extend(stuck);
        Ok(saved)
    }
}

impl<'a> Plan<'a> {
    /// Finds every reason not to write into a folder, before anything in it changes
    fn new(folder: &Path, files: &'a [File], leftovers: Leftovers) -> Result<Self> {
        let record = Record::read(folder)?;
        check_staging(&folder.join(STAGING), !record.files.is_empty())?;
        if record.is_mixed && leftovers != Leftovers::Remove {
            return Err(mixed(folder));
        }
        let mut saved = Saved::default();
        let mut changes = Vec::new();
        let (mut during, mut after) = (Record::new(), Record::new());
        during.is_mixed = leftovers == Leftovers::Remove && !record.files.is_empty();
        let known: HashMap<&str, &Entry> =
            record.files.iter().map(|e| (e.path.as_str(), e)).collect();
        let mut paths = HashSet::new();
        for (number, file) in files.iter().enumerate() {
            let path = file.path();
            if !paths.insert(path) {
                return Err(Fault::new(FaultCode::BadName, path, "it is there twice"));
            }
            let new = hash(file.bytes());
            let entry = known.get(path).copied();
            let old = current(folder, path).and_then(|old| {
                let other = old.as_ref().filter(|now| **now != new);
                if let Some(now) = other.filter(|now| !file.may_replace(now)) {
                    check_ours(&folder.join(path), now, entry)?;
                }
                Ok(old)
            });
            let old = match old {
                Err(e) if file.is_spare() => {
                    saved.skipped.push(Skipped {
                        path: path.into(),
                        reason: match e.code {
                            FaultCode::NotOurs => STAYS.into(),
                            _ => e.reason.clone(),
                        },
                    });
                    for list in [&mut during, &mut after] {
                        list.files.extend(entry.cloned());
                    }
                    continue;
                }
                old => old?,
            };
            let mut hashes = vec![new.clone()];
            if old.as_ref() == Some(&new) {
                saved.unchanged.push(path.into());
            } else {
                let is_there = old.is_some();
                // one of somebody never counts as ours, also when this run is cut off
                hashes.extend(old.filter(|old| !file.may_replace(old)));
                saved.written.push(path.into());
                changes.push(Change {
                    file,
                    number,
                    is_there,
                });
            }
            if file.is_kept() {
                continue;
            }
            during.push(file, hashes);
            after.push(file, vec![new]);
        }
        // in place before all others, and back after them
        changes.sort_by_key(|c: &Change<'_>| !c.file.guards());
        for e in record
            .files
            .iter()
            .filter(|e| !paths.contains(e.path.as_str()))
        {
            during.files.push(e.clone());
            if leftovers.takes(&e.path) {
                match current(folder, &e.path) {
                    Ok(None) => continue,
                    Ok(Some(now)) if e.sha256.contains(&now) => {
                        saved.removed.push(e.path.clone());
                        continue;
                    }
                    Ok(Some(_)) => saved.edited.push(e.path.clone()),
                    Err(fault) if e.is_spare => {
                        saved.skipped.push(stays(&e.path, &fault.reason));
                        after.files.push(e.clone());
                        continue;
                    }
                    Err(fault) => return Err(fault),
                }
            }
            saved.leftover.push(e.path.clone());
            after.files.push(e.clone());
        }
        Ok(Self {
            changes,
            during,
            after,
            saved,
            record,
        })
    }

    /// Gives the files that nothing needs and that could not be taken away
    fn write(&self, disk: &impl Disk, folder: &Path) -> std::result::Result<Vec<Skipped>, Unsaved> {
        let staging = folder.join(STAGING);
        // what a run left that was cut off, when each file outside was already a complete old or
        // new one
        if staging.exists() {
            remove_staging(disk, &staging).map_err(Unsaved::unchanged)?;
        }
        let outcome = self.staged(disk, folder).map_err(Unsaved::unchanged);
        let outcome = outcome.and_then(|()| self.replace(disk, folder));
        // a failure leaves copies behind, which the next run removes
        let _ = remove_staging(disk, &staging);
        outcome
    }

    /// Does everything that takes long or may run out of space, without touching a file of the user
    fn staged(&self, disk: &impl Disk, folder: &Path) -> std::result::Result<(), Stopped> {
        // a folder is there in one step, while a file is there before it is whole
        let mark = folder.join(STAGING).join(MARK);
        disk.make_dirs(&mark).at(&mark)?;
        for c in &self.changes {
            let path = folder.join(c.file.path());
            if let Some(inner) = path.parent() {
                disk.make_dirs(inner).at(inner)?;
            }
            let new = c.new_copy(folder);
            disk.write(&new, c.file.bytes()).at(&new)?;
            if c.is_there {
                let old = c.old_copy(folder);
                disk.copy(&path, &old).at(&old)?;
            }
        }
        self.during.write(disk, folder)
    }

    fn replace(
        &self,
        disk: &impl Disk,
        folder: &Path,
    ) -> std::result::Result<Vec<Skipped>, Unsaved> {
        self.move_all(disk, folder)?;
        let mut changed = Changed::default();
        for path in &self.saved.written {
            let is_there = self
                .changes
                .iter()
                .find(|c| c.file.path() == path)
                .is_some_and(|c| c.is_there);
            changed.record(path.clone(), Effect::written(is_there));
        }
        let mut stuck = Vec::new();
        let mut after = Cow::Borrowed(&self.after);
        // the list still has them here, so a run that stops now leaves nothing that a later one
        // takes for foreign
        for gone in &self.saved.removed {
            let path = folder.join(gone);
            let Err(e) = disk.remove(&path).at(&path) else {
                changed.record(gone.clone(), Effect::Removed);
                continue;
            };
            let entry = self.record.files.iter().find(|e| e.path == *gone);
            if let Some(entry) = entry.filter(|e| e.is_spare) {
                stuck.push(stays(
                    gone,
                    &format!("it could not be removed: {}", why(&e.error)),
                ));
                after.to_mut().files.push(entry.clone());
                continue;
            }
            let why = Failure::NotRemoved(e);
            return Err(Unsaved { why, changed });
        }
        // where this fails, the list from before the moves still counts the new files as written here
        match after.write(disk, folder) {
            Ok(()) => Ok(stuck),
            Err(e) => Err(Unsaved {
                why: Failure::NotListed(e),
                changed,
            }),
        }
    }

    /// Moves the new files into place, and the old ones back if a move fails
    fn move_all(&self, disk: &impl Disk, folder: &Path) -> std::result::Result<(), Unsaved> {
        for (i, c) in self.changes.iter().enumerate() {
            let path = folder.join(c.file.path());
            let Err(first) = disk.rename(&c.new_copy(folder), &path).at(&path) else {
                continue;
            };
            let Err(stuck) = put_back(&self.changes[..i], disk, folder) else {
                let listed = self.record.write(disk, folder);
                return Err(Unsaved::unchanged(listed.err().unwrap_or(first)));
            };
            return Err(Unsaved {
                why: Failure::NotPutBack {
                    first: first.error,
                    stuck: stuck.first,
                },
                changed: Changed { files: stuck.paths },
            });
        }
        Ok(())
    }
}

/// Puts the old files back, the last one first. A file that guards the others stays new when one of
/// them does
fn put_back(
    done: &[Change<'_>],
    disk: &impl Disk,
    folder: &Path,
) -> std::result::Result<(), Stuck> {
    let mut stuck: Option<Stuck> = None;
    for c in done.iter().rev() {
        let path = folder.join(c.file.path());
        if let Some(stuck) = stuck.as_mut().filter(|_| c.file.guards()) {
            stuck
                .paths
                .push((c.file.path().into(), Effect::written(c.is_there)));
            continue;
        }
        let back = if c.is_there {
            disk.rename(&c.old_copy(folder), &path)
        } else {
            disk.remove(&path)
        };
        if let Err(first) = back.at(&path) {
            let stuck = stuck.get_or_insert_with(|| Stuck {
                first,
                paths: Vec::new(),
            });
            stuck
                .paths
                .push((c.file.path().into(), Effect::written(c.is_there)));
        }
    }
    stuck.map_or(Ok(()), Err)
}

/// Files that stay new although they should be the old ones again
struct Stuck {
    /// Why the first of them did not go back
    first: Stopped,
    /// All of them, that one first, with whether each existed before
    paths: Vec<(String, Effect)>,
}

/// How a try left a file that is no longer as it was before that try
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Effect {
    /// It was not there before, and now it has the new version
    Created,
    /// It was there before, and now it has the new version
    Replaced,
    /// It was there before, and now it is gone
    Removed,
}

impl Effect {
    fn written(was_there: bool) -> Self {
        if was_there {
            Self::Replaced
        } else {
            Self::Created
        }
    }
}

/// What of a folder is not as it was before, by paths inside of it
#[derive(Debug, Default)]
struct Changed {
    files: Vec<(String, Effect)>,
}

impl Changed {
    /// Applies one more change to a path, reconciling it with any earlier change from this export
    fn record(&mut self, path: String, effect: Effect) {
        let Some(pos) = self.files.iter().position(|(p, _)| *p == path) else {
            self.files.push((path, effect));
            return;
        };
        match (self.files[pos].1, effect) {
            // created on try 1 and deleted on try 2 leaves the folder as it began
            (Effect::Created, Effect::Removed) => {
                self.files.remove(pos);
            }
            (Effect::Created, Effect::Replaced) => {}
            (Effect::Removed, Effect::Created) => self.files[pos].1 = Effect::Replaced,
            (_, next) => self.files[pos].1 = next,
        }
    }

    /// Reconciles `later` on top of the changes already in `self`
    fn then(mut self, later: Self) -> Self {
        for (path, effect) in later.files {
            self.record(path, effect);
        }
        self
    }

    fn is_written(&self, path: &str) -> bool {
        self.files
            .iter()
            .any(|(p, e)| p == path && matches!(e, Effect::Created | Effect::Replaced))
    }

    fn written(&self) -> Vec<&str> {
        self.files
            .iter()
            .filter(|(_, e)| matches!(e, Effect::Created | Effect::Replaced))
            .map(|(p, _)| p.as_str())
            .collect()
    }

    fn removed(&self) -> Vec<&str> {
        self.files
            .iter()
            .filter(|(_, e)| *e == Effect::Removed)
            .map(|(p, _)| p.as_str())
            .collect()
    }
}

/// Why files could not be saved
#[derive(Debug)]
enum Failure {
    /// Something in the folder forbids it, so this try changed nothing
    Refused(Fault),
    /// The system refused a step, and everything is as it was before this try
    Unchanged(Stopped),
    /// The system refused to move a new file into place, and then to put an old one back
    NotPutBack {
        first: std::io::Error,
        stuck: Stopped,
    },
    /// All new files are there, and one that should be gone is too
    NotRemoved(Stopped),
    /// All files are as they should be, and only their list is not
    NotListed(Stopped),
}

/// A save that did not come to its end
///
/// It has every change that it leaves behind, also those of a try before. What a person reads about
/// changes comes from them alone, in `fault`
#[derive(Debug)]
struct Unsaved {
    why: Failure,
    changed: Changed,
}

impl Unsaved {
    fn refused(fault: Fault) -> Self {
        Self {
            why: Failure::Refused(fault),
            changed: Changed::default(),
        }
    }

    fn unchanged(stopped: Stopped) -> Self {
        Self {
            why: Failure::Unchanged(stopped),
            changed: Changed::default(),
        }
    }

    /// Whether the system refused something, which other files may not run into
    fn is_of_disk(&self) -> bool {
        match &self.why {
            Failure::Refused(fault) => fault.code == FaultCode::File,
            Failure::Unchanged(_)
            | Failure::NotPutBack { .. }
            | Failure::NotRemoved(_)
            | Failure::NotListed(_) => true,
        }
    }

    /// The same after a try that left these changes
    fn after(self, before: Changed) -> Self {
        Self {
            why: self.why,
            changed: before.then(self.changed),
        }
    }

    /// What this try and a second one without the spare ones of the `files` did together
    fn made_good(self, second: Saved, files: &[File]) -> Saved {
        let reason = self.cause();
        let mut net = self.changed;
        for path in &second.written {
            net.record(path.clone(), Effect::Replaced);
        }
        for path in &second.removed {
            net.record(path.clone(), Effect::Removed);
        }
        let is_new = |path: &String| net.is_written(path);
        let paths = files.iter().map(|f| f.path().to_owned());
        let spare = files.iter().filter(|f| f.is_spare()).map(|f| f.path());
        let skipped = spare
            .clone()
            .filter(|path| !net.is_written(path))
            .map(|path| Skipped {
                path: path.into(),
                reason: reason.clone(),
            });
        // an old one may still be there, and it is no leftover of a part that is gone
        let needed = |all: &[String]| -> Vec<String> {
            let is_spare = |path: &String| spare.clone().any(|own| own == path);
            all.iter().filter(|path| !is_spare(path)).cloned().collect()
        };
        Saved {
            written: paths.filter(is_new).collect(),
            unchanged: second
                .unchanged
                .iter()
                .filter(|path| !is_new(path))
                .cloned()
                .collect(),
            leftover: needed(&second.leftover),
            edited: needed(&second.edited),
            removed: net.removed().into_iter().map(str::to_owned).collect(),
            // what the second try says of a spare one is about the old one
            skipped: second
                .skipped
                .iter()
                .filter(|s| !spare.clone().any(|own| own == s.path))
                .cloned()
                .chain(skipped)
                .collect(),
        }
    }

    /// What was in the way, without a word about changes
    fn cause(&self) -> String {
        match &self.why {
            Failure::Refused(fault) => fault.to_string(),
            Failure::NotPutBack { first, .. } => format!("the disk failed: {}", why(first)),
            Failure::Unchanged(e) | Failure::NotRemoved(e) | Failure::NotListed(e) => {
                format!("the disk failed at {}: {}", shown(&e.path), why(&e.error))
            }
        }
    }

    /// The same for a person, who has to know which files are not as they were
    fn fault(self, folder: &Path) -> Fault {
        let Self {
            why: failure,
            changed,
        } = self;
        let all = |paths: &[&str]| {
            let paths = paths.iter().map(|path| shown(&folder.join(path)));
            paths.collect::<Vec<_>>().join(", ")
        };
        let written = changed.written();
        let removed = changed.removed();
        let mut left = Vec::new();
        if !written.is_empty() {
            left.push(format!("these have the new version: {}", all(&written)));
        }
        if !removed.is_empty() {
            left.push(format!("these are gone: {}", all(&removed)));
        }
        let left = left.join(", and ");
        let told = if left.is_empty() {
            String::new()
        } else {
            format!(" Of all files, {left}.")
        };
        let of = |path: &Path, reason: String| Fault::new(FaultCode::File, shown(path), reason);
        match failure {
            Failure::Refused(fault) if left.is_empty() => fault,
            Failure::Refused(fault) => {
                let reason = format!(
                    "a try to write all files failed, and what it changed could not be put back: {left}. The next try changed nothing more: {}",
                    fault.reason
                );
                Fault::new(fault.code, fault.subject.clone(), reason)
            }
            Failure::Unchanged(e) if left.is_empty() => no_file(
                &e.path,
                "could not write it, so no file was changed",
                &e.error,
            ),
            Failure::Unchanged(e) => {
                let reason = format!(
                    "could not write it: {}. A try before this one changed files that could not be put back: {left}. Run again",
                    why(&e.error)
                );
                of(&e.path, reason)
            }
            Failure::NotPutBack { first, stuck } => {
                let reason = format!(
                    "another file failed ({}), and this one could not be put back ({}).{told} Run again",
                    why(&first),
                    why(&stuck.error)
                );
                of(&stuck.path, reason)
            }
            Failure::NotRemoved(e) => {
                let reason = format!(
                    "the new files are there, but this old one could not be removed: {}.{told} Run again",
                    why(&e.error)
                );
                of(&e.path, reason)
            }
            Failure::NotListed(e) => {
                let reason = format!(
                    "every file was written, but not the list of them: {}.{told} Run again",
                    why(&e.error)
                );
                of(&e.path, reason)
            }
        }
    }
}

/// An old file that nothing needs, and that is still there though it should be gone
fn stays(path: &str, why: &str) -> Skipped {
    Skipped {
        path: path.into(),
        reason: format!("it is of an earlier export and stays: {why}"),
    }
}

/// Why nothing but an export of everything may write into a folder
pub(super) fn mixed(folder: &Path) -> Fault {
    let reason = "an export that replaces all files was cut off here, so files of two designs can be in it. OrcaSlicer could give a part the settings of another one after a reload";
    let hint = "export anew once more, which replaces all of them that nobody changed by hand";
    Fault::new(FaultCode::OrderChanged, shown(folder), reason).hint(hint)
}

impl Change<'_> {
    fn new_copy(&self, folder: &Path) -> PathBuf {
        folder.join(STAGING).join(format!("new-{}", self.number))
    }

    fn old_copy(&self, folder: &Path) -> PathBuf {
        folder.join(STAGING).join(format!("old-{}", self.number))
    }
}

fn check_ours(path: &Path, now: &String, known: Option<&Entry>) -> Result<()> {
    let reason = match known {
        Some(e) if e.sha256.contains(now) => return Ok(()),
        Some(_) => {
            "it changed since it was written, and may be a project that you tuned. Nothing was replaced. Save yours under another name, or write to another folder"
        }
        None => {
            "something else wrote it. Nothing was replaced. Move it away, or write to another folder"
        }
    };
    Err(Fault::new(FaultCode::NotOurs, shown(path), reason))
}

/// The hash of the file that is there now
fn current(folder: &Path, path: &str) -> Result<Option<String>> {
    let path = folder.join(path);
    match there(&path)? {
        There::Nothing => Ok(None),
        There::File(now) => Ok(Some(now)),
        There::Other => {
            let reason = "it is a folder or a link, so it was not replaced";
            Err(Fault::new(FaultCode::NotOurs, shown(&path), reason))
        }
    }
}

impl Record {
    fn new() -> Self {
        Self {
            version: 1,
            is_mixed: false,
            files: Vec::new(),
        }
    }

    fn push(&mut self, file: &File, sha256: Vec<String>) {
        self.files.push(Entry {
            path: file.path().into(),
            sha256,
            is_spare: file.is_spare(),
        });
    }

    pub(super) fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub(super) fn required_paths(&self) -> impl Iterator<Item = &str> {
        self.files
            .iter()
            .filter(|e| !e.is_spare)
            .map(|e| e.path.as_str())
    }

    /// Whether an export was cut off that leaves files of two designs
    pub(super) fn is_mixed(&self) -> bool {
        self.is_mixed
    }

    /// Whether an export wrote a file with this hash
    pub(super) fn has(&self, path: &str, sha256: &String) -> bool {
        let mut of_path = self.files.iter().filter(|e| e.path == path);
        of_path.any(|e| e.sha256.contains(sha256))
    }

    pub(super) fn read(folder: &Path) -> Result<Self> {
        let path = folder.join(RECORD);
        let elsewhere = |fault: Fault| fault.hint("use another folder");
        let refused = |reason: String| {
            let fault = Fault::new(FaultCode::NotOurs, shown(&path), reason);
            Err(elsewhere(fault))
        };
        let there = path.try_exists();
        if !there.map_err(|e| no_file(&path, "could not read it", &e))? {
            return Ok(Self::new());
        }
        let bytes = read_limited(&path, MOST_RECORD).map_err(elsewhere)?;
        let Ok(record) = serde_json::from_slice::<Self>(&bytes) else {
            return refused("it is broken, so it cannot tell which files are ours".into());
        };
        if record.version != 1 {
            return refused("a newer version wrote it".into());
        }
        // an export can remove what is in this list, so a path that leads out of the folder must
        // not get into it
        match record.files.iter().find(|e| !is_plain_path(&e.path)) {
            Some(stray) => refused(format!(
                "it names \"{}\", which this program never writes",
                cut(&stray.path)
            )),
            None => Ok(record),
        }
    }

    /// Replaces the list in one step. The staging folder has to be there
    fn write(&self, disk: &impl Disk, folder: &Path) -> std::result::Result<(), Stopped> {
        let path = folder.join(RECORD);
        let text = pretty(self).map_err(Into::into).at(&path)?;
        let new = folder.join(STAGING).join(NEXT_RECORD);
        disk.write(&new, text.as_bytes()).at(&new)?;
        disk.rename(&new, &path).at(&path)
    }
}

/// The next list while it is written, by a name that only the staging folder has
const NEXT_RECORD: &str = "new-record";

/// Refuses a staging folder that somebody else made
///
/// An earlier version could be cut off when its mark was gone already and only some copies were
/// left. Beside a list of files that it wrote, those can only be its own
fn check_staging(path: &Path, is_recorded: bool) -> Result<()> {
    let is_ours = || -> std::io::Result<bool> {
        match fs::symlink_metadata(path) {
            Ok(found) if !found.is_dir() => return Ok(false),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(true),
            found => found?,
        };
        let there = fs::read_dir(path)?.collect::<std::io::Result<Vec<_>>>()?;
        let is_marked = there.iter().any(|e| e.file_name() == MARK);
        Ok(there.is_empty() || is_marked || is_recorded && there.iter().all(is_copy))
    };
    if is_ours().map_err(|e| no_file(path, "could not read it", &e))? {
        return Ok(());
    }
    let reason = "it has files that this program did not put there. Nothing was replaced. Look at them, move the folder away, or write to another one";
    Err(Fault::new(FaultCode::NotOurs, shown(path), reason))
}

/// Whether it has the name of a copy that an export makes
fn is_copy(e: &fs::DirEntry) -> bool {
    let name = e.file_name();
    let name = name.to_string_lossy();
    let number = name.strip_prefix("new-").or(name.strip_prefix("old-"));
    let is_number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    number.is_some_and(is_number) && e.file_type().is_ok_and(|kind| kind.is_file())
}

/// The mark goes last, so that a run which is cut off here still leaves a folder that the next one
/// knows
fn remove_staging(disk: &impl Disk, path: &Path) -> std::result::Result<(), Stopped> {
    for e in fs::read_dir(path).at(path)? {
        let inner = e.at(path)?;
        if inner.file_name() != MARK {
            disk.remove_all(&inner.path()).at(&inner.path())?;
        }
    }
    let mark = path.join(MARK);
    disk.remove_all(&mark).at(&mark)?;
    disk.remove_all(path).at(path)
}
