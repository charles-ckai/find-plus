# find+

[English](#english) | [简体中文](#简体中文)

## English

find+ is a local desktop search application built with Rust and GPUI. It provides directory search, a persistent full-text index, PDF and Word/PowerPoint page previews, table views for Excel, Access, and Project, OCR, subtitle time ranges, image similarity search, and audio similarity search. Word, PowerPoint, Excel, and Access are parsed in-process; a separate helper executable next to the application parses Project files. Before Word content reaches `rwml`, preview rendering applies compatibility handling for OOXML page sizes, image dimensions, revision marks, table borders, and font aliases. PowerPoint registers Office font aliases. The Excel viewer displays merged cells, fills, fonts, borders, and actual row heights and column widths. It determines minimum column widths and row heights from text content and font size to prevent clipping in any direction. Dragging column or row header boundaries resizes columns and rows as in Excel, and copied content uses the current dimensions. The application does not require LibreOffice.

The interface supports Simplified Chinese, Traditional Chinese, English, Spanish, and Japanese. You can switch languages immediately from Settings > Appearance or from the language button between Settings and the theme button on the activity bar. The selection is persisted.

Content recognition languages are configured separately in Settings > Content recognition. OCR for images, scanned PDFs, and video keyframes uses checkboxes. You can select any non-empty combination of Simplified Chinese, Traditional Chinese, English, Spanish, and Japanese. With multiple languages selected, find+ compares candidate models by Tesseract TSV confidence and keeps the best result. For audio without subtitles and for video audio tracks, Whisper can be limited to automatic detection, Chinese, English, Spanish, or Japanese. After you change recognition settings, existing indexes are marked as requiring a rebuild, and live scanning uses the new settings immediately.

In the sidebar, the include and exclude fields accept glob patterns or exact file and folder paths. You can also open a multi-select dialog over the workspace's recursive tree, expand folders to inspect subfolders and files, filter by path, select multiple items, and deselect items individually. Selected sidebar scopes remain a one-line summary; click it to open a Popover with all selections and remove items one at a time. Starting a search merges these selections with manually entered rules. Folders become recursive globs, and `* ? [ ] { } ,` in file names are escaped as literals.

The right-hand viewer lets you select and copy every visible element. Text can be selected normally, and tables support cell, row, column, or full-table selection. In PDF, Word, and PowerPoint pages, text, tables, images, vector graphics, charts, placeholders, annotations, and composite or vendor-specific objects that cannot be split further all enter the same page-object selection layer. You can select one object, use `Shift`/`Ctrl` for multi-select, drag a marquee, or use `Ctrl+A` and `Ctrl+C`. The toolbar, context menu, and keyboard shortcuts copy the current selection. Structured text, tables, and vector graphics serialize to HTML, RTF, TSV, and SVG, respectively. The Windows clipboard also receives data in `CF_HTML`, `Rich Text Format`, `CF_UNICODETEXT`, `CF_DIB`, `PNG`, and `image/svg+xml` formats. When the editable semantics of a complex object cannot be recovered reliably from the file, the viewer uses an object-level render crop as a visual fallback so the element remains selectable and copyable.

### Project structure

```text
.
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── crates/
│   ├── find-plus-core/
│   ├── find-plus-gpui/
│   ├── find-plus-project-helper/
│   └── find-plus-shell/
├── runtime/
│   ├── linux-x64/
│   └── windows-x64/
├── scripts/
├── docs/
├── screenshots/
└── prototype/
```

Project documentation starts at the [documentation index](docs/README.md). The product prototype is available as the [full-page HTML prototype](prototype/product-prototype.html), and final interface screenshots are in the [GPUI screenshot suite](screenshots/final-v2/README.md).

### Requirements

- Rust `1.100.1`, pinned by [`rust-toolchain.toml`](rust-toolchain.toml).
- Windows 10/11 x64 is the first release target.
- Linux and macOS have not been tested on physical hardware.
- Building GPUI on Linux requires local runtime or development libraries for X11/Wayland, fontconfig, and xkbcommon.

Run:

```bash
cargo build -p find-plus-project-helper
cargo run -p find-plus-gpui
```

The Linux x64 runtime under [`runtime/linux-x64/`](runtime/linux-x64/README.md) includes OCR, PDF, LGPL FFmpeg, Whisper, SigLIP 2, CLAP, and ONNX Runtime. Word, PowerPoint, Excel, and Access parsing libraries are compiled into the main binary, and the Project helper sits next to it. Start with the local runtime:

```bash
./runtime/linux-x64/run.sh
```

You can also pass the workspace directory directly:

```bash
./runtime/linux-x64/run.sh /path/to/workspace
```

To load the environment and run the application yourself:

```bash
source runtime/linux-x64/env.sh
cargo run -p find-plus-gpui
```

The Windows x64 runtime is downloaded and verified by [`runtime/windows-x64/download-runtime.ps1`](runtime/windows-x64/download-runtime.ps1) using [`manifest.json`](runtime/windows-x64/manifest.json). The release workflow runs this script automatically before building Windows packages.

### File browser integration

"Open with find+" is enabled by default and can be turned off or back on in Settings > File browser. Disabling it immediately removes the menu entries for the current user.

- Windows Explorer: the portable build registers classic menu entries through `HKCU` `command` keys. The sparse package and the full Microsoft Store MSIX package register `IExplorerCommand` through `desktop4:FileExplorerContextMenus`. The same commands appear in both the Windows 11 modern menu and the classic "Show more options" menu. Menu titles, descriptions, icons, and execution paths stay synchronized under `%USERPROFILE%\.find-plus\shell-menu`. Titles support all five interface languages. The full package also removes legacy HKCU static menu registrations.
- macOS Finder: registers a Quick Action that accepts folders.
- Linux: installs a Nautilus script, a Nemo Action, and a Dolphin Service Menu.

Activating an entry starts `find-plus <folder>`, sets the directory as the search root, loads the file tree, and switches to the Search page. File browser menu names and descriptions follow the current interface language; switching languages replaces entries for the old language.

### Verified commands

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p find-plus-core
cargo test -p find-plus-project-helper
cargo test -p find-plus-gpui --features test-support
cargo check --workspace --all-targets
```

GPUI headless UI tests live in [`tests/ui.rs`](crates/find-plus-gpui/tests/ui.rs). They cover search, opening results, text location, closing tabs, Settings navigation, immediate switching among five interface languages, OCR and speech-recognition language changes, recursive tree scope multi-selection, the one-line selection summary, the all-selections Popover, and merging with manually entered globs. They also cover keyboard selection and copying for text, tables, images, and page objects, plus dragging table column widths and row heights. Scope-picker screenshots are in [`screenshots/scope-picker/`](screenshots/scope-picker/README.md), and screenshots for all-element selection and table resizing are in [`screenshots/final-v2/`](screenshots/final-v2/README.md).

### Release packages

[`release.yml`](.github/workflows/release.yml) builds and uploads the following packages after a GitHub Release is published:

- `find-plus-<version>-linux-x64.tar.gz`
- `find-plus-<version>-windows-x64.zip`
- `find-plus-<version>-windows-x64.msix`
- `find-plus-<version>-windows-x64.msixupload`
- `find-plus-<version>-macos-arm64.zip`
- `find-plus-<version>-macos-x64.zip`

The workflow also supports manual runs. A run without `release_tag` keeps packages only as Actions artifacts; a run with `release_tag` uploads them to that existing GitHub Release. Packages include the application binary, Project helper, `runtime/` dependencies, `LICENSE`, `PRIVACY.md`, the complete `THIRD_PARTY_NOTICES.txt`, and the LGPL helper source archive. Design documents and old release notes are excluded. The Settings page downloads model weights on demand to the user data directory.

Before creating a local commercial package, generate the legal notices and LGPL source archive:

```bash
python3 scripts/generate-third-party-notices.py \
  --target x86_64-unknown-linux-gnu \
  --output dist/legal/THIRD_PARTY_NOTICES.txt
python3 scripts/package-lgpl-source.py \
  --target x86_64-unknown-linux-gnu \
  --output dist/legal/find-plus-project-helper-source.tar.gz
```

`scripts/package-release.*` refuses to create a package if either file is missing, the Project helper or LGPL FFmpeg is missing, or Poppler is detected.

macOS packages are unsigned by default. With the following repository secrets configured, the workflow imports the certificate, signs the app, and submits notarization:

```text
MACOS_CERTIFICATE_BASE64
MACOS_CERTIFICATE_PASSWORD
MACOS_SIGN_IDENTITY
APPLE_ID
APPLE_APP_PASSWORD
APPLE_TEAM_ID
```

Windows packages are unsigned by default. Code signing requires certificate secrets and `signtool` to be added later. Packages include `AppxManifest.xml` and `Assets/` and can register as a Windows 11 sparse package in developer mode. Before packaging, place a signed `find-plus-shell.msix` in the Windows release output directory or set `FIND_PLUS_SHELL_MSIX` to its path. The package then includes that MSIX and automatically enables the Windows 11 modern context menu. Windows 11 does not allow unsigned packages in the modern top-level menu, so without developer mode and a signed package, only classic menu entries remain. Windows executables embed the application icon and version resources. Release builds use the Windows GUI subsystem without a console window.

Microsoft Store uses a separate full package manifest, [`packaging/windows/StoreAppxManifest.xml`](packaging/windows/StoreAppxManifest.xml). `scripts/package-msix.ps1` generates it with `MakeAppx.exe` from the Windows SDK. `.msixupload` is the upload format recommended by Partner Center and contains only the same-version `.msix`. Keep both files unsigned before submission; Microsoft Store re-signs them after certification. Do not distribute them as direct sideload packages. The full package includes the application, Project helper, `find_plus_shell.dll`, the Windows runtime, third-party notices, and the LGPL helper source archive. The target is Windows 10 2004 or later x64. Both the Windows 11 modern context menu and the classic "Show more options" menu use the same in-package `IExplorerCommand` commands. Titles and descriptions follow the application interface language, and the menu shows the `find-plus.ico` icon. Model weights are still downloaded on demand from Settings.

Partner Center package identity and display information must be configured in repository Variables (package name and publisher can also use Secrets) or local environment variables:

```text
FIND_PLUS_STORE_PACKAGE_NAME
FIND_PLUS_STORE_PUBLISHER
FIND_PLUS_STORE_PUBLISHER_DISPLAY_NAME
FIND_PLUS_STORE_DISPLAY_NAME
FIND_PLUS_STORE_DESCRIPTION
FIND_PLUS_STORE_VERSION
```

`Identity/Name`, `Identity/Publisher`, and `Properties/PublisherDisplayName` must match the Partner Center app identity page character for character. If unset, the script uses `squareandcircle.findplus`, `CN=D9B13FDD-E1E3-4D00-AE3C-07CA23C9BD06`, and `square and circle` as local development defaults. This product's publisher display name is `square and circle`. `Package/Properties/DisplayName` and the application display name must use the reserved name `find plus`, not the branding `find+`. The Store package only declares the `Windows.Desktop` device family. In Partner Center, select Windows 10/11 Desktop and uncheck Xbox; if market groups are used, upload the rebuilt package to every group. By default, the package version uses the first three segments of the release tag and appends `.0`. Microsoft Store requires a first segment greater than `0` and a fourth segment of `0` at build time. Tags such as `0.x` or non-numeric tags therefore require an explicit `FIND_PLUS_STORE_VERSION`. The full package declares `unvirtualizedResources` and disables HKCU write virtualization to clean up legacy `HKCU\Software\Classes` static menu registrations. Partner Center submissions must explain this restricted capability. Partner Center submission also requires a privacy policy and a desktop-app purpose description for the `runFullTrust` restricted capability. Windows CI needs Windows SDK 10.0.22621 or newer with `MakeAppx.exe`. For a local portable package only, pass `-SkipMsix` to `package-release.ps1`.

### Local runtime

Model weights can be downloaded on demand from Settings; all other resources come from the local runtime. The following commands can come from `PATH` or be specified with absolute paths through environment variables:

| Capability | Default program | Environment variable |
|---|---|---|
| PDF page rendering and page-count reading | PDFium | `FIND_PLUS_PDFIUM_PATH` |
| Office Chinese font | Runtime Noto Sans SC | `FIND_PLUS_OFFICE_FONT` |
| Project task parsing | `find-plus-project-helper` in the same directory | `FIND_PLUS_PROJECT_HELPER` |
| OCR | `tesseract` | `FIND_PLUS_TESSERACT` |
| OCR languages | `chi_sim+chi_tra+eng+spa+jpn` | `FIND_PLUS_TESSERACT_LANGS` |
| OCR data directory | Runtime `share/` | `TESSDATA_PREFIX` |
| Media probing, subtitles, and keyframes | `ffmpeg` | `FIND_PLUS_FFMPEG` |
| Audio playback | `ffplay`, with PulseAudio fallback on Linux | `FIND_PLUS_FFPLAY` |
| ONNX Runtime | Runtime `lib/` | `FIND_PLUS_ONNX_RUNTIME` |
| Visual model assets | Included in the Linux x64 runtime | `FIND_PLUS_VISUAL_MODEL` |
| Audio model assets | Included in the Linux x64 runtime | `FIND_PLUS_AUDIO_MODEL` |
| Speech model assets | Included in the Linux x64 runtime | `FIND_PLUS_SPEECH_MODEL` |

`FIND_PLUS_OCR_DPI` controls scan-page OCR rasterization DPI and defaults to `200`. Set `FIND_PLUS_PDF_OCR_MODE=all` to force page-by-page PDF OCR. `FIND_PLUS_VIDEO_FRAME_INTERVAL` controls the video keyframe interval and defaults to `10` seconds.

The Settings page marks missing external engines as unavailable. If Word or PowerPoint preview fails, the viewer falls back to extracted text. Excel, Access, and Project open table views. Images still open. OCR or media analysis failures appear as file-level warnings and do not stop the whole search.

The model downloader uses Rust `ureq` and rustls and does not depend on the system `curl`. At download start, it probes `hf-mirror.com`, `hf-mirror.net`, and `huggingface.co` in parallel for availability and latency, then sorts endpoints by the result. Settings does not show a route selector. When the current endpoint fails, the downloader moves to the next one immediately. All endpoints reuse one `.part` file and verify SHA-256.

On 2026-12-05, a 1 KiB Range request test for the SigLIP 2 visual model from the development environment returned `206` from both `hf-mirror.com` and `hf-mirror.net`; `huggingface.co` timed out on that network. Automatic probing places unreachable official endpoints after reachable mirrors so the downloader switches without repeatedly retrying the official endpoint.

### Current search implementation

- Tantivy stores the persistent full-text index, page text, media segments, and location metadata.
- Each index query first runs incremental file reconciliation and then reads the committed index. Live scanning also runs to cover files that are not yet in the index.
- Image similarity uses local color and layout fingerprints; audio similarity uses local energy-envelope and zero-crossing-rate fingerprints. Both are fully offline baseline similarity searches and can be replaced by local SigLIP/CLAP models.
- Keyword image search comes from OCR; keyword media search comes from subtitles, transcription sidecars, media tags, and video keyframe OCR.
- Include and exclude rules accept manually entered globs or exact paths and files or folders selected from the workspace's recursive tree. The sidebar manages selections as a one-line summary with a Popover. Folder selections map to `<path>/**`, special characters in file names are escaped as literals, and selected entries merge with manually entered rules. The same rules constrain live text search, persistent index search, semantic search, and image/audio similarity search, with exclusions taking precedence over inclusions.
- Natural-language semantic search for images and video uses the local SigLIP 2 model. Speech keyword search uses Whisper transcription and lets you explicitly select Chinese, English, Spanish, or Japanese. Without a configured model, the app does not fabricate semantic similarity results.
- Tantivy uses Unicode 2-3 character n-grams and accent folding, so Simplified Chinese, Traditional Chinese, Japanese, and Spanish text can participate directly in persistent index search. `espanola` also matches `española`.
- Search uses Plain mode by default, and the search toolbar provides a quick three-way switch between Plain, Words, and Regex. Words mode uses the ICU4X built-in dictionaries for Simplified Chinese, Traditional Chinese, and Japanese, and Unicode word boundaries for English and Spanish. Every query term must match, while terms from a phrase can appear separately in the body. Live scanning and the Tantivy index share the same semantics and do not require rebuilding an existing index.

### Data locations

- User configuration: `find-plus/config.json` under the platform configuration directory.
- Application data: `find-plus/` under the platform local data directory.
- Workspace index: `find-plus/workspaces/<workspace-hash>/`.
- Page and media cache: `find-plus/cache/`.

Sensitive files do not persist body text by default. When rebuilding an index or changing the persistence policy, delete and rebuild the old index.

### Feedback and issues

If you encounter any problems, submit them through [GitHub Issues](https://github.com/charles-ckai/find-plus/issues).

### License and compliance

- The main application uses Apache License 2.0; the full terms are in [`LICENSE`](LICENSE). The license allows free commercial use, modification, and redistribution without a separate commercial license or additional EULA.
- `find-plus-project-helper` and `mpxj-rs` use LGPL-2.1-or-later and run in a separate process. Release packages include a complete source archive and build instructions.
- Runtime licenses are consolidated under [`packaging/licenses/`](packaging/licenses/) and copied to `runtime/licenses/` in each release package. They cover PDFium, ONNX Runtime, whisper.cpp, Tesseract, libtiff, zlib, FFmpeg LGPLv3, fonts, and model notices.
- Windows Tesseract 5.5.6 uses a libtiff build without GPL JBIG-KIT. Packages include the official installer SBOM, third-party notices, component source URLs and checksums, and a free source delivery commitment of at least three years. The packaging script rejects `libjbig` files.
- Linux uses libtiff 4.7.2 built by `runtime/linux-x64/install-libtiff-no-jbig.sh`, with JBIG, JPEG, LERC, LZMA, Zstandard, WebP, and libdeflate disabled. The build keeps the built-in TIFF codecs and static zlib 1.4; the package includes both libtiff and zlib sources.
- FFmpeg LGPLv3/GPLv3 texts, actual configure arguments, upstream source, and the FFmpeg-Builds build-script archive are in [`packaging/licenses/ffmpeg/`](packaging/licenses/ffmpeg/). Release packages provide a free source delivery commitment of at least three years and require no copyright license fee. Software patents are not covered by the LGPL license and need separate assessment for each distribution region.
- The privacy policy in [`PRIVACY.md`](PRIVACY.md) is available in Simplified Chinese, Traditional Chinese, English, Spanish, and Japanese. Microsoft Store identity, device-family, privacy-policy, and restricted-capability instructions are in the Microsoft Store package section above.

## 简体中文

find+ 是一个基于 Rust 与 GPUI 的本地搜索桌面应用。工作区实现目录搜索、持久化全文索引、PDF 与 Word/PowerPoint 页面预览、Excel/Access/Project 表格查看、OCR、字幕时段、图片相似度和音频相似度检索。Word、PowerPoint、Excel 和 Access 在进程内解析；Project 由同目录的独立 helper 解析。Word 预览在进入 `rwml` 前按 OOXML 页面尺寸、图片尺寸、修订标记、表格边框和字体别名做兼容处理；PowerPoint 注册 Office 字体别名；Excel 查看器显示合并单元格、填充、字体、边框和真实行列尺寸，并按文本内容与字号自动确定最小列宽和行高，避免单元格文字被上下左右裁切；拖动列标题或行标题边界可像 Excel 一样调整列宽和行高，复制时沿用当前尺寸。应用不需要 LibreOffice。

界面支持简体中文、繁体中文、英文、西班牙语和日语，可在“设置 → 外观”或活动栏“设置”和主题按钮之间的语言按钮即时切换并持久化。

内容识别语言在“设置 → 内容识别”中独立配置。图片、扫描 PDF 和视频关键帧的 OCR 语言使用复选框，可多选简中、繁中、英文、西班牙文和日文；多选时按 Tesseract TSV 置信度比较候选模型并选择最佳结果。无字幕的音频与视频音轨可将 Whisper 限定为自动、中文、英文、西班牙文或日文。更改识别设置后，旧索引会明确标记为需要重建，实时扫描立即使用新设置。

搜索侧栏的包含与排除区域既可输入 glob 通配符或精确文件/文件夹路径，也可打开工作区递归树多选对话框：文件夹可展开查看子文件夹和文件，并支持按路径筛选、多选和逐项取消。侧栏已选范围固定为单行摘要，点击可展开 Popover 查看全部已选项并逐项移除；启动搜索时与手输规则合并，文件夹自动转换为递归 glob，文件名中的 `* ? [ ] { } ,` 按字面转义。

右侧查看器支持所有可见元素的选择与复制。文本可直接选区，表格可选择单元格、行、列或整表；PDF、Word 和 PowerPoint 页面中的文字、表格、图片、矢量图形、图表、占位符、批注以及无法细分解析的复合/厂商对象都进入同一页面对象选择层，支持单击、`Shift`/`Ctrl` 多选、拖动框选、`Ctrl+A` 和 `Ctrl+C`。工具栏、右键菜单和快捷键均复制当前选区。结构化文本、表格和矢量图形分别序列化为 HTML/RTF/TSV/SVG；Windows 系统剪贴板还会写入 `CF_HTML`、`Rich Text Format`、`CF_UNICODETEXT`、`CF_DIB`、`PNG` 和 `image/svg+xml`。复杂对象的可编辑语义无法从文件格式可靠恢复时，以对象级渲染裁剪作为视觉回退，保证元素仍可完整选择和复制。

### 项目结构

```text
.
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── crates/
│   ├── find-plus-core/
│   ├── find-plus-gpui/
│   ├── find-plus-project-helper/
│   └── find-plus-shell/
├── runtime/
│   ├── linux-x64/
│   └── windows-x64/
├── scripts/
├── docs/
├── screenshots/
└── prototype/
```

项目文档从 [文档索引](docs/README.md) 开始。产品原型见[全页面 HTML 原型](prototype/product-prototype.html)，最终界面截图见[GPUI 截图测试集](screenshots/final-v2/README.md)。

### 环境

- Rust `1.100.1`，由 [`rust-toolchain.toml`](rust-toolchain.toml) 固定。
- Windows 10/11 x64 为首发目标。
- Linux 和 macOS 尚未进行实机测试。
- Linux 构建 GPUI 需要 X11/Wayland、fontconfig、xkbcommon 的本地运行或开发库。

运行：

```bash
cargo build -p find-plus-project-helper
cargo run -p find-plus-gpui
```

Linux x64 的 OCR、PDF、LGPL FFmpeg、Whisper、SigLIP 2、CLAP 和 ONNX Runtime 已放在 [`runtime/linux-x64/`](runtime/linux-x64/README.md)。Word、PowerPoint、Excel 和 Access 解析库编译进主程序，Project helper 放在主程序旁。使用本地运行时启动：

```bash
./runtime/linux-x64/run.sh
```

也可以直接指定工作区：

```bash
./runtime/linux-x64/run.sh /path/to/workspace
```

只加载环境后自行运行：

```bash
source runtime/linux-x64/env.sh
cargo run -p find-plus-gpui
```

Windows x64 运行时由 [`runtime/windows-x64/download-runtime.ps1`](runtime/windows-x64/download-runtime.ps1)
按 [`manifest.json`](runtime/windows-x64/manifest.json) 下载并校验。Release
工作流会在 Windows 打包前自动执行该脚本。

### 文件浏览器集成

“使用 find+ 打开”默认开启，可在“设置 → 文件浏览器”中关闭或重新开启；关闭后立即移除当前用户范围内的菜单入口。

- Windows Explorer：便携版通过 `HKCU` 的 `command` 键注册经典菜单；稀疏包和 Microsoft Store 完整 MSIX 通过 `desktop4:FileExplorerContextMenus` 注册 `IExplorerCommand`，同一套命令会同时显示在 Windows 11 新式菜单和“显示更多选项”传统菜单中。菜单标题、说明、图标和执行路径同步到 `%USERPROFILE%\.find-plus\shell-menu`，标题支持五种界面语言，完整包还会清理旧版残留的 HKCU 静态菜单注册。
- macOS Finder：注册接收文件夹的 Quick Action。
- Linux：安装 Nautilus 脚本、Nemo Action 和 Dolphin Service Menu。

激活入口后会启动 `find-plus <folder>`，将目录设为搜索根目录、加载文件树并切换到搜索页。
文件浏览器菜单名称和说明跟随当前界面语言；切换语言时旧语言入口会被替换。

### 已验证命令

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p find-plus-core
cargo test -p find-plus-project-helper
cargo test -p find-plus-gpui --features test-support
cargo check --workspace --all-targets
```

GPUI 无头 UI 测试位于 [`tests/ui.rs`](crates/find-plus-gpui/tests/ui.rs)，覆盖搜索、结果打开、文本定位、标签关闭、设置页导航、五种界面语言即时切换、OCR 与语音识别语言切换、工作区递归树范围多选、单行已选摘要、全部已选 Popover 与手输 glob 合并、文本/表格/图片/页面对象的键盘选择复制，以及表格列宽/行高拖动调整。范围多选器截图见 [`screenshots/scope-picker/`](screenshots/scope-picker/README.md)，全元素选择与表格调整截图见 [`screenshots/final-v2/`](screenshots/final-v2/README.md)。

### 发行包

[`release.yml`](.github/workflows/release.yml) 在 GitHub Release 发布后构建并上传以下发行包：

- `find-plus-<version>-linux-x64.tar.gz`
- `find-plus-<version>-windows-x64.zip`
- `find-plus-<version>-windows-x64.msix`
- `find-plus-<version>-windows-x64.msixupload`
- `find-plus-<version>-macos-arm64.zip`
- `find-plus-<version>-macos-x64.zip`

工作流也支持手动触发：未提供 `release_tag` 时只保留 Actions artifacts；提供
`release_tag` 时将发行包上传到对应的现有 GitHub Release。
发行包包含应用二进制、Project helper、`runtime/` 依赖、`LICENSE`、`PRIVACY.md`、
完整 `THIRD_PARTY_NOTICES.txt` 和 LGPL helper 源码包。设计文档和旧发布说明
不进入包。模型权重由设置页按需下载到用户数据目录。

本地打商业包前先生成法律清单和 LGPL 源码包：

```bash
python3 scripts/generate-third-party-notices.py \
  --target x86_64-unknown-linux-gnu \
  --output dist/legal/THIRD_PARTY_NOTICES.txt
python3 scripts/package-lgpl-source.py \
  --target x86_64-unknown-linux-gnu \
  --output dist/legal/find-plus-project-helper-source.tar.gz
```

`scripts/package-release.*` 在缺少任一文件、Project helper、LGPL FFmpeg 或检测到
Poppler 时拒绝生成发行包。

macOS 包默认未签名。配置以下仓库 secrets 后会自动导入证书、签名和提交 notarization：

```text
MACOS_CERTIFICATE_BASE64
MACOS_CERTIFICATE_PASSWORD
MACOS_SIGN_IDENTITY
APPLE_ID
APPLE_APP_PASSWORD
APPLE_TEAM_ID
```

Windows 包默认未签名，代码签名需要后续接入证书 secrets 和 `signtool`。发行包附带
`AppxManifest.xml` 和 `Assets/`，可在开发者模式下注册 Windows 11 稀疏包；打包前将
已签名的 `find-plus-shell.msix` 放到 Windows release 输出目录，或通过
`FIND_PLUS_SHELL_MSIX` 指定路径，会把该包一并打入发行包并自动启用 Windows 11 新式右键菜单。
Windows 11 不允许无签名包进入新式一级菜单，因此未启用开发者模式且未提供签名包时，只会保留经典菜单入口。
Windows 可执行文件嵌入应用图标和版本资源，Release 构建使用 Windows GUI
子系统，不显示控制台窗口。

Microsoft Store 使用独立的完整包清单
[`packaging/windows/StoreAppxManifest.xml`](packaging/windows/StoreAppxManifest.xml)，
由 `scripts/package-msix.ps1` 调用 Windows SDK 的 `MakeAppx.exe` 生成。`.msixupload`
是 Partner Center 推荐的上传文件，内部只包含同版本的 `.msix`；两个文件在提交前保持
未签名，由 Microsoft Store 认证后统一重签名，不应作为直接旁加载安装包分发。完整包
包含应用、Project helper、`find_plus_shell.dll`、Windows 运行时、第三方声明和 LGPL
helper 源码包，目标为 Windows 10 2004 及以上 x64。Windows 11 新式右键菜单和“显示更多选项”传统菜单由同一套包内 `IExplorerCommand` 命令提供，标题与描述跟随应用界面语言，并显示 `find-plus.ico` 图标。模型权重仍由设置页按需下载。

Partner Center 的包身份与显示信息必须在仓库 Variables（包名和发布者也可使用
Secrets）或本地环境变量中配置：

```text
FIND_PLUS_STORE_PACKAGE_NAME
FIND_PLUS_STORE_PUBLISHER
FIND_PLUS_STORE_PUBLISHER_DISPLAY_NAME
FIND_PLUS_STORE_DISPLAY_NAME
FIND_PLUS_STORE_DESCRIPTION
FIND_PLUS_STORE_VERSION
```

`Identity/Name`、`Identity/Publisher` 和 `Properties/PublisherDisplayName` 必须与
Partner Center 应用标识页逐字符一致。未配置时脚本使用
`squareandcircle.findplus`、`CN=D9B13FDD-E1E3-4D00-AE3C-07CA23C9BD06` 和
`square and circle` 作为本地开发默认值。
本产品的发布者显示名是 `square and circle`；商店应用显示名是 `find plus`，不是品牌名 `find+`。Store
包只声明 `Windows.Desktop` 设备族；Partner Center 的设备系列可选范围只保留
Windows 10/11 Desktop，并取消勾选 Xbox；如果使用市场组，每个市场组都需要上传
重新生成的包。`Package/Properties/DisplayName` 和应用显示名必须使用已保留名称
`find plus`，不能填写品牌名 `find+`。包版本默认取发布
标签的前三段并补 `.0`；Microsoft Store 要求首段大于 `0` 且构建时第四段为 `0`，
因此 `0.x` 或非数字标签需通过 `FIND_PLUS_STORE_VERSION` 显式指定。
完整包声明 `unvirtualizedResources` 并关闭 HKCU 写入虚拟化，用于清理旧版残留的
`HKCU\Software\Classes` 静态菜单注册；提交 Partner Center 时需说明该受限能力用途。
Partner Center 提交仍需提供隐私政策，并为 `runFullTrust` 受限能力填写桌面应用用途说明。
Windows CI 需要包含 `MakeAppx.exe` 的 Windows SDK 10.0.22621 或更新版本；本地只需
打便携包时可给 `package-release.ps1` 传入 `-SkipMsix`。

### 本地运行时

模型可由设置页按需下载；其余资源来自本地运行时。以下命令可来自 `PATH`，也可用环境变量指定绝对路径：

| 能力 | 默认程序 | 环境变量 |
|---|---|---|
| PDF 页面渲染和页数读取 | PDFium | `FIND_PLUS_PDFIUM_PATH` |
| Office 中文字体 | 运行时 Noto Sans SC | `FIND_PLUS_OFFICE_FONT` |
| Project 任务解析 | 同目录 `find-plus-project-helper` | `FIND_PLUS_PROJECT_HELPER` |
| OCR | `tesseract` | `FIND_PLUS_TESSERACT` |
| OCR 语言 | `chi_sim+chi_tra+eng+spa+jpn` | `FIND_PLUS_TESSERACT_LANGS` |
| OCR 数据目录 | 运行时 `share/` | `TESSDATA_PREFIX` |
| 媒体探测、字幕、关键帧 | `ffmpeg` | `FIND_PLUS_FFMPEG` |
| 音频播放 | `ffplay`，Linux 回退 PulseAudio | `FIND_PLUS_FFPLAY` |
| ONNX Runtime | 运行时 `lib/` | `FIND_PLUS_ONNX_RUNTIME` |
| 视觉模型资产 | Linux x64 运行时已包含 | `FIND_PLUS_VISUAL_MODEL` |
| 音频模型资产 | Linux x64 运行时已包含 | `FIND_PLUS_AUDIO_MODEL` |
| 语音模型资产 | Linux x64 运行时已包含 | `FIND_PLUS_SPEECH_MODEL` |

扫描页 OCR 的栅格化 DPI 由 `FIND_PLUS_OCR_DPI` 控制，默认 `200`。PDF OCR 可设置 `FIND_PLUS_PDF_OCR_MODE=all` 强制逐页识别。视频关键帧间隔由 `FIND_PLUS_VIDEO_FRAME_INTERVAL` 控制，默认 `10` 秒。

未安装的外部引擎会在设置页显示不可用状态。Word/PowerPoint 预览失败时回退到提取文字，Excel/Access/Project 使用表格页；图片仍可打开；OCR 或媒体分析失败会作为文件级警告处理，不终止整个搜索。

模型下载器使用 Rust `ureq` 和 rustls，不依赖系统 `curl`。下载开始时并行
探测 `hf-mirror.com`、`hf-mirror.net` 和 `huggingface.co` 的可用性与延迟，
按结果自动排序，设置页不显示线路选项。当前地址失败后立即切换到下一地址，
所有地址复用同一个 `.part` 文件并执行 SHA-256 校验。

2026-12-05 从当前开发环境对 SigLIP 2 视觉模型执行 1 KiB Range 请求：
`hf-mirror.com` 和 `hf-mirror.net` 都返回 `206`，`huggingface.co` 在当前
网络超时。自动探测会把不可达官方源排到可用镜像之后，不在它上面连续重试后
才切换。

### 当前检索实现

- Tantivy 保存持久化全文索引、页文本、媒体片段和定位元数据。
- 每次索引查询先执行增量文件对账，再读取已提交索引；实时扫描同时运行以覆盖未建库文件。
- 图片相似度使用本地颜色/布局指纹；音频相似度使用本地能量包络和过零率指纹。它们是完全离线的基础相似检索，可替换为 SigLIP/CLAP 本地模型。
- 关键字图片检索来自 OCR；媒体关键字检索来自字幕、转写 sidecar、媒体标签和视频关键帧 OCR。
- 包含与排除规则支持手输 glob/精确路径，以及从当前工作区递归树多选文件和文件夹；侧栏以单行摘要加 Popover 管理已选项，文件夹映射为 `<path>/**`，特殊字符按字面转义后与手输规则合并。同一规则约束实时文本搜索、持久化索引搜索、语义搜索和相似图片/相似音频搜索，且排除优先于包含。
- 自然语言图片/视频语义检索使用本地 SigLIP 2 模型；语音关键词使用 Whisper，并可显式指定中文、英文、西班牙文或日文；未配置模型时不会伪造语义相似结果。
- Tantivy 使用 Unicode 2-3 字 n-gram 和重音折叠，中文、繁体中文、日文和西班牙语正文可直接参与持久化索引检索；`espanola` 也能命中 `española`。
- 默认使用普通搜索，搜索页工具栏提供“普通 / 分词 / 正则”三态快速切换；分词模式使用 ICU4X 内置词典处理简体中文、繁体中文和日文，并按 Unicode 词边界处理英文和西班牙文。查询中的每个词都必须命中，词组可以在正文中分开出现；实时扫描和 Tantivy 索引共用同一语义，且无需重建已有索引。

### 数据位置

- 用户配置：平台配置目录下的 `find-plus/config.json`。
- 应用数据：平台本地数据目录下的 `find-plus/`。
- 工作区索引：`find-plus/workspaces/<workspace-hash>/`。
- 页面和媒体缓存：`find-plus/cache/`。

敏感文件默认不持久化正文。索引重建或策略改变时应删除并重建旧索引。

### 问题反馈

如遇到各类问题，请通过 [GitHub Issues](https://github.com/charles-ckai/find-plus/issues) 提交。

### 许可证与合规

- 主应用使用 Apache License 2.0，完整条款见 [`LICENSE`](LICENSE)。该许可允许免费商用、修改和再分发，不需要单独购买商业授权或接受附加 EULA。
- `find-plus-project-helper` 和 `mpxj-rs` 使用 LGPL-2.1-or-later，独立进程运行，发行包含完整源码归档和构建说明。
- 运行时许可证统一放在 [`packaging/licenses/`](packaging/licenses/) 并随发行包复制到 `runtime/licenses/`，覆盖 PDFium、ONNX Runtime、whisper.cpp、Tesseract、libtiff、zlib、FFmpeg LGPLv3、字体和模型通知。
- Windows Tesseract 5.5.6 使用不带 GPL JBIG-KIT 的 libtiff 构建，并随包提供官方安装器 SBOM、第三方通知、组件源码 URL 与校验和，以及至少三年的免费源码交付承诺；打包脚本会拒绝 `libjbig` 文件。
- Linux 使用 `runtime/linux-x64/install-libtiff-no-jbig.sh` 构建的 libtiff 4.7.2，关闭 JBIG、JPEG、LERC、LZMA、Zstandard、WebP 和 libdeflate，保留内置 TIFF 编解码器与静态 zlib 1.4；包内同时包含 libtiff 和 zlib 源码。
- FFmpeg 的 LGPLv3/GPLv3 文本、实际 configure 参数、上游源码和 FFmpeg-Builds 构建脚本归档见 [`packaging/licenses/ffmpeg/`](packaging/licenses/ffmpeg/)。发行包提供至少三年的免费源码交付承诺，不需要支付版权许可费；软件专利不属于 LGPL 授权范围，需按发行地区单独评估。
- 隐私政策见 [`PRIVACY.md`](PRIVACY.md)，提供简体中文、繁体中文、英文、西班牙文和日文五个语言版本。Microsoft Store 的包身份、设备系列、隐私政策和受限能力说明见上方“发行包”部分。
