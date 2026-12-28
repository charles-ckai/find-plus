# Windows x64 runtime

Run `./download-runtime.ps1` before packaging a Windows build. The script
downloads and verifies the exact binaries declared in `manifest.json`, extracts
them into this directory, and copies their license files under `licenses/`.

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
Chinese, English, Spanish, and Japanese. `scripts/package-release.ps1` refuses
to package a Windows build when any of those language files is missing.
