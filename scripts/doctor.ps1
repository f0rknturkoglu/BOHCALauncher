#Requires -Version 5.1
<#
.SYNOPSIS
Inspect BOHCA tooling; optionally compile a temporary native Rust project.
.PARAMETER Benchmark
Compare no-change/timestamp-triggered rebuilds with incremental Cargo and sccache.
This is a small synthetic experiment, not a BOHCA application benchmark.
#>
[CmdletBinding()]
param([switch]$SmokeTest, [switch]$Benchmark)
$ErrorActionPreference = 'Stop'
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$missing = [Collections.Generic.List[string]]::new()
$rows = [Collections.Generic.List[object]]::new()

function Probe([string]$Name, [string[]]$Arguments, [bool]$Required = $true) {
    $commands = @(Get-Command $Name -All -ErrorAction SilentlyContinue)
    if (!$commands.Count) {
        $rows.Add([pscustomobject]@{Tool=$Name;Version='MISSING';Path=''})
        if ($Required) { $missing.Add($Name) }; return
    }
    try {
        $result = @(& $commands[0].Source @Arguments 2>&1)
        if ($LASTEXITCODE -ne 0) { throw ($result -join ' ') }
        $rows.Add([pscustomobject]@{Tool=$Name;Version=($result | Select-Object -First 1);Path=$commands[0].Source})
        $paths = @($commands.Source | Select-Object -Unique)
        if ($paths.Count -gt 1) { Write-Host "Resolution ${Name}: $($paths -join ' | ')" }
    } catch {
        $rows.Add([pscustomobject]@{Tool=$Name;Version="FAILED: $($_.Exception.Message)";Path=$commands[0].Source})
        if ($Required) { $missing.Add($Name) }
    }
}
function Run-Cargo([string[]]$Arguments) {
    & cargo @Arguments
    if ($LASTEXITCODE -ne 0) { throw "cargo $($Arguments -join ' ') failed (exit $LASTEXITCODE)." }
}
function Measure-Cargo([string[]]$Arguments, [string]$Log) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    & cargo @Arguments *> $Log
    $code = $LASTEXITCODE
    $timer.Stop()
    if ($code -ne 0) {
        Get-Content -LiteralPath $Log -Tail 24 | Write-Host
        throw "Benchmark cargo failed (exit $code)."
    }
    return [math]::Round($timer.Elapsed.TotalMilliseconds, 1)
}

