# Install FerusCAD

The programs run without anything else to install, and without a network. They are in one folder of yours, together with their licences,
and nothing outside of it changes.

| System | Processor |
| --- | --- |
| Linux, any distribution, also one without glibc | x86_64, arm64 |
| macOS 11 or newer | chips of Apple, Intel |
| Windows 10 or newer | x86_64 |

There are three ways to get them. Each gives the same command `feruscad`:

| Way | Line | Needs |
| --- | --- | --- |
| a script | `curl ... \| sh` or `irm ... \| iex`, as below | nothing else |
| [Cargo](#with-cargo) | `cargo install --locked feruscad-cli` or `cargo binstall feruscad-cli` | Rust |
| [npm](#with-npm) | `npm i -g feruscad` or `npx feruscad` | Node 18 or newer |

FerusCAD 0.1.0 has yet to ship. Until the first release is out, none of them finds anything. [Build from source](../README.md#build) to try
FerusCAD before the release or to use it on another system.

## Linux and macOS

```sh
curl -fsSL https://github.com/praveenperera/feruscad/releases/latest/download/install.sh | sh
```

This takes the newest release into `~/.feruscad`. The [script](../release/install.sh) is short, so read it first if you like. It finds your
system, downloads one archive, compares its checksum, and tries the program before it puts anything in place. If one of these fails it says
why, and an earlier version stays as it was. It never asks for the password of an administrator, and refuses to run with `sudo`.

At the end it prints the line that makes your shell find the programs by their names. Add that line to the start file of your shell yourself.

Another version or folder goes at the end of the command:

```sh
curl -fsSL https://github.com/praveenperera/feruscad/releases/latest/download/install.sh | sh -s -- --version 0.1.0 --to ~/tools/cad
```

The folder has to be new or empty, or have an earlier version in it.

## Windows

Paste this into PowerShell:

```powershell
irm https://github.com/praveenperera/feruscad/releases/latest/download/install.ps1 | iex
```

The [script](../release/install.ps1) does the same as the one above, into `.feruscad` in your home, and keeps to the same rules. At the end it
prints the line that adds the folder to the search path of your account. Another version or folder goes at the end of this one:

```powershell
& ([scriptblock]::Create((irm https://github.com/praveenperera/feruscad/releases/latest/download/install.ps1))) -Version 0.1.0 -To C:\tools\cad
```

## With Cargo

```sh
cargo binstall feruscad-cli          # takes the program out of the release
cargo install --locked feruscad-cli  # builds it from its source
```

The first one needs [cargo-binstall](https://github.com/cargo-bins/cargo-binstall). The second one works on any system that Rust builds for.
The compiler takes up to 6 GB for it, so add `-j 2` with little memory. The crates `feruscad-check` and `feruscad-view` have the programs that
judge and draw finished files.

## With npm

```sh
npm i -g feruscad
npx feruscad check starter.fcad  # or without an install
```

npm takes the program for your system out of a package of its own, such as `@feruscad/linux-x64`. That is an optional dependency, so it is missing
after an install with `--omit=optional`. No script runs at the install, so `--ignore-scripts`, `pnpm` and `bun` work too.

## Try it

A box with a lid is a good first model. This gets it, checks it, and writes files for a slicer:

```sh
curl -fsSLO https://raw.githubusercontent.com/praveenperera/feruscad/master/rust/models/starter.fcad
feruscad check starter.fcad width=80mm
feruscad export starter.fcad width=80mm --out box
```

Look at `box/pictures/overview.png`, also open `box/viewer.html` in a browser, and then open `box/starter.3mf` in OrcaSlicer. [language.md](language.md) goes on from there.

## By hand

Each [release](https://github.com/praveenperera/feruscad/releases) has an archive for each system, and `SHA256SUMS` with their checksums. Put
both into one folder and compare them, on Linux with `sha256sum --check --ignore-missing SHA256SUMS`, and on macOS with
`shasum -a 256 --check --ignore-missing SHA256SUMS`. Then unpack the archive wherever you want it.

An archive has four programs: `feruscad`, and three more that judge, compare and draw finished files. The scripts put all of them into the folder.
Cargo and npm only bring the first one.

The programs are not signed. A browser marks what it downloads, and then macOS and Windows refuse to start them. After you compared the
checksum, take the mark away with `xattr -dr com.apple.quarantine FOLDER` on macOS, or with `Unblock-File` for the archive on Windows before
you unpack it. The ways above leave no such mark.

A checksum that agrees tells that nothing broke on the way. It comes from the same place as the archive, so it does not tell who made it.

## Update and remove

Run the script again for the newest release. The files that you put into the folder yourself stay there. To remove it all, delete the folder,
and the line in the start file of your shell or the folder in the search path of your account.

`cargo install` and `cargo binstall` update it when they run again, and `cargo uninstall feruscad-cli` removes it. For npm these are
`npm i -g feruscad@latest` and `npm rm -g feruscad`.

On Windows an export also leaves an empty file in the temporary folder, whose name begins with `feruscad-` and ends with `.lock`. You can delete it
while no export runs.
