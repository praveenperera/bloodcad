//! The installer as somebody meets it, with a download of its own in place of GitHub
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

const PRODUCT: &str = "BloodCAD";
const PROGRAM: &str = "bloodcad";
const REPOSITORY: &str = "https://github.com/praveenperera/bloodcad";

/// Takes files from the folder `server` instead of GitHub, and writes down what it was asked for
const CURL: &str = r#"#!/bin/sh
while [ $# -gt 1 ]; do case $1 in -o) shift; to=$1 ;; esac; shift; done
echo "$1" >> "$SERVER/asked"
exec cp "$SERVER/${1#"$RELEASES"}" "$to" 2>/dev/null
"#;

/// A home, a server with a release, and the programs that the installer finds
struct World {
    folder: TempDir,
    system: (&'static str, &'static str),
}

impl World {
    fn new(kind: &'static str, machine: &'static str) -> Self {
        let own = Self {
            folder: tempfile::tempdir().expect("a folder"),
            system: (kind, machine),
        };
        for folder in ["home", "bin", "server"] {
            fs::create_dir(own.at(folder)).expect("a folder");
        }
        own.program("bin/curl", CURL);
        own.program(
            "bin/uname",
            &format!("#!/bin/sh\ncase $1 in -s) echo {kind} ;; -m) echo {machine} ;; esac\n"),
        );
        // no Mac that translates programs for Intel, whatever runs this test
        own.program("bin/sysctl", "#!/bin/sh\necho 0\n");
        own
    }

    fn at(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn program(&self, name: &str, text: &str) {
        fs::write(self.at(name), text).expect("a file");
        fs::set_permissions(self.at(name), fs::Permissions::from_mode(0o755)).expect("a program");
    }

    /// Puts archives for some systems on the server, as the release of a version and as the newest one
    fn release(&self, version: &str, systems: &[&str]) {
        let place = format!("server/download/v{version}");
        fs::create_dir_all(self.at(&place)).expect("a folder");
        for system in systems {
            let name = format!("{PROGRAM}-{version}-{system}");
            let inside = format!("{place}/{name}");
            fs::create_dir(self.at(&inside)).expect("a folder");
            let says = format!("#!/bin/sh\necho {PROGRAM} {version} for {system}\n");
            for program in [PROGRAM, &format!("{PROGRAM}-check")] {
                self.program(&format!("{inside}/{program}"), &says);
            }
            for paper in ["LICENSE", "NOTICES.md"] {
                fs::write(self.at(&inside).join(paper), version).expect("a file");
            }
            self.shell(&place, &format!("tar -czf {name}.tar.gz {name}"));
        }
        self.shell(
            &place,
            "(sha256sum *.tar.gz || shasum -a 256 *.tar.gz) > SHA256SUMS 2>/dev/null",
        );
        let _ = fs::remove_dir_all(self.at("server/latest"));
        self.shell(
            "server",
            &format!("mkdir latest && cp -R download/v{version} latest/download"),
        );
    }

    fn shell(&self, folder: &str, script: &str) {
        let mut command = Command::new("sh");
        let done = command
            .args(["-c", script])
            .current_dir(self.at(folder))
            .status();
        assert!(done.expect("a shell").success(), "{script}");
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../release/install.sh");
        let path = std::env::var("PATH").expect("a path");
        let mut command = Command::new("sh");
        command
            .arg(script)
            .args(arguments)
            .env("PATH", format!("{}:{path}", self.at("bin").display()))
            .env("HOME", self.at("home"))
            .env("SERVER", self.at("server"))
            .env("RELEASES", format!("{REPOSITORY}/releases/"))
            .env_remove("SUDO_USER")
            .current_dir(self.at("home"));
        command
    }

    fn installs(&self, arguments: &[&str]) -> String {
        let output = self.command(arguments).output().expect("a shell");
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).expect("text")
    }

    fn refuses(&self, arguments: &[&str], words: &str) {
        refused(&self.command(arguments).output().expect("a shell"), words);
    }

    /// What is in the home, with all that is inside of it
    fn home(&self) -> Vec<String> {
        let output = Command::new("find")
            .arg(".")
            .current_dir(self.at("home"))
            .output();
        let text = String::from_utf8(output.expect("find").stdout).expect("text");
        let mut all: Vec<String> = text
            .lines()
            .filter(|line| *line != ".")
            .map(str::to_owned)
            .collect();
        all.sort();
        all
    }

    fn installed(&self, program: &str) -> String {
        let output = Command::new(self.at("home").join(program))
            .output()
            .expect(program);
        String::from_utf8(output.stdout)
            .expect("text")
            .trim()
            .to_owned()
    }
}

fn refused(output: &Output, words: &str) {
    assert_eq!(output.status.code(), Some(1), "{words}: {output:?}");
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains(words), "no {words:?} in {said}");
}

