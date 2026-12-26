# install.ps1 [-Version 0.1.0] [-To FOLDER]: puts the programs of a release into a folder of yours, on Windows. Without -Version it takes
# the newest release, and without -To a hidden folder in your home with the name of the program
# It downloads one archive from GitHub, compares its checksum, tries the program, and only then puts the files in place. Nothing outside
# that folder changes, and nobody has to be an administrator. To remove it all, delete the folder
param([string]$Version = '', [string]$To = '')

# a block of its own, so that nothing stays behind in a window where somebody pasted this
& {
    param([string]$Version, [string]$To)
    $product = 'FerusCAD'
    $program = 'feruscad'
    $repository = 'https://github.com/praveenperera/feruscad'
    $system = 'windows-x64'

    # the first thing that fails ends it
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    function Stop-Install([string]$Why) { throw "install: $Why" }

    if ($env:OS -ne 'Windows_NT') { Stop-Install "this script is for Windows. $repository/blob/master/rust/docs/install.md says how it goes on Linux and macOS" }
    if (-not [Environment]::Is64BitOperatingSystem) { Stop-Install "there is no $product for a Windows with 32 bits" }
    # the PowerShell of Windows 10 does not take it by itself everywhere, and GitHub wants it
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    if ($Version -ne '') {
        $asked = $Version
        $Version = $Version -creplace '^v', ''
        if ($Version -cnotmatch '\A[0-9A-Za-z][0-9A-Za-z.-]*\z') { Stop-Install "$asked is no version, such as 0.1.0" }
    }
    if ($To -eq '') { $To = Join-Path $HOME ".$program" }
    $folder = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($To)

    # a folder with files of somebody else stays as it is, and one with an earlier version gets the new one
    $made = $false
    if (-not (Test-Path -LiteralPath $folder)) {
        New-Item -ItemType Directory -Path $folder | Out-Null
        $made = $true
    } elseif (-not (Test-Path -LiteralPath $folder -PathType Container)) {
        Stop-Install "$folder is there and is no folder. Take another one with -To"
    } elseif (-not (Test-Path -LiteralPath (Join-Path $folder "$program.exe"))) {
        $others = @(Get-ChildItem -LiteralPath $folder -Force | Where-Object { $_.Name -ne '.new' })
        if ($others.Count -gt 0) { Stop-Install "$folder has other files in it. Take an empty or a new folder with -To" }
    }
    $work = Join-Path $folder '.new'
    try { New-Item -ItemType Directory -Path $work | Out-Null }
    catch { Stop-Install "cannot write there, or another install is running. If none is, delete $work" }

    try {
        $from = "$repository/releases/latest/download"
        $named = '[0-9A-Za-z.-]+'
        if ($Version -ne '') {
            $from = "$repository/releases/download/v$Version"
            $named = [regex]::Escape($Version)
        }
        $sums = Join-Path $work 'sums'
        try { Invoke-WebRequest "$from/SHA256SUMS" -OutFile $sums -UseBasicParsing }
        catch { Stop-Install "cannot download $from/SHA256SUMS. Is there such a release, and a network?" }
        # each line is a checksum and the name of an archive, which has the version in it
        $lines = @(Get-Content -LiteralPath $sums | Where-Object { $_ -cmatch "^[0-9a-f]{64}  $program-$named-$system\.zip$" })
        if ($lines.Count -eq 0) { Stop-Install "that release has nothing for $system. See $repository/releases" }
        if ($lines.Count -gt 1) { Stop-Install "that release has more than one archive for $system" }
        $wanted, $name = $lines[0] -split '  '

        Write-Output "downloading $name"
        $archive = Join-Path $work $name
        try { Invoke-WebRequest "$from/$name" -OutFile $archive -UseBasicParsing }
        catch { Stop-Install "cannot download $from/$name" }
        $found = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($found -cne $wanted) { Stop-Install "$name has the checksum $found, and it should be $wanted. Nothing is installed. Try it again" }

        try { Expand-Archive -LiteralPath $archive -DestinationPath $work }
        catch { Stop-Install "cannot unpack $name" }
        $new = Join-Path $work ($name -replace '\.zip$', '')
        $said = $null
        try { $said = & (Join-Path $new "$program.exe") --version } catch { $said = $null }
        if ($null -eq $said -or $LASTEXITCODE -ne 0) { Stop-Install "$program does not run on this system. Nothing is installed" }
        # the licences go first, since no program is to be without them
        $files = @(Get-ChildItem -LiteralPath $new -Force | Sort-Object { $_.Extension -eq '.exe' }, Name)
        try { foreach ($file in $files) { Move-Item -LiteralPath $file.FullName -Destination $folder -Force } }
        catch { Stop-Install "cannot replace the files in $folder. Close every program of $product, and run this again" }
        Write-Output "$product is in ${folder}: $said"
    } finally {
        # what went wrong before is worth more than a file that does not go away
        Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
        if ($made -and @(Get-ChildItem -LiteralPath $folder -Force).Count -eq 0) { Remove-Item -LiteralPath $folder -Force -ErrorAction SilentlyContinue }
    }

    if (($env:Path -split [IO.Path]::PathSeparator) -notcontains $folder) {
        $quoted = $folder -replace "'", "''"
        Write-Output "To call it by its name, run this line once and open a new window:
  [Environment]::SetEnvironmentVariable('Path', '$quoted;' + [Environment]::GetEnvironmentVariable('Path', 'User'), 'User')"
    }
} $Version $To
