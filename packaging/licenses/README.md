# Runtime license bundle

This directory is the shared license overlay used by
`runtime/windows-x64/download-runtime.ps1`, `scripts/package-release.ps1`, and
`scripts/package-release.sh`. The Windows scripts use the complete Tesseract
5.5.6 bundle below; the Unix packaging script keeps those Windows-only
installer SBOM files out of Linux/macOS packages and collects the exact
distribution-package notices for their runtime instead.

The files are pinned to the runtime components declared in
`runtime/windows-x64/manifest.json` or used by the platform runtimes:

- `pdfium/`: PDFium 160.0.8193, the `pdfium-binaries` packaging license, and the
  upstream PDFium and third-party licenses.
- `onnxruntime/`: ONNX Runtime 1.32.0 MIT license and Microsoft
  `ThirdPartyNotices.txt`.
- `whisper.cpp/`: whisper.cpp MIT license.
- `tesseract/`: Tesseract 5.5.6 Apache-2.0 license, authors, official installer
  SBOM, generated component notices/source references, and license texts.
- `tessdata_fast/`: Apache-2.0 license and source notice for the bundled OCR
  language models.
- `models/`: attribution and license texts for optional image, audio, and speech
  model downloads.
- `ffmpeg/`: LGPLv3 and GPLv3 texts plus generic fallback source/build
  templates. Release packaging overlays build-specific metadata generated from
  the packaged FFmpeg binaries, including upstream source archives,
  FFmpeg-Builds scripts, and a three-year written source offer.
- `noto/` and `liberation/`: SIL Open Font License 1.1 texts.

Linux packages also carry `tiff/` and `zlib/` from the no-JBIG libtiff build
produced by `runtime/linux-x64/install-libtiff-no-jbig.sh`, including the exact
source archives.

Do not remove these files from a release package. Packaging scripts fail when
required entries are missing.
