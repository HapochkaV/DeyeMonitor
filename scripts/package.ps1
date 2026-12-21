# Run after cargo build --release --locked on a Windows x64 MSVC host.
[CmdletBinding()]
param([string]$Iscc)

$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    if (!$Iscc) {
        $Iscc = @(
            "$HOME\AppData\Local\Programs\Inno Setup 6\ISCC.exe"
            "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
            "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
            (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
        ) | Where-Object { $_ -and (Test-Path -LiteralPath $_ -PathType Leaf) } | Select-Object -First 1
    }
    if (!$Iscc) { throw 'Install Inno Setup 6 or specify -Iscc <ISCC.exe>.' }
    $platform = 'x86_64-pc-windows-msvc'
    $metadata = cargo metadata --locked --offline --format-version 1 --filter-platform $platform | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'cargo metadata failed' }
    $project = $metadata.packages | Where-Object name -eq 'deye-monitor'
    $exe = Join-Path $metadata.target_directory 'release\DeyeMonitor.exe'
    if (!(Test-Path -LiteralPath $exe)) { throw 'Run cargo build --release --locked first.' }
    $release = Join-Path $PWD 'release'
    New-Item -ItemType Directory -Force -Path "$release\docs" | Out-Null
    Copy-Item -LiteralPath $exe, 'assets\DeyeMonitor.ico', 'DEYE_INTEGRATION.md' -Destination $release
    Copy-Item -LiteralPath "START.md" -Destination "$release\README.md"
    Copy-Item -LiteralPath 'docs\APPEARANCE.md' -Destination "$release\docs"

    # Include only normal dependencies for this target. Cargo metadata alone
    # includes optional and build-only packages not linked by the application.
    $tree = cargo tree --locked --offline --target $platform --edges normal --prefix none --format '{p}'
    if ($LASTEXITCODE) { throw 'cargo tree failed' }
    $wanted = @{}
    foreach ($line in $tree) {
        if ($line -match '^(\S+) v(\S+)' -and $Matches[1] -ne $project.name) {
            $wanted["$($Matches[1]) $($Matches[2])"] = $true
        }
    }
    $packages = $metadata.packages | Where-Object { $wanted["$($_.name) $($_.version)"] }
    if (!$packages -or $packages.Count -ne $wanted.Count) { throw 'Incomplete Cargo metadata.' }
    $standard = @{}
    foreach ($package in $packages) {
        $dir = Split-Path $package.manifest_path
        if ($package.name -eq 'serde') { $standard['Apache-2.0'] = Join-Path $dir 'LICENSE-APACHE' }
        if ($package.name -eq 'error-code') { $standard['BSL-1.0'] = Join-Path $dir 'LICENSE' }
    }
    $notices = [Text.StringBuilder]::new()
    [void]$notices.AppendLine("DeyeMonitor $($project.version) - third-party notices ($platform)")
    foreach ($package in ($packages | Sort-Object name, version)) {
        $dir = Split-Path $package.manifest_path
        [void]$notices.AppendLine("`r`n=== $($package.name) $($package.version) | $($package.license) ===")
        [void]$notices.AppendLine("$($package.repository)")
        [void]$notices.AppendLine("$($package.authors -join ', ')")
        $files = @(Get-ChildItem -LiteralPath $dir -File | Where-Object Name -Match '^(LICENSE|LICENCE|COPYING|NOTICE|UNLICENSE)')
        # Some crates provide an SPDX expression without shipping the license.
        if (!$files.Count) {
            if ($package.license -match 'Apache-2.0') { $files = @(Get-Item -LiteralPath $standard['Apache-2.0']) }
            elseif ($package.license -eq 'BSL-1.0') { $files = @(Get-Item -LiteralPath $standard['BSL-1.0']) }
            else { throw "Missing license for $($package.name)" }
        }
        if ($package.name -eq 'epaint_default_fonts') {
            $files += Get-ChildItem -LiteralPath "$dir\fonts" -File -Filter '*.txt'
        }
        foreach ($file in $files) {
            [void]$notices.AppendLine("--- $($file.Name) ---")
            [void]$notices.AppendLine([IO.File]::ReadAllText($file.FullName))
        }
    }
    [IO.File]::WriteAllText("$release\THIRD-PARTY-NOTICES.txt", $notices.ToString())

    # Build the archive from an explicit list. Never package local data or logs.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    Add-Type -AssemblyName System.IO.Compression
    $zipPath = Join-Path $release 'DeyeMonitor-Portable.zip'
    $stream = [IO.File]::Create($zipPath)
    try {
        $zip = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Create)
        try {
            foreach ($file in 'DeyeMonitor.exe','DeyeMonitor.ico','README.md','DEYE_INTEGRATION.md','docs/APPEARANCE.md','THIRD-PARTY-NOTICES.txt') {
                [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, (Join-Path $release $file), $file)
            }
            [void]$zip.CreateEntry('portable.txt')
        } finally { $zip.Dispose() }
    } finally { $stream.Dispose() }
    & $Iscc /Q "/DAppVersion=$($project.version)" "$PSScriptRoot\setup.iss"
    if ($LASTEXITCODE) { throw 'Inno Setup compilation failed.' }
    Get-ChildItem -LiteralPath $release -File | Select-Object Name, Length
} finally {
    Pop-Location
}
