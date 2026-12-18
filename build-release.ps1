<#
.SYNOPSIS
    Builds a release binary and drops it into <OutputRoot>\neumann-control-<version>\ (on Linux
    <OutputRoot>/neumann-control-<version>-linux-x86_64/). Each
    build raises the patch of the version in VERSION (0.1.0 -> 0.1.1) once the gate has passed
    and commits that alone; -KeepVersion builds the version as it is (a rebuild). OutputRoot
    defaults to release\ in the repository. A release folder that already holds files is refused
    unless -Force is given.
#>
[CmdletBinding()]
param(
    [string] $OutputRoot = 'release',
    [switch] $Force,
    [switch] $KeepVersion
)

$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

# $IsWindows does not exist in Windows PowerShell 5.1; this works in both.
$onWindows = $env:OS -eq 'Windows_NT'
$executable = if ($onWindows) { 'neumann-control.exe' } else { 'neumann-control' }
$folderSuffix = if ($onWindows) { '' } else { '-linux-x86_64' }
# The shipped licence list names this system's libraries only (about.toml checks both).
$licenceTarget = if ($onWindows) { 'x86_64-pc-windows-msvc' } else { 'x86_64-unknown-linux-gnu' }
# The newest glibc the Linux binary may ask for: Ubuntu 24.04's; Debian 13 has 2.41. Built on a
# newer system, the floor rises unseen (Ubuntu 26.04 asked for 2.43) and the build does not start.
$glibcFloor = [version]'2.39'
# The one list of what a release folder holds; anything else in it fails the build.
$releaseFiles = @($executable, 'neumann-control-manual.html', 'LICENSE', 'THIRD-PARTY-LICENSES.html', 'SHA256SUMS')
# The product version; Cargo.toml stays at 0.0.0 (see crates/app/build.rs).
$versionFile = 'VERSION'
# A workspace crate as the licence list names one: name, space, version.
$ownCrates = 'neumann-control-(app|core|manual) \d'

function Invoke-Step {
    param([string] $Name, [scriptblock] $Command)
    Write-Host ""
    Write-Host "=== $Name" -ForegroundColor Cyan
    $global:LASTEXITCODE = 0
    & $Command
    if ($LASTEXITCODE -ne 0) {
        Write-Host ""
        Write-Host "FAILED: $Name" -ForegroundColor Red
        exit 1
    }
}

function Assert-Tool {
    param([string] $Name, [string] $InstallHint)
    if (-not (Get-Command $Name -ErrorAction SilentlyContinue)) {
        Write-Host "FAILED: $Name is not installed. $InstallHint" -ForegroundColor Red
        exit 1
    }
}

function Assert-CleanTree {
    $status = git status --porcelain
    # A git that cannot run prints nothing, which would otherwise read as a clean tree.
    if ($LASTEXITCODE -ne 0) {
        Write-Host "FAILED: git status did not run; cannot prove the release maps to a commit" -ForegroundColor Red
        exit 1
    }
    if ($status) {
        Write-Host "FAILED: working tree is dirty; a release must map to a commit" -ForegroundColor Red
        exit 1
    }
}

function Get-ProductVersion {
    [System.IO.File]::ReadAllText((Resolve-Path $versionFile)).Trim()
}

# Only the patch moves: the version stays below 1.0 until a release says otherwise.
function Get-NextPatch {
    param([string] $Version)
    if ($Version -notmatch '^(\d+)\.(\d+)\.(\d+)$') { throw "version $Version is not major.minor.patch" }
    "$($Matches[1]).$($Matches[2]).$([int]$Matches[3] + 1)"
}

function Set-ProductVersion {
    param([string] $Version)
    $path = (Resolve-Path $versionFile).Path
    [System.IO.File]::WriteAllText($path, "$Version`n", (New-Object System.Text.UTF8Encoding $false))
}

Assert-Tool 'cargo-about' 'Install with: cargo install cargo-about --locked'
if (-not $onWindows) { Assert-Tool 'objdump' 'Install binutils.' }
Assert-CleanTree

$version = Get-ProductVersion
if (-not $KeepVersion) { $version = Get-NextPatch $version }

# Checked before the gate: a rerun must not silently replace an exe already built.
# Absolute: .NET file calls resolve relative paths against the process directory, not Set-Location.
$root = if ([System.IO.Path]::IsPathRooted($OutputRoot)) { $OutputRoot } else { Join-Path $PSScriptRoot $OutputRoot }
# Only the default root (ignored by git) is created; a given root must exist, so a typo does
# not invent a folder somewhere.
if ($OutputRoot -eq 'release') { New-Item -ItemType Directory -Force -Path $root | Out-Null }
if (-not (Test-Path -LiteralPath $root -PathType Container)) {
    Write-Host "FAILED: output root $root does not exist" -ForegroundColor Red
    exit 1
}
$releaseDirectory = Join-Path (Resolve-Path -LiteralPath $root).Path "neumann-control-$version$folderSuffix"
$holdsEarlierBuild = (Test-Path -LiteralPath $releaseDirectory) -and @(Get-ChildItem -LiteralPath $releaseDirectory -Force).Count -gt 0
if ($holdsEarlierBuild -and -not $Force) {
    Write-Host "FAILED: $releaseDirectory already holds files; pass -Force to overwrite them" -ForegroundColor Red
    exit 1
}

