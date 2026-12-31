# Builds this version and its installer with Velopack's vpk, into target\installer:
#   RondellApp-win-Setup.exe          installs for one Windows user, into %LOCALAPPDATA%\RondellApp, without admin rights
#   RondellApp-<version>-full.nupkg   the package that installed copies update themselves with (src/update.rs)
#   releases.win.json                 the feed that names it; services.json's updateFeedUrl is the address of its folder
#   rondell-<version>-x64.zip         the same rondell.exe for RustyFiles' add-on store (docs/rustyfiles.md)
#   rustyring-<version>-x64.zip       RustyRing, the light build without WebView2, for the same store (docs/light-build.md)
#   notes.md                          the release's text: its part of CHANGELOG.md, and the installer's SHA-256
#
#   powershell -ExecutionPolicy Bypass -File tools/installer.ps1
#
# It needs what a build needs, and the .NET SDK, which gets vpk into target\ in the velopack crate's version. Nothing is
# signed. docs/releasing.md says how a release is made.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$root = Split-Path -Parent $PSScriptRoot
$packId = 'RondellApp' # never Rondell: uninstall deletes %LOCALAPPDATA%\<pack id> (N133)

function Fail($text) { Write-Output "INSTALLER FAILED $text"; exit 1 }

Push-Location $root
try {
    $meta = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if (-not $meta) { Fail 'cargo metadata (Cargo.lock needs the new version too: cargo check)' }
    $version = $meta.packages[0].version
    $target = $meta.target_directory

    $part = [regex]::Match([IO.File]::ReadAllText("$root\CHANGELOG.md"), "(?ms)^## $([regex]::Escape($version)) \([^\r\n]*\)\r?\n(.*?)(?=^## |\z)")
    if (-not $part.Success) { Fail "CHANGELOG.md has no part for $version" }

    # The exe names its source files (a panic's place): without the folders of the PC that builds it
    # The C++ runtime is linked in: the ZIP has no installer that could fetch it, and the exe loads its DLLs from System32 only
    $env:CARGO_ENCODED_RUSTFLAGS = ("--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$root=.", '-Ctarget-feature=+crt-static') -join [char]31
    cargo build --release --locked
    if ($LASTEXITCODE) { Fail 'cargo build' }
    $exe = Join-Path $target 'release\rondell.exe'

    $latin = [Text.Encoding]::GetEncoding(28591)
    $built = $latin.GetString([IO.File]::ReadAllBytes($exe))
    if ($built.Contains('VCRUNTIME140')) { Fail 'the exe needs the C++ runtime DLLs: it was not linked in' }

    # build.rs sees a services.json only from its next run on: an exe built before the file was there lacks its values,
    # and would ship without updates
    $online = $false
    if (Test-Path services.json) {
        foreach ($p in (Get-Content -Raw -Encoding UTF8 services.json | ConvertFrom-Json).PSObject.Properties) {
            $value = "$($p.Value)".Trim()
            if ($value -and -not $built.Contains($latin.GetString([Text.Encoding]::UTF8.GetBytes($value)))) {
                Fail "the exe lacks services.json's $($p.Name): touch build.rs and build again"
            }
            if ($value -and $p.Name -eq 'updateFeedUrl') { $online = $true }
        }
    }

    # vpk writes the package that the crate reads: both in one version
    $vpkVersion = [regex]::Match([IO.File]::ReadAllText("$root\Cargo.lock"), '(?m)^name = "velopack"\r?\nversion = "([^"]+)"').Groups[1].Value
    $tools = Join-Path $target "vpk-$vpkVersion"
    if (-not (Test-Path "$tools\vpk.exe")) {
        dotnet tool install vpk --version $vpkVersion --tool-path $tools
        if ($LASTEXITCODE) { Fail "vpk $vpkVersion couldn't be installed (it needs the .NET SDK)" }
    }

    # The app folder holds the exe and nothing else (N134). Each run starts with empty folders: no package of an earlier
    # version, so no delta against it either
    $pack = Join-Path $target 'installer-pack'
    $out = Join-Path $target 'installer'
    foreach ($dir in $pack, $out) {
        if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
        New-Item -ItemType Directory $dir | Out-Null
    }
    Copy-Item $exe $pack
    & "$tools\vpk.exe" -x --skip-updates pack -u $packId -v $version -p $pack -e rondell.exe -r win-x64 -c win `
        --packTitle Rondell --packAuthors Rondell -i assets\rondell.ico --framework 'webview2,vcredist143-x64' --noPortable -o $out
    $setup = Join-Path $out "$packId-win-Setup.exe"
    if ($LASTEXITCODE -or -not (Test-Path $setup)) { Fail 'vpk pack' }

    # RustyFiles' store wants <id>.exe at the ZIP's top level. The DLLs beside it are for the built-in models' llama-server
    # (src/core/builtin/server.rs clean_env), from Visual Studio's redistributable files
    $vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -all -products * -find 'VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT\vcruntime140.dll'
    $crt = $vs | Sort-Object { (Get-Item $_).VersionInfo.FileVersionRaw } | Select-Object -Last 1
    if (-not $crt) { Fail "Visual Studio's C++ redistributable files weren't found" }
    $dlls = 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll' | ForEach-Object { Join-Path (Split-Path $crt) $_ }
    $zip = Join-Path $out "rondell-$version-x64.zip"
    Compress-Archive -LiteralPath (@($exe) + $dlls) -DestinationPath $zip -CompressionLevel Optimal

    # The light build comes last: Cargo writes it over target\release\rondell.exe
    cargo build --release --locked --no-default-features
    if ($LASTEXITCODE) { Fail 'cargo build of the light build' }
    $light = Join-Path $pack 'rustyring.exe'
    Copy-Item $exe $light
    $built = $latin.GetString([IO.File]::ReadAllBytes($light))
    if ($built.Contains('VCRUNTIME140')) { Fail 'the light exe needs the C++ runtime DLLs' }
    if (cargo tree --locked --no-default-features -e normal | Select-String '\b(wry|webview2-com) v') { Fail 'the light build has WebView2 in it' }
    $lightZip = Join-Path $out "rustyring-$version-x64.zip"
    Compress-Archive -LiteralPath (@($light) + $dlls) -DestinationPath $lightZip -CompressionLevel Optimal

    $sum = (Get-FileHash -Algorithm SHA256 $setup).Hash.ToLowerInvariant()
    $notes = @"
$($part.Groups[1].Value.Trim())

Download ``$packId-win-Setup.exe`` and start it. Windows warns you, because the installer isn't signed: click **More info**, then **Run anyway**. The ``.nupkg`` and ``.json`` files are for Rondell's own updates, and the ``.zip`` files are for RustyFiles' add-on store: ``rustyring`` is the light version.

SHA-256 of ``$packId-win-Setup.exe``: ``$sum``
"@
    [IO.File]::WriteAllText("$out\notes.md", $notes.Replace("`r`n", "`n") + "`n")

    $mb = [math]::Round((Get-Item $setup).Length / 1MB, 1).ToString([Globalization.CultureInfo]::InvariantCulture)
    if (-not $online) { Write-Output "No updateFeedUrl in services.json: what this installs never updates itself" }
    Write-Output "INSTALLER OK $version, $mb MB, SHA-256 $sum"
    Write-Output $setup
    foreach ($z in $zip, $lightZip) {
        Write-Output "$z ($((Get-Item $z).Length) bytes, SHA-256 $((Get-FileHash -Algorithm SHA256 $z).Hash.ToLowerInvariant()))"
    }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $null
    Pop-Location
}
