#Requires -Version 7.0
# Installs, updates and removes BOHCA in a temporary folder, and tries the portable ZIP.
# Run scripts\package-windows.ps1 first. The test installer has its own name and identity,
# so an installed BOHCA, its library and its shortcuts are not touched.
[CmdletBinding()]
param([switch]$PortableOnly)
$ErrorActionPreference='Stop'
$repo=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$app=Get-ChildItem -LiteralPath (Join-Path $repo 'target\package') -Directory -ErrorAction SilentlyContinue | Select-Object -First 1
if(!$app){throw 'Run scripts\package-windows.ps1 first'}
$zip=Join-Path $repo "dist\$($app.Name).zip"
$work=Join-Path ([IO.Path]::GetTempPath()) ('bohca-setup-test-'+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
$work=(Get-Item -LiteralPath $work).FullName
$running=$null
$uninstaller=$null

function Assert([bool]$Condition,[string]$What){
    if(!$Condition){throw "FAILED: $What"}
    Write-Host "ok  $What"
}
function Run([string]$File,[string[]]$Arguments){
    $process=Start-Process -FilePath $File -ArgumentList $Arguments -PassThru -WindowStyle Hidden
    if(!$process.WaitForExit(120000)){$process.Kill($true);throw "$File did not finish within two minutes"}
    $process.ExitCode
}

try{
    foreach($line in Get-Content -LiteralPath (Join-Path $repo 'dist\SHA256SUMS.txt')){
        $hash,$file=$line -split '  ',2
        Assert ((Get-FileHash -LiteralPath (Join-Path $repo "dist\$file") -Algorithm SHA256).Hash -eq $hash) "checksum of $file"
    }

    # A space and a letter outside ASCII, as in many Windows user names.
    $unpacked=Join-Path $work 'taşınabilir kopya'
    Expand-Archive -LiteralPath $zip -DestinationPath $unpacked
    $portable=Join-Path $unpacked $app.Name
    Assert ((Run "$portable\bohca.exe" @('--diagnose')) -eq 0) 'the portable copy opens a new library'
    Assert (Test-Path -LiteralPath "$portable\data\library.sqlite3") 'the portable library is beside the program'
    if($PortableOnly){return}

    $compiler=@((Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source,"$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe","${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") | Where-Object {$_ -and (Test-Path -LiteralPath $_)} | Select-Object -First 1
    if(!$compiler){throw 'Inno Setup 6 is missing'}
    $icon=Get-ChildItem -LiteralPath (Join-Path $repo 'target\release\build') -Recurse -File -Filter 'bohca.ico' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    $id='D2F6B7E8-6A0B-4C53-9C1E-5B0A7C1D0F42'
    $title='BOHCA Setup Test'
    & $compiler /Q "/DSourceDir=$($app.FullName)" "/DOutputDir=$work" '/DBohcaVersion=0.0.1' '/DBohcaNumericVersion=0.0.1' "/DSetupIcon=$($icon.FullName)" "/DAppIdentity={$id}" "/DAppTitle=$title" (Join-Path $repo 'packaging\windows\bohca.iss')
    Assert ($LASTEXITCODE -eq 0) 'the test installer was built'

    $setup=Join-Path $work 'BOHCA-0.0.1-windows-x64-setup.exe'
    $target=Join-Path $work 'kurulu bohça'
    $library=Join-Path $work 'library'
    $exe=Join-Path $target 'bohca.exe'
    $entry="HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{$id}_is1"
    $shortcut=Join-Path ([Environment]::GetFolderPath('Programs')) "$title.lnk"
    $install=@('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/CURRENTUSER',"/DIR=`"$target`"","/LOG=`"$work\setup.log`"")

    Assert ((Run $setup $install) -eq 0) 'installs without administrator rights'
    $uninstaller=Join-Path $target 'unins000.exe'
    Assert ((Test-Path -LiteralPath $exe) -and (Test-Path -LiteralPath $entry) -and (Test-Path -LiteralPath $shortcut)) 'program, entry in Windows Settings and shortcut are there'
    Assert (!(Test-Path -LiteralPath "$target\portable.txt")) 'an installed copy is not portable'
    Assert ((Run $exe @('--data-dir',"`"$library`"",'--diagnose')) -eq 0) 'the installed copy opens a library'

    $hidden=@('--data-dir',"`"$library`"",'--tray','--smoke-seconds','100')
    $running=Start-Process -FilePath $exe -ArgumentList $hidden -PassThru
    Start-Sleep -Seconds 6
    Assert (!$running.HasExited) 'BOHCA runs with only its tray icon'
    Assert ((Run $setup $install) -eq 0) 'updates while BOHCA is running'
    Assert ($running.HasExited -and $running.ExitCode -eq 0) 'the running BOHCA was asked to quit, not killed'

    $startup='HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
    $own=(Get-ItemProperty -LiteralPath $startup -ErrorAction SilentlyContinue).'BOHCA Launcher'
    if(!$own){Set-ItemProperty -LiteralPath $startup -Name 'BOHCA Launcher' -Value "`"$exe`" --tray"}
    $running=Start-Process -FilePath $exe -ArgumentList $hidden -PassThru
    Start-Sleep -Seconds 6
    Assert ((Run $uninstaller @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART')) -eq 0) 'uninstalls while BOHCA is running'
    # The uninstaller hands over to a copy of itself, which may need another moment.
    for($i=0;$i -lt 40 -and ((Test-Path -LiteralPath $target) -or (Test-Path -LiteralPath $entry));$i++){Start-Sleep -Milliseconds 500}
    Assert (!(Test-Path -LiteralPath $target) -and !(Test-Path -LiteralPath $entry) -and !(Test-Path -LiteralPath $shortcut)) 'nothing of the program is left'
    $left=(Get-ItemProperty -LiteralPath $startup -ErrorAction SilentlyContinue).'BOHCA Launcher'
    Assert ($left -eq $own) $(if($own){"another copy's start with Windows is untouched"}else{'it no longer starts with Windows'})
    Assert (Test-Path -LiteralPath "$library\library.sqlite3") 'the library is still there'
}finally{
    if($running -and !$running.HasExited){$running.Kill()}
    if($uninstaller -and (Test-Path -LiteralPath $uninstaller)){Run $uninstaller @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART') | Out-Null;Start-Sleep -Seconds 3}
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
