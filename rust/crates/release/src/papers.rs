//! The files that go along with the programs of a release

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{create_dir_all, read, read_to_string, write};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::fault::Fault;
use crate::licence::{Licence, plain, unnamed};
use crate::packages::{Package, Packages, output};
use crate::texts::{texts_in, tidy};

const LINE: &str =
    "================================================================================";

/// What the papers are about
#[derive(Clone, Debug)]
pub struct Release {
    /// The system that the programs are for, as Rust names it, such as `x86_64-unknown-linux-musl`
    pub target: String,
    /// The packages of the workspace that the programs come from
    pub packages: Vec<String>,
    /// What stands in the short README in place of `{NAME}`
    pub values: BTreeMap<String, String>,
}

/// Looks at every dependency of the workspace, also at those that only build and test it, on any system. The number of packages, or
/// all whose licence is not known, not allowed, or not all that their files say
pub fn check_licences(packages: &Packages) -> Result<usize, Fault> {
    let mut count = 0;
    let mut refused = Vec::new();
    for package in packages.all().filter(|package| !packages.is_ours(package)) {
        count += 1;
        let said = package.licence_text();
        match package.licence().filter(Licence::is_allowed) {
            None => refused.push(format!("{package}: {said}")),
            Some(licence) => {
                let texts = texts_in(package.folder()?)?;
                if let Some(words) = unnamed(&package.name, &licence, &texts) {
                    refused.push(format!(
                        "{package}: {said}, but a file of it has the {words}"
                    ));
                }
            }
        }
    }
    if refused.is_empty() {
        Ok(count)
    } else {
        Err(Fault::Licences(refused))
    }
}

/// Writes the papers of a release into a folder. What it has to say to whoever makes one comes back
pub fn write_papers(
    packages: &Packages,
    release: &Release,
    folder: &Path,
) -> Result<String, Fault> {
    check_licences(packages)?;
    let own = packages.root.join("release");
    let inside = packages.inside(&release.packages)?;
    let (ours, others): (Vec<_>, Vec<_>) = inside
        .into_iter()
        .partition(|package| packages.is_ours(package));

    let path = packages.root.join("../LICENSE");
    let licence = read_to_string(&path).map_err(Fault::io(&path))?;
    let notices = notices(&packages.root.join("NOTICES.md"), &ours, &licence)?;
    let said = match &notices {
        Some(_) => "NOTICES.md goes along",
        None => {
            "there is no NOTICES.md, and no package here has work of others in its folder that would need one"
        }
    };
    let nothing = "# Notices\n\nNo data that others made is a part of these programs. The licences of the code that they use are in \
        LICENSES.txt and RUST-LIBRARY.html\n";
    let papers = [
        ("LICENSE", licence),
        (
            "README.md",
            filled(&own.join("archive.md"), &release.values)?,
        ),
        ("NOTICES.md", notices.unwrap_or_else(|| nothing.to_owned())),
        ("LICENSES.txt", licences(&others, &own, &release.target)?),
        ("RUST-LIBRARY.html", library()?),
    ];
    // nothing is written before all of it is known
    create_dir_all(folder).map_err(Fault::io(folder))?;
    for (name, text) in papers {
        let path = folder.join(name);
        write(&path, text).map_err(Fault::io(&path))?;
    }
    Ok(format!("{} packages of others, {said}", others.len()))
}

/// The notices of the workspace about data of others in its own packages. Without the file, those packages may have no licence of
/// others in their folders, and with it, it has to have the text of each. Copies of the repository licence are covered by LICENSE
fn notices(file: &Path, ours: &[&Package], licence: &str) -> Result<Option<String>, Fault> {
    let text = match read_to_string(file) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(Fault::io(file)(e)),
    };
    let held = plain(text.as_deref().unwrap_or_default());
    let repository_licence = tidy(licence);
    for package in ours {
        for licence in texts_in(package.folder()?)? {
            if licence != repository_licence && !held.contains(&plain(&licence)) {
                let first = licence.lines().next().unwrap_or_default();
                return Err(Fault::Notice(format!("{first:?} in {}", package.name)));
            }
        }
    }
    Ok(text)
}

