param(
    [Parameter(Mandatory = $true)][string]$TargetTriple,
    [Parameter(Mandatory = $true)][string]$Platform,
    [Parameter(Mandatory = $true)][string]$Arch,
    [Parameter(Mandatory = $true)][string]$Version,
    [switch]$SkipMsix
)

$ErrorActionPreference = "Stop"

$Version = $Version -replace "^v", ""
$Version = $Version -replace "[^A-Za-z0-9._-]", "-"
$ScriptDir = Split-Path -Parent $PSCommandPath
$ProjectRoot = Split-Path -Parent $ScriptDir
$StorePackageScript = Join-Path $ScriptDir "package-msix.ps1"
$Binary = if ($env:FIND_PLUS_BINARY) {
    $env:FIND_PLUS_BINARY
} else {
    Join-Path $ProjectRoot "target\$TargetTriple\release\find-plus-gpui.exe"
}
$ProjectHelper = if ($env:FIND_PLUS_PROJECT_HELPER_BINARY) {
    $env:FIND_PLUS_PROJECT_HELPER_BINARY
} else {
    Join-Path $ProjectRoot "target\$TargetTriple\release\find-plus-project-helper.exe"
}
$ShellExtension = if ($env:FIND_PLUS_SHELL_BINARY) {
    $env:FIND_PLUS_SHELL_BINARY
} else {
    Join-Path $ProjectRoot "target\$TargetTriple\release\find_plus_shell.dll"
}
$ShellManifest = Join-Path $ProjectRoot "packaging\windows\AppxManifest.xml"
$ShellAssets = Join-Path $ProjectRoot "packaging\windows\Assets"
$ShellPackage = if ($env:FIND_PLUS_SHELL_MSIX) {
    $env:FIND_PLUS_SHELL_MSIX
} else {
    Join-Path $ProjectRoot "target\$TargetTriple\release\find-plus-shell.msix"
}
$DistDir = Join-Path $ProjectRoot "dist\release"
$LegalDir = Join-Path $ProjectRoot "dist\legal"
$Notices = Join-Path $LegalDir "THIRD_PARTY_NOTICES.txt"
$LgplSource = Join-Path $LegalDir "find-plus-project-helper-source.tar.gz"
$AssetStem = "find-plus-$Version-$Platform-$Arch"
$StageDir = Join-Path $DistDir $AssetStem
$RuntimeDir = Join-Path $ProjectRoot "runtime\windows-x64"

if (-not (Test-Path $Binary)) {
    throw "release binary not found: $Binary"
}
if (-not (Test-Path $ProjectHelper)) {
    throw "Project helper not found: $ProjectHelper"
}
if (-not (Test-Path $ShellExtension)) {
    throw "Windows shell extension not found: $ShellExtension"
}
if (-not (Test-Path $ShellManifest)) {
    throw "Windows sparse package manifest not found: $ShellManifest"
}
if (-not (Test-Path $ShellAssets)) {
    throw "Windows sparse package assets not found: $ShellAssets"
}
if ($env:FIND_PLUS_SHELL_MSIX -and -not (Test-Path $ShellPackage)) {
    throw "Windows sparse package not found: $ShellPackage"
}
if (-not (Test-Path $Notices)) {
    throw "generated third-party notices not found: $Notices"
}
if (-not (Test-Path $LgplSource)) {
    throw "LGPL source archive not found: $LgplSource"
}
if (-not $SkipMsix -and -not (Test-Path -LiteralPath $StorePackageScript -PathType Leaf)) {
    throw "Microsoft Store MSIX packaging script not found: $StorePackageScript"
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
    "bin\tesseract.exe",
    "bin\whisper-cli.exe",
    "lib\pdfium.dll",
    "lib\onnxruntime.dll",
    "share\tessdata\chi_sim.traineddata",
    "share\tessdata\chi_tra.traineddata",
    "share\tessdata\eng.traineddata",
    "share\tessdata\jpn.traineddata",
    "share\tessdata\spa.traineddata",
    "fonts\NotoSansCJKsc-Regular.otf",
    "bin\vcruntime140.dll",
    "FFMPEG-SOURCE-OFFER.txt"
)
foreach ($relative in $requiredRuntimeFiles) {
    $candidate = Join-Path $RuntimeDir $relative
    if (-not (Test-Path $candidate)) {
        throw "Windows runtime file is missing: $candidate. Run runtime/windows-x64/download-runtime.ps1 first."
    }
}

