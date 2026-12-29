param(
    [Parameter(Mandatory = $true)][string]$StageDir,
    [Parameter(Mandatory = $true)][string]$OutputPath,
    [Parameter(Mandatory = $true)][string]$Version,
    [string]$Arch = "x64"
)

$ErrorActionPreference = "Stop"

function Get-EnvOrDefault {
    param(
        [string]$Name,
        [string]$Default
    )
    $value = [Environment]::GetEnvironmentVariable($Name)
    if ([string]::IsNullOrWhiteSpace($value)) {
        return $Default
    }
    return $value.Trim()
}

function Get-ManifestNode {
    param(
        [System.Xml.XmlNode]$Document,
        [string]$XPath,
        [string]$Description
    )
    $node = $Document.SelectSingleNode($XPath)
    if (-not $node) {
        throw "$Description not found"
    }
    return $node
}

function Set-ManifestChildText {
    param(
        [System.Xml.XmlNode]$Parent,
        [string]$LocalName,
        [string]$Value
    )
    $child = $Parent.SelectSingleNode("./*[local-name()='$LocalName']")
    if (-not $child) {
        throw "manifest element '$LocalName' not found under '$($Parent.Name)'"
    }
    $child.InnerText = $Value
}

function ConvertTo-MsixVersion {
    param(
        [string]$Value,
        [string]$Label,
        [switch]$Strict
    )
    $pattern = if ($Strict) {
        '^(\d+)\.(\d+)\.(\d+)(?:\.(\d+))?$'
    } else {
        '^(\d+)\.(\d+)\.(\d+)'
    }
    $match = [regex]::Match(
        $Value.Trim(),
        $pattern,
        [System.Text.RegularExpressions.RegexOptions]::CultureInvariant
    )
    if (-not $match.Success) {
        if ($Strict) {
            throw "$Label must use Major.Minor.Build or Major.Minor.Build.Revision"
        }
        Write-Warning "$Label '$Value' is not numeric; using MSIX version 0.1.0.0"
        return "0.1.0.0"
    }

    $parts = @()
    for ($index = 1; $index -le 3; $index++) {
        $part = 0
        if (-not [int]::TryParse(
            $match.Groups[$index].Value,
            [System.Globalization.NumberStyles]::None,
            [System.Globalization.CultureInfo]::InvariantCulture,
            [ref]$part
        )) {
            throw "$Label contains an invalid version component"
        }
        if ($part -gt 65535) {
            throw "$Label components must be between 0 and 65535"
        }
        $parts += $part
    }

    if ($Strict -and $match.Groups[4].Success) {
        $revision = 0
        if (-not [int]::TryParse(
            $match.Groups[4].Value,
            [System.Globalization.NumberStyles]::None,
            [System.Globalization.CultureInfo]::InvariantCulture,
            [ref]$revision
        )) {
            throw "$Label revision component must be between 0 and 65535"
        }
        if ($revision -ne 0) {
            throw "Microsoft Store packages require the revision component to be 0"
        }
    }
    if ($Strict -and $parts[0] -lt 1) {
        throw "$Label must start with a component between 1 and 65535 for Microsoft Store submission"
    }
    if ($parts[0] -lt 1) {
        Write-Warning (
            "Microsoft Store requires the first package version component to be greater than 0; " +
            "set FIND_PLUS_STORE_VERSION before submitting this package."
        )
    }
    return "$($parts[0]).$($parts[1]).$($parts[2]).0"
}

function Save-XmlDocument {
    param(
        [System.Xml.XmlDocument]$Document,
        [string]$Path
    )
    $settings = New-Object System.Xml.XmlWriterSettings
    $settings.Indent = $true
    $settings.Encoding = [System.Text.UTF8Encoding]::new($false)
    $writer = [System.Xml.XmlWriter]::Create($Path, $settings)
    try {
        $Document.Save($writer)
    } finally {
        $writer.Dispose()
    }
}

