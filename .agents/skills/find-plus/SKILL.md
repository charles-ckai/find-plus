---
name: find-plus
description: Work in find+, a Rust 2024 Cargo workspace and GPUI Kit 0.12 desktop search application with document extraction, Tantivy indexing, OCR, media analysis, runtime packaging, and cross-platform releases. Use for Rust, GPUI UI, search-core, extraction, packaging, or release changes in this repository.
---

# find+

Read [`README.md`](../../../README.md) and [`docs/README.md`](../../../docs/README.md)
before a non-trivial change. The README contains runtime assets, verified
commands, packaging rules, and platform prerequisites.

## Code map

- `crates/find-plus-core`: discovery, extraction, indexing, query, rendering
  models, and media analysis. It must not depend on GPUI.
- `crates/find-plus-gpui`: GPUI/GPUI Kit desktop UI, view state, documents,
  media viewer, settings, and screenshots.
- `crates/find-plus-project-helper`: isolated LGPL Microsoft Project parser.
- `runtime`: local PDFium, OCR, FFmpeg, ONNX, and model assets.
- `scripts` and `.github/workflows/release.yml`: packaging and release.

## Route to project and global skills

- Read the sibling `gpui-kit` skill for GPUI Kit APIs and coding rules.
- Read the sibling `gpui-kit-design-guides` skill before choosing or changing
  any visible layout, component, interaction state, or interface copy.
- Use project-level `rust-skills` for ownership, errors, async, APIs, and
  performance.
- Use `code-testing-agent` when tests are requested and `test-gap-analysis` for
  verified gaps. Use project-level `authoring-github-workflows` only for
  workflow changes.

## Repository invariants

- Keep `find-plus-core` independent of GPUI, windows, rendering, and UI copy.
- Keep GPUI Kit pinned exactly and preserve the committed lockfile unless the
  task is an intentional dependency upgrade.
- Do not reintroduce LibreOffice or a browser/WebView UI path.
- Preserve runtime asset layout, environment-variable names, SHA-256 checks,
  licensing notices, and LGPL source-offer requirements.
- Use real sample files for format behavior; do not replace unsupported paths
  with fabricated success results.

## Verification

Start with the narrowest affected command from the README, then run the broader
workspace checks for cross-crate work:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p find-plus-core
cargo test -p find-plus-project-helper
cargo test -p find-plus-gpui --features test-support
cargo check --workspace --all-targets
```
