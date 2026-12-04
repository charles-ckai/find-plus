param(
    [Parameter(Mandatory = $true)][string]$TargetTriple,
    [Parameter(Mandatory = $true)][string]$Platform,
    [Parameter(Mandatory = $true)][string]$Arch,
    [Parameter(Mandatory = $true)][string]$Version
)

$ErrorActionPreference = "Stop"

$Version = $Version -replace "^v", ""
$Version = $Version -replace "[^A-Za-z0-9._-]", "-"
$ScriptDir = Split-Path -Parent $PSCommandPath
$RustRoot = Split-Path -Parent $ScriptDir
$RepoRoot = Split-Path -Parent $RustRoot
$Binary = if ($env:FIND_PLUS_BINARY) {
    $env:FIND_PLUS_BINARY
} else {
    Join-Path $RustRoot "target\$TargetTriple\release\find-plus-gpui.exe"
}
$DistDir = Join-Path $RustRoot "dist\release"
$AssetStem = "find-plus-$Version-$Platform-$Arch"
$StageDir = Join-Path $DistDir $AssetStem
$RuntimeDir = Join-Path $RustRoot "runtime\windows-x64"

if (-not (Test-Path $Binary)) {
    throw "release binary not found: $Binary"
}

$DistPrefix = [System.IO.Path]::GetFullPath($DistDir) + [System.IO.Path]::DirectorySeparatorChar
$StagePath = [System.IO.Path]::GetFullPath($StageDir)
if (-not $StagePath.StartsWith($DistPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "refusing to modify unexpected staging path: $StageDir"
}

if (Test-Path $StageDir) {
    Remove-Item -Recurse -Force $StageDir
}
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

$requiredRuntimeFiles = @(
    "bin\ffmpeg.exe",
    "bin\ffplay.exe",
    "bin\ffprobe.exe",
    "bin\tesseract.exe",
    "bin\whisper-cli.exe",
    "lib\pdfium.dll",
    "lib\onnxruntime.dll",
    "share\tessdata\chi_sim.traineddata",
    "share\tessdata\eng.traineddata",
    "fonts\NotoSansCJKsc-Regular.otf",
    "bin\vcruntime140.dll"
)
foreach ($relative in $requiredRuntimeFiles) {
    $candidate = Join-Path $RuntimeDir $relative
    if (-not (Test-Path $candidate)) {
        throw "Windows runtime file is missing: $candidate. Run rust/runtime/windows-x64/download-runtime.ps1 first."
    }
}

Copy-Item $Binary (Join-Path $StageDir "find-plus.exe")
$stagedRuntime = Join-Path $StageDir "runtime"
New-Item -ItemType Directory -Force -Path $stagedRuntime | Out-Null
foreach ($item in @("bin", "lib", "fonts", "share", "licenses", "runtime-manifest.json")) {
    $source = Join-Path $RuntimeDir $item
    if (Test-Path $source) {
        Copy-Item $source (Join-Path $stagedRuntime $item) -Recurse -Force
    }
}
Get-ChildItem (Join-Path $RuntimeDir "bin") -File |
    Where-Object { $_.Name -match "^(vcruntime|msvcp|concrt).*\.dll$" } |
    ForEach-Object { Copy-Item $_.FullName (Join-Path $StageDir $_.Name) -Force }
Copy-Item (Join-Path $RepoRoot "THIRD_PARTY_NOTICES.txt") (Join-Path $StageDir "THIRD_PARTY_NOTICES.txt")

$Archive = Join-Path $DistDir "$AssetStem.zip"
if (Test-Path $Archive) {
    Remove-Item -Force $Archive
}
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $Archive -CompressionLevel Optimal

$Hash = Get-FileHash -Algorithm SHA256 -Path $Archive
$Checksum = "$($Hash.Hash.ToLowerInvariant())  $(Split-Path -Leaf $Archive)"
Set-Content -Path "$Archive.sha256" -Value $Checksum -Encoding ASCII
Write-Output "created $Archive"