Copy-Item $Binary (Join-Path $StageDir "find-plus.exe")
Copy-Item $ProjectHelper (Join-Path $StageDir "find-plus-project-helper.exe")
Copy-Item $ShellExtension (Join-Path $StageDir "find_plus_shell.dll")
if ($Version -match "^(\d+)\.(\d+)\.(\d+)") {
    $ManifestVersion = "$($Matches[1]).$($Matches[2]).$($Matches[3]).0"
} else {
    $ManifestVersion = "0.1.0.0"
}
$Publisher = if ($env:FIND_PLUS_WINDOWS_PUBLISHER) {
    $env:FIND_PLUS_WINDOWS_PUBLISHER
} else {
    "CN=FindPlus"
}
$ManifestDocument = New-Object System.Xml.XmlDocument
$ManifestDocument.Load($ShellManifest)
$ManifestIdentity = $ManifestDocument.SelectSingleNode(
    "/*[local-name()='Package']/*[local-name()='Identity']"
)
if (-not $ManifestIdentity) {
    throw "Windows sparse package manifest has no Identity element: $ShellManifest"
}
$ManifestIdentity.SetAttribute("Publisher", $Publisher)
$ManifestIdentity.SetAttribute("Version", $ManifestVersion)
$AllowExternalContent = $ManifestDocument.SelectSingleNode(
    "/*[local-name()='Package']/*[local-name()='Properties']/*[local-name()='AllowExternalContent']"
)
if ($AllowExternalContent) {
    [void]$AllowExternalContent.ParentNode.RemoveChild($AllowExternalContent)
}
$ManifestPath = Join-Path $StageDir "AppxManifest.xml"
$ManifestSettings = New-Object System.Xml.XmlWriterSettings
$ManifestSettings.Indent = $true
$ManifestSettings.Encoding = [System.Text.UTF8Encoding]::new($false)
$ManifestWriter = [System.Xml.XmlWriter]::Create($ManifestPath, $ManifestSettings)
try {
    $ManifestDocument.Save($ManifestWriter)
} finally {
    $ManifestWriter.Dispose()
}
$ValidatedManifest = New-Object System.Xml.XmlDocument
$ValidatedManifest.Load($ManifestPath)
$ValidatedIdentity = $ValidatedManifest.SelectSingleNode(
    "/*[local-name()='Package']/*[local-name()='Identity']"
)
$ValidatedTarget = $ValidatedManifest.SelectSingleNode(
    "/*[local-name()='Package']/*[local-name()='Dependencies']/*[local-name()='TargetDeviceFamily']"
)
if (-not $ValidatedIdentity -or $ValidatedIdentity.GetAttribute("Version") -ne $ManifestVersion) {
    throw "generated Windows sparse package manifest has an invalid Identity version"
}
if (-not $ValidatedTarget -or $ValidatedTarget.GetAttribute("MinVersion") -ne "10.0.22000.0") {
    throw "generated Windows sparse package manifest has an invalid TargetDeviceFamily MinVersion"
}
if (-not (Get-Content -LiteralPath $ManifestPath -TotalCount 1).StartsWith('<?xml version="1.0"')) {
    throw "generated Windows sparse package manifest has an invalid XML declaration"
}
Copy-Item $ShellAssets (Join-Path $StageDir "Assets") -Recurse -Force
if (Test-Path $ShellPackage) {
    Copy-Item $ShellPackage (Join-Path $StageDir "find-plus-shell.msix")
}
$stagedRuntime = Join-Path $StageDir "runtime"
New-Item -ItemType Directory -Force -Path $stagedRuntime | Out-Null
foreach ($item in @("bin", "fonts", "share", "runtime-manifest.json")) {
    $source = Join-Path $RuntimeDir $item
    if (Test-Path $source) {
        Copy-Item $source (Join-Path $stagedRuntime $item) -Recurse -Force
    }
}
Remove-Item (Join-Path $stagedRuntime "bin\ffprobe.exe") -Force -ErrorAction SilentlyContinue
foreach ($item in @("lib", "licenses")) {
    $source = Join-Path $RuntimeDir $item
    if (Test-Path $source) {
        $destination = Join-Path $stagedRuntime $item
        New-Item -ItemType Directory -Force -Path $destination | Out-Null
        Get-ChildItem $source -Force |
            Where-Object { $_.Name -notmatch "poppler" } |
            ForEach-Object {
                Copy-Item $_.FullName (Join-Path $destination $_.Name) -Recurse -Force
            }
    }
}
Get-ChildItem (Join-Path $RuntimeDir "bin") -File |
    Where-Object { $_.Name -match "^(vcruntime|msvcp|concrt).*\.dll$" } |
    ForEach-Object { Copy-Item $_.FullName (Join-Path $StageDir $_.Name) -Force }
Copy-Item $Notices (Join-Path $StageDir "THIRD_PARTY_NOTICES.txt")
$licenseDir = Join-Path $StageDir "licenses"
New-Item -ItemType Directory -Force -Path $licenseDir | Out-Null
Copy-Item (Join-Path $ProjectRoot "LGPL-SOURCE-OFFER.txt") $licenseDir
Copy-Item $LgplSource $licenseDir
Copy-Item (Join-Path $RuntimeDir "FFMPEG-SOURCE-OFFER.txt") $licenseDir

foreach ($ffmpegTool in @("ffmpeg.exe", "ffplay.exe", "ffprobe.exe")) {
    $ffmpeg = Join-Path $RuntimeDir "bin\$ffmpegTool"
    $ffmpegVersion = (& $ffmpeg -hide_banner -version 2>&1 | Out-String)
    if ($ffmpegVersion -match "--enable-gpl") {
        throw "refusing to package a GPL FFmpeg build: $ffmpeg"
    }
}
$forbiddenFile = Get-ChildItem $StageDir -Recurse -File |
    Where-Object { $_.Name -match "(?i)poppler" } |
    Select-Object -First 1
if ($forbiddenFile) {
    throw "refusing to package Poppler file: $($forbiddenFile.FullName)"
}

$Archive = Join-Path $DistDir "$AssetStem.zip"
if (Test-Path $Archive) {
    Remove-Item -Force $Archive
}
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $Archive -CompressionLevel Optimal

$Hash = Get-FileHash -Algorithm SHA256 -Path $Archive
$Checksum = "$($Hash.Hash.ToLowerInvariant())  $(Split-Path -Leaf $Archive)"
Set-Content -Path "$Archive.sha256" -Value $Checksum -Encoding ASCII
Write-Output "created $Archive"

if (-not $SkipMsix) {
    $Msix = Join-Path $DistDir "$AssetStem.msix"
    & $StorePackageScript `
        -StageDir $StageDir `
        -OutputPath $Msix `
        -Version $Version `
        -Arch $Arch
}

if (Test-Path -LiteralPath $StageDir) {
    Remove-Item -LiteralPath $StageDir -Recurse -Force
    Write-Output "removed staging directory $StageDir"
}