Push-Location $repo
try {
    $os = Get-CimInstance Win32_OperatingSystem
    Write-Host "$($os.Caption), build $($os.BuildNumber), $($os.OSArchitecture); PowerShell $($PSVersionTable.PSVersion)"
    & git status --short --branch
    Probe git @('--version')
    Probe winget @('--version')
    Probe pwsh @('-NoProfile','-Command','$PSVersionTable.PSVersion.ToString()')
    Probe rustup @('--version')
    Probe rustc @('--version')
    Probe cargo @('--version')
    Probe rustfmt @('--version')
    Probe cargo-clippy @('--version')
    Probe rust-analyzer @('--version')
    Probe rg @('--version')
    Probe fd @('--version')
    Probe fzf @('--version')
    Probe ast-grep @('--version')
    Probe bat @('--version')
    Probe cargo-binstall @('-V')
    foreach ($tool in @('sccache','cargo-nextest','bacon','cargo-audit','cargo-deny','cargo-machete')) {
        Probe $tool @('--version')
    }
    Probe cargo-bloat @('bloat','--version')
    Probe cargo-llvm-cov @('llvm-cov','--version')
    Probe node @('--version')
    Probe npm.cmd @('--version')
    Probe bun @('--version')
    Probe codex @('--version')
    Probe omp @('--version')
    Probe pi @('--version')
    Probe just @('--version') $false
    Probe jq @('--version') $false
    Probe code @('--version') $false
    $rows | Format-Table -AutoSize -Wrap | Out-Host
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $vs = if (Test-Path -LiteralPath $vswhere) {
        & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    }
    if (!$vs) { $missing.Add('MSVC C++ Build Tools') } else {
        $linker = Get-ChildItem -LiteralPath (Join-Path $vs 'VC\Tools\MSVC') -Filter link.exe -Recurse |
            Where-Object FullName -match 'Hostx64\\x64\\link.exe$' | Sort-Object FullName -Descending | Select-Object -First 1
        if (!$linker) { $missing.Add('MSVC x64 linker') } else { Write-Host "Linker: $($linker.FullName)" }
    }
    $sdkRoot = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\Lib'
    $sdks = @(Get-ChildItem -LiteralPath $sdkRoot -Directory -ErrorAction SilentlyContinue | Where-Object {
        (Test-Path (Join-Path $_.FullName 'um\x64\kernel32.lib')) -and
        (Test-Path (Join-Path $_.FullName 'ucrt\x64\ucrt.lib'))
    })
    if (!$sdks.Count) { $missing.Add('Windows SDK x64 libraries') }
    else { Write-Host "Windows SDKs: $($sdks.Name -join ', ')" }
    $gitBash = @((Join-Path $env:ProgramFiles 'Git\bin\bash.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'Git\bin\bash.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Git\bin\bash.exe')) |
        Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    if (!$gitBash) { $missing.Add('Git Bash') } else { & $gitBash --version | Select-Object -First 1 | Write-Host }
    Write-Host "PATH bash resolution: $((@(Get-Command bash -All -ErrorAction SilentlyContinue).Source) -join ' | ')"
    Write-Host 'Git Bash is resolved independently by OMP/Pi; a PATH bash may be the WSL launcher.'
    & rustup show
    if ($LASTEXITCODE -ne 0) { $missing.Add('rustup active toolchain') }
    & rustup component list --installed
    & cargo fmt --version
    & cargo clippy --version
    if (Get-Command sccache -ErrorAction SilentlyContinue) { & sccache --show-stats }
    foreach ($name in @('RUSTC_WRAPPER','CARGO_INCREMENTAL','CARGO_TARGET_DIR','CARGO_BUILD_TARGET')) {
        $value = [Environment]::GetEnvironmentVariable($name,'Process')
        if ($value) { Write-Host "${name}=$value" }
    }

    if ($SmokeTest -or $Benchmark) {
        $stage = Join-Path ([IO.Path]::GetTempPath()) ('bohca-doctor-' + [guid]::NewGuid().ToString('N'))
        $saved = @{}
        foreach ($name in @('CARGO_TARGET_DIR','RUSTC_WRAPPER','CARGO_INCREMENTAL')) {
            $saved[$name] = [Environment]::GetEnvironmentVariable($name,'Process')
        }
        try {
            New-Item -ItemType Directory -Path (Join-Path $stage 'src') -Force | Out-Null
            $utf8 = [Text.UTF8Encoding]::new($false)
            [IO.File]::WriteAllText((Join-Path $stage 'Cargo.toml'), @'
[package]
name = "bohca_env_smoke"
version = "0.0.0"
edition = "2024"
'@, $utf8)
            [IO.File]::WriteAllText((Join-Path $stage 'src\lib.rs'), @'
pub fn add(left: u64, right: u64) -> u64 {
    left + right
}
#[cfg(test)]
mod tests {
    #[test]
    fn arithmetic() {
        assert_eq!(super::add(2, 3), 5);
    }
}
'@, $utf8)
            [IO.File]::WriteAllText((Join-Path $stage 'src\main.rs'), @'
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcessId() -> u32;
}
fn main() {
    let pid = unsafe { GetCurrentProcessId() };
    println!("Windows native smoke: pid={pid}, sum={}", bohca_env_smoke::add(2, 3));
}
'@, $utf8)
            $env:RUSTC_WRAPPER = $null
            $env:CARGO_INCREMENTAL = '1'
            $env:CARGO_TARGET_DIR = Join-Path $stage 'target-smoke'
            # Keep cwd at repo root so the pinned rust-toolchain applies to the temp manifest.
            $common = @('--manifest-path',(Join-Path $stage 'Cargo.toml'),'--target','x86_64-pc-windows-msvc','--offline')
            Run-Cargo (@('fmt','--manifest-path',(Join-Path $stage 'Cargo.toml')))
            Run-Cargo (@('run') + $common)
            Run-Cargo (@('check') + $common)
            Run-Cargo (@('clippy') + $common + @('--','-D','warnings'))
            if (Get-Command cargo-nextest -ErrorAction SilentlyContinue) { Run-Cargo (@('nextest','run') + $common) }
            else { Run-Cargo (@('test') + $common) }
            if (Get-Command ast-grep -ErrorAction SilentlyContinue) {
                & ast-grep run --lang rust --pattern '$A + $B' (Join-Path $stage 'src\lib.rs')
                if ($LASTEXITCODE -ne 0) { throw 'Rust ast-grep smoke failed.' }
            }
            if ($Benchmark) {
                if (!(Get-Command sccache -ErrorAction SilentlyContinue)) { throw 'Benchmark requires sccache.' }
                $measurements = @()
                foreach ($strategy in @('incremental','sccache')) {
                    $env:CARGO_TARGET_DIR = Join-Path $stage "target-$strategy"
                    $env:CARGO_INCREMENTAL = if ($strategy -eq 'incremental') { '1' } else { '0' }
                    $env:RUSTC_WRAPPER = if ($strategy -eq 'sccache') { (Get-Command sccache).Source } else { $null }
                    $log = Join-Path $stage 'benchmark.log'
                    $cold = Measure-Cargo (@('build') + $common) $log
                    $noChange = @(); $touched = @(); $checks = @()
                    for ($i=0; $i -lt 3; $i++) {
                        $noChange += Measure-Cargo (@('build') + $common) $log
                        $checks += Measure-Cargo (@('check') + $common) $log
                        Start-Sleep -Milliseconds 100
                        [IO.File]::SetLastWriteTimeUtc((Join-Path $stage 'src\lib.rs'),[DateTime]::UtcNow)
                        $touched += Measure-Cargo (@('build') + $common) $log
                    }
                    $measurements += [pscustomobject]@{Strategy=$strategy;InitialBuildMs=$cold;
                        NoChangeBuildMeanMs=[math]::Round(($noChange | Measure-Object -Average).Average,1);
                        CheckMeanMs=[math]::Round(($checks | Measure-Object -Average).Average,1);
                        TouchedBuildMeanMs=[math]::Round(($touched | Measure-Object -Average).Average,1)}
                }
                $measurements | Format-Table -AutoSize | Out-Host
                & sccache --show-stats
                Write-Host 'Small synthetic sample: touched source has identical bytes. Re-measure with BOHCA before changing defaults.'
            }
            Write-Host 'PASS: Rust 2024 MSVC build/link/run/check/clippy/tests and Rust AST search.'
        } finally {
            foreach ($name in $saved.Keys) { [Environment]::SetEnvironmentVariable($name,$saved[$name],'Process') }
            $resolved = [IO.Path]::GetFullPath($stage)
            $prefix = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\') + '\bohca-doctor-'
            if (!$resolved.StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase)) { throw 'Unsafe cleanup path.' }
            if (Test-Path -LiteralPath $resolved) { Remove-Item -LiteralPath $resolved -Recurse -Force }
        }
    }
} finally { Pop-Location }
if ($missing.Count) {
    Write-Host "Missing/failed required tools: $($missing -join ', ')"
    exit 1
}
Write-Host 'Doctor completed successfully.'
