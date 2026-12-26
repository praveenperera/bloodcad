//! gmsh and CalculiX, each run in a container of its own

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sha2::{Digest, Sha256};

use crate::Trouble;

/// The image with gmsh and CalculiX. Separate programs, of which nothing is linked
const DOCKERFILE: &str = include_str!("../tools/Dockerfile");

/// Reads a file
pub fn read(path: &Path) -> Result<Vec<u8>, Trouble> {
    fs::read(path).map_err(|why| Trouble::File {
        path: path.into(),
        why,
    })
}
/// Reads a text
pub fn text_of(path: &Path) -> Result<String, Trouble> {
    String::from_utf8(read(path)?)
        .map_err(|_| Trouble::Unreadable(format!("{} is no text", path.display())))
}
/// Writes a file, and makes its folder
pub fn write(path: &Path, bytes: impl AsRef<[u8]>) -> Result<(), Trouble> {
    let own = |why| Trouble::File {
        path: path.into(),
        why,
    };
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .map_err(own)?;
    fs::write(path, bytes).map_err(own)
}
/// The first digits of a SHA-256, in hexadecimal
pub fn hash(bytes: &[u8], count: usize) -> String {
    let all: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    all[..count].to_owned()
}

/// Runs a program to its end, and gives whether it succeeded and all that it said
pub fn run_to_end(command: &mut Command) -> Result<(bool, String), Trouble> {
    let out = command.stdin(Stdio::null()).output();
    let out = out.map_err(|why| Trouble::File {
        path: command.get_program().into(),
        why,
    })?;
    let said = [out.stdout, out.stderr]
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .concat();
    Ok((out.status.success(), said))
}

/// How much a run may use
#[derive(Clone, Copy, Debug)]
pub struct Limit {
    /// Memory in GB
    pub memory: u32,
    /// Cores
    pub cores: u32,
    /// The time of one program, in seconds
    pub seconds: u32,
}

/// A place where the tools may work: an image, and a folder that the container sees as /work
#[derive(Clone, Debug)]
pub struct Bench {
    image: String,
    limit: Limit,
    /// Where the files of a run lie
    pub folder: PathBuf,
}

impl Bench {
    /// Finds the image, and builds it when it is not there
    pub fn new(folder: &Path, limit: Limit) -> Result<Self, Trouble> {
        // the tag follows the Dockerfile, so a change to it makes a new image
        let image = format!("feruscad-loads:2.21-{}", hash(DOCKERFILE.as_bytes(), 12));
        if !run_to_end(Command::new("docker").args(["image", "inspect", &image]))?.0 {
            eprintln!("building the image with gmsh and CalculiX, which downloads about 300 MB");
            let tools = concat!(env!("CARGO_MANIFEST_DIR"), "/tools");
            launch(Command::new("docker").args(["build", "-t", &image, tools]))?;
        }
        Ok(Self {
            image,
            limit,
            folder: folder.into(),
        })
    }
    /// Points of the largest mesh that CalculiX solves in its memory for parts of any form. With 6 GB it solved all of up
    /// to 162,000 and none of more than 220,000. With 2 GB it solved all of up to 104,000 and failed from 115,000 on.
    /// The direct solver needs about the power 4/3 of the points
    pub fn most_points(&self) -> usize {
        (170_000.0 * (f64::from(self.limit.memory) / 6.0).powf(0.75)) as usize
    }
    /// The same tools in a folder below
    pub fn at(&self, name: &str) -> Self {
        Self {
            folder: self.folder.join(name),
            ..self.clone()
        }
    }

    /// Runs a program in a container without a network, which ends after some time and with a limit for its memory
    pub fn run(&self, words: &[&str]) -> Result<String, Trouble> {
        let folder = fs::canonicalize(&self.folder).map_err(|why| Trouble::File {
            path: self.folder.clone(),
            why,
        })?;
        let id = |what: &str| Ok(launch(Command::new("id").arg(what))?.trim().to_owned());
        let who = format!("{}:{}", id("-u")?, id("-g")?);
        let Limit {
            memory,
            cores,
            seconds,
        } = self.limit;
        let mut docker = Command::new("docker");
        docker.args(["run", "--rm", "--init", "--network", "none", "--user", &who]);
        docker.args([
            "--memory",
            &format!("{memory}g"),
            "--memory-swap",
            &format!("{memory}g"),
        ]);
        docker.args(["--cpus", &cores.to_string(), "-e", "HOME=/tmp"]);
        docker.args(["-e", &format!("OMP_NUM_THREADS={cores}")]);
        docker.args([
            "-v",
            &format!("{}:/work", folder.display()),
            "-w",
            "/work",
            &self.image,
        ]);
        docker
            .args(["nice", "-n", "10", "timeout", &seconds.to_string()])
            .args(words);
        launch(&mut docker)
    }
}

/// Runs a program that has to succeed
fn launch(command: &mut Command) -> Result<String, Trouble> {
    let (is_done, said) = run_to_end(command)?;
    if is_done {
        return Ok(said);
    }
    let tail: Vec<&str> = said.trim().lines().rev().take(15).collect();
    let tail: Vec<&str> = tail.into_iter().rev().collect();
    Err(Trouble::Tool(format!("{command:?}\n{}", tail.join("\n"))))
}
