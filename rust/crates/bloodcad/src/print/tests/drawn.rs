//! Exports whose pictures are drawn once for each design and layout
//!
//! They take most of the time of an export, and the tests with kills make thousands of them. The
//! pictures are the real ones, and all other steps are done anew each time

use std::path::Path;
use std::sync::{Arc, Mutex};

use super::super::file::File;
use super::super::save::Leftovers;
use super::Result;
use crate::export::Export;
use crate::pictures::Pictures;
use crate::plates::Plates;
use crate::verify::Verified;

type Known<K, V> = Mutex<Vec<(String, K, V)>>;

static PICTURES: Known<Plates, Pictures> = Mutex::new(Vec::new());
static FILES: Known<(), Arc<Vec<File>>> = Mutex::new(Vec::new());

/// What was made for this design and key, or what `make` gives now
fn once<K: PartialEq, V: Clone>(
    known: &Known<K, V>,
    verified: &Verified,
    key: K,
    make: impl FnOnce() -> Result<V>,
) -> Result<V> {
    let digest = verified.design().digest().to_string();
    let mut known = known.lock().unwrap();
    if let Some((.., made)) = known.iter().find(|k| k.0 == digest && k.1 == key) {
        return Ok(made.clone());
    }
    let made = make()?;
    known.push((digest, key, made.clone()));
    Ok(made)
}

/// The same as `Verified::export`, or `export_anew` when the leftovers go
pub(super) fn export_as(verified: &Verified, folder: &Path, is_anew: bool) -> Result<Export> {
    let leftovers = [Leftovers::Keep, Leftovers::Remove][usize::from(is_anew)];
    let ready = verified.ready_drawn(folder, leftovers, |verified, plates| {
        once(&PICTURES, verified, plates.clone(), || {
            verified.pictures_on(plates)
        })
    })?;
    ready.write()
}

/// The same as `Verified::files`
pub(super) fn files_of(verified: &Verified) -> Arc<Vec<File>> {
    once(&FILES, verified, (), || verified.files().map(Arc::new)).unwrap()
}

#[test]
fn an_export_with_known_pictures_writes_the_files_of_an_export() {
    let blocks = |parts: &[&str]| {
        let design = super::designs::design_of(10.0, parts, 50.0);
        design.verify(&crate::verify::Exceptions::none()).unwrap()
    };
    let [first, next] = [&["base", "lid"][..], &["base", "lid", "spare"]].map(blocks);
    let [real, known] = [0, 1].map(|_| tempfile::TempDir::new().unwrap());
    // parts from before stay in their places, so the layout is not the same in every round
    for (verified, is_anew) in [
        (&first, false),
        (&next, false),
        (&first, true),
        (&next, true),
    ] {
        let made = if is_anew {
            verified.export_anew(real.path())
        } else {
            verified.export(real.path())
        }
        .unwrap();
        // the second time surely comes from what is known
        for _ in 0..2 {
            let again = export_as(verified, known.path(), is_anew).unwrap();
            assert_eq!(again.notes, made.notes);
            let bytes = |export: &Export, folder: &Path| -> Vec<_> {
                let named = |f: &std::path::PathBuf| {
                    let path = f.strip_prefix(folder).unwrap().to_owned();
                    (path, std::fs::read(f).unwrap())
                };
                export.files.iter().map(named).collect()
            };
            let made = bytes(&made, real.path());
            assert!(made.len() > 10, "{}", made.len());
            assert!(made == bytes(&again, known.path()));
        }
    }
}