Invoke-Step 'Quality gates' { & (Join-Path $PSScriptRoot 'check.ps1') }

if (-not $KeepVersion) {
    Invoke-Step "Raise the version to $version" {
        Set-ProductVersion $version
        git add $versionFile
        if ($LASTEXITCODE -ne 0) { return }
        # Only VERSION: anything else staged meanwhile (another program in the same tree) stays
        # out of the version commit.
        git commit -q -m "Bump version to $version" -- $versionFile
    }
}

Invoke-Step 'Build release binary' { cargo build --release --locked -p neumann-control-app }

# Where Cargo put it: a CARGO_TARGET_DIR or a config elsewhere moves it from target/release,
# where an older build could still lie.
$metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) {
    Write-Host 'FAILED: cargo metadata did not run; cannot find the built binary' -ForegroundColor Red
    exit 1
}
$builtBinary = Join-Path (Join-Path $metadata.target_directory 'release') $executable

if ($onWindows) {
    Invoke-Step 'Check the exe needs only DLLs of Windows itself' {
        & (Join-Path $PSScriptRoot 'check-imports.ps1') -Path $builtBinary
    }
} else {
    Invoke-Step "Check the binary needs no glibc newer than $glibcFloor" {
        $needed = objdump -T $builtBinary |
            Select-String -Pattern 'GLIBC_([0-9.]+)' -AllMatches |
            ForEach-Object { $_.Matches } |
            ForEach-Object { [version]$_.Groups[1].Value } |
            Sort-Object |
            Select-Object -Last 1
        if ($LASTEXITCODE -ne 0) { return }
        if (-not $needed) {
            Write-Host 'objdump names no glibc version in the binary' -ForegroundColor Red
            $global:LASTEXITCODE = 1
            return
        }
        Write-Host "The binary needs glibc $needed"
        if ($needed -gt $glibcFloor) { $global:LASTEXITCODE = 1 }
    }
}

New-Item -ItemType Directory -Force -Path $releaseDirectory | Out-Null
Copy-Item $builtBinary $releaseDirectory
Copy-Item 'LICENSE' $releaseDirectory

# The app opens this file from its own folder (help.rs names it the same).
$manualPath = Join-Path $releaseDirectory 'neumann-control-manual.html'
Invoke-Step 'Generate the manual' {
    cargo run --release --locked -q -p neumann-control-manual -- README.md $manualPath
}

$licensesPath = Join-Path $releaseDirectory 'THIRD-PARTY-LICENSES.html'
Invoke-Step 'Generate third-party licenses' {
    # The app's graph only: the manual generator is not part of what ships.
    cargo about generate -m crates/app/Cargo.toml --target $licenceTarget --locked --fail -c about.toml about.hbs -o $licensesPath
    if ($LASTEXITCODE -ne 0) { return }
    # Our own crates are not third-party, and their Cargo version is a fixed 0.0.0.
    if (Select-String -LiteralPath $licensesPath -Pattern $ownCrates -Quiet) {
        Write-Host "THIRD-PARTY-LICENSES.html lists the app's own crates" -ForegroundColor Red
        $global:LASTEXITCODE = 1
    }
}

$sumsPath = Join-Path $releaseDirectory 'SHA256SUMS'
$sumLines = $releaseFiles |
    Where-Object { $_ -ne 'SHA256SUMS' } |
    ForEach-Object { "$((Get-FileHash (Join-Path $releaseDirectory $_) -Algorithm SHA256).Hash.ToLower())  $_" }
# Plain LF and no byte order mark: `sha256sum -c` reads the list on any platform,
# while Set-Content would write CRLF and -Encoding utf8 a BOM on PowerShell 5.1.
[System.IO.File]::WriteAllText($sumsPath, (($sumLines -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding $false))

# With -Force the folder is reused, so a stray file from earlier would ship unnoticed.
$present = @(Get-ChildItem -LiteralPath $releaseDirectory -Force | ForEach-Object { $_.Name })
$unexpected = @($present | Where-Object { $releaseFiles -notcontains $_ })
$missing = @($releaseFiles | Where-Object { $present -notcontains $_ })
if ($unexpected -or $missing) {
    $unexpected | ForEach-Object { Write-Host "  unexpected: $_" }
    $missing | ForEach-Object { Write-Host "  missing: $_" }
    Write-Host "FAILED: $releaseDirectory does not hold exactly $($releaseFiles -join ', ')" -ForegroundColor Red
    exit 1
}
Assert-CleanTree

Write-Host ""
Write-Host "Release written to $releaseDirectory" -ForegroundColor Green
