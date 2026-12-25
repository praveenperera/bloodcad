//! What Cargo knows about the workspace and all that it depends on

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use crate::fault::Fault;
use crate::licence::Licence;

/// A package, of the workspace or of somebody else
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Package {
    id: String,
    pub(crate) name: String,
    pub(crate) version: String,
    license: Option<String>,
    pub(crate) repository: Option<String>,
    manifest_path: PathBuf,
}

impl Package {
    pub(crate) fn folder(&self) -> Result<&Path, Fault> {
        let folder = self.manifest_path.parent();
        folder.ok_or_else(|| Fault::Metadata(format!("{self} has no folder")))
    }

    /// The licence as the package writes it, or what is said in its place
    pub(crate) fn licence_text(&self) -> &str {
        self.license.as_deref().unwrap_or("names no licence")
    }

    pub(crate) fn licence(&self) -> Option<Licence> {
        Licence::read(self.license.as_deref()?)
    }
}

impl std::fmt::Display for Package {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.name, self.version)
    }
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    resolve: Resolve,
    workspace_members: BTreeSet<String>,
    workspace_root: PathBuf,
}

#[derive(Deserialize)]
struct Resolve {
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    id: String,
    deps: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    pkg: String,
    dep_kinds: Vec<Kind>,
}

#[derive(Deserialize)]
struct Kind {
    /// Nothing for what goes into the program, else `build` or `dev`
    kind: Option<String>,
}

/// All packages of a workspace, by their id
#[derive(Debug)]
pub struct Packages {
    pub(crate) root: PathBuf,
    all: BTreeMap<String, Package>,
    /// Members of the workspace itself, excluding non-workspace path dependencies
    members: BTreeSet<String>,
    /// What goes into the program with each of them
    with: BTreeMap<String, Vec<String>>,
}

impl Packages {
    /// Asks Cargo about the workspace of a folder. With a target, only about what is used there
    pub fn of(folder: &Path, target: Option<&str>) -> Result<Self, Fault> {
        let mut command = Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()));
        command.args(["metadata", "--format-version", "1", "--locked"]);
        if let Some(target) = target {
            command.args(["--filter-platform", target]);
        }
        Self::read(&output(command.current_dir(folder))?)
    }

    pub(crate) fn read(json: &[u8]) -> Result<Self, Fault> {
        let read: Metadata =
            serde_json::from_slice(json).map_err(|e| Fault::Metadata(e.to_string()))?;
        let into_program = |dependency: &Dependency| {
            let kinds = &dependency.dep_kinds;
            kinds.iter().any(|kind| kind.kind.is_none())
        };
        let with = read.resolve.nodes.into_iter().map(|node| {
            let used = node.deps.into_iter().filter(into_program);
            (node.id, used.map(|dependency| dependency.pkg).collect())
        });
        let all = read.packages.into_iter();
        Ok(Self {
            root: read.workspace_root,
            members: read.workspace_members,
            with: with.collect(),
            all: all.map(|package| (package.id.clone(), package)).collect(),
        })
    }

    /// Whether a package belongs to the workspace itself
    pub(crate) fn is_ours(&self, package: &Package) -> bool {
        self.members.contains(&package.id)
    }

    /// All packages, also those that only build or test
    pub(crate) fn all(&self) -> impl Iterator<Item = &Package> {
        self.all.values()
    }

    /// What goes into the programs of these packages, themselves included, by name and version
    pub(crate) fn inside(&self, names: &[String]) -> Result<Vec<&Package>, Fault> {
        let mut open = Vec::new();
        for name in names {
            let ours = |package: &&Package| self.is_ours(package) && package.name == *name;
            let found = self
                .all()
                .find(ours)
                .ok_or_else(|| Fault::Metadata(format!("the workspace has no package {name}")))?;
            open.push(&found.id);
        }
        let mut seen = BTreeSet::new();
        let mut inside = Vec::new();
        while let Some(id) = open.pop() {
            if !seen.insert(id) {
                continue;
            }
            // a package that Cargo names and does not describe has a licence that nobody knows
            let unknown = || Fault::Metadata(format!("nothing about {id}"));
            inside.push(self.all.get(id).ok_or_else(unknown)?);
            open.extend(self.with.get(id).ok_or_else(unknown)?);
        }
        inside.sort_by(|a, b| (&a.name, &a.version, &a.id).cmp(&(&b.name, &b.version, &b.id)));
        Ok(inside)
    }
}

/// What another program prints
pub(crate) fn output(command: &mut Command) -> Result<Vec<u8>, Fault> {
    let named = format!("{command:?}");
    let fault = |why: String| Fault::Program {
        command: named.clone(),
        why,
    };
    let done = command.output().map_err(|e| fault(e.to_string()))?;
    if !done.status.success() {
        let said = String::from_utf8_lossy(&done.stderr);
        return Err(fault(format!("{}\n{}", done.status, said.trim())));
    }
    Ok(done.stdout)
}
