//! The licences that lie in the folder of a package

use std::fs::{read, read_dir};
use std::path::Path;

use crate::fault::Fault;

/// How the names of such files begin, in small letters
const NAMES: [&str; 7] = [
    "licence",
    "license",
    "copying",
    "copyright",
    "notice",
    "unlicense",
    "patents",
];

/// Folders in folders
const DEEPEST: usize = 32;

/// The texts of all files in a folder that are named like a licence, in the order of their paths. A package that brings code of
/// others has theirs in a folder further down
pub(crate) fn texts_in(folder: &Path) -> Result<Vec<String>, Fault> {
    let mut texts = Vec::new();
    collect(folder, false, DEEPEST, &mut texts)?;
    Ok(texts)
}

/// `inside` is for a folder that has such a name itself, such as LICENSES. All of its files count
fn collect(
    folder: &Path,
    inside: bool,
    deeper: usize,
    texts: &mut Vec<String>,
) -> Result<(), Fault> {
    let Some(deeper) = deeper.checked_sub(1) else {
        return Err(Fault::io(folder)(std::io::Error::other(
            "has too many folders in folders",
        )));
    };
    let entries = read_dir(folder).map_err(Fault::io(folder))?;
    let mut entries = entries
        .collect::<Result<Vec<_>, _>>()
        .map_err(Fault::io(folder))?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        // a link is neither of the two, and could lead out of the package
        let kind = entry.file_type().map_err(Fault::io(&path))?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let named = inside || NAMES.iter().any(|start| name.starts_with(start));
        if kind.is_dir() {
            collect(&path, named, deeper, texts)?;
        } else if kind.is_file() && named && !name.ends_with(".rs") {
            let bytes = read(&path).map_err(Fault::io(&path))?;
            let text = tidy(&String::from_utf8_lossy(&bytes));
            if !text.is_empty() {
                texts.push(text);
            }
        }
    }
    Ok(())
}

/// The same text for every system and editor, so that two copies of one licence are found to be one
pub(crate) fn tidy(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    lines.join("\n").trim_matches('\n').to_owned()
}
