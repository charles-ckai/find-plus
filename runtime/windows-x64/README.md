# Windows x64 runtime

Run `./download-runtime.ps1` before packaging a Windows build. The script
downloads and verifies the exact binaries declared in `manifest.json`, extracts
them into this directory, and copies their license files under `licenses/`.
It also overlays the canonical license bundle from `packaging/licenses/`.
The rotating FFmpeg `latest` artifact is resolved through the published
`checksums.sha256`, and the resolved SHA-256 is written to
`runtime-manifest.json` together with the rest of the verified manifest.
The downloader also uses `git.exe` to export the exact FFmpeg upstream commit
and the matching FFmpeg-Builds scripts snapshot into
`licenses/ffmpeg/source/`, and records a three-year no-charge source offer in
`licenses/ffmpeg/SOURCE-OFFER.txt`.
The Windows Tesseract installer is pinned to 5.5.6, whose libtiff is built
without the GPL JBIG-KIT library; the downloader rejects `libjbig*.dll` and
records the official installer SBOM under `licenses/tesseract/`.

Generated runtime content is ignored by Git. Release packages include the
complete `runtime/` directory, `find-plus-project-helper.exe`,
`find_plus_shell.dll`, `AppxManifest.xml`, `Assets/`, the generated
`THIRD_PARTY_NOTICES.txt`, and the LGPL helper source archive under `licenses/`.

`scripts/package-release.ps1` also creates a full Microsoft Store
`find-plus-<version>-windows-x64.msix` and its Partner Center upload wrapper
`find-plus-<version>-windows-x64.msixupload`. The MSIX build uses
`packaging/windows/StoreAppxManifest.xml` and Windows SDK 10.0.22621 or newer
`MakeAppx.exe`, stores the complete runtime and legal files inside the package,
and leaves signing to the Microsoft Store. The `.msixupload` file is the
preferred Partner Center submission artifact; the raw `.msix` is retained for
inspection and direct upload.

The runtime downloads Tesseract data for Simplified Chinese, Traditional
Chinese, English, Spanish, and Japanese. Only `whisper-cli.exe` and its DLLs
are extracted from the whisper.cpp archive, and Tesseract installer plugin
DLLs are excluded. `scripts/package-release.ps1` refuses to package a Windows
build when any required engine, license, notice, or language file is missing.
