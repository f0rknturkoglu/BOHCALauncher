#Requires -Version 7.0
param([Parameter(Mandatory)][string]$OutputPath)
$ErrorActionPreference='Stop'
$metadata=& cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
if($LASTEXITCODE -ne 0){throw 'cargo metadata failed'}
$text=[Text.StringBuilder]::new()
[void]$text.AppendLine('BOHCA third-party notices. Includes build/dev/platform dependencies conservatively; not all are shipped in the binary.')
$providerAssets=Join-Path $PSScriptRoot '..\crates\bohca-app\assets\providers'
[void]$text.AppendLine("`n========================================`nBundled provider marks (see provenance and individual notices)")
foreach($notice in 'README.md','LICENSE-PlayniteExtensions.md'){
    $noticePath=Join-Path $providerAssets $notice
    if(!(Test-Path -LiteralPath $noticePath)){throw "Required bundled-asset notice missing: $notice"}
    [void]$text.AppendLine([IO.File]::ReadAllText($noticePath))
}
foreach($notice in 'icons\README.md','icons\LICENSE-Phosphor.txt','fonts\README.md','fonts\OFL.txt'){
    $noticePath=Join-Path $PSScriptRoot "..\crates\bohca-app\assets\$notice"
    if(!(Test-Path -LiteralPath $noticePath)){throw "Required bundled-asset notice missing: $notice"}
    [void]$text.AppendLine([IO.File]::ReadAllText($noticePath))
}
# Changed copies of GPUI crates in vendor\ are third-party too, but have no registry source.
foreach($package in $metadata.packages | Where-Object {$_.source -or $_.manifest_path -match '[\\/]vendor[\\/]'} | Sort-Object name,version){
    [void]$text.AppendLine("`n========================================`n$($package.name) $($package.version)`nLicense: $($package.license)`nSource: $($package.repository)$(if(!$package.source){' (changed by BOHCA, see vendor/README.md in its source)'})")
    $directory=Split-Path $package.manifest_path -Parent
    $licenses=Get-ChildItem -LiteralPath $directory -Recurse -File | Where-Object {
        $_.Extension -notin @('.ttf','.otf','.woff','.woff2','.png','.jpg','.rs') -and
        $_.Name -match '(?i)license|licence|copyright|^(COPYING|NOTICE|OFL|UFL|Hack-Regular|egui-icons)([._-].*)?$'
    }
    foreach($license in $licenses){[void]$text.AppendLine("`n--- $($license.Name) ---`n$([IO.File]::ReadAllText($license.FullName))")}
    if(!$licenses){[void]$text.AppendLine('No top-level license text in the crate archive; consult the source URL and SPDX license identifier above.')}
    if($package.license -match 'MPL-2.0'){
        # Include the unmodified crate source for the file-level MPL dependency.
        $cargoRoot=if($env:CARGO_HOME){$env:CARGO_HOME}else{Join-Path $env:USERPROFILE '.cargo'}
        $archive=Get-ChildItem -LiteralPath (Join-Path $cargoRoot 'registry\cache') -Recurse -File -Filter "$($package.name)-$($package.version).crate" | Select-Object -First 1
        if(!$archive){throw "Source archive required for $($package.name) is missing"}
        $sources=Join-Path (Split-Path ([IO.Path]::GetFullPath($OutputPath)) -Parent) 'third-party-sources'
        New-Item -ItemType Directory -Force -Path $sources | Out-Null
        Copy-Item -LiteralPath $archive.FullName -Destination $sources
    }
}
[IO.File]::WriteAllText([IO.Path]::GetFullPath($OutputPath),$text.ToString(),[Text.UTF8Encoding]::new($false))
