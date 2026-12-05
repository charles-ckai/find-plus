# Windows x64 runtime

Run `./download-runtime.ps1` before packaging a Windows build. The script
downloads and verifies the exact binaries declared in `manifest.json`, extracts
them into this directory, and copies their license files under `licenses/`.

Generated runtime content is ignored by Git. Release packages must include the
complete `runtime/` directory together with `THIRD_PARTY_NOTICES.txt`.
