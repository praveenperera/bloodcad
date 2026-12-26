//! The installer for Windows as somebody meets it, with a download of its own in place of GitHub
//!
//! PowerShell also runs on other systems. On one without it these tests say so and pass, but never on Windows

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

const PROGRAM: &str = "feruscad";
const REPOSITORY: &str = "https://github.com/praveenperera/feruscad";

/// Takes files from the folder `server` instead of GitHub, and writes down what it was asked for
const DOWNLOAD: &str = r"param([string]$Script, [string]$Version = '', [string]$To = '')
function Invoke-WebRequest([string]$Uri, [string]$OutFile, [switch]$UseBasicParsing) {
    Add-Content (Join-Path $env:SERVER 'asked') $Uri
    Copy-Item (Join-Path $env:SERVER $Uri.Substring($env:RELEASES.Length)) $OutFile -ErrorAction Stop
}
# only Windows runs a program out of an archive without a mark on it
if ($IsWindows -eq $false) {
    function Expand-Archive([string]$LiteralPath, [string]$DestinationPath) {
        Microsoft.PowerShell.Archive\Expand-Archive -LiteralPath $LiteralPath -DestinationPath $DestinationPath
        chmod -R u+x $DestinationPath
    }
}
& $Script -Version $Version -To $To
";

/// The PowerShell of Windows itself comes first, since that is the one that everybody has
fn shell() -> Option<&'static str> {
    let shells: &[&str] = if cfg!(windows) {
        &["powershell", "pwsh"]
    } else {
        &["pwsh"]
    };
    let starts = |name: &&&str| {
        let mut command = Command::new(name);
        let done = command.args(["-NoProfile", "-Command", "exit 0"]).output();
        done.is_ok_and(|output| output.status.success())
    };
    shells.iter().find(starts).copied()
}

/// A home, and a server with releases
struct World {
    folder: TempDir,
    shell: &'static str,
}

