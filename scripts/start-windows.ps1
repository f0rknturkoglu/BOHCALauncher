[CmdletBinding(SupportsShouldProcess)]
param(
    [ValidateSet('Debug', 'Release')]
    [string]$Configuration = 'Debug'
)

$ErrorActionPreference = 'Stop'
$taskRepo = Split-Path -Parent $PSScriptRoot
$taskExe = Join-Path $taskRepo "target\$($Configuration.ToLowerInvariant())\bohca.exe"
if (-not (Test-Path -LiteralPath $taskExe -PathType Leaf)) {
    throw "BOHCA executable not found: $taskExe. Build it with cargo build -p bohca-app first (add --release for Release)."
}

# Launch through the user's desktop shell. A child started directly by the
# Microsoft Store Codex host can inherit its package identity and silently open
# a different, virtualized AppData database instead of the user's normal library.
if ($PSCmdlet.ShouldProcess($taskExe, 'Open BOHCA through the Windows desktop shell')) {
    Start-Process -FilePath (Join-Path $env:WINDIR 'explorer.exe') -ArgumentList ('"{0}"' -f $taskExe)
}