/// The packages with their licences, and then each text once
fn licences(others: &[&Package], own: &Path, target: &str) -> Result<String, Fault> {
    let mut list = String::new();
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut missing = Vec::new();
    for package in others {
        let mut held = texts_in(package.folder()?)?;
        held.extend(added(own, &package.name)?);
        if !package
            .licence()
            .is_some_and(|licence| licence.is_met_by(&held))
        {
            let licence = package.licence_text();
            missing.push(format!("{package}: {licence}, but no file has its text"));
        }
        let source = package.repository.as_deref().unwrap_or("crates.io");
        let _ = writeln!(list, "{package}: {}, {source}", package.licence_text());
        for text in held {
            let of = texts.entry(text).or_default();
            // two folders of one package can have the same text
            if of.last() != Some(&package.to_string()) {
                of.push(package.to_string());
            }
        }
    }
    // the C library is a part of a program that asks for none on its system
    if target.contains("musl") {
        let held = added(own, "musl")?.unwrap_or_default();
        if Licence::One("MIT".to_owned()).is_met_by(std::slice::from_ref(&held)) {
            let _ = writeln!(list, "musl: MIT, https://musl.libc.org");
            texts.entry(held).or_default().push("musl".to_owned());
        } else {
            missing.push("musl: MIT, but no file has its text".to_owned());
        }
    }
    if !missing.is_empty() {
        return Err(Fault::Texts(missing));
    }
    let mut texts: Vec<(String, Vec<String>)> = texts.into_iter().collect();
    texts.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
    let mut all = format!(
        "Code of others that the programs in this folder use, with its licences and where it comes from. Their texts follow. The \
        standard library\nof Rust, which is in the programs too, has a file of its own: RUST-LIBRARY.html\n\n{list}"
    );
    for (text, of) in texts {
        let _ = write!(all, "\n{LINE}\n{}\n{LINE}\n\n{text}\n", of.join(", "));
    }
    Ok(all)
}

/// A text that a package itself does not have, and that somebody took from its source
fn added(own: &Path, name: &str) -> Result<Option<String>, Fault> {
    let path = own.join("texts").join(format!("{name}.txt"));
    match read_to_string(&path) {
        Ok(text) => Ok(Some(tidy(&text))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Fault::io(&path)(e)),
    }
}

/// A text with a value in place of each `{NAME}`. A name without a value and a value without a name are slips
fn filled(path: &Path, values: &BTreeMap<String, String>) -> Result<String, Fault> {
    let fault = |why: String| Fault::Template {
        path: path.to_owned(),
        why,
    };
    let mut text = read_to_string(path).map_err(Fault::io(path))?;
    for (name, value) in values {
        let place = format!("{{{name}}}");
        if !text.contains(&place) {
            return Err(fault(format!("has no place for {place}")));
        }
        if value.is_empty() || value.contains(['{', '}']) {
            return Err(fault(format!("{value:?} is no value for {place}")));
        }
        text = text.replace(&place, value);
    }
    match text.find(['{', '}']) {
        Some(at) => {
            let rest: String = text[at..].chars().take(20).collect();
            Err(fault(format!("nothing fills {rest:?}")))
        }
        None => Ok(text),
    }
}

/// What the Rust project says about the licences of its standard library, which is a part of every program
fn library() -> Result<String, Fault> {
    let sysroot = output(Command::new("rustc").args(["--print", "sysroot"]))?;
    let sysroot = PathBuf::from(String::from_utf8_lossy(&sysroot).trim());
    let path = sysroot.join("share/doc/rust/COPYRIGHT-library.html");
    let bytes = read(&path).map_err(Fault::io(&path))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests;