function Find-MakeAppx {
    $minimumSdkVersion = [version]"10.0.22621.0"
    if ($env:WindowsSDKBinPath) {
        $sdkBinVersion = Split-Path -Leaf (Split-Path -Parent $env:WindowsSDKBinPath)
        $candidate = Join-Path $env:WindowsSDKBinPath "MakeAppx.exe"
        if ($sdkBinVersion -match '^\d+(?:\.\d+){3}$' -and
            [version]$sdkBinVersion -ge $minimumSdkVersion -and
            (Test-Path -LiteralPath $candidate -PathType Leaf)) {
            return $candidate
        }
    }

    $sdkRoots = @()
    if ($env:WindowsSdkDir) {
        $sdkRoots += (Join-Path $env:WindowsSdkDir "bin")
    }
    if (${env:ProgramFiles(x86)}) {
        $sdkRoots += (Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin")
    }
    if ($env:ProgramFiles) {
        $sdkRoots += (Join-Path $env:ProgramFiles "Windows Kits\10\bin")
    }

    foreach ($root in $sdkRoots | Select-Object -Unique) {
        if (-not (Test-Path -LiteralPath $root -PathType Container)) {
            continue
        }
        $versions = Get-ChildItem -LiteralPath $root -Directory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -match '^\d+(?:\.\d+){3}$' } |
            Where-Object { [version]$_.Name -ge $minimumSdkVersion } |
            Sort-Object { [version]$_.Name } -Descending
        foreach ($versionDir in $versions) {
            foreach ($toolArch in @("x64", "x86")) {
                $candidate = Join-Path $versionDir.FullName "$toolArch\MakeAppx.exe"
                if (Test-Path -LiteralPath $candidate -PathType Leaf) {
                    return $candidate
                }
            }
        }
    }

    $command = Get-Command "MakeAppx.exe" -ErrorAction SilentlyContinue
    if ($command) {
        $fileVersion = (Get-Item -LiteralPath $command.Source).VersionInfo.FileVersion
        if ($fileVersion -match '^(\d+(?:\.\d+){1,3})' -and
            [version]$Matches[1] -ge $minimumSdkVersion) {
            return $command.Source
        }
    }

    throw "MakeAppx.exe from Windows SDK 10.0.22621 or newer was not found."
}

function Write-Checksum {
    param([string]$Path)
    $hash = Get-FileHash -Algorithm SHA256 -Path $Path
    $checksum = "$($hash.Hash.ToLowerInvariant())  $(Split-Path -Leaf $Path)"
    Set-Content -LiteralPath "$Path.sha256" -Value $checksum -Encoding ASCII
}

$ScriptDir = Split-Path -Parent $PSCommandPath
$ProjectRoot = Split-Path -Parent $ScriptDir
$ManifestTemplate = Join-Path $ProjectRoot "packaging\windows\StoreAppxManifest.xml"
$StageFull = [System.IO.Path]::GetFullPath($StageDir)
$OutputFull = [System.IO.Path]::GetFullPath($OutputPath)
$UploadPath = [System.IO.Path]::ChangeExtension($OutputFull, ".msixupload")

if (-not (Test-Path -LiteralPath $StageFull -PathType Container)) {
    throw "MSIX staging directory not found: $StageFull"
}
if (-not (Test-Path -LiteralPath $ManifestTemplate -PathType Leaf)) {
    throw "Microsoft Store MSIX manifest template not found: $ManifestTemplate"
}
if ([System.IO.Path]::GetExtension($OutputFull) -ne ".msix") {
    throw "MSIX output path must end with .msix: $OutputFull"
}

