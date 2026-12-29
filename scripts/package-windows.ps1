#Requires -Version 7.0
# Makes the installer, the portable ZIP and their checksums in dist\. Publishes nothing.
[CmdletBinding()]
param(
    [switch]$SkipBuild,
    # Overwrite this version's files in dist\. The old ones move to dist\previous\.
    [switch]$ReplaceArtifacts,
    # For machines without Inno Setup.
    [switch]$PortableOnly,
    # Without this key BOHCA does not tell anyone about the release. See ROADMAP.md, "Releases".
    [string]$SigningKey=(Join-Path $HOME '.bohca-signing\update.key')
)
$ErrorActionPreference='Stop'
# The DLLs that a program loads, from its import tables. Names that only occur as text in it,
# such as those BOHCA looks for when it checks an emulator, do not count.
function Get-ImportedDlls([string]$Path){
    $stream=[IO.File]::OpenRead($Path)
    try {
        $pe=[Reflection.PortableExecutable.PEReader]::new($stream)
        # Size of an entry, and where in it the address of the name is: normal, then delayed.
        foreach($table in @($pe.PEHeaders.PEHeader.ImportTableDirectory,20,12),@($pe.PEHeaders.PEHeader.DelayImportTableDirectory,32,4)){
            $directory,$size,$nameAt=$table
            if($directory.Size -eq 0){continue}
            $entries=$pe.GetSectionData($directory.RelativeVirtualAddress).GetReader()
            while($entries.RemainingBytes -ge $size){
                $entry=$entries.ReadBytes($size)
                $address=[BitConverter]::ToInt32($entry,$nameAt)
                if($address -eq 0){break}
                $name=$pe.GetSectionData($address).GetReader()
                $text=[Text.StringBuilder]::new()
                while($name.RemainingBytes -and ($byte=$name.ReadByte())){[void]$text.Append([char]$byte)}
                $text.ToString()
            }
        }
    } finally {$stream.Dispose()}
}

