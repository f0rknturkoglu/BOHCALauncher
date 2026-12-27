#Requires -Version 7.0
[CmdletBinding()]
param(
    [string]$Binary=(Join-Path $PSScriptRoot '..\target\release\bohca.exe'),
    [int[]]$Counts=@(0,100,2000,10000),
    [ValidateSet(60,120,144,240)][int]$Fps=120,
    [string]$FixtureRoot=(Join-Path $PSScriptRoot '..\target\bench-fixtures'),
    [ValidatePattern('^[A-Za-z0-9._-]*$')][string]$ReportName='',
    [switch]$Scroll,
    # Budgets: 0 leaves a value unchecked, anything above it fails the run.
    [double]$MaxFirstFrameMs=0,
    [double]$MaxWorkingSetMiB=0,
    [double]$MaxP95FrameMs=0,
    # Share of one core between seconds 6 and 12 of a run without scrolling.
    [double]$MaxIdleCpuPercent=0
)
$ErrorActionPreference='Stop'
$repo=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$exe=[IO.Path]::GetFullPath($Binary)
if(!(Test-Path -LiteralPath $exe)){throw 'Build the native release binary first'}
$oldLog=$env:RUST_LOG
$cyclesPerSecond=1e6*(Get-ItemPropertyValue -LiteralPath 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0' -Name '~MHz')
$results=@();$failures=@()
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
    // CPU time is counted in steps of 15.6 ms, too coarse for an idle program. Cycles are exact.
    [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);
    public static double Cycles(IntPtr process) {
        ulong cycles;
        return QueryProcessCycleTime(process,out cycles)?cycles:0;
    }
}
'@
}
try {
    $env:RUST_LOG='bohca=info'
    foreach($count in $Counts){
        $data=[IO.Path]::GetFullPath((Join-Path $FixtureRoot "$count"))
        if(!(Test-Path -LiteralPath (Join-Path $data 'library.sqlite3'))){throw 'Generate isolated benchmark fixtures with the database benchmark --export-dir target\bench-fixtures first'}
        $flags=@(if($Scroll){'--smoke-scroll'}else{'--smoke-seconds','13'})
        $timer=[Diagnostics.Stopwatch]::StartNew()
        # GPUI draws nothing in a hidden window, so the window has to be on screen.
        $process=Start-Process -FilePath $exe -ArgumentList ($flags+@('--fps',[string]$Fps,'--data-dir',('"'+$data+'"'))) -WindowStyle Normal -PassThru
        $createdUtc=$process.StartTime.ToUniversalTime()
        $ready=$null;$working=$null;$private=$null;$peak=0.;$width=$null;$height=$null;$displayHz=$null;$idleFrom=$null;$idleCpu=$null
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
                $seconds=$timer.Elapsed.TotalSeconds
                if(!$Scroll -and $null -eq $idleFrom -and $seconds -ge 6){$idleFrom=@($seconds,[BohcaWindowMetrics]::Cycles($process.Handle))}
                if($idleFrom -and $null -eq $idleCpu -and $seconds -ge 12){$idleCpu=[math]::Round(100*([BohcaWindowMetrics]::Cycles($process.Handle)-$idleFrom[1])/(($seconds-$idleFrom[0])*$cyclesPerSecond),3)}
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
        $read={param($line,$name) if($line -match "$name=([\d.]+)"){[double]$Matches[1]}else{$null}}
        $first=$lines | Where-Object {$_ -match 'GPUI first frame'} | Select-Object -Last 1
        $complete=$lines | Where-Object {$_ -match 'GPUI smoke run completed'} | Select-Object -Last 1
        if(!$first -or !$complete){throw 'Current process did not record first-frame and completed-smoke evidence'}
        $cadence=$lines | Where-Object {$_ -match 'GPUI scroll measurement'} | Select-Object -Last 1
        if($Scroll -and $count -gt 0 -and (!$cadence -or (& $read $complete 'visible_cards_max') -lt 1)){throw 'The scroll run never showed covers, so it measured nothing'}
        $row=[pscustomobject]@{Games=$count;Mode=if($Scroll){'scroll'}else{'idle'};TargetFps=$Fps;DisplayHz=$displayHz;Width=$width;Height=$height;WindowReadyMs=$ready;FirstFrameMs=(& $read $first 'elapsed_ms');WorkingSetMiB=$working;PrivateMiB=$private;PeakWorkingSetMiB=[math]::Round($peak,1);IdleCpuPercent=$idleCpu;MeanFps=(& $read $cadence 'mean_fps');P95FrameMs=(& $read $cadence 'p95_frame_ms');WorstFrameMs=(& $read $cadence 'worst_frame_ms');VisibleCovers=(& $read $complete 'visible_cards_max');Exit=$process.ExitCode}
        $results+=$row;$row | ConvertTo-Json -Compress | Write-Host
        foreach($check in @(@('FirstFrameMs',$MaxFirstFrameMs),@('PeakWorkingSetMiB',$MaxWorkingSetMiB),@('P95FrameMs',$MaxP95FrameMs),@('IdleCpuPercent',$MaxIdleCpuPercent))){
            $name,$limit=$check
            if($limit -gt 0 -and $row.$name -gt $limit){$failures+="$count games: $name $($row.$name) is above $limit"}
        }
    }
    $output=Join-Path $repo ("target\"+$(if($ReportName){$ReportName}else{"benchmark-$(if($Scroll){'scroll'}else{'idle'})-$Fps"})+'.json')
    $results | ConvertTo-Json | Set-Content -LiteralPath $output -Encoding utf8
    Write-Host "Saved $output. Frame times are the gaps between UI frames, not GPU presentation."
    if($failures){throw ($failures -join '; ')}
} finally {$env:RUST_LOG=$oldLog}
