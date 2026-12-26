//! The supplement gets a new version only with a change list, and no number changes in silence

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use feruscad_filaments::{Catalog, Index};
use feruscad_filaments_update::{compared, comparisons, seal};

const SHEET: &str =
    include_str!("../../filaments/data/supplement/sources/overture-easy-nylon.json");
const PETG_SHEET: &str = include_str!("../../filaments/data/supplement/sources/overture-petg.json");

/// A folder of a supplement with one source, which goes away with it
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let id = std::process::id();
        let path = std::env::temp_dir().join(format!("feruscad-seal-{name}-{id}"));
        fs::create_dir_all(path.join("sources")).unwrap();
        let folder = Self(path);
        folder.write("sources/nylon.json", SHEET);
        folder.write("CHANGES.md", "# Changes\n\n## 1.0.0\n\nThe first one\n");
        folder
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }

    fn refused(&self, version: &str, accept: bool) -> String {
        let before = self.read("index.json");
        let error = format!("{:#}", seal(&self.0, version, accept).unwrap_err());
        assert_eq!(self.read("index.json"), before);
        error
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // a folder that stays behind harms nobody
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_changed_number_needs_a_version_a_word_and_a_yes() {
    let folder = Folder::new("changed");
    let first = seal(&folder.0, "1.0.0", false).unwrap();
    assert_eq!((first.added.len(), first.changed.len()), (7, 0));
    let index = Index::read(&folder.read("index.json")).unwrap();
    assert_eq!((index.version.as_str(), index.files.len()), ("1.0.0", 2));
    assert!(
        folder
            .read("files.in")
            .contains(r#"("nylon", include_str!("sources/nylon.json"))"#)
    );
    // the same files again are the same version
    assert!(seal(&folder.0, "1.0.0", false).unwrap().added.is_empty());

    folder.write("sources/nylon.json", &SHEET.replacen("14.4", "41.4", 1));
    let same = folder.refused("1.0.0", true);
    assert!(same.contains("they need another version"), "{same}");
    let untold = folder.refused("1.1.0", true);
    assert!(
        untold.contains("CHANGES.md has no \"## 1.1.0\""),
        "{untold}"
    );
    folder.write("CHANGES.md", "## 1.1.0\n\nAnother number\n\n## 1.0.0\n");
    let silent = folder.refused("1.1.0", false);
    assert!(silent.contains("1 records would change or go"), "{silent}");
    assert!(
        silent.contains("strength 14.4 ± 1.8 MPa, meaning of the ±: not said, across")
            && silent.contains("41.4 ± 1.8"),
        "{silent}"
    );
    assert_eq!(seal(&folder.0, "1.1.0", true).unwrap().changed.len(), 1);
}

#[test]
fn nothing_that_an_answer_depends_on_changes_in_silence() {
    let folder = Folder::new("silence");
    seal(&folder.0, "1.0.0", false).unwrap();
    folder.write("CHANGES.md", "## 1.0.0\n## 1.0.1\n");
    for (from, to) in [
        (r#""means": "not said""#, r#""means": "standard error""#),
        (r#""layer_mm": "not said""#, r#""layer_mm": 0.3"#),
        (
            r#""humidity_percent": "not said""#,
            r#""humidity_percent": 50"#,
        ),
        (
            r#""revision": "Version 5.1""#,
            r#""revision": "Version 5.2""#,
        ),
    ] {
        assert!(SHEET.contains(from), "{from}");
        folder.write("sources/nylon.json", &SHEET.replacen(from, to, 1));
        let silent = folder.refused("1.0.1", false);
        assert!(silent.contains("would change or go"), "{from}: {silent}");
    }
}

#[test]
fn a_note_is_told_and_a_lost_file_counts_as_change() {
    let folder = Folder::new("lost");
    seal(&folder.0, "1.0.0", false).unwrap();
    folder.write("CHANGES.md", "## 1.0.0\n## 1.0.1\n## 1.0.2\n");
    folder.write(
        "sources/nylon.json",
        &SHEET.replacen("Overture 3D", "Overture", 1),
    );
    let changes = seal(&folder.0, "1.0.1", false).unwrap();
    assert_eq!(changes.described, ["nylon"]);
    assert!(changes.added.is_empty() && changes.changed.is_empty());

    let bad = SHEET.replacen("overture/PA6/easy_nylon", "overture/PA6/hard_nylon", 1);
    folder.write("sources/nylon.json", &bad);
    let unknown = folder.refused("1.0.2", true);
    assert!(unknown.contains("hard_nylon\" is no"), "{unknown}");
    folder.write("sources/nylon.json", SHEET);
    fs::rename(
        folder.0.join("sources/nylon.json"),
        folder.0.join("sources/other.json"),
    )
    .unwrap();
    let lost = folder.refused("1.0.2", false);
    assert!(lost.contains("and is gone"), "{lost}");
}

#[test]
fn a_comparison_is_noted_and_sealed() {
    let folder = Folder::new("compared");
    seal(&folder.0, "1.0.0", false).unwrap();
    folder.write("CHANGES.md", "## 1.0.0\n## 1.0.1\n");
    let address = "https://overture3d.com/cdn/shop/files/OVERTURE_EASY_NYLON_TDS_EN_V5.1_b6ce0042-6686-42dd-a5ab-696d2cc734b8.pdf";
    let addresses = [address.to_string()];
    let none = BTreeMap::new();
    let is_open = || {
        let open = comparisons(&folder.0)
            .unwrap()
            .open(Catalog::bundled().unwrap());
        open.contains_key(address)
    };
    assert!(is_open());
    let wrong = BTreeMap::from([("a value".to_string(), "a reason".to_string())]);
    let refused = compared(
        &folder.0,
        &addresses,
        "2026-12-24",
        &BTreeSet::new(),
        &wrong,
    )
    .unwrap_err();
    assert!(refused.to_string().contains("no \"a value\""), "{refused}");
    assert!(is_open());

    assert_eq!(
        compared(&folder.0, &addresses, "2026-12-24", &BTreeSet::new(), &none).unwrap(),
        8
    );
    assert!(!is_open());
    let changes = seal(&folder.0, "1.0.1", false).unwrap();
    assert_eq!((changes.added.len(), changes.changed.len()), (1, 0));
    assert!(
        changes.added[0].contains("compared on 2026-12-24"),
        "{:?}",
        changes.added
    );
}

#[test]
fn editing_an_editions_lacks_list_counts_as_a_change() {
    let folder = Folder::new("lacks");
    folder.write("sources/petg.json", PETG_SHEET);
    seal(&folder.0, "1.0.0", false).unwrap();
    folder.write("CHANGES.md", "## 1.0.0\n## 1.0.1\n");
    // changing lacks changes the edition's index line without invalidating the sheet
    let reordered = PETG_SHEET.replacen(
        "            {\"property\": \"tensile_strength\", \"direction\": \"Z\"},\n            {\"property\": \"elongation_at_break\", \"direction\": \"Z\"},",
        "            {\"property\": \"elongation_at_break\", \"direction\": \"Z\"},\n            {\"property\": \"tensile_strength\", \"direction\": \"Z\"},",
        1,
    );
    assert_ne!(reordered, PETG_SHEET);
    folder.write("sources/petg.json", &reordered);
    let silent = folder.refused("1.0.1", false);
    assert!(silent.contains("would change or go"), "{silent}");
    assert_eq!(seal(&folder.0, "1.0.1", true).unwrap().changed.len(), 1);
}
