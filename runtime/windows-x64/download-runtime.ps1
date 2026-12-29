param(
    [switch]$Refresh
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$RuntimeRoot = $PSScriptRoot
$Downloads = Join-Path $RuntimeRoot "downloads"
$ExtractRoot = Join-Path $RuntimeRoot ".extract"
$BinDir = Join-Path $RuntimeRoot "bin"
$LibDir = Join-Path $RuntimeRoot "lib"
$FontDir = Join-Path $RuntimeRoot "fonts"
$TessdataDir = Join-Path $RuntimeRoot "share\tessdata"
$LicenseDir = Join-Path $RuntimeRoot "licenses"
$RepoRoot = Split-Path -Parent (Split-Path -Parent $RuntimeRoot)
$SharedLicenseDir = Join-Path $RepoRoot "packaging\licenses"
$FfmpegSourceOfferUrl = "https://github.com/charles-ckai/find-plus/issues"
$utf8NoBom = [System.Text.UTF8Encoding]::new($false)

if ($Refresh -and (Test-Path $Downloads)) {
    Get-ChildItem -LiteralPath $Downloads -Force |
        Remove-Item -Recurse -Force
}
foreach ($directory in @($Downloads, $ExtractRoot, $BinDir, $LibDir, $FontDir, $TessdataDir, $LicenseDir)) {
    New-Item -ItemType Directory -Force -Path $directory | Out-Null
}
foreach ($directory in @($ExtractRoot, $BinDir, $LibDir, $FontDir, $TessdataDir)) {
    Get-ChildItem -LiteralPath $directory -Force |
        Remove-Item -Recurse -Force
}

function Assert-ChildPath([string]$Path) {
    $root = [System.IO.Path]::GetFullPath($RuntimeRoot) + [System.IO.Path]::DirectorySeparatorChar
    $resolved = [System.IO.Path]::GetFullPath($Path)
    if (-not $resolved.StartsWith($root, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "refusing to modify path outside runtime root: $Path"
    }
}

function Download-Verified([string]$Name, [string]$Url, [string]$Sha256) {
    $fileName = [System.IO.Path]::GetFileName(([Uri]$Url).AbsolutePath)
    $destination = Join-Path $Downloads $fileName
    if ((Test-Path $destination) -and ((Get-FileHash -Algorithm SHA256 $destination).Hash.ToLowerInvariant() -eq $Sha256)) {
        return $destination
    }
    if (Test-Path $destination) {
        Remove-Item -Force $destination
    }
    Write-Host "Downloading $Name..."
    Invoke-WebRequest -Uri $Url -OutFile $destination -UseBasicParsing
    $actual = (Get-FileHash -Algorithm SHA256 $destination).Hash.ToLowerInvariant()
    if ($actual -ne $Sha256) {
        Remove-Item -Force $destination
        throw "$Name checksum mismatch: expected $Sha256, received $actual"
    }
    return $destination
}

function Resolve-DownloadChecksum([object]$Artifact) {
    $sha256 = [string]$Artifact.sha256
    if (-not [string]::IsNullOrWhiteSpace($sha256)) {
        return $sha256.ToLowerInvariant()
    }
    $checksumUrl = [string]$Artifact.checksumUrl
    if ([string]::IsNullOrWhiteSpace($checksumUrl)) {
        throw "no checksum configured for runtime artifact: $($Artifact.name)"
    }
    $fileName = [System.IO.Path]::GetFileName(([Uri]$Artifact.url).AbsolutePath)
    $checksumPath = Join-Path $Downloads (
        "{0}-checksums.sha256" -f ($Artifact.name -replace "[^A-Za-z0-9._-]", "-")
    )
    Invoke-WebRequest -Uri $checksumUrl -OutFile $checksumPath -UseBasicParsing
    $escapedName = [regex]::Escape($fileName)
    $line = Get-Content -LiteralPath $checksumPath |
        Where-Object { $_ -match "^[0-9a-fA-F]{64}\s+\*?$escapedName$" } |
        Select-Object -First 1
    if (-not $line) {
        throw "checksum entry for $fileName was not found in $checksumUrl"
    }
    return (($line -split "\s+", 2)[0]).ToLowerInvariant()
}

function Get-ChecksumsLastModified([string]$Url) {
    $headers = & curl.exe -fsSLI $Url
    if ($LASTEXITCODE -ne 0) {
        throw "failed to read checksum response headers: $Url"
    }
    $line = $headers |
        Where-Object { $_ -match "^last-modified:\s*" } |
        Select-Object -Last 1
    if (-not $line) {
        throw "checksum response has no Last-Modified header: $Url"
    }
    return ($line -replace "^last-modified:\s*", "").Trim()
}

function Initialize-GitHistory(
    [string]$RepositoryUrl,
    [string]$GitDirectory,
    [string]$ShallowSince
) {
    if (Test-Path -LiteralPath $GitDirectory) {
        Remove-Item -LiteralPath $GitDirectory -Recurse -Force
    }
    New-Item -ItemType Directory -Force -Path $GitDirectory | Out-Null
    & git.exe -C $GitDirectory init -q
    if ($LASTEXITCODE -ne 0) {
        throw "git init failed: $GitDirectory"
    }
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        & git.exe `
            -C $GitDirectory `
            -c http.version=HTTP/1.1 `
            -c http.lowSpeedLimit=1024 `
            -c http.lowSpeedTime=30 `
            fetch `
            "--shallow-since=$ShallowSince" `
            $RepositoryUrl `
            master
        if ($LASTEXITCODE -eq 0) {
            return
        }
        if ($attempt -eq 3) {
            throw "failed to fetch git history from $RepositoryUrl"
        }
        Start-Sleep -Seconds 2
    }
}

function New-GitSourceZip(
    [string]$GitDirectory,
    [string]$Commit,
    [string]$Prefix,
    [string]$Destination
) {
    if (Test-Path -LiteralPath $Destination) {
        Remove-Item -LiteralPath $Destination -Force
    }
    & git.exe `
        -C $GitDirectory `
        archive `
        --format=zip `
        "--prefix=$Prefix/" `
        "--output=$Destination" `
        $Commit
    if ($LASTEXITCODE -ne 0) {
        throw "git archive failed for commit $Commit"
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [System.IO.Compression.ZipFile]::OpenRead($Destination)
    try {
        if ($archive.Entries.Count -le 0) {
            throw "source archive is empty: $Destination"
        }
    } finally {
        $archive.Dispose()
    }
    return (Get-FileHash -LiteralPath $Destination -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Copy-FlattenedFiles([string]$Source, [string]$Destination, [string[]]$Patterns) {
    New-Item -ItemType Directory -Force -Path $Destination | Out-Null
    foreach ($pattern in $Patterns) {
        Get-ChildItem -Path $Source -Recurse -File -Filter $pattern |
            ForEach-Object { Copy-Item -Force $_.FullName (Join-Path $Destination $_.Name) }
    }
}

function Copy-Licenses([string]$Source, [string]$Name) {
    $target = Join-Path $LicenseDir $Name
    New-Item -ItemType Directory -Force -Path $target | Out-Null
    $sourceRoot = $Source.TrimEnd([char[]]@('\', '/'))
    Get-ChildItem -Path $Source -Recurse -File |
        ForEach-Object {
            $relative = $_.FullName.Substring($sourceRoot.Length).TrimStart([char[]]@('\', '/'))
            $segments = $relative -split '[\\/]'
            $insideLicenseDirectory = $false
            if ($segments.Length -gt 1) {
                $directorySegments = $segments[0..($segments.Length - 2)]
                $insideLicenseDirectory = [bool](
                    $directorySegments | Where-Object {
                        $_ -match '^(?i:licenses?|notices?)$'
                    }
                )
            }
            $licenseName = $_.Name -match '(?i)(license|licence|copying|notice|unlicense|authors|ofl)'
            if (-not $insideLicenseDirectory -and -not $licenseName) {
                return
            }
            $destination = Join-Path $target $_.Name
            if ((Test-Path -LiteralPath $destination) -and
                ((Get-FileHash -LiteralPath $destination).Hash -ne
                    (Get-FileHash -LiteralPath $_.FullName).Hash)) {
                $subdir = Split-Path -Parent $relative
                if (-not $subdir) {
                    $subdir = "duplicate"
                }
                $destination = Join-Path (Join-Path $target $subdir) $_.Name
                New-Item -ItemType Directory -Force -Path (Split-Path -Parent $destination) | Out-Null
            }
            Copy-Item -LiteralPath $_.FullName -Destination $destination -Force
        }
}

$manifest = Get-Content (Join-Path $RuntimeRoot "manifest.json") -Raw | ConvertFrom-Json
$artifacts = @{}
$downloadShas = @{}
foreach ($artifact in $manifest.artifacts) {
    $expectedSha = Resolve-DownloadChecksum $artifact
    $downloadShas[$artifact.name] = $expectedSha
    $artifact.sha256 = $expectedSha
    $artifacts[$artifact.name] = Download-Verified $artifact.name $artifact.url $expectedSha
}

$pdfiumExtract = Join-Path $ExtractRoot "pdfium"
$ffmpegExtract = Join-Path $ExtractRoot "ffmpeg"
$whisperExtract = Join-Path $ExtractRoot "whisper"
$tesseractExtract = Join-Path $ExtractRoot "tesseract"
$onnxExtract = Join-Path $ExtractRoot "onnx"
$liberationExtract = Join-Path $ExtractRoot "liberation"
foreach ($directory in @($pdfiumExtract, $ffmpegExtract, $whisperExtract, $tesseractExtract, $onnxExtract, $liberationExtract)) {
    Assert-ChildPath $directory
    New-Item -ItemType Directory -Force -Path $directory | Out-Null
}

tar.exe -xzf $artifacts["PDFium"] -C $pdfiumExtract
Copy-FlattenedFiles $pdfiumExtract $LibDir @("*.dll")
Copy-Licenses $pdfiumExtract "pdfium"

Expand-Archive -LiteralPath $artifacts["FFmpeg shared LGPL"] -DestinationPath $ffmpegExtract -Force
$ffmpegBin = Get-ChildItem $ffmpegExtract -Recurse -Directory | Where-Object { $_.Name -eq "bin" } | Select-Object -First 1
if (-not $ffmpegBin) { throw "FFmpeg archive has no bin directory" }
Copy-Item -Path (Join-Path $ffmpegBin.FullName "*") -Destination $BinDir -Recurse -Force
Copy-Licenses $ffmpegExtract "ffmpeg"

Expand-Archive -LiteralPath $artifacts["whisper.cpp CPU"] -DestinationPath $whisperExtract -Force
$whisperCli = Get-ChildItem $whisperExtract -Recurse -File -Filter "whisper-cli.exe" |
    Select-Object -First 1
if (-not $whisperCli) {
    throw "whisper.cpp archive has no whisper-cli.exe"
}
Copy-Item -LiteralPath $whisperCli.FullName (Join-Path $BinDir "whisper-cli.exe") -Force
Copy-FlattenedFiles $whisperExtract $BinDir @("*.dll")
Copy-Licenses $whisperExtract "whisper.cpp"

$sevenZip = Get-Command "7z.exe" -ErrorAction SilentlyContinue
if (-not $sevenZip) { throw "7z.exe is required to extract the Tesseract installer" }
& $sevenZip.Source x $artifacts["Tesseract OCR"] "-o$tesseractExtract" -y | Out-Null
$tesseractExe = Get-ChildItem $tesseractExtract -Recurse -File -Filter "tesseract.exe" |
    Select-Object -First 1
if (-not $tesseractExe) {
    throw "Tesseract installer has no tesseract.exe"
}
$tesseractRuntimeDir = Split-Path -Parent $tesseractExe.FullName
Copy-Item -LiteralPath $tesseractExe.FullName (Join-Path $BinDir "tesseract.exe") -Force
Get-ChildItem -LiteralPath $tesseractRuntimeDir -File -Filter "*.dll" |
    ForEach-Object { Copy-Item -LiteralPath $_.FullName (Join-Path $BinDir $_.Name) -Force }
Copy-Licenses $tesseractExtract "tesseract"
Copy-Item -LiteralPath $artifacts["Tesseract SBOM"] `
    -Destination (Join-Path $LicenseDir "tesseract\SBOM.spdx.json") -Force

Copy-Item -LiteralPath $artifacts["ONNX Runtime"] -Destination (Join-Path $onnxExtract "onnxruntime.zip") -Force
Expand-Archive -LiteralPath (Join-Path $onnxExtract "onnxruntime.zip") -DestinationPath $onnxExtract -Force
$onnxNative = Get-ChildItem $onnxExtract -Recurse -Directory |
    Where-Object { $_.FullName -match "runtimes[\\/]win-x64[\\/]native$" } |
    Select-Object -First 1
if (-not $onnxNative) { throw "ONNX Runtime package has no Windows x64 native directory" }
Copy-Item -Path (Join-Path $onnxNative.FullName "*.dll") -Destination $LibDir -Force
Copy-Licenses $onnxExtract "onnxruntime"

Copy-Item -Force $artifacts["Noto Sans CJK SC Regular"] (Join-Path $FontDir "NotoSansCJKsc-Regular.otf")
Copy-Item -Force $artifacts["Noto Sans CJK SC Bold"] (Join-Path $FontDir "NotoSansCJKsc-Bold.otf")
tar.exe -xzf $artifacts["Liberation Fonts 2.1.5"] -C $liberationExtract
Copy-FlattenedFiles $liberationExtract $FontDir @("LiberationSans-*.ttf", "LiberationSerif-*.ttf", "LiberationMono-*.ttf")
Copy-Licenses $liberationExtract "liberation"
Copy-Item -Force $artifacts["Tesseract English fast data"] (Join-Path $TessdataDir "eng.traineddata")
Copy-Item -Force $artifacts["Tesseract Simplified Chinese fast data"] (Join-Path $TessdataDir "chi_sim.traineddata")
Copy-Item -Force $artifacts["Tesseract Traditional Chinese fast data"] (Join-Path $TessdataDir "chi_tra.traineddata")
Copy-Item -Force $artifacts["Tesseract Spanish fast data"] (Join-Path $TessdataDir "spa.traineddata")
Copy-Item -Force $artifacts["Tesseract Japanese fast data"] (Join-Path $TessdataDir "jpn.traineddata")
$tessdataConfigs = Get-ChildItem -Path $tesseractExtract -Recurse -Directory |
    Where-Object { $_.Name -eq "configs" -and $_.Parent.Name -eq "tessdata" } |
    Select-Object -First 1
if (-not $tessdataConfigs) {
    throw "Tesseract archive has no tessdata/configs directory"
}
$targetConfigs = Join-Path $TessdataDir "configs"
New-Item -ItemType Directory -Force -Path $targetConfigs | Out-Null
Copy-Item -Path (Join-Path $tessdataConfigs.FullName "*") -Destination $targetConfigs -Recurse -Force

if (-not (Test-Path -LiteralPath $SharedLicenseDir -PathType Container)) {
    throw "shared license bundle not found: $SharedLicenseDir"
}
Copy-Item -Path (Join-Path $SharedLicenseDir "*") -Destination $LicenseDir -Recurse -Force

$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
if (-not (Test-Path $vswhere)) {
    throw "vswhere.exe is required to locate the redistributable Visual C++ runtime"
}
$visualStudio = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $visualStudio) {
    throw "Visual C++ build tools were not found"
}
$redistRoot = Join-Path $visualStudio "VC\Redist\MSVC"
$crtDirectory = if (Test-Path $redistRoot) {
    Get-ChildItem $redistRoot -Recurse -Directory |
        Where-Object {
            $_.Name -match "^Microsoft\.VC.*\.CRT$" -and
            $_.Parent.Name -eq "x64"
        } |
        Sort-Object FullName -Descending |
        Select-Object -First 1
}
if (-not $crtDirectory) {
    $toolsRoot = Join-Path $visualStudio "VC\Tools\MSVC"
    $toolsetCrt = Get-ChildItem $toolsRoot -Recurse -File -Filter "vcruntime140.dll" |
        Where-Object { $_.Directory.Name -eq "x64" } |
        Sort-Object FullName -Descending |
        Select-Object -First 1
    if ($toolsetCrt) {
        $crtDirectory = $toolsetCrt.Directory
    }
}
if (-not $crtDirectory) {
    throw "Visual C++ x64 CRT directory was not found under $redistRoot or $toolsRoot"
}
Copy-Item -Path (Join-Path $crtDirectory.FullName "*.dll") -Destination $BinDir -Force

$thirdPartyNotice = Join-Path $RepoRoot "THIRD_PARTY_NOTICES.txt"
if (Test-Path $thirdPartyNotice) {
    Copy-Item -Force $thirdPartyNotice (Join-Path $RuntimeRoot "THIRD_PARTY_NOTICES.txt")
}

$tesseractVersion = (& (Join-Path $BinDir "tesseract.exe") --version 2>&1 | Out-String)
if ($tesseractVersion -notmatch "tesseract\s+v?5\.5\.6\b") {
    throw "Windows runtime requires Tesseract 5.5.6 (without GPL JBIG); found: $($tesseractVersion.Trim())"
}
$forbiddenJbig = Get-ChildItem -LiteralPath $BinDir -File |
    Where-Object { $_.Name -match "(?i)^libjbig" } |
    Select-Object -First 1
if ($forbiddenJbig) {
    throw "refusing GPL-licensed JBIG runtime component: $($forbiddenJbig.FullName)"
}
$installedLanguages = (& (Join-Path $BinDir "tesseract.exe") --list-langs 2>&1 | Out-String)
foreach ($language in @("chi_sim", "chi_tra", "eng", "spa", "jpn")) {
    if ($installedLanguages -notmatch "(?m)^$language$") {
        throw "Tesseract language data is missing: $language"
    }
}
$ffmpegVersionText = $null
foreach ($ffmpegTool in @("ffmpeg.exe", "ffplay.exe", "ffprobe.exe")) {
    $ffmpeg = Join-Path $BinDir $ffmpegTool
    if (-not (Test-Path -LiteralPath $ffmpeg -PathType Leaf)) {
        throw "FFmpeg tool missing after runtime download: $ffmpeg"
    }
    $ffmpegVersion = (& $ffmpeg -hide_banner -version 2>&1 | Out-String)
    if ($ffmpegTool -eq "ffmpeg.exe") {
        $ffmpegVersionText = $ffmpegVersion
    }
    if ($ffmpegVersion -match "--enable-(gpl|nonfree)") {
        throw "refusing GPL or nonfree FFmpeg runtime: $ffmpeg"
    }
    if ($ffmpegVersion -notmatch "--enable-version3") {
        throw "refusing FFmpeg runtime without the pinned LGPLv3 configuration: $ffmpeg"
    }
}
& (Join-Path $BinDir "whisper-cli.exe") --help | Out-Null

$ffmpegArtifact = $manifest.artifacts |
    Where-Object { $_.name -eq "FFmpeg shared LGPL" } |
    Select-Object -First 1
if (-not $ffmpegArtifact -or -not $ffmpegVersionText) {
    throw "FFmpeg build metadata is unavailable"
}
$ffmpegVersionLine = ($ffmpegVersionText -split "`r?`n" |
    Where-Object { $_ -match "^ffmpeg version " } |
    Select-Object -First 1)
$ffmpegConfigureLine = ($ffmpegVersionText -split "`r?`n" |
    Where-Object { $_ -match "^configuration: " } |
    Select-Object -First 1)
if (-not $ffmpegVersionLine -or -not $ffmpegConfigureLine) {
    throw "FFmpeg version or configuration metadata is missing"
}
$ffmpegCommit = [regex]::Match($ffmpegVersionLine, "-g([0-9a-fA-F]{7,40})")
if (-not $ffmpegCommit.Success) {
    throw "FFmpeg version output has no upstream commit: $ffmpegVersionLine"
}
$ffmpegShortCommit = $ffmpegCommit.Groups[1].Value.ToLowerInvariant()
$versionDateMatch = [regex]::Match($ffmpegVersionLine, "-(20[0-9]{6})(?:-|\s|$)")
$versionDate = if ($versionDateMatch.Success) {
    [DateTime]::ParseExact(
        $versionDateMatch.Groups[1].Value,
        "yyyyMMdd",
        [System.Globalization.CultureInfo]::InvariantCulture,
        [System.Globalization.DateTimeStyles]::AssumeUniversal -bor
            [System.Globalization.DateTimeStyles]::AdjustToUniversal
    )
} else {
    [DateTime]::UtcNow
}
$ffmpegShallowSince = $versionDate.AddDays(-2).ToString("yyyy-MM-ddTHH:mm:ssZ")
$sourceGitWork = Join-Path $ExtractRoot "ffmpeg-source-git"
$ffmpegGitDir = Join-Path $sourceGitWork "ffmpeg"
Initialize-GitHistory `
    "https://git.ffmpeg.org/ffmpeg.git" `
    $ffmpegGitDir `
    $ffmpegShallowSince
$ffmpegFullCommit = (& git.exe `
    -C $ffmpegGitDir `
    rev-parse `
    --verify `
    "$ffmpegShortCommit^{commit}")
if ($LASTEXITCODE -ne 0) {
    throw "FFmpeg short commit could not be resolved: $ffmpegShortCommit"
}
$ffmpegFullCommit = ([string]$ffmpegFullCommit).Trim().ToLowerInvariant()
if ($ffmpegFullCommit -notmatch "^[0-9a-f]{40}$") {
    throw "FFmpeg commit lookup returned an invalid SHA: $ffmpegFullCommit"
}
$ffmpegSourceUrl = "https://github.com/FFmpeg/FFmpeg/commit/$ffmpegFullCommit"
$ffmpegLicenseDir = Join-Path $LicenseDir "ffmpeg"
$ffmpegSourceDir = Join-Path $ffmpegLicenseDir "source"
if (Test-Path -LiteralPath $ffmpegSourceDir) {
    Remove-Item -LiteralPath $ffmpegSourceDir -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $ffmpegSourceDir | Out-Null
$ffmpegSourceFile = "ffmpeg-$ffmpegFullCommit.zip"
$ffmpegSourceSha256 = New-GitSourceZip `
    $ffmpegGitDir `
    $ffmpegFullCommit `
    "ffmpeg-$ffmpegFullCommit" `
    (Join-Path $ffmpegSourceDir $ffmpegSourceFile)

$checksumLastModified = if ([string]::IsNullOrWhiteSpace([string]$ffmpegArtifact.checksumUrl)) {
    [DateTimeOffset]::UtcNow.ToString("R")
} else {
    Get-ChecksumsLastModified ([string]$ffmpegArtifact.checksumUrl)
}
$checksumTime = [DateTimeOffset]::Parse(
    $checksumLastModified,
    [System.Globalization.CultureInfo]::InvariantCulture,
    [System.Globalization.DateTimeStyles]::AssumeUniversal
)
$buildsShallowSince = $checksumTime.AddDays(-3).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
$buildsGitDir = Join-Path $sourceGitWork "ffmpeg-builds"
Initialize-GitHistory `
    "https://github.com/FFmpeg-Builds/FFmpeg-Builds.git" `
    $buildsGitDir `
    $buildsShallowSince
$ffmpegBuildScriptsCommit = (& git.exe `
    -C $buildsGitDir `
    log `
    --format=%H `
    "--before=$checksumLastModified" `
    -n 1 `
    FETCH_HEAD)
if ($LASTEXITCODE -ne 0) {
    throw "FFmpeg-Builds build script commit could not be resolved"
}
$ffmpegBuildScriptsCommit = ([string]$ffmpegBuildScriptsCommit).Trim().ToLowerInvariant()
if ($ffmpegBuildScriptsCommit -notmatch "^[0-9a-f]{40}$") {
    throw "FFmpeg-Builds returned an invalid commit: $ffmpegBuildScriptsCommit"
}
$buildScriptsFile = "ffmpeg-builds-$ffmpegBuildScriptsCommit.zip"
$buildScriptsSha256 = New-GitSourceZip `
    $buildsGitDir `
    $ffmpegBuildScriptsCommit `
    "ffmpeg-builds-$ffmpegBuildScriptsCommit" `
    (Join-Path $ffmpegSourceDir $buildScriptsFile)
Remove-Item -LiteralPath $sourceGitWork -Recurse -Force
$sourceManifest = [ordered]@{
    schemaVersion = 1
    generatedAt = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    ffmpeg = [ordered]@{
        binaryArchiveUrl = [string]$ffmpegArtifact.url
        binaryArchiveSha256 = [string]$downloadShas["FFmpeg shared LGPL"]
        version = $ffmpegVersionLine
        upstreamCommit = $ffmpegFullCommit
        upstreamSourceArchive = "source/$ffmpegSourceFile"
        upstreamSourceSha256 = $ffmpegSourceSha256
    }
    buildScripts = [ordered]@{
        repository = "https://github.com/FFmpeg-Builds/FFmpeg-Builds"
        commit = $ffmpegBuildScriptsCommit
        archive = "source/$buildScriptsFile"
        archiveSha256 = $buildScriptsSha256
    }
    writtenOffer = [ordered]@{
        validForYears = 3
        contact = $FfmpegSourceOfferUrl
        scope = "Complete Corresponding Source for the packaged FFmpeg build, including pinned dependency sources not included in the archives above"
    }
}
[System.IO.File]::WriteAllText(
    (Join-Path $ffmpegSourceDir "SOURCE-MANIFEST.json"),
    ($sourceManifest | ConvertTo-Json -Depth 10) + "`n",
    $utf8NoBom
)
$ffmpegOffer = @(
    "FFmpeg LGPLv3 source and build information",
    "==========================================",
    "",
    "Archive: $($ffmpegArtifact.url)",
    "Archive SHA-256: $($downloadShas["FFmpeg shared LGPL"])",
    "FFmpeg version: $ffmpegVersionLine",
    "Upstream source: $ffmpegSourceUrl",
    "Build scripts commit: $ffmpegBuildScriptsCommit",
    "",
    "The build configuration is recorded in CONFIGURE.txt. It enables",
    "--enable-version3 and does not enable --enable-gpl or --enable-nonfree.",
    "The package includes LGPLv3 and GPLv3 license texts in this directory.",
    "",
    "Included corresponding source:",
    "  source/$ffmpegSourceFile",
    "  source/$buildScriptsFile",
    "  source/SOURCE-MANIFEST.json",
    "",
    "The FFmpeg-Builds scripts pin the versions and source locations of the",
    "external libraries linked into the shared build. For at least three years",
    "after distribution, find+ offers the complete Corresponding Source for",
    "this build at no charge, including any pinned dependency source not already",
    "included above. Requests: $FfmpegSourceOfferUrl",
    "",
    "The LGPL permits commercial use without a license fee. Patent rights are",
    "separate from the copyright license."
) -join "`n"
$ffmpegConfigure = @(
    "FFmpeg configure line for the packaged Windows x64 build",
    "========================================================",
    "",
    $ffmpegConfigureLine
) -join "`n"
[System.IO.File]::WriteAllText(
    (Join-Path $ffmpegLicenseDir "SOURCE-OFFER.txt"),
    $ffmpegOffer + "`n",
    $utf8NoBom
)
[System.IO.File]::WriteAllText(
    (Join-Path $ffmpegLicenseDir "CONFIGURE.txt"),
    $ffmpegConfigure + "`n",
    $utf8NoBom
)
[System.IO.File]::WriteAllText(
    (Join-Path $ffmpegLicenseDir "BUILD-METADATA.txt"),
    "Generated from the downloaded FFmpeg binary and verified archive.`n",
    $utf8NoBom
)
$requiredLicenses = @(
    "pdfium\LICENSE",
    "pdfium\pdfium.txt",
    "onnxruntime\LICENSE",
    "onnxruntime\ThirdPartyNotices.txt",
    "whisper.cpp\LICENSE",
    "tesseract\LICENSE",
    "tesseract\THIRD_PARTY_NOTICES.txt",
    "tesseract\SOURCE-OFFER.txt",
    "tesseract\SBOM.spdx.json",
    "ffmpeg\LICENSE.txt",
    "ffmpeg\COPYING.GPLv3",
    "ffmpeg\SOURCE-OFFER.txt",
    "ffmpeg\CONFIGURE.txt",
    "ffmpeg\BUILD-METADATA.txt",
    "ffmpeg\source\SOURCE-MANIFEST.json",
    "models\NOTICE.txt",
    "models\APACHE-2.0.txt",
    "models\WHISPER-MIT.txt",
    "tessdata_fast\LICENSE",
    "tessdata_fast\NOTICE.txt",
    "noto\OFL.txt",
    "liberation\LICENSE",
    "liberation\Liberation.txt"
)
foreach ($relative in $requiredLicenses) {
    $candidate = Join-Path $LicenseDir $relative
    if (-not (Test-Path -LiteralPath $candidate -PathType Leaf)) {
        throw "required runtime license file is missing: $candidate"
    }
}
[System.IO.File]::WriteAllText(
    (Join-Path $RuntimeRoot "runtime-manifest.json"),
    ($manifest | ConvertTo-Json -Depth 10) + "`n",
    $utf8NoBom
)

Write-Host "Windows runtime is ready at $RuntimeRoot"
