#Requires -Version 7.0
[CmdletBinding()]
param([switch]$SkipBuild,[switch]$ReplaceArtifacts)
$ErrorActionPreference='Stop'
$repo=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
Push-Location $repo
try {
    $metadata=& cargo metadata --no-deps --format-version 1
    if($LASTEXITCODE -ne 0){throw 'Cannot read workspace package version'}
    $version=($metadata | ConvertFrom-Json).packages | Where-Object name -eq 'bohca-app' | Select-Object -ExpandProperty version -First 1
    if($version -notmatch '^\d+\.\d+\.\d+(-alpha(\.\d+)?)?$'){throw 'Expected a numeric or alpha release version'}
    if (!$SkipBuild) {& cargo build --release --locked -p bohca-app; if($LASTEXITCODE -ne 0){throw 'Release build failed'}}
    $exe=Join-Path $repo 'target\release\bohca.exe'
    if(!(Test-Path -LiteralPath $exe)){throw 'Build bohca.exe first'}
    if((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -ne $version){throw 'Release executable version differs from the workspace; rebuild before packaging'}
    $dist=Join-Path $repo 'dist';$portable=Join-Path $dist "BOHCA-$version-windows-x64"
    New-Item -ItemType Directory -Force -Path $portable | Out-Null
    Copy-Item -LiteralPath $exe -Destination (Join-Path $portable 'bohca.exe')
    foreach($file in 'LICENSE-MIT','LICENSE-APACHE','README.md'){Copy-Item -LiteralPath (Join-Path $repo $file) -Destination $portable}
    Copy-Item -LiteralPath (Join-Path $repo 'docs\USER-GUIDE.md') -Destination $portable
    Copy-Item -LiteralPath (Join-Path $repo 'docs') -Destination $portable -Recurse -Force
    & (Join-Path $PSScriptRoot 'third-party-notices.ps1') -OutputPath (Join-Path $portable 'THIRD-PARTY-NOTICES.txt')
    $zip=Join-Path $dist "BOHCA-$version-windows-x64.zip"
    if(Test-Path -LiteralPath $zip){
        if(!$ReplaceArtifacts){throw 'Portable ZIP already exists; preserve it or use -ReplaceArtifacts (creates a backup)'}
        $archive=Join-Path $dist ('previous\'+[guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Force -Path $archive | Out-Null
        foreach($name in @("BOHCA-$version-windows-x64.zip","BOHCA-$version-windows-x64-setup.exe",'SHA256SUMS.json')){
            $prior=Join-Path $dist $name
            if(Test-Path -LiteralPath $prior){Copy-Item -LiteralPath $prior -Destination $archive}
        }
    }
    Compress-Archive -LiteralPath $portable -DestinationPath $zip -Force
    $iscc=Get-Command ISCC.exe -ErrorAction SilentlyContinue
    $compiler=if($iscc){$iscc.Source}else{@("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe","${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") | Where-Object {Test-Path -LiteralPath $_} | Select-Object -First 1}
    if(!$compiler){throw 'Installer compiler missing. Verify winget show --id JRSoftware.InnoSetup --exact --source winget, then install that official package and rerun ISCC (portable ZIP is already preserved).'}
    $numericVersion=$version.Split('-')[0]
    & $compiler "/DSourceDir=$portable" "/DBohcaVersion=$version" "/DBohcaNumericVersion=$numericVersion" (Join-Path $repo 'packaging\windows\bohca.iss')
    if($LASTEXITCODE -ne 0){throw 'Inno Setup compilation failed'}
    Get-ChildItem -LiteralPath $dist -File | Where-Object Extension -in '.exe','.zip' | ForEach-Object {
        [pscustomobject]@{File=$_.Name;Bytes=$_.Length;SHA256=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash}
    } | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $dist 'SHA256SUMS.json') -Encoding utf8
    Get-ChildItem -LiteralPath $dist -File | ForEach-Object {Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256} | Format-Table
} finally {Pop-Location}
