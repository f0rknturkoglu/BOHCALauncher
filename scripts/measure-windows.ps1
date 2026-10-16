#Requires -Version 7.0
[CmdletBinding()]
param(
    [string]$Binary=(Join-Path $PSScriptRoot '..\target\release\bohca.exe'),
    [int[]]$Counts=@(0,100,2000,10000),
    [ValidateSet('default','dx12','vulkan')][string]$Backend='default',
    [ValidateSet('default','low','high')][string]$PowerPreference='default',
    [ValidateSet(60,120,144,240)][int]$Fps=120,
    [ValidateSet(1,2,3)][int]$FrameLatency=2,
    [string]$FixtureRoot=(Join-Path $PSScriptRoot '..\target\bench-fixtures'),
    [ValidatePattern('^[A-Za-z0-9._-]*$')][string]$ReportName='',
    [switch]$Scroll
)
$ErrorActionPreference='Stop'
$repo=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$exe=[IO.Path]::GetFullPath($Binary)
if(!(Test-Path -LiteralPath $exe)){throw 'Build the native release binary first'}
$oldBackend=$env:WGPU_BACKEND;$oldLog=$env:RUST_LOG;$oldPower=$env:WGPU_POWER_PREF
$results=@()
if(!('BohcaWindowMetrics' -as [type])){
    Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class BohcaWindowMetrics {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr handle, out Rect rectangle);
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct MonitorInfo {
        public int Size; public Rect Monitor, Work; public uint Flags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string Device;
    }
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct DisplayMode {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string Device;
        public ushort Spec, Driver, Size, Extra; public uint Fields;
        public int X, Y; public uint Orientation, FixedOutput;
        public short Color, Duplex, YResolution, TTOption, Collate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string Form;
        public ushort LogPixels; public uint Bits, Width, Height, Flags, Frequency;
        public uint ICMMethod, ICMIntent, MediaType, DitherType, Reserved1, Reserved2, PanningWidth, PanningHeight;
    }
    [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr window, uint flags);
    [DllImport("user32.dll",EntryPoint="GetMonitorInfoW",CharSet=CharSet.Unicode)] static extern bool GetMonitorInfo(IntPtr monitor, ref MonitorInfo info);
    [DllImport("user32.dll",EntryPoint="EnumDisplaySettingsW",CharSet=CharSet.Unicode)] static extern bool EnumDisplaySettings(string name, int number, ref DisplayMode mode);
    public static uint RefreshRate(IntPtr window) {
        var info=new MonitorInfo{Size=Marshal.SizeOf<MonitorInfo>()};
        if(!GetMonitorInfo(MonitorFromWindow(window,2),ref info)) return 0;
        var mode=new DisplayMode{Size=(ushort)Marshal.SizeOf<DisplayMode>()};
        return EnumDisplaySettings(info.Device,-1,ref mode)?mode.Frequency:0;
    }
}
'@
}
try {
    $env:WGPU_BACKEND=if($Backend -eq 'default'){$null}else{$Backend}
    $env:WGPU_POWER_PREF=if($PowerPreference -eq 'default'){$null}else{$PowerPreference}
    $env:RUST_LOG='bohca=info,egui_wgpu=debug,wgpu=warn'
    foreach($count in $Counts){
        $data=[IO.Path]::GetFullPath((Join-Path $FixtureRoot "$count"))
        if(!(Test-Path -LiteralPath (Join-Path $data 'library.sqlite3'))){throw 'Generate isolated benchmark fixtures with the database benchmark --export-dir target\bench-fixtures first'}
        $flag=if($Scroll){'--smoke-scroll'}else{'--smoke-ui'}
        $timer=[Diagnostics.Stopwatch]::StartNew()
        $process=Start-Process -FilePath $exe -ArgumentList @($flag,'--fps',[string]$Fps,'--frame-latency',[string]$FrameLatency,'--data-dir',('"'+$data+'"')) -WindowStyle Hidden -PassThru
        $createdUtc=$process.StartTime.ToUniversalTime()
        $ready=$null;$working=$null;$private=$null;$peak=0.;$width=$null;$height=$null;$displayHz=$null
        while(!$process.HasExited -and $timer.Elapsed.TotalSeconds -lt 20){
            $sample=Get-Process -Id $process.Id -ErrorAction SilentlyContinue
            if($sample){
                if($null -eq $ready -and $sample.MainWindowHandle -ne 0){$ready=[math]::Round($timer.Elapsed.TotalMilliseconds,1)}
                if($sample.MainWindowHandle -ne 0 -and $timer.Elapsed.TotalSeconds -ge 4 -and $timer.Elapsed.TotalSeconds -lt 6){
                    $rectangle=[BohcaWindowMetrics+Rect]::new()
                    if([BohcaWindowMetrics]::GetWindowRect($sample.MainWindowHandle,[ref]$rectangle)){$width=$rectangle.Right-$rectangle.Left;$height=$rectangle.Bottom-$rectangle.Top}
                    $displayHz=[BohcaWindowMetrics]::RefreshRate($sample.MainWindowHandle)
                }
                # Sample a steady window; never use the closing/resized HWND's lower memory.
                if($timer.Elapsed.TotalSeconds -ge 4 -and $timer.Elapsed.TotalSeconds -lt 6){$working=[math]::Round($sample.WorkingSet64/1MB,1);$private=[math]::Round($sample.PrivateMemorySize64/1MB,1)}
                $peak=[math]::Max($peak,$sample.WorkingSet64/1MB)
            }
            Start-Sleep -Milliseconds 100
        }
        if(!$process.HasExited){throw "Owned benchmark process $($process.Id) did not close in 20 seconds; inspect it before continuing"}
        $process.WaitForExit()
        if($process.ExitCode -ne 0){throw "Native benchmark exited $($process.ExitCode); see $data\logs"}
        $log=Get-ChildItem -LiteralPath (Join-Path $data 'logs') -File | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        # Daily logs can contain earlier runs, including a scrolling cadence in
        # an idle run. Only this process's timestamp range is evidence.
        $lines=Get-Content -LiteralPath $log.FullName | Where-Object {
            $_ -match '^(\d{4}-\d{2}-\d{2}T[0-9:.]+Z)' -and
            [DateTimeOffset]::Parse($Matches[1]).UtcDateTime -ge $createdUtc
        }
        $first=$lines | Where-Object {$_ -match 'first native UI frame'} | Select-Object -Last 1
        $complete=$lines | Where-Object {$_ -match 'UI smoke completed'} | Select-Object -Last 1
        if(!$first -or !$complete){throw 'Current process did not record first-frame and completed-smoke evidence'}
        $firstMs=if($first -match 'elapsed_ms=(\d+)'){[int]$Matches[1]}else{$null}
        $processFirstMs=if($first -match '^(\d{4}-\d{2}-\d{2}T[0-9:.]+Z)'){[math]::Round(([DateTimeOffset]::Parse($Matches[1]).UtcDateTime-$createdUtc).TotalMilliseconds,1)}else{$null}
        $mean=if($complete -match 'mean_ui_ms=([\d.]+)'){[double]$Matches[1]}else{$null}
        $p95=if($complete -match 'p95_ui_ms=([\d.]+)'){[double]$Matches[1]}else{$null}
        $cadence=$lines | Where-Object {$_ -match 'Native UI frame-start cadence'} | Select-Object -Last 1
        $observed=if($cadence -match 'observed_ui_fps=([\d.]+)'){[double]$Matches[1]}else{$null}
        $intervalP95=if($cadence -match 'p95_interval_ms=([\d.]+)'){[double]$Matches[1]}else{$null}
        $row=[pscustomobject]@{FrameLatency=$FrameLatency;DisplayHz=$displayHz;TargetFps=$Fps;ObservedUiFps=$observed;P95FrameStartIntervalMs=$intervalP95;Games=$count;Mode=if($Scroll){'scroll'}else{'idle'};Backend=$Backend;PowerPreference=$PowerPreference;Width=$width;Height=$height;WindowReadyMs=$ready;FirstUiFrameMs=$firstMs;WorkingSetMiB=$working;PrivateMiB=$private;PeakWorkingSetMiB=[math]::Round($peak,1);MeanCpuUiMs=$mean;P95CpuUiMs=$p95;Exit=$process.ExitCode}
        $row | Add-Member -NotePropertyName ProcessToFirstUiFrameMs -NotePropertyValue $processFirstMs
        $results+=$row;$row | ConvertTo-Json -Compress | Write-Host
    }
    $output=Join-Path $repo ("target\"+$(if($ReportName){$ReportName}else{"benchmark-$Backend-$PowerPreference-$(if($Scroll){'scroll'}else{'idle'})-$Fps-latency$FrameLatency"})+'.json')
    $results | ConvertTo-Json | Set-Content -LiteralPath $output -Encoding utf8
    Write-Host "Saved $output. CPU UI timings exclude GPU presentation; these are not FPS measurements."
} finally {$env:WGPU_BACKEND=$oldBackend;$env:RUST_LOG=$oldLog;$env:WGPU_POWER_PREF=$oldPower}