$separators = [char[]]@(
    [System.IO.Path]::DirectorySeparatorChar,
    [System.IO.Path]::AltDirectorySeparatorChar
)
$stagePrefix = $StageFull.TrimEnd($separators) + [System.IO.Path]::DirectorySeparatorChar
if ($OutputFull.StartsWith($stagePrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "refusing to place the MSIX package inside its own staging directory: $OutputFull"
}

$requiredFiles = @(
    "find-plus.exe",
    "find-plus-project-helper.exe",
    "find_plus_shell.dll",
    "find-plus.ico",
    "Assets\Square150x150Logo.png",
    "Assets\Square44x44Logo.png",
    "Assets\StoreLogo.png",
    "runtime\bin\ffmpeg.exe",
    "LICENSE",
    "PRIVACY.md",
    "THIRD_PARTY_NOTICES.txt",
    "licenses\LGPL-SOURCE-OFFER.txt",
    "licenses\find-plus-project-helper-source.tar.gz",
    "licenses\FFMPEG-SOURCE-OFFER.txt",
    "runtime\licenses\pdfium\LICENSE",
    "runtime\licenses\pdfium\pdfium.txt",
    "runtime\licenses\onnxruntime\LICENSE",
    "runtime\licenses\onnxruntime\ThirdPartyNotices.txt",
    "runtime\licenses\whisper.cpp\LICENSE",
    "runtime\licenses\tesseract\LICENSE",
    "runtime\licenses\tesseract\THIRD_PARTY_NOTICES.txt",
    "runtime\licenses\tesseract\SOURCE-OFFER.txt",
    "runtime\licenses\tesseract\SBOM.spdx.json",
    "runtime\licenses\ffmpeg\LICENSE.txt",
    "runtime\licenses\ffmpeg\COPYING.GPLv3",
    "runtime\licenses\ffmpeg\SOURCE-OFFER.txt",
    "runtime\licenses\ffmpeg\CONFIGURE.txt",
    "runtime\licenses\ffmpeg\BUILD-METADATA.txt",
    "runtime\licenses\ffmpeg\source\SOURCE-MANIFEST.json",
    "runtime\licenses\models\NOTICE.txt",
    "runtime\licenses\models\APACHE-2.0.txt",
    "runtime\licenses\models\WHISPER-MIT.txt",
    "runtime\licenses\tessdata_fast\LICENSE",
    "runtime\licenses\tessdata_fast\NOTICE.txt",
    "runtime\licenses\noto\OFL.txt",
    "runtime\licenses\liberation\LICENSE",
    "runtime\licenses\liberation\Liberation.txt"
)
foreach ($relative in $requiredFiles) {
    $candidate = Join-Path $StageFull $relative
    if (-not (Test-Path -LiteralPath $candidate -PathType Leaf)) {
        throw "required MSIX payload file is missing: $candidate"
    }
}
$ffmpegLicenseRoot = Join-Path $StageFull "runtime\licenses\ffmpeg"
$ffmpegSourceManifest = Get-Content `
    (Join-Path $ffmpegLicenseRoot "source\SOURCE-MANIFEST.json") `
    -Raw |
    ConvertFrom-Json
$ffmpegLicensePrefix = [System.IO.Path]::GetFullPath($ffmpegLicenseRoot) +
    [System.IO.Path]::DirectorySeparatorChar
foreach ($relativeArchive in @(
    $ffmpegSourceManifest.ffmpeg.upstreamSourceArchive,
    $ffmpegSourceManifest.buildScripts.archive
)) {
    if ([string]::IsNullOrWhiteSpace($relativeArchive)) {
        throw "FFmpeg source manifest contains an empty archive path"
    }
    $candidate = [System.IO.Path]::GetFullPath(
        (Join-Path $ffmpegLicenseRoot $relativeArchive)
    )
    if (-not $candidate.StartsWith(
        $ffmpegLicensePrefix,
        [System.StringComparison]::OrdinalIgnoreCase
    )) {
        throw "FFmpeg source manifest escapes the license directory: $relativeArchive"
    }
    if (-not (Test-Path -LiteralPath $candidate -PathType Leaf)) {
        throw "required MSIX FFmpeg source archive is missing: $candidate"
    }
}

$IdentityName = Get-EnvOrDefault "FIND_PLUS_STORE_PACKAGE_NAME" "squareandcircle.findplus"
if ($IdentityName -notmatch '^[A-Za-z0-9.-]{3,50}$') {
    throw "FIND_PLUS_STORE_PACKAGE_NAME must be 3-50 alphanumeric, period, or dash characters: $IdentityName"
}
$Publisher = Get-EnvOrDefault "FIND_PLUS_STORE_PUBLISHER" "CN=D9B13FDD-E1E3-4D00-AE3C-07CA23C9BD06"
if ([string]::IsNullOrWhiteSpace($Publisher)) {
    throw "FIND_PLUS_STORE_PUBLISHER must match the Partner Center Identity/Publisher value"
}
$DisplayName = Get-EnvOrDefault "FIND_PLUS_STORE_DISPLAY_NAME" "find plus"
$PublisherDisplayName = Get-EnvOrDefault "FIND_PLUS_STORE_PUBLISHER_DISPLAY_NAME" "square and circle"
$Description = Get-EnvOrDefault "FIND_PLUS_STORE_DESCRIPTION" "find+ local file search"
if ([string]::IsNullOrWhiteSpace($DisplayName) -or [string]::IsNullOrWhiteSpace($PublisherDisplayName)) {
    throw "Microsoft Store display names must not be empty"
}
if ($DisplayName.Length -gt 256 -or $PublisherDisplayName.Length -gt 256) {
    throw "Microsoft Store display names must not exceed 256 characters"
}
if ([string]::IsNullOrWhiteSpace($Description) -or $Description.Length -gt 2048) {
    throw "Microsoft Store description must contain 1-2048 characters"
}

$Architecture = switch ($Arch.ToLowerInvariant()) {
    "x64" { "x64"; break }
    "amd64" { "x64"; break }
    "arm64" { "arm64"; break }
    "aarch64" { "arm64"; break }
    "x86" { "x86"; break }
    default { throw "unsupported MSIX architecture: $Arch" }
}

$StoreVersionOverride = Get-EnvOrDefault "FIND_PLUS_STORE_VERSION" ""
if ($StoreVersionOverride) {
    $ManifestVersion = ConvertTo-MsixVersion `
        -Value $StoreVersionOverride `
        -Label "FIND_PLUS_STORE_VERSION" `
        -Strict
} else {
    $ManifestVersion = ConvertTo-MsixVersion -Value $Version -Label "-Version"
}

$ManifestDocument = New-Object System.Xml.XmlDocument
$ManifestDocument.Load($ManifestTemplate)

if ($ManifestDocument.SelectSingleNode("//*[local-name()='AllowExternalContent']")) {
    throw "Microsoft Store MSIX manifest must not allow external content: $ManifestTemplate"
}

$ManifestIdentity = Get-ManifestNode `
    $ManifestDocument `
    "/*[local-name()='Package']/*[local-name()='Identity']" `
    "Microsoft Store manifest Identity"
$ManifestIdentity.SetAttribute("Name", $IdentityName)
$ManifestIdentity.SetAttribute("Publisher", $Publisher)
$ManifestIdentity.SetAttribute("Version", $ManifestVersion)
$ManifestIdentity.SetAttribute("ProcessorArchitecture", $Architecture)

$ManifestProperties = Get-ManifestNode `
    $ManifestDocument `
    "/*[local-name()='Package']/*[local-name()='Properties']" `
    "Microsoft Store manifest Properties"
Set-ManifestChildText $ManifestProperties "DisplayName" $DisplayName
Set-ManifestChildText $ManifestProperties "PublisherDisplayName" $PublisherDisplayName
Set-ManifestChildText $ManifestProperties "Description" $Description
Set-ManifestChildText $ManifestProperties "Logo" "Assets\StoreLogo.png"

$ManifestApplication = Get-ManifestNode `
    $ManifestDocument `
    "/*[local-name()='Package']/*[local-name()='Applications']/*[local-name()='Application']" `
    "Microsoft Store manifest Application"
$ManifestVisualElements = Get-ManifestNode `
    $ManifestApplication `
    "./*[local-name()='VisualElements']" `
    "Microsoft Store manifest VisualElements"
$ManifestVisualElements.SetAttribute("AppListEntry", "default")
$ManifestVisualElements.SetAttribute("DisplayName", $DisplayName)
$ManifestVisualElements.SetAttribute("Description", $Description)

$NestedShellPackage = Join-Path $StageFull "find-plus-shell.msix"
if (Test-Path -LiteralPath $NestedShellPackage) {
    # The portable ZIP already contains the sparse shell package. A full Store
    # MSIX must not carry a second package or attempt self-registration at runtime.
    Remove-Item -LiteralPath $NestedShellPackage -Force
}

$ManifestPath = Join-Path $StageFull "AppxManifest.xml"
Save-XmlDocument $ManifestDocument $ManifestPath

$ValidatedManifest = New-Object System.Xml.XmlDocument
$ValidatedManifest.Load($ManifestPath)
$ValidatedIdentity = Get-ManifestNode `
    $ValidatedManifest `
    "/*[local-name()='Package']/*[local-name()='Identity']" `
    "generated Microsoft Store Identity"
$ValidatedApplication = Get-ManifestNode `
    $ValidatedManifest `
    "/*[local-name()='Package']/*[local-name()='Applications']/*[local-name()='Application']" `
    "generated Microsoft Store Application"
$ValidatedVisualElements = Get-ManifestNode `
    $ValidatedApplication `
    "./*[local-name()='VisualElements']" `
    "generated Microsoft Store VisualElements"
$ValidatedTarget = Get-ManifestNode `
    $ValidatedManifest `
    "/*[local-name()='Package']/*[local-name()='Dependencies']/*[local-name()='TargetDeviceFamily']" `
    "generated Microsoft Store TargetDeviceFamily"

if ($ValidatedIdentity.GetAttribute("Name") -ne $IdentityName) {
    throw "generated Store manifest has an invalid Identity Name"
}
if ($ValidatedIdentity.GetAttribute("Publisher") -ne $Publisher) {
    throw "generated Store manifest has an invalid Identity Publisher"
}
if ($ValidatedIdentity.GetAttribute("Version") -ne $ManifestVersion) {
    throw "generated Store manifest has an invalid Identity Version"
}
if ($ValidatedApplication.GetAttribute("Executable") -ne "find-plus.exe") {
    throw "generated Store manifest has an invalid Application Executable"
}
$uap10Namespace = "http://schemas.microsoft.com/appx/manifest/uap/windows10/10"
if ($ValidatedApplication.GetAttribute("RuntimeBehavior", $uap10Namespace) -ne "packagedClassicApp") {
    throw "generated Store manifest must use packagedClassicApp runtime behavior"
}
if ($ValidatedApplication.GetAttribute("TrustLevel", $uap10Namespace) -ne "mediumIL") {
    throw "generated Store manifest must use mediumIL trust level"
}
if ($ValidatedVisualElements.GetAttribute("AppListEntry") -ne "default") {
    throw "generated Store manifest must expose a Start menu entry"
}
if ($ValidatedManifest.SelectSingleNode("//*[local-name()='AllowExternalContent']")) {
    throw "generated Store manifest must not allow external content"
}
if ($ValidatedTarget.GetAttribute("MinVersion") -ne "10.0.19041.0") {
    throw "generated Store manifest has an invalid TargetDeviceFamily MinVersion"
}
if ($ValidatedTarget.GetAttribute("Name") -ne "Windows.Desktop") {
    throw "generated Store manifest must target only Windows.Desktop"
}
if (-not $ValidatedManifest.SelectSingleNode(
    "/*[local-name()='Package']/*[local-name()='Capabilities']/*[local-name()='Capability' and @Name='runFullTrust']"
)) {
    throw "generated Store manifest is missing the runFullTrust capability"
}
if (-not $ValidatedManifest.SelectSingleNode(
    "/*[local-name()='Package']/*[local-name()='Capabilities']/*[local-name()='Capability' and @Name='unvirtualizedResources']"
)) {
    throw "generated Store manifest is missing the unvirtualizedResources capability"
}
if (-not $ValidatedManifest.SelectSingleNode(
    "/*[local-name()='Package']/*[local-name()='Properties']/*[local-name()='RegistryWriteVirtualization' and text()='disabled']"
)) {
    throw "generated Store manifest must disable HKCU write virtualization for legacy menu cleanup"
}
if (-not $ValidatedManifest.SelectSingleNode(
    "//*[local-name()='Verb' and @Id='0000FindPlusFolder']"
)) {
    throw "generated Store manifest is missing the Windows 11 modern context-menu command"
}
if (-not $ValidatedManifest.SelectSingleNode(
    "//*[local-name()='Class' and @Id='63C58E48-6D45-49A7-9B4F-39D76C75C2A1']"
)) {
    throw "generated Store manifest is missing the context-menu COM class"
}
if (-not (Get-Content -LiteralPath $ManifestPath -TotalCount 1).StartsWith('<?xml version="1.0"')) {
    throw "generated Store manifest has an invalid XML declaration"
}

$OutputDir = Split-Path -Parent $OutputFull
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

foreach ($candidate in @(
    $OutputFull,
    "$OutputFull.sha256",
    $UploadPath,
    "$UploadPath.sha256"
)) {
    if (Test-Path -LiteralPath $candidate) {
        Remove-Item -LiteralPath $candidate -Force
    }
}

$MakeAppx = Find-MakeAppx
Write-Output "packing Microsoft Store MSIX with $MakeAppx"
& $MakeAppx pack /h SHA256 /o /d $StageFull /p $OutputFull
if ($LASTEXITCODE -ne 0) {
    throw "MakeAppx pack failed with exit code $LASTEXITCODE"
}
if (-not (Test-Path -LiteralPath $OutputFull -PathType Leaf)) {
    throw "MakeAppx did not create the MSIX package: $OutputFull"
}

$Package = Get-Item -LiteralPath $OutputFull
if ($Package.Length -le 0 -or $Package.Length -gt 25GB) {
    throw "MSIX package size must be between 1 byte and 25 GB: $($Package.Length)"
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
$UploadWriter = [System.IO.Compression.ZipFile]::Open(
    $UploadPath,
    [System.IO.Compression.ZipArchiveMode]::Create
)
try {
    $expectedEntry = Split-Path -Leaf $OutputFull
    [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
        $UploadWriter,
        $OutputFull,
        $expectedEntry,
        [System.IO.Compression.CompressionLevel]::NoCompression
    )
} finally {
    $UploadWriter.Dispose()
}

$UploadArchive = [System.IO.Compression.ZipFile]::OpenRead($UploadPath)
try {
    if ($UploadArchive.Entries.Count -ne 1 -or
        $UploadArchive.Entries[0].FullName -ne $expectedEntry) {
        throw "MSIX upload archive must contain exactly $expectedEntry"
    }
} finally {
    $UploadArchive.Dispose()
}

Write-Checksum $OutputFull
Write-Checksum $UploadPath
Write-Output "created $OutputFull"
Write-Output "created $UploadPath"
