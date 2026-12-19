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

if ($Refresh -and (Test-Path $ExtractRoot)) {
    Remove-Item -Recurse -Force $ExtractRoot
}
foreach ($directory in @($Downloads, $ExtractRoot, $BinDir, $LibDir, $FontDir, $TessdataDir, $LicenseDir)) {
    New-Item -ItemType Directory -Force -Path $directory | Out-Null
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
    Get-ChildItem -Path $Source -Recurse -File |
        Where-Object { $_.Name -match "^(LICENSE|COPYING|NOTICE|OFL)" } |
        ForEach-Object { Copy-Item -Force $_.FullName (Join-Path $target $_.Name) }
}

$manifest = Get-Content (Join-Path $RuntimeRoot "manifest.json") -Raw | ConvertFrom-Json
$artifacts = @{}
foreach ($artifact in $manifest.artifacts) {
    $artifacts[$artifact.name] = Download-Verified $artifact.name $artifact.url $artifact.sha256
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
Copy-FlattenedFiles $whisperExtract $BinDir @("*.exe", "*.dll")
Copy-Licenses $whisperExtract "whisper.cpp"

$sevenZip = Get-Command "7z.exe" -ErrorAction SilentlyContinue
if (-not $sevenZip) { throw "7z.exe is required to extract the Tesseract installer" }
& $sevenZip.Source x $artifacts["Tesseract OCR"] "-o$tesseractExtract" -y | Out-Null
Copy-FlattenedFiles $tesseractExtract $BinDir @("tesseract.exe", "*.dll")
Copy-Licenses $tesseractExtract "tesseract"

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

$repoRoot = Split-Path -Parent (Split-Path -Parent $RuntimeRoot)
$thirdPartyNotice = Join-Path $repoRoot "THIRD_PARTY_NOTICES.txt"
if (Test-Path $thirdPartyNotice) {
    Copy-Item -Force $thirdPartyNotice (Join-Path $RuntimeRoot "THIRD_PARTY_NOTICES.txt")
}
Copy-Item -Force (Join-Path $RuntimeRoot "manifest.json") (Join-Path $RuntimeRoot "runtime-manifest.json")

& (Join-Path $BinDir "tesseract.exe") --version | Out-Null
$installedLanguages = (& (Join-Path $BinDir "tesseract.exe") --list-langs 2>&1 | Out-String)
foreach ($language in @("chi_sim", "chi_tra", "eng", "spa", "jpn")) {
    if ($installedLanguages -notmatch "(?m)^$language$") {
        throw "Tesseract language data is missing: $language"
    }
}
& (Join-Path $BinDir "ffmpeg.exe") -version | Out-Null
& (Join-Path $BinDir "whisper-cli.exe") --help | Out-Null

Write-Host "Windows runtime is ready at $RuntimeRoot"