/// The home after an install, with nothing that was left behind
fn files() -> Vec<String> {
    let own = format!("./.{PROGRAM}");
    let inside = [
        "LICENSE",
        "NOTICES.md",
        PROGRAM,
        &format!("{PROGRAM}-check"),
    ];
    let inside = inside.map(|name| format!("{own}/{name}"));
    [vec![own], inside.into()].concat()
}

#[test]
fn each_system_gets_its_own_archive() {
    for (kind, machine, system) in [
        ("Linux", "x86_64", "linux-x64"),
        ("Linux", "aarch64", "linux-arm64"),
        ("Darwin", "arm64", "macos-arm64"),
        ("Darwin", "x86_64", "macos-x64"),
    ] {
        let world = World::new(kind, machine);
        world.release(
            "0.2.0",
            &["linux-x64", "linux-arm64", "macos-arm64", "macos-x64"],
        );
        let said = world.installs(&[]);
        assert!(
            said.contains(&format!("{PROGRAM} 0.2.0 for {system}")),
            "{said}"
        );
        assert!(said.contains("export PATH="), "{said}");
        // nothing else, also no archive that was left behind
        assert_eq!(world.home(), files(), "{system}");
        let asked = fs::read_to_string(world.at("server/asked")).expect("what it asked for");
        let from = format!("{REPOSITORY}/releases/latest/download");
        assert_eq!(
            asked,
            format!("{from}/SHA256SUMS\n{from}/{PROGRAM}-0.2.0-{system}.tar.gz\n")
        );
    }
    // a shell for Intel on a Mac with a chip of Apple
    let world = World::new("Darwin", "x86_64");
    world.program("bin/sysctl", "#!/bin/sh\necho 1\n");
    world.release("0.2.0", &["macos-arm64", "macos-x64"]);
    assert!(world.installs(&[]).contains("macos-arm64"));
}

#[test]
fn a_version_and_a_folder_can_be_named_and_a_newer_one_replaces_it() {
    let world = World::new("Linux", "x86_64");
    world.release("0.1.0", &["linux-x64"]);
    world.release("0.2.0", &["linux-x64"]);
    world.installs(&["--version", "v0.1.0", "--to", "my tools"]);
    assert_eq!(
        world.installed(&format!("my tools/{PROGRAM}")),
        format!("{PROGRAM} 0.1.0 for linux-x64")
    );
    fs::write(world.at("home/my tools/mine.txt"), "mine").expect("a file");
    world.installs(&["--to", "my tools"]);
    assert_eq!(
        world.installed(&format!("my tools/{PROGRAM}-check")),
        format!("{PROGRAM} 0.2.0 for linux-x64")
    );
    assert_eq!(
        fs::read_to_string(world.at("home/my tools/mine.txt")).expect("mine"),
        "mine"
    );
    assert_eq!(world.home().len(), 6);
}

#[test]
fn a_system_without_a_release_is_refused() {
    for (kind, machine, words) in [
        (
            "FreeBSD",
            "x86_64",
            format!("there is no {PRODUCT} for FreeBSD").as_str(),
        ),
        ("Linux", "riscv64", "of the kind riscv64"),
        ("Linux", "i686", "of the kind i686"),
        (
            "MINGW64_NT-10.0",
            "x86_64",
            "install.md says how it goes on Windows",
        ),
    ] {
        let world = World::new(kind, machine);
        world.release("0.2.0", &["linux-x64"]);
        world.refuses(&[], words);
        assert!(world.home().is_empty(), "{kind} {machine}");
        assert!(
            !world.at("server/asked").exists(),
            "{:?} asked for something",
            world.system
        );
    }
    let world = World::new("Linux", "aarch64");
    world.release("0.2.0", &["linux-x64"]);
    world.refuses(&[], "that release has nothing for linux-arm64");
    assert!(world.home().is_empty());
}

#[test]
fn a_download_that_is_not_what_it_should_be_leaves_nothing() {
    let world = World::new("Linux", "x86_64");
    world.refuses(&[], "cannot download https://github.com/");
    world.release("0.2.0", &["linux-x64"]);
    world.refuses(
        &["--version", "0.3.0"],
        "/releases/download/v0.3.0/SHA256SUMS",
    );

    let archive = format!("server/latest/download/{PROGRAM}-0.2.0-linux-x64.tar.gz");
    let whole = fs::read(world.at(&archive)).expect("the archive");
    fs::write(world.at(&archive), &whole[..whole.len() - 1]).expect("a file");
    world.refuses(&[], "Nothing is installed");
    fs::remove_file(world.at(&archive)).expect("the archive");
    world.refuses(&[], &format!("{PROGRAM}-0.2.0-linux-x64.tar.gz"));

    // a list of sums that is a page of a web server, or has a name with a folder in it
    let sums = "server/latest/download/SHA256SUMS";
    fs::write(world.at(sums), "<html>not found</html>").expect("a file");
    world.refuses(&[], "has nothing for linux-x64");
    let line = format!("{}  ../{PROGRAM}-0.2.0-linux-x64.tar.gz\n", "0".repeat(64));
    fs::write(world.at(sums), line).expect("a file");
    world.refuses(&[], "has nothing for linux-x64");

    // dots in --version are literal, not regex wildcards
    let sums_v = "server/download/v0.2.0/SHA256SUMS";
    let bogus = format!("{}  {PROGRAM}-0x2x0-linux-x64.tar.gz\n", "0".repeat(64));
    fs::write(world.at(sums_v), bogus).expect("a file");
    world.refuses(&["--version", "0.2.0"], "has nothing for linux-x64");
    assert!(world.home().is_empty(), "{:?}", world.home());
}

