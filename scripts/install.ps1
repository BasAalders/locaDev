# locaDev first install (design §6.10). Run in PowerShell:
#   powershell -ExecutionPolicy Bypass -File install.ps1
# It checks the build tools, clones locaDev into its own source folder, builds it
# and runs the installer. Running it again rebuilds from the newest `main`: the way
# back if an update ever leaves the app unable to start.

$ErrorActionPreference = 'Stop'
$Repo = 'https://github.com/BasAalders/locaDev.git'
$FamilyUi = 'BasAalders/family-ui'
$Data = Join-Path $env:LOCALAPPDATA 'locaDev'
$Source = Join-Path $Data 'source'

function Say($text) { Write-Host "==> $text" -ForegroundColor Cyan }
function Fail($text) { Write-Host "`n$text" -ForegroundColor Red; exit 1 }
function Has($cmd) { [bool](Get-Command $cmd -ErrorAction SilentlyContinue) }
# A check: true if the command worked. Its output is dropped, but its error
# stream is left on screen, unredirected: that is where Git Credential Manager
# asks you to sign in, and a hidden question would wait forever. (Unredirected,
# Windows PowerShell 5.1 also doesn't turn that stream into fatal errors.)
function Works($exe, [string[]]$argv) {
    $ErrorActionPreference = 'Continue'
    try { & $exe @argv > $null; return ($LASTEXITCODE -eq 0) }
    catch { return $false }
}
function Run($exe, [string[]]$argv) {
    & $exe @argv
    if ($LASTEXITCODE -ne 0) { Fail "This step failed: $exe $($argv -join ' ')" }
}

# 1. Build tools: list everything that is missing, with the winget line for it.
Say 'Checking the build tools'
$missing = @()
if (-not (Has 'git')) { $missing += 'Git:                  winget install --id Git.Git -e' }
$npmMajor = 0
if (Has 'npm') { try { $npmMajor = [int]((npm --version) -split '\.')[0] } catch { $npmMajor = 0 } }
if (-not (Has 'node') -or $npmMajor -lt 11) {
    $missing += 'Node.js with npm 11:  winget install --id OpenJS.NodeJS.LTS -e   (then: npm install -g npm@11)'
}
if (-not (Has 'cargo') -or -not (Has 'rustup')) { $missing += 'Rust:                 winget install --id Rustlang.Rustup -e' }
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$msvc = $false
if (Test-Path $vswhere) {
    $found = & $vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    $msvc = [bool]$found
}
if (-not $msvc) {
    $missing += 'C++ Build Tools:      winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"'
}
if ($missing.Count -gt 0) {
    Write-Host "`nThese are missing. Install them, open a new PowerShell window and run this script again:`n" -ForegroundColor Yellow
    $missing | ForEach-Object { Write-Host "  $_" }
    exit 1
}

# 2. GitHub access to both private repositories, with this PC's own login.
Say 'Checking GitHub access (sign in if git asks)'
if (-not (Works git @('ls-remote', $Repo, 'HEAD'))) { Fail "git cannot read $Repo. Sign in to GitHub with git on this PC (Git Credential Manager), then try again." }
# The lock file names family-ui by SSH. Use HTTPS for it when that works (Git
# Credential Manager), for npm's git only; else SSH must work.
if (Works git @('ls-remote', "https://github.com/$FamilyUi.git", 'HEAD')) {
    $env:GIT_CONFIG_COUNT = '1'
    $env:GIT_CONFIG_KEY_0 = 'url.https://github.com/.insteadOf'
    $env:GIT_CONFIG_VALUE_0 = 'ssh://git@github.com/'
} else {
    if (-not (Works git @('ls-remote', "git@github.com:$FamilyUi.git", 'HEAD'))) { Fail "git cannot read $FamilyUi (the shared look package). Give this PC's GitHub login access to it, then try again." }
}

# 3. The app's own clone (never your working copy).
New-Item -ItemType Directory -Force -Path $Data | Out-Null
if (Test-Path (Join-Path $Source '.git')) {
    Say "Updating $Source"
    Run git @('-C', $Source, 'fetch', 'origin', 'main')
    Run git @('-C', $Source, 'reset', '--hard', 'origin/main')
} else {
    Say "Cloning into $Source"
    Run git @('clone', '--branch', 'main', $Repo, $Source)
}

# 4. Frontend packages.
Say 'Installing the frontend packages'
Push-Location (Join-Path $Source 'frontend')
try { Run npm @('ci') } finally { Pop-Location }

# 5. Build with the version 0.1.<commits on main> and the short commit.
$count = (git -C $Source rev-list --count origin/main).Trim()
$commit = (git -C $Source rev-parse --short HEAD).Trim()
$version = "0.1.$count"
$env:LOCADEV_VERSION = $version
$env:LOCADEV_COMMIT = $commit
# Passed as a file: Windows PowerShell mangles quotes in native arguments.
$versionFile = Join-Path $Data 'build-version.json'
Set-Content -Path $versionFile -Value "{`"version`": `"$version`"}" -Encoding ASCII
Say "Building locaDev $version ($commit). The first build takes a while."
Push-Location (Join-Path $Source 'src-tauri')
try { Run (Join-Path $Source 'frontend\node_modules\.bin\tauri.cmd') @('build', '--config', $versionFile) } finally { Pop-Location }
# The php and node shims for PATH (design §6.14), into the same target folder.
Push-Location $Source
try { Run cargo @('build', '--release', '-p', 'locadev-shim') } finally { Pop-Location }

# 6. Run the installer (per user, no admin).
$setup = Get-ChildItem (Join-Path $Source 'target\release\bundle\nsis') -Filter "*_${version}_x64-setup.exe" | Select-Object -First 1
if (-not $setup) { Fail 'The build finished but no installer was found in target\release\bundle\nsis.' }
# Program files go to Programs\locaDev: the installer's default would be the
# data folder itself. /D must be the last argument and is not quoted.
$programDir = Join-Path $env:LOCALAPPDATA 'Programs\locaDev'
Say "Running $($setup.Name)"
# Wait for the installer only: -Wait would also wait for locaDev when the
# installer's Finish page starts it, and locaDev stays in the tray.
$installer = Start-Process -FilePath $setup.FullName -ArgumentList "/D=$programDir" -PassThru
$installer.WaitForExit()
Say 'Done. Start locaDev from the Start menu.'
