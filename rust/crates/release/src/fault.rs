//! Why there are no papers

use std::io;
use std::path::{Path, PathBuf};

use crate::licence::allowed;

/// Why there are no papers. A release without them is none, so nothing here is a warning
#[derive(Debug, thiserror::Error)]
pub enum Fault {
    /// A file or folder cannot be read or written
    #[error("{}: {source}", path.display())]
    Io {
        /// The file or folder
        path: PathBuf,
        /// What the system says
        source: io::Error,
    },
    /// Another program did not run, or said that it failed
    #[error("{command}: {why}")]
    Program {
        /// What was to run
        command: String,
        /// What it or the system said
        why: String,
    },
    /// Cargo answers in a form that is not known
    #[error("cargo metadata does not look as it should: {0}")]
    Metadata(String),
    /// Dependencies whose licence is not known or not allowed
    #[error("{}\nallowed are {}. Read what the licence asks for before you add it to the list in crates/release/src/licence.rs, or \
        the package to CLEARED there. Or do without the package", .0.join("\n"), allowed())]
    Licences(Vec<String>),
    /// Packages that go into a program without the text of their licence
    #[error("{}\nput the text from the source of the package into release/texts, in a file with the name of the package and .txt",
        .0.join("\n"))]
    Texts(Vec<String>),
    /// The work of somebody else is in the repository, and NOTICES.md does not say so
    #[error("NOTICES.md does not have the text of {0}, which goes into the programs")]
    Notice(String),
    /// The file that is to be filled in, and what it lacks
    #[error("{}: {why}", path.display())]
    Template {
        /// The file
        path: PathBuf,
        /// What is wrong with it
        why: String,
    },
    /// The tag names another version than Cargo.toml
    #[error("the tag {tag} is not v{version}, the version in Cargo.toml")]
    Tag {
        /// The tag
        tag: String,
        /// The version of the workspace
        version: String,
    },
    /// The text of the release is about another version
    #[error("{} begins with {first:?} and not with \"# {version}\", so it is about another release", path.display())]
    Text {
        /// The file with the text
        path: PathBuf,
        /// Its first line
        first: String,
        /// The version of the workspace
        version: String,
    },
}

impl Fault {
    pub(crate) fn io(path: &Path) -> impl FnOnce(io::Error) -> Self {
        let path = path.to_owned();
        |source| Self::Io { path, source }
    }
}
