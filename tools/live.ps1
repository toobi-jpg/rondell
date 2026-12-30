# Try a build by hand:
#   live.ps1 start [-Exe <path>] [-TakeOver] [-Welcome]
#                         starts target\fast\rondell.exe (from tools/check.sh --exe), else target\debug\rondell.exe, with
#                         RONDELL_DEV=1: it keeps its settings in this folder, apart from an installed Rondell's.
#                         Only one Rondell runs at a time: with another one running this stops here, unless -TakeOver
#                         closes that one. -Welcome opens the welcome window (a test build never does by itself).
#   live.ps1 settings     opens Settings in the running Rondell (a second start does that)
#   live.ps1 shot <png>   saves a screenshot of all screens
#   live.ps1 log [-Lines <n>]   the end of %LOCALAPPDATA%\Rondell\rondell.log
#   live.ps1 stop         closes the test build, and starts again what -TakeOver closed
param(
    [Parameter(Position = 0)][ValidateSet('start', 'settings', 'shot', 'log', 'stop')][string]$Verb = 'start',
    [Parameter(Position = 1)][string]$Path = '',
    [string]$Exe = '',
    [switch]$TakeOver,
    [switch]$Welcome,
    [int]$Lines = 40
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..").Path
$target = Join-Path $root 'target'
$closed = Join-Path $target 'live-closed.txt' # what -TakeOver closed

Add-Type -Namespace Live -Name Win -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string title);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
'@

function Running { Get-Process rondell -ErrorAction SilentlyContinue | Where-Object { $_.Path } }

# WM_CLOSE to the host window is Rondell's own Exit (a kill can leave the tray icon and the helper processes behind)
function Close-Rondell {
    $h = [Live.Win]::FindWindowW('Rondell.Host', [NullString]::Value)
    if ($h -ne [IntPtr]::Zero) { [void][Live.Win]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) }
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ((Running) -and $t.Elapsed.TotalSeconds -lt 15) { Start-Sleep -Milliseconds 300 }
    if (Running) { throw "Rondell didn't exit within 15 s: $((Running).Path -join ', ')" }
}

switch ($Verb) {
    'start' {
        if (-not $Exe) {
            $Exe = Join-Path $target 'fast\rondell.exe'
            if (-not (Test-Path $Exe)) { $Exe = Join-Path $target 'debug\rondell.exe' }
        }
        if (-not (Test-Path $Exe)) { throw "no ${Exe}: run bash tools/check.sh --exe first" }
        $r = Running | Select-Object -First 1
        if ($r) {
            if (-not $TakeOver) { throw "Rondell is running ($($r.Path)). -TakeOver closes it; live.ps1 stop starts it again." }
            if (-not $r.Path.StartsWith($target, 'OrdinalIgnoreCase')) { Set-Content -LiteralPath $closed -Value $r.Path -Encoding utf8 }
            Close-Rondell
        }
        $env:RONDELL_DEV = '1'
        $p = if ($Welcome) { Start-Process $Exe -ArgumentList '--welcome' -WorkingDirectory (Split-Path $Exe) -PassThru }
             else { Start-Process $Exe -WorkingDirectory (Split-Path $Exe) -PassThru }
        Start-Sleep -Seconds 2
        if ($p.HasExited) { throw "${Exe} exited at once (code $($p.ExitCode)); see live.ps1 log" }
        "started $Exe (pid $($p.Id))"
    }
    'settings' {
        $r = Running | Select-Object -First 1
        if (-not $r) { throw 'Rondell is not running' }
        Start-Process $r.Path -WorkingDirectory (Split-Path $r.Path)
        'asked the running Rondell for Settings'
    }
    'shot' {
        if (-not $Path) { throw 'live.ps1 shot <png>' }
        $Path = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
        [void][Live.Win]::SetProcessDPIAware()
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        $b = [Windows.Forms.SystemInformation]::VirtualScreen
        $bmp = New-Object Drawing.Bitmap $b.Width, $b.Height
        $g = [Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size)
        $bmp.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $bmp.Dispose()
        "saved $Path ($($b.Width)x$($b.Height))"
    }
    'log' {
        $log = Join-Path $env:LOCALAPPDATA 'Rondell\rondell.log'
        if (-not (Test-Path $log)) { throw 'no rondell.log yet' }
        Get-Content $log -Tail $Lines
    }
    'stop' {
        $r = Running | Select-Object -First 1
        if ($r -and $r.Path.StartsWith($target, 'OrdinalIgnoreCase')) { Close-Rondell; "closed $($r.Path)" }
        elseif ($r) { "$($r.Path) is no test build: nothing to stop"; break }
        if (Test-Path $closed) {
            $was = (Get-Content -LiteralPath $closed -Encoding utf8 | Select-Object -First 1)
            Remove-Item -LiteralPath $closed
            # Through Explorer, as from the Start menu: not a child of this shell, with its environment
            if ($was -and (Test-Path -LiteralPath $was)) { Start-Process explorer.exe -ArgumentList "`"$was`""; "started $was" }
        }
    }
}
