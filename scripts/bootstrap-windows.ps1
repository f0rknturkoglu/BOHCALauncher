#Requires -Version 5.1
<#
.SYNOPSIS
Install missing BOHCA development tools without replacing user configuration.
.DESCRIPTION
Run from any directory after cloning this repository. -CheckOnly makes no changes.
WinGet may request UAC for Git, Node, or Visual Studio. Accept those prompts
yourself; this script never elevates itself or changes security policy.
#>
[CmdletBinding()]
param([switch]$CheckOnly, [switch]$SkipAgents, [switch]$SkipUtilities)

$ErrorActionPreference = 'Stop'
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
if (!(Test-Path -LiteralPath (Join-Path $repo '.git'))) {
    throw 'Clone the BOHCA Git repository before running this script.'
}
if ($env:OS -ne 'Windows_NT' -or ![Environment]::Is64BitOperatingSystem) {
    throw 'This bootstrap requires Windows x64.'
}
$failures = [Collections.Generic.List[string]]::new()
$planned = [Collections.Generic.List[string]]::new()
$cargoRoot = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustVersion = (Select-String -LiteralPath (Join-Path $repo 'rust-toolchain.toml') -Pattern '^channel\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value

function Refresh-ToolPath {
    # Preserve the current process PATH and add newly installed user tools.
    $paths = @((Join-Path $cargoRoot 'bin'), (Join-Path $env:APPDATA 'npm'),
        (Join-Path $env:USERPROFILE '.bun\bin'),
        (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Links'),
        (Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps'),
        (Join-Path $env:ProgramFiles 'Git\cmd'),
        (Join-Path $env:ProgramFiles 'nodejs'))
    foreach ($entry in $paths) {
        if ((Test-Path -LiteralPath $entry) -and ($env:Path -split ';') -notcontains $entry) {
            $env:Path += ";$entry"
        }
    }
}
function Invoke-Step([string]$Name, [scriptblock]$Action) {
    Write-Host "`n[$Name]"
    if ($CheckOnly) { $planned.Add($Name); Write-Host 'Would install/configure'; return }
    try { & $Action } catch {
        $failures.Add("${Name}: $($_.Exception.Message)")
        Write-Warning $failures[$failures.Count - 1]
    }
}
function Invoke-Checked([string]$Exe, [string[]]$Arguments) {
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Exe failed (exit $LASTEXITCODE)." }
}
function Install-WinGetTool([string]$Command, [string]$Id, [string[]]$Extra = @()) {
    if (Get-Command $Command -ErrorAction SilentlyContinue) { Write-Host "Reuse $Command"; return }
    Invoke-Step $Id {
        if (!(Get-Command winget -ErrorAction SilentlyContinue)) {
            throw 'Install Microsoft App Installer (WinGet), then rerun bootstrap.'
        }
        # Resolve the exact current ID/installer before installing; WinGet verifies its hash.
        Invoke-Checked winget (@('show','--id',$Id,'--exact','--source','winget',
            '--accept-source-agreements','--disable-interactivity'))
        Invoke-Checked winget (@('install','--id',$Id,'--exact','--source','winget',
            '--silent','--accept-source-agreements','--accept-package-agreements',
            '--disable-interactivity') + $Extra)
        Refresh-ToolPath
    }
}

Refresh-ToolPath
Write-Host "Repository: $repo"
Write-Host 'User-local Rust/Cargo/agents; Git, Node and VS may require UAC. No automatic login.'
Install-WinGetTool git 'Git.Git'
# App-bundled PowerShell works in Codex; require a standalone install for external terminals.
$standalonePwsh = @((Join-Path $env:ProgramFiles 'PowerShell\7\pwsh.exe'),
    (Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\pwsh.exe')) | Where-Object { Test-Path -LiteralPath $_ }
if (!$standalonePwsh) {
    Invoke-Step 'Standalone PowerShell 7' {
        Invoke-Checked winget @('show','--id','Microsoft.PowerShell','--exact','--source','winget','--accept-source-agreements','--disable-interactivity')
        Invoke-Checked winget @('install','--id','Microsoft.PowerShell','--exact','--source','winget','--scope','user','--silent','--accept-source-agreements','--accept-package-agreements','--disable-interactivity')
    }
}
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = if (Test-Path -LiteralPath $vswhere) {
    & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
}
$vsAny = if (Test-Path -LiteralPath $vswhere) {
    & $vswhere -latest -products '*' -property installationPath
}
$sdk = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\Lib'
$sdkReady = @(Get-ChildItem -LiteralPath $sdk -Directory -ErrorAction SilentlyContinue | Where-Object {
    (Test-Path (Join-Path $_.FullName 'um\x64\kernel32.lib')) -and
    (Test-Path (Join-Path $_.FullName 'ucrt\x64\ucrt.lib'))
}).Count -gt 0
if (!$vs -or !$sdkReady) {
    Invoke-Step 'MSVC C++ Build Tools and Windows SDK (UAC may be required)' {
        Invoke-Checked winget @('show','--id','Microsoft.VisualStudio.2022.BuildTools','--exact','--source','winget','--accept-source-agreements','--disable-interactivity')
        if ($vsAny) {
            # An existing VS instance with an incomplete SDK needs a targeted modify.
            $installer = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\setup.exe'
            $result = Start-Process -FilePath $installer -ArgumentList @('modify','--installPath',('"' + $vsAny + '"'),
                '--add','Microsoft.VisualStudio.Workload.VCTools','--includeRecommended','--passive','--norestart') -WindowStyle Hidden -Wait -PassThru
            if ($result.ExitCode -notin @(0,3010)) { throw "VS modification failed: $($result.ExitCode)" }
        } else {
            Invoke-Checked winget @('install','--id','Microsoft.VisualStudio.2022.BuildTools','--exact','--source','winget',
                '--accept-source-agreements','--accept-package-agreements','--disable-interactivity',
                '--override','--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended')
        }
    }
} else { Write-Host "Reuse MSVC: $vs; Windows SDK: $sdk" }
Install-WinGetTool rustup 'Rustlang.Rustup'
$rustReady = $false
if (Get-Command rustup -ErrorAction SilentlyContinue) {
    $installedToolchains = @(& rustup toolchain list)
    if ($LASTEXITCODE -eq 0 -and ($installedToolchains -match ('^' + [regex]::Escape($rustVersion) + '-x86_64-pc-windows-msvc(?:\s|$)'))) {
        $installedComponents = @(& rustup component list --toolchain $rustVersion --installed)
        $neededComponents = @('rustfmt-x86_64-pc-windows-msvc','clippy-x86_64-pc-windows-msvc',
            'rust-analyzer-x86_64-pc-windows-msvc','rust-src','llvm-tools-x86_64-pc-windows-msvc','rust-std-x86_64-pc-windows-msvc')
        $rustReady = @($neededComponents | Where-Object { $installedComponents -notcontains $_ }).Count -eq 0
    }
}
if ($rustReady) { Write-Host "Reuse pinned Rust $rustVersion and all components" } else {
    Invoke-Step "Rust $rustVersion stable MSVC and components" {
        Invoke-Checked rustup @('toolchain','install',$rustVersion,'--profile','minimal','--target','x86_64-pc-windows-msvc',
            '--component','rustfmt,clippy,rust-analyzer,rust-src,llvm-tools-preview')
    }
}
Install-WinGetTool rg 'BurntSushi.ripgrep.MSVC'
Install-WinGetTool fd 'sharkdp.fd'
Install-WinGetTool fzf 'junegunn.fzf'
Install-WinGetTool bat 'sharkdp.bat'

if (!$SkipUtilities) {
    if (!(Get-Command cargo-binstall -ErrorAction SilentlyContinue)) {
        Invoke-Step 'cargo-binstall 1.25.3 official prebuilt' {
            $stage = Join-Path ([IO.Path]::GetTempPath()) ('bohca-binstall-' + [guid]::NewGuid().ToString('N'))
            New-Item -ItemType Directory -Path $stage | Out-Null
            try {
                $zip = Join-Path $stage 'binstall.zip'
                Invoke-WebRequest -UseBasicParsing 'https://github.com/cargo-bins/cargo-binstall/releases/download/v1.25.3/cargo-binstall-x86_64-pc-windows-msvc.zip' -OutFile $zip
                # GitHub release asset SHA-256, checked 2026-10-15.
                if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne 'de20bf4eefbbc4d90888e32938e4e66808c14bfe122458b2dd7d826821529cd9') {
                    throw 'cargo-binstall archive checksum mismatch.'
                }
                Expand-Archive -LiteralPath $zip -DestinationPath (Join-Path $stage 'unpacked')
                $exe = Get-ChildItem -LiteralPath (Join-Path $stage 'unpacked') -Filter cargo-binstall.exe -Recurse | Select-Object -First 1
                if (!$exe) { throw 'cargo-binstall.exe missing in archive.' }
                $dest = Join-Path $cargoRoot 'bin\cargo-binstall.exe'
                New-Item -ItemType Directory -Force -Path (Split-Path $dest -Parent) | Out-Null
                if (Test-Path -LiteralPath $dest) { throw "Refusing to overwrite $dest" }
                Copy-Item -LiteralPath $exe.FullName -Destination $dest
            } finally {
                $resolved = [IO.Path]::GetFullPath($stage)
                $tempPrefix = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\') + '\bohca-binstall-'
                if (!$resolved.StartsWith($tempPrefix,[StringComparison]::OrdinalIgnoreCase)) { throw 'Unsafe cleanup path.' }
                Remove-Item -LiteralPath $resolved -Recurse -Force
            }
        }
    }
    $packages = [ordered]@{
        'ast-grep'='0.51.0'; 'bacon'='3.26.0'; 'cargo-nextest'='0.9.148';
        'cargo-audit'='0.22.2'; 'cargo-deny'='0.20.2'; 'cargo-machete'='0.9.2';
        'cargo-bloat'='0.12.1'; 'cargo-llvm-cov'='0.9.1'; 'sccache'='0.18.0'; 'just'='1.59.0'
    }
    foreach ($pkg in $packages.GetEnumerator()) {
        if (Get-Command $pkg.Key -ErrorAction SilentlyContinue) { Write-Host "Reuse $($pkg.Key)"; continue }
        Invoke-Step "$($pkg.Key)@$($pkg.Value)" {
            Invoke-Checked cargo-binstall @('--no-confirm','--strategies','crate-meta-data,quick-install',
                '--disable-telemetry','--no-discover-github-token',"$($pkg.Key)@$($pkg.Value)")
        }
    }
}
if (!$SkipAgents) {
    if (!(Get-Command omp -ErrorAction SilentlyContinue)) {
        Install-WinGetTool bun 'Oven-sh.Bun'
        Invoke-Step 'OMP official Bun distribution 18.11.0' {
            $bunVersion = & bun --version
            if ([version]$bunVersion -lt [version]'1.3.14') { throw 'OMP needs Bun >=1.3.14. Upgrade Bun first.' }
            Invoke-Checked bun @('install','-g','@oh-my-pi/pi-coding-agent@18.11.0')
        }
    } else { Write-Host 'Reuse OMP' }
    if (!(Get-Command pi -ErrorAction SilentlyContinue)) {
        Install-WinGetTool node 'OpenJS.NodeJS.LTS'
        Invoke-Step 'Pi official npm distribution 1.2.0' {
            $nodeVersion = [version]((& node --version).Trim().TrimStart('v'))
            if ($nodeVersion -lt [version]'22.19.0') { throw 'Pi needs Node >=22.19. Upgrade Node first.' }
            Invoke-Checked npm.cmd @('install','-g','--ignore-scripts','--no-fund','--no-audit','@earendil-works/pi-coding-agent@1.2.0')
        }
    } else { Write-Host 'Reuse Pi' }
    $codexCommand = Get-Command codex -ErrorAction SilentlyContinue
    $npmCodex = Join-Path $env:APPDATA 'npm\codex.cmd'
    if (!$codexCommand -or ($codexCommand.Source -match '\\OpenAI\\Codex\\bin\\' -and !(Test-Path -LiteralPath $npmCodex))) {
        Install-WinGetTool node 'OpenJS.NodeJS.LTS'
        Invoke-Step 'Codex official CLI 0.162.1 (available outside the desktop app)' {
            Invoke-Checked npm.cmd @('install','-g','--ignore-scripts','--no-fund','--no-audit','@openai/codex@0.162.1')
        }
    } else { Write-Host 'Reuse Codex CLI' }
}
if ($CheckOnly) { Write-Host "`nCheck only: $($planned.Count) pending operations. No changes made."; return }
if ($failures.Count) {
    Write-Host "`nFailures (rerun after addressing each):"
    $failures | ForEach-Object { Write-Host "- $_" }
    exit 1
}
Write-Host "`nBootstrap complete. Open a new terminal, then run scripts/doctor.ps1 -SmokeTest."
