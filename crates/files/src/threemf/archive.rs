//! The files inside a 3MF file

use std::collections::HashMap;
use std::io::{Cursor, Read};

use zip::ZipArchive;

use crate::error::{ImportError, ImportErrorKind};
use crate::text::MOST_BYTES;

/// Most files in an archive. Each takes many times its own bytes in memory
const MOST_FILES: usize = 100_000;

/// A zip archive whose names are all safe and different
pub(super) struct Archive<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    /// The place of each file by its name in small letters, as packages do not tell capitals from
    /// them
    places: HashMap<String, usize>,
    /// How many more bytes may be unpacked
    room: usize,
}

impl<'a> Archive<'a> {
    pub(super) fn open(data: &'a [u8]) -> Result<Self, ImportError> {
        let bad = |_| ImportErrorKind::BadArchive;
        // each file has such a mark in the list at the end, so there are never more files than
        // marks. The archive itself says how many only when all of them are in memory
        let marks = data.windows(4).filter(|w| w == b"PK\x01\x02");
        if marks.take(MOST_FILES + 1).count() > MOST_FILES {
            return Err(ImportErrorKind::TooMany { most: MOST_FILES }.into());
        }
        let zip = ZipArchive::new(Cursor::new(data)).map_err(bad)?;
        let mut places = HashMap::new();
        for (i, name) in zip.file_names().enumerate() {
            let name = name.map_err(bad)?;
            // of two files with one name, every reader may take another one
            if !is_safe(&name) || places.insert(name.to_ascii_lowercase(), i).is_some() {
                return Err(ImportErrorKind::BadArchive.into());
            }
        }
        if zip.has_duplicate_names() {
            return Err(ImportErrorKind::BadArchive.into());
        }
        Ok(Self {
            zip,
            places,
            room: MOST_BYTES,
        })
    }

    /// The content of a file, or nothing if there is none with this name
    pub(super) fn read(&mut self, path: &str) -> Result<Option<Vec<u8>>, ImportError> {
        let Some(&i) = self.places.get(&path.to_ascii_lowercase()) else {
            return Ok(None);
        };
        let bad = ImportErrorKind::BadArchive;
        let file = self.zip.by_index(i).map_err(|_| bad)?;
        let too_long = |bytes| ImportErrorKind::TooLong {
            bytes,
            most: MOST_BYTES,
        };
        let taken = MOST_BYTES - self.room;
        let said = usize::try_from(file.size()).unwrap_or(usize::MAX);
        if said > self.room {
            return Err(too_long(taken.saturating_add(said)).into());
        }
        // what the archive says about its size may be a lie
        let mut out = Vec::new();
        let most = self.room as u64 + 1;
        file.take(most).read_to_end(&mut out).map_err(|_| bad)?;
        self.room = self
            .room
            .checked_sub(out.len())
            .ok_or(too_long(taken + out.len()))?;
        Ok(Some(out))
    }
}

/// Whether a name stays inside the folder that someone unpacks the archive into
fn is_safe(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= super::LONGEST_NAME
        && !path.starts_with('/')
        && !path.contains(['\\', ':'])
        && path.split('/').all(|step| step != "..")
}