impl World {
    fn new() -> Option<Self> {
        let Some(shell) = shell() else {
            if cfg!(windows) {
                panic!("Windows has a PowerShell");
            }
            eprintln!("skipped, as there is no PowerShell here");
            return None;
        };
        let own = Self {
            folder: tempfile::tempdir().expect("a folder"),
            shell,
        };
        for folder in ["home", "server"] {
            fs::create_dir(own.at(folder)).expect("a folder");
        }
        fs::write(own.at("run.ps1"), DOWNLOAD).expect("a file");
        Some(own)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Puts an archive on the server, as the release of a version and as the newest one. Its program is the one of this crate, which
    /// also knows `--version`, or a file that is no program
    fn release(&self, version: &str, runs: bool) {
        let place = self.at(&format!("server/download/v{version}"));
        let name = format!("{PROGRAM}-{version}-windows-x64");
        let inside = place.join(&name);
        fs::create_dir_all(&inside).expect("a folder");
        let program = inside.join(format!("{PROGRAM}.exe"));
        if runs {
            fs::copy(env!("CARGO_BIN_EXE_feruscad-release"), program).expect("a program");
        } else {
            fs::write(program, "no program").expect("a file");
        }
        fs::write(inside.join("LICENSE"), version).expect("a file");
        let zip = format!(
            "Compress-Archive {name} {name}.zip; $sum = (Get-FileHash {name}.zip).Hash.ToLower(); \
             [IO.File]::WriteAllText(\"$PWD/SHA256SUMS\", \"$sum  {name}.zip`n\")"
        );
        let mut command = Command::new(self.shell);
        command.args(["-NoProfile", "-Command", &zip]);
        let output = command.current_dir(&place).output().expect("a shell");
        assert!(output.status.success(), "{output:?}");
        let latest = self.at("server/latest/download");
        let _ = fs::remove_dir_all(&latest);
        fs::create_dir_all(&latest).expect("a folder");
        for file in [format!("{name}.zip"), "SHA256SUMS".to_owned()] {
            fs::copy(place.join(&file), latest.join(&file)).expect("a file");
        }
    }

    fn run(&self, arguments: &[&str]) -> Output {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../release/install.ps1");
        let home = self.at("home").into_os_string();
        let home = home.into_string().expect("text");
        // the PowerShell of Windows puts its home together from the letter of a drive and the rest
        let (drive, rest) = home.split_at(2);
        let mut command = Command::new(self.shell);
        command
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(self.at("run.ps1"))
            .arg("-Script")
            .arg(script)
            .args(arguments)
            .env("OS", "Windows_NT")
            .env("HOMEDRIVE", drive)
            .env("HOMEPATH", rest)
            // and a newer one takes the first of these there, and the second elsewhere
            .env("USERPROFILE", &home)
            .env("HOME", &home)
            .env("SERVER", self.at("server"))
            .env("RELEASES", format!("{REPOSITORY}/releases/"))
            .current_dir(self.at("home"));
        command.output().expect("a shell")
    }

    fn installs(&self, arguments: &[&str]) -> String {
        let output = self.run(arguments);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn refuses(&self, arguments: &[&str], words: &str) {
        let output = self.run(arguments);
        assert_eq!(output.status.code(), Some(1), "{words}: {output:?}");
        // it breaks lines and colors them as wide as the window is
        let said = String::from_utf8_lossy(&output.stderr);
        let plain = |text: &str| -> String {
            let mut out = String::new();
            let mut is_color = false;
            for own in text.chars() {
                match own {
                    '\u{1b}' => is_color = true,
                    'm' if is_color => is_color = false,
                    _ if is_color || own.is_whitespace() || own == '|' => {}
                    _ => out.push(own),
                }
            }
            out
        };
        assert!(
            plain(&said).contains(&plain(words)),
            "no {words:?} in {said}"
        );
    }

    /// What lies in a folder of the home. The home itself also has what PowerShell keeps there
    fn files(&self, folder: &str) -> Vec<String> {
        let mut all: Vec<String> = fs::read_dir(self.at("home").join(folder))
            .expect("a folder")
            .map(|own| {
                own.expect("a file")
                    .file_name()
                    .into_string()
                    .expect("text")
            })
            .collect();
        all.sort();
        all
    }
}

#[test]
fn the_newest_release_goes_into_a_hidden_folder_of_the_home() {
    let Some(world) = World::new() else { return };
    world.release("0.1.0", true);
    world.release("0.2.0", true);
    let said = world.installs(&[]);
    assert!(said.contains("FerusCAD is in "), "{said}");
    assert!(said.contains("SetEnvironmentVariable('Path', '"), "{said}");
    let folder = format!(".{PROGRAM}");
    assert_eq!(world.files(&folder), ["LICENSE", "feruscad.exe"]);
    let licence = world.at("home").join(folder).join("LICENSE");
    assert_eq!(fs::read_to_string(licence).expect("a file"), "0.2.0");
    let asked = fs::read_to_string(world.at("server/asked")).expect("what it asked for");
    let from = format!("{REPOSITORY}/releases/latest/download");
    assert_eq!(
        asked.lines().collect::<Vec<_>>(),
        [
            format!("{from}/SHA256SUMS"),
            format!("{from}/{PROGRAM}-0.2.0-windows-x64.zip")
        ]
    );
}

#[test]
fn a_version_and_a_folder_can_be_named_and_a_newer_one_replaces_it() {
    let Some(world) = World::new() else { return };
    world.release("0.1.0", true);
    world.release("0.2.0", true);
    world.installs(&["-Version", "v0.1.0", "-To", "my tools"]);
    let licence = || fs::read_to_string(world.at("home/my tools/LICENSE")).expect("a file");
    assert_eq!(licence(), "0.1.0");
    fs::write(world.at("home/my tools/mine.txt"), "mine").expect("a file");
    world.installs(&["-To", "my tools"]);
    assert_eq!(licence(), "0.2.0");
    assert_eq!(
        world.files("my tools"),
        ["LICENSE", "feruscad.exe", "mine.txt"]
    );
}

#[test]
fn what_is_not_as_it_should_be_leaves_nothing() {
    let Some(world) = World::new() else { return };
    world.refuses(&[], "cannot download https://github.com/");
    world.refuses(&["-Version", "../../other"], "is no version");
    world.refuses(&["-Version", "v"], "is no version");
    world.release("0.2.0", false);
    world.refuses(&[], "feruscad does not run on this system");

    let archive = world.at("server/latest/download/feruscad-0.2.0-windows-x64.zip");
    fs::write(archive, "changed").expect("a file");
    world.refuses(&[], "Nothing is installed. Try it again");
    // dots of a version are dots, and a page of a web server is no list
    let sums = world.at("server/download/v0.2.0/SHA256SUMS");
    let other = format!("{}  {PROGRAM}-0x2x0-windows-x64.zip\n", "0".repeat(64));
    fs::write(&sums, other).expect("a file");
    world.refuses(&["-Version", "0.2.0"], "has nothing for windows-x64");
    fs::write(&sums, "<html>not found</html>").expect("a file");
    world.refuses(&["-Version", "0.2.0"], "has nothing for windows-x64");
    assert!(!world.at(&format!("home/.{PROGRAM}")).exists());
}

#[test]
fn folders_of_somebody_else_stay_as_they_are() {
    let Some(world) = World::new() else { return };
    world.release("0.2.0", true);
    fs::create_dir(world.at("home/photos")).expect("a folder");
    fs::write(world.at("home/photos/cat.png"), "cat").expect("a file");
    world.refuses(&["-To", "photos"], "has other files in it");
    world.refuses(&["-To", "photos/cat.png"], "is no folder");
    assert_eq!(world.files("photos"), ["cat.png"]);
    // another install, or one that was killed
    fs::create_dir_all(world.at("home/tools/.new")).expect("a folder");
    world.refuses(&["-To", "tools"], "another install is running");
    assert_eq!(world.files("tools"), [".new"]);
    fs::remove_dir(world.at("home/tools/.new")).expect("a folder");
    world.installs(&["-To", "tools"]);
}