#[test]
fn a_program_that_does_not_run_is_not_installed() {
    let world = World::new("Linux", "x86_64");
    world.release("0.1.0", &["linux-x64"]);
    world.installs(&[]);
    // the same version again, whose program is for something else
    let place = "server/latest/download";
    let program = format!("{place}/{PROGRAM}-0.1.0-linux-x64/{PROGRAM}");
    world.program(&program, "#!/bin/sh\nexit 126\n");
    world.shell(
        place,
        &format!("tar -czf {PROGRAM}-0.1.0-linux-x64.tar.gz {PROGRAM}-0.1.0-linux-x64"),
    );
    world.shell(
        place,
        "(sha256sum *.tar.gz || shasum -a 256 *.tar.gz) > SHA256SUMS 2>/dev/null",
    );
    world.refuses(&[], &format!("{PROGRAM} does not run on this system"));
    assert_eq!(
        world.installed(&format!(".{PROGRAM}/{PROGRAM}")),
        format!("{PROGRAM} 0.1.0 for linux-x64")
    );
    assert_eq!(world.home(), files());
}

#[test]
fn folders_of_somebody_else_stay_as_they_are() {
    let world = World::new("Linux", "x86_64");
    world.release("0.2.0", &["linux-x64"]);
    fs::create_dir(world.at("home/photos")).expect("a folder");
    fs::write(world.at("home/photos/cat.png"), "cat").expect("a file");
    world.refuses(&["--to", "photos"], "has other files in it");
    world.refuses(&["--to", "photos/cat.png"], "is no folder");
    // another install, or one that was killed
    fs::create_dir_all(world.at(&format!("home/.{PROGRAM}/.new"))).expect("a folder");
    world.refuses(&[], "another install is running");
    let left = [
        &format!("./.{PROGRAM}"),
        &format!("./.{PROGRAM}/.new"),
        "./photos",
        "./photos/cat.png",
    ];
    assert_eq!(world.home(), left);
    fs::remove_dir(world.at(&format!("home/.{PROGRAM}/.new"))).expect("a folder");
    world.installs(&[]);
}

#[test]
fn a_wrong_command_line_is_refused() {
    let world = World::new("Linux", "x86_64");
    world.release("0.2.0", &["linux-x64"]);
    for arguments in [
        &["--to"][..],
        &["--to", ""],
        &["0.2.0"],
        &["--into", "here"],
    ] {
        world.refuses(
            arguments,
            "usage: install.sh [--version 0.1.0] [--to FOLDER]",
        );
    }
    world.refuses(&["--version", "../../other"], "is no version");
    world.refuses(&["--version", "v"], "is no version");
    refused(
        &world
            .command(&[])
            .env("SUDO_USER", "somebody")
            .output()
            .expect("a shell"),
        "without sudo",
    );
    refused(
        &world
            .command(&[])
            .env_remove("HOME")
            .output()
            .expect("a shell"),
        "HOME is not set",
    );
    assert!(world.home().is_empty());
}

#[test]
fn a_system_without_the_tools_is_told_which_ones() {
    let world = World::new("Linux", "x86_64");
    world.release("0.2.0", &["linux-x64"]);
    let only = |tools: &str| {
        let bin = world.at("only");
        let _ = fs::remove_dir_all(&bin);
        fs::create_dir(&bin).expect("a folder");
        world.shell(
            "only",
            &format!("PATH=/usr/bin:/bin; for tool in {tools}; do ln -s \"$(command -v $tool)\" $tool; done"),
        );
        for own in ["uname", "curl"] {
            fs::copy(world.at("bin").join(own), bin.join(own)).expect("a program");
        }
        bin
    };
    let run = |bin: &Path| {
        let mut command = Command::new("/bin/sh");
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../release/install.sh");
        command
            .arg(script)
            .env("PATH", bin)
            .env("HOME", world.at("home"));
        command
            .env("SERVER", world.at("server"))
            .env("RELEASES", format!("{REPOSITORY}/releases/"))
            .env_remove("SUDO_USER");
        command.output().expect("a shell")
    };
    let usual = "mkdir rmdir rm ls grep wc cp";
    refused(&run(&only(usual)), "this needs tar");
    refused(
        &run(&only(&format!("{usual} tar"))),
        "this needs sha256sum or shasum",
    );
    let bin = only(&format!("{usual} tar gzip"));
    fs::remove_file(bin.join("curl")).expect("a program");
    refused(&run(&bin), "this needs curl or wget");
    assert!(world.home().is_empty(), "{:?}", world.home());
}
