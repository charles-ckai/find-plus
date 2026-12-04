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

Copy-Item $Binary (Join-Path $StageDir "find-plus.exe")
Copy-Item (Join-Path $RepoRoot "README.md") (Join-Path $StageDir "README.md")
Copy-Item (Join-Path $RepoRoot "docs") (Join-Path $StageDir "docs") -Recurse
Copy-Item (Join-Path $RustRoot "runtime\linux-x64\manifest.json") (Join-Path $StageDir "runtime-manifest.json")

$ReleaseText = @"
find+ $Version
Target: $TargetTriple
Commit: $env:GITHUB_SHA
Workflow run: $env:GITHUB_RUN_ID

Word, PowerPoint, Excel, Access, and Project parsing is built into the application.
OCR, PDF rasterization, media playback, and speech analysis require platform-native helper tools.
Open Settings > Document engines to download optional models and inspect engine status.
This Windows package is unsigned unless a separate signing step is added.
"@
Set-Content -Path (Join-Path $StageDir "RELEASE.txt") -Value $ReleaseText -Encoding UTF8

$Archive = Join-Path $DistDir "$AssetStem.zip"
if (Test-Path $Archive) {
    Remove-Item -Force $Archive
}
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $Archive -CompressionLevel Optimal

$Hash = Get-FileHash -Algorithm SHA256 -Path $Archive
$Checksum = "$($Hash.Hash.ToLowerInvariant())  $(Split-Path -Leaf $Archive)"
Set-Content -Path "$Archive.sha256" -Value $Checksum -Encoding ASCII
Write-Output "created $Archive"
