//! Puts the files of the engineering supplement under a new version, and says what changed

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::Path;

use bloodcad_filaments::{Catalog, Comparisons, Index, Supplement, values_from};
use color_eyre::Result;
use color_eyre::eyre::{WrapErr, bail, ensure};

/// The differences between two versions of the supplement
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SupplementChanges {
    /// Documents and records that are only in the new one
    pub added: Vec<String>,
    /// Documents and records that say something else now, or are gone. These change answers
    pub changed: Vec<String>,
    /// Files that changed while each of their records says the same, as with a note
    pub described: Vec<String>,
}

impl SupplementChanges {
    /// From the old one to the new one
    pub fn between(old: &Index, new: &Index) -> Self {
        let mut changes = Self::default();
        for (id, was) in &old.records {
            match new.records.get(id) {
                Some(is) if is == was => {}
                Some(is) => changes.changed.push(format!("{id}: {was} -> {is}")),
                None => changes.changed.push(format!("{id}: was {was} and is gone")),
            }
        }
        let fresh = |(id, _): &(&String, &String)| !old.records.contains_key(*id);
        let added = new.records.iter().filter(fresh);
        changes.added = added.map(|(id, is)| format!("{id}: {is}")).collect();
        let is_told = |file: &str| {
            let all = changes.added.iter().chain(&changes.changed);
            let rest = |line: &String| line.strip_prefix(file).map(|r| r.starts_with(['/', ':']));
            all.into_iter().any(|line| rest(line) == Some(true))
        };
        changes.described = old
            .files
            .iter()
            .filter(|(name, digest)| new.files.get(*name) != Some(*digest) && !is_told(name))
            .map(|(name, _)| name.clone())
            .collect();
        changes
    }
}

impl fmt::Display for SupplementChanges {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, list) in [
            (
                "records changed or gone, which changes answers",
                &self.changed,
            ),
            ("new records", &self.added),
            (
                "files with other words around the same records",
                &self.described,
            ),
        ] {
            writeln!(f, "{name}: {}", list.len())?;
            for line in list {
                writeln!(f, "  {line}")?;
            }
        }
        Ok(())
    }
}

/// Seals the files in `folder` as this version. Nothing is written unless all of them can be read, the change list has
/// the version, and no record changed without `accept_changed_values`
pub fn seal(
    folder: &Path,
    version: &str,
    accept_changed_values: bool,
) -> Result<SupplementChanges> {
    let files = sources(&folder.join("sources"))?;
    let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (&**n, &**t)).collect();
    let confirmed = comparisons(folder)?.to_text();
    let new = Index::of(version, &files, &confirmed)?;
    // it has to be a dataset that the program takes, with products that are in the catalog
    Supplement::read(&new.to_text(), &files, &confirmed, Catalog::bundled()?)?;

    let list = read(&folder.join("CHANGES.md"))?;
    ensure!(
        list.lines().any(|line| line == format!("## {version}")),
        "CHANGES.md has no \"## {version}\" that tells what changed"
    );
    let index = folder.join("index.json");
    let mut changes = SupplementChanges::between(&Index::default(), &new);
    if index.exists() {
        let old = Index::read(&read(&index)?)?;
        changes = SupplementChanges::between(&old, &new);
        ensure!(
            old == new || old.version != new.version,
            "the files are not those of {version} any more, so they need another version\n{changes}"
        );
    }
    if !changes.changed.is_empty() && !accept_changed_values {
        bail!(
            "nothing was written: {} records would change or go. Read them, then add --accept-changed-values\n{changes}",
            changes.changed.len()
        );
    }
    fs::write(folder.join(CONFIRMED), confirmed)?;
    fs::write(folder.join("files.in"), files_in(&files))?;
    fs::write(index, new.to_text())?;
    Ok(changes)
}

/// The file that lists which values of the catalog were compared with their documents
const CONFIRMED: &str = "confirmed.json";

/// The list of `folder`, which is empty before the first comparison
pub fn comparisons(folder: &Path) -> Result<Comparisons> {
    let path = folder.join(CONFIRMED);
    match path.exists() {
        true => Ok(Comparisons::read(&read(&path)?)?),
        false => Ok(Comparisons::default()),
    }
}

/// Notes in the list of `folder` that somebody compared all values from these addresses with their documents. It takes
/// effect with the next [`seal`]. Returns how many values that are
pub fn compared(
    folder: &Path,
    addresses: &[String],
    on: &str,
    by_eye: &BTreeSet<String>,
    not_found: &BTreeMap<String, String>,
) -> Result<usize> {
    let catalog = Catalog::bundled()?;
    let mut list = comparisons(folder)?;
    let mut count = 0;
    let mut left: BTreeSet<&String> = not_found.keys().chain(by_eye).collect();
    for address in addresses {
        let own = values_from(catalog, address);
        left.retain(|value| !own.contains(*value));
        let seen = by_eye.intersection(&own).cloned().collect();
        let missed = not_found.iter().filter(|(value, _)| own.contains(*value));
        let missed = missed.map(|(v, why)| (v.clone(), why.clone())).collect();
        count += list.add(catalog, address, on, seen, missed)?;
    }
    if let Some(value) = left.first() {
        bail!("the catalog has no \"{value}\" from these addresses");
    }
    fs::write(folder.join(CONFIRMED), list.to_text())?;
    Ok(count)
}

/// The list of files as the library includes it
fn files_in(files: &[(&str, &str)]) -> String {
    let line = |(name, _): &(&str, &str)| {
        format!("    (\"{name}\", include_str!(\"sources/{name}.json\")),\n")
    };
    let lines: String = files.iter().map(line).collect();
    format!("[\n{lines}]\n")
}

/// Every source with its name, in the order of the names
fn sources(folder: &Path) -> Result<BTreeMap<String, String>> {
    let entries = fs::read_dir(folder).wrap_err_with(|| folder.display().to_string())?;
    let mut all = BTreeMap::new();
    for entry in entries {
        let path = entry?.path();
        let name = path.file_name().and_then(|n| n.to_str());
        let stem = name.and_then(|n| n.strip_suffix(".json"));
        // the name goes into a list that the compiler reads, so it may hold nothing that ends a text there
        let plain = stem.filter(|s| {
            let is_plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
            !s.is_empty() && s.bytes().all(is_plain)
        });
        let Some(stem) = plain else {
            bail!(
                "{}: a source is called like petg-creep-2025.json",
                path.display()
            );
        };
        all.insert(stem.to_string(), read(&path)?);
    }
    Ok(all)
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).wrap_err_with(|| path.display().to_string())
}