$repo=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
Push-Location $repo
try {
    $metadata=& cargo metadata --no-deps --format-version 1
    if($LASTEXITCODE -ne 0){throw 'Cannot read workspace package version'}
    $version=($metadata | ConvertFrom-Json).packages | Where-Object name -eq 'bohca-app' | Select-Object -ExpandProperty version -First 1
    if($version -notmatch '^\d+\.\d+\.\d+(-alpha(\.\d+)?)?$'){throw 'Expected a numeric or alpha release version'}

    $compiler=$null
    if(!$PortableOnly){
        $compiler=@(
            (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
            "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
            "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
        ) | Where-Object {$_ -and (Test-Path -LiteralPath $_)} | Select-Object -First 1
        if(!$compiler){throw 'Inno Setup 6 is missing. Install JRSoftware.InnoSetup with winget, or use -PortableOnly.'}
    }

    if(!$SkipBuild){& cargo build --release --locked -p bohca-app; if($LASTEXITCODE -ne 0){throw 'Release build failed'}}
    $exe=Join-Path $repo 'target\release\bohca.exe'
    if(!(Test-Path -LiteralPath $exe)){throw 'Build bohca.exe first'}
    if((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -ne $version){throw 'Release executable version differs from the workspace; rebuild before packaging'}
    # RUSTFLAGS in the environment would silently replace .cargo\config.toml.
    $dlls=@(Get-ImportedDlls $exe)
    if(!$dlls){throw 'Could not read which DLLs bohca.exe loads'}
    if($dlls -match '^(vcruntime|msvcp)140'){
        throw 'bohca.exe needs the Visual C++ runtime, which a fresh Windows lacks. Build without RUSTFLAGS set.'
    }

    $name="BOHCA-$version-windows-x64"
    $dist=Join-Path $repo 'dist'
    $artifacts=@("$name.zip";if($compiler){"$name-setup.exe"})
    $written=@($artifacts;'SHA256SUMS.txt';'update.json';'update.json.sig')
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    $existing=@($written | ForEach-Object {Join-Path $dist $_} | Where-Object {Test-Path -LiteralPath $_})
    if($existing){
        if(!$ReplaceArtifacts){throw "dist\ already holds files of version $version; use -ReplaceArtifacts to keep a copy and write new ones"}
        $archive=Join-Path $dist ('previous\'+(Get-Date -Format 'yyyyMMdd-HHmmss'))
        New-Item -ItemType Directory -Force -Path $archive | Out-Null
        Move-Item -LiteralPath $existing -Destination $archive
    }

    # Always a fresh folder, so that nothing from an earlier version is packed.
    $stage=Join-Path $repo 'target\package'
    if(Test-Path -LiteralPath $stage){Remove-Item -LiteralPath $stage -Recurse -Force}
    $app=Join-Path $stage $name
    New-Item -ItemType Directory -Force -Path $app | Out-Null
    Copy-Item -LiteralPath $exe -Destination $app
    foreach($file in 'LICENSE-MIT','LICENSE-APACHE'){Copy-Item -LiteralPath (Join-Path $repo $file) -Destination $app}
    # The other documents are not packed, so links to them lead to the repository.
    $guide=[IO.File]::ReadAllText((Join-Path $repo 'README.md'))
    $guide=$guide -replace '\]\((?!https?://|#)([^)]+)\)','](https://github.com/f0rknturkoglu/BOHCALauncher/blob/main/$1)'
    [IO.File]::WriteAllText((Join-Path $app 'README.md'),$guide)
    & (Join-Path $PSScriptRoot 'third-party-notices.ps1') -OutputPath (Join-Path $app 'THIRD-PARTY-NOTICES.txt')

    if($compiler){
        $icon=Get-ChildItem -LiteralPath (Join-Path $repo 'target\release\build') -Recurse -File -Filter 'bohca.ico' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if(!$icon){throw 'bohca.ico was not found in the release build'}
        & $compiler /Q "/DSourceDir=$app" "/DOutputDir=$dist" "/DBohcaVersion=$version" "/DBohcaNumericVersion=$($version.Split('-')[0])" "/DSetupIcon=$($icon.FullName)" (Join-Path $repo 'packaging\windows\bohca.iss')
        if($LASTEXITCODE -ne 0){throw 'Inno Setup compilation failed'}
    }

    # Only the ZIP gets this file: it moves the library beside the program.
    Copy-Item -LiteralPath (Join-Path $repo 'packaging\windows\portable.txt') -Destination $app
    Compress-Archive -LiteralPath $app -DestinationPath (Join-Path $dist "$name.zip")

    # The format of sha256sum, so that `sha256sum -c SHA256SUMS.txt` works too.
    $sums=foreach($artifact in $artifacts){
        "$((Get-FileHash -LiteralPath (Join-Path $dist $artifact) -Algorithm SHA256).Hash.ToLowerInvariant())  $artifact"
    }
    [IO.File]::WriteAllText((Join-Path $dist 'SHA256SUMS.txt'),($sums -join "`n")+"`n")

    # What an installed BOHCA reads to learn about this version.
    if($compiler -and (Test-Path -LiteralPath $SigningKey)){
        $setup=Get-Item -LiteralPath (Join-Path $dist "$name-setup.exe")
        $update=Join-Path $dist 'update.json'
        $information=[ordered]@{version=$version;size=$setup.Length;sha256=(Get-FileHash -LiteralPath $setup.FullName -Algorithm SHA256).Hash.ToLowerInvariant()}
        [IO.File]::WriteAllText($update,($information | ConvertTo-Json -Compress))
        & cargo run --quiet --locked -p bohca-metadata --example sign_update -- sign $SigningKey $update
        if($LASTEXITCODE -ne 0){Remove-Item -LiteralPath $update;throw 'The update information could not be signed'}
    }elseif($compiler){
        Write-Warning "No signing key at $SigningKey, so there is no update.json. Installed copies will not hear of these files."
    }

    Get-ChildItem -LiteralPath $dist -File | Where-Object Name -in $written | Select-Object Name,@{n='MiB';e={[math]::Round($_.Length/1MB,1)}} | Format-Table
    $sums
} finally {Pop-Location}
