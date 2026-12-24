//! Makes the two datasets that `bloodcad-filaments` carries: the snapshot of the Open Filament Database, and the
//! engineering supplement under its version
//!
//! `rust/docs/filaments.md` says how to use it

mod changes;
mod seal;
mod source;

use bloodcad_filaments::{Catalog, Pin, sha256};
use color_eyre::Result;

pub use changes::Changes;
pub use seal::{SupplementChanges, compared, comparisons, seal};
pub use source::Source;

/// Where the host gives out the archive of a commit
pub fn address(commit: &str) -> String {
    format!(
        "https://codeload.github.com/OpenFilamentCollective/open-filament-database/tar.gz/{commit}"
    )
}

/// A snapshot with its pin and the licence that goes along with it
pub struct Made {
    /// The bytes of the snapshot
    pub snapshot: String,
    /// What it was made from
    pub pin: Pin,
    /// The licence of the database
    pub licence: String,
}

/// Makes the snapshot from a packed archive. The same archive always gives the same bytes
pub fn make(archive: &[u8]) -> Result<Made> {
    let source = Source::read(archive)?;
    let snapshot = Catalog::write(&source.commit, &source.sha256, source.products()?);
    // what this program writes, the library has to read
    Catalog::read(&snapshot)?;
    Ok(Made {
        pin: Pin {
            archive: address(&source.commit),
            archive_sha256: source.sha256,
            commit: source.commit,
            snapshot_sha256: sha256(snapshot.as_bytes()),
        },
        snapshot,
        licence: source.licence,
    })
}
