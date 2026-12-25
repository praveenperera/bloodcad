# Install FerusCAD

The programs run without anything else to install, and without a network. They are in one folder of yours, together with their licences,
and nothing outside of it changes.

| System | Processor |
| --- | --- |
| Linux, any distribution, also one without glibc | x86_64, arm64 |
| macOS 11 or newer | chips of Apple, Intel |
| Windows 10 or newer | x86_64 |

Until the first release is out, the installer says that it finds none. The [README](../README.md#build) says how to build the programs
yourself, which is also the way for any other system.

## Linux and macOS

```sh
curl -fsSL https://raw.githubusercontent.com/praveenperera/feruscad/master/rust/release/install.sh | sh
```

This takes the newest release into `~/.feruscad`. The [script](../release/install.sh) is short, so read it first if you like. It finds your
system, downloads one archive, compares its checksum, and tries the program before it puts anything in place. If one of these fails it says
why, and an earlier version stays as it was. It never asks for the password of an administrator, and refuses to run with `sudo`.

At the end it prints the line that makes your shell find the programs by their names. Add that line to the start file of your shell yourself.

Another version or folder goes at the end of the command:

```sh
curl -fsSL https://raw.githubusercontent.com/praveenperera/feruscad/master/rust/release/install.sh | sh -s -- --version 0.1.0 --to ~/tools/cad
```

The folder has to be new or empty, or have an earlier version in it.

## Windows

Paste this into PowerShell. It does the same by hand:

```powershell
& {
    $program = "feruscad"
    $repository = "https://github.com/praveenperera/feruscad"
    $folder = "$HOME\.$program"

    # the first thing that fails ends it
    $ErrorActionPreference = "Stop"
    $ProgressPreference = "SilentlyContinue"
    $new = "$folder\.new"
    if (Test-Path $new) { Remove-Item $new -Recurse -Force }
    New-Item $new -ItemType Directory | Out-Null
    try {
        $from = "$repository/releases/latest/download"
        Invoke-WebRequest "$from/SHA256SUMS" -OutFile "$new\SHA256SUMS" -UseBasicParsing
        # a line has the checksum and the name of an archive
        $pattern = "^([0-9a-f]{64})  ($program-[0-9A-Za-z.-]+-windows-x64\.zip)$"
        $lines = @(Select-String -Path "$new\SHA256SUMS" -Pattern $pattern)
        if ($lines.Count -eq 0) { throw "that release has nothing for Windows" }
        if ($lines.Count -gt 1) { throw "that release has more than one archive for Windows" }
        $wanted = $lines[0].Matches[0].Groups[1].Value
        $name = $lines[0].Matches[0].Groups[2].Value
        Invoke-WebRequest "$from/$name" -OutFile "$new\$name" -UseBasicParsing
        if ((Get-FileHash "$new\$name" -Algorithm SHA256).Hash -ne $wanted) { throw "$name has another checksum. Nothing is installed" }
        Expand-Archive "$new\$name" $new
        $unpacked = "$new\$($name -replace '\.zip$')"
        & "$unpacked\$program.exe" --version
        if ($LASTEXITCODE -ne 0) { throw "$program does not run on this system. Nothing is installed" }
        Move-Item "$unpacked\*" $folder -Force
    } finally {
        if (Test-Path $new) { Remove-Item $new -Recurse -Force }
    }
}
```

To call the programs by their names, add the folder to the search path of your account, and open a new window:

```powershell
[Environment]::SetEnvironmentVariable("Path", "$HOME\.feruscad;" + [Environment]::GetEnvironmentVariable("Path", "User"), "User")
```

## Try it

`feruscad demo` builds a pipe clamp, checks it, writes its files and opens it in your browser.

A box with a lid is a good first model. This gets it, checks it, and writes files for a slicer:

```sh
curl -fsSLO https://raw.githubusercontent.com/praveenperera/feruscad/master/rust/models/starter.fcad
feruscad check starter.fcad width=80mm
feruscad export starter.fcad width=80mm --out box
```

Look at `box/pictures/overview.png`, also open `box/viewer.html` in a browser, and then open `box/starter.3mf` in OrcaSlicer. [language.md](language.md) goes on from there.

## Without the script

Each [release](https://github.com/praveenperera/feruscad/releases) has an archive for each system, and `SHA256SUMS` with their checksums. Put
both into one folder and compare them, on Linux with `sha256sum --check --ignore-missing SHA256SUMS`, and on macOS with
`shasum -a 256 --check --ignore-missing SHA256SUMS`. Then unpack the archive wherever you want it.

The programs are not signed. A browser marks what it downloads, and then macOS and Windows refuse to start them. After you compared the
checksum, take the mark away with `xattr -dr com.apple.quarantine FOLDER` on macOS, or with `Unblock-File` for the archive on Windows before
you unpack it. The ways above leave no such mark.

A checksum that agrees tells that nothing broke on the way. It comes from the same place as the archive, so it does not tell who made it.

## Update and remove

Run the installer again for the newest release. The files that you put into the folder yourself stay there. To remove it all, delete the folder,
and the line in the start file of your shell.

On Windows an export also leaves an empty file in the temporary folder, whose name begins with `feruscad-` and ends with `.lock`. You can delete it
while no export runs.
