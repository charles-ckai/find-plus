# find+

find+ 是一个基于 Rust 与 GPUI 的本地搜索桌面应用。工作区实现目录搜索、持久化全文索引、PDF 与 Word/PowerPoint 页面预览、Excel/Access/Project 表格查看、OCR、字幕时段、图片相似度和音频相似度检索。Word、PowerPoint、Excel 和 Access 在进程内解析；Project 由同目录的独立 helper 解析。应用不需要 LibreOffice。

## 项目结构

```text
.
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── crates/
│   ├── find-plus-core/
│   ├── find-plus-gpui/
│   └── find-plus-project-helper/
├── runtime/
│   ├── linux-x64/
│   └── windows-x64/
├── scripts/
├── docs/
├── screenshots/
└── prototype/
```

项目文档从 [文档索引](docs/README.md) 开始。产品原型见[全页面 HTML 原型](prototype/product-prototype.html)，最终界面截图见[GPUI 截图测试集](screenshots/final-v2/README.md)。

## 环境

- Rust `1.100.1`，由 [`rust-toolchain.toml`](rust-toolchain.toml) 固定。
- Windows 10/11 x64 为首发目标。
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

## 文件浏览器集成

首次启动会在当前用户范围注册“使用 find+ 打开”：

- Windows Explorer：目录、磁盘和目录空白处菜单。Windows 11 在“显示更多选项”中显示。
- macOS Finder：注册接收文件夹的 Quick Action。
- Linux：安装 Nautilus 脚本、Nemo Action 和 Dolphin Service Menu。

激活入口后会启动 `find-plus <folder>`，将目录设为搜索根目录、加载文件树并切换到搜索页。

## 已验证命令

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p find-plus-core
cargo test -p find-plus-project-helper
cargo test -p find-plus-gpui --features test-support
cargo check --workspace --all-targets
```

GPUI 无头 UI 测试位于 [`tests/ui.rs`](crates/find-plus-gpui/tests/ui.rs)，覆盖搜索、结果打开、文本定位、标签关闭和设置页导航。

## 发行包

[`release.yml`](.github/workflows/release.yml) 在 GitHub Release 发布后构建并上传四个发行包：

- `find-plus-<version>-linux-x64.tar.gz`
- `find-plus-<version>-windows-x64.zip`
- `find-plus-<version>-macos-arm64.zip`
- `find-plus-<version>-macos-x64.zip`

工作流也支持手动触发，此时只保留 Actions artifacts，不修改 GitHub Release。
发行包包含应用二进制、Project helper、`runtime/` 依赖、完整
`THIRD_PARTY_NOTICES.txt` 和 LGPL helper 源码包。README、设计文档和旧发布说明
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

Windows 包默认未签名，代码签名需要后续接入证书 secrets 和 `signtool`。
Windows 可执行文件嵌入应用图标和版本资源，Release 构建使用 Windows GUI
子系统，不显示控制台窗口。

## 本地运行时

模型可由设置页按需下载；其余资源来自本地运行时。以下命令可来自 `PATH`，也可用环境变量指定绝对路径：

| 能力 | 默认程序 | 环境变量 |
|---|---|---|
| PDF 页面渲染和页数读取 | PDFium | `FIND_PLUS_PDFIUM_PATH` |
| Office 中文字体 | 运行时 Noto Sans SC | `FIND_PLUS_OFFICE_FONT` |
| Project 任务解析 | 同目录 `find-plus-project-helper` | `FIND_PLUS_PROJECT_HELPER` |
| OCR | `tesseract` | `FIND_PLUS_TESSERACT` |
| OCR 语言 | `chi_sim+eng` | `FIND_PLUS_TESSERACT_LANGS` |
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

## 当前检索实现

- Tantivy 保存持久化全文索引、页文本、媒体片段和定位元数据。
- 每次索引查询先执行增量文件对账，再读取已提交索引；实时扫描同时运行以覆盖未建库文件。
- 图片相似度使用本地颜色/布局指纹；音频相似度使用本地能量包络和过零率指纹。它们是完全离线的基础相似检索，可替换为 SigLIP/CLAP 本地模型。
- 关键字图片检索来自 OCR；媒体关键字检索来自字幕、转写 sidecar、媒体标签和视频关键帧 OCR。
- 自然语言图片/视频语义检索使用本地 SigLIP 2 模型；语音关键词使用 Whisper；未配置模型时不会伪造语义相似结果。

## 数据位置

- 用户配置：平台配置目录下的 `find-plus/config.json`。
- 应用数据：平台本地数据目录下的 `find-plus/`。
- 工作区索引：`find-plus/workspaces/<workspace-hash>/`。
- 页面和媒体缓存：`find-plus/cache/`。

敏感文件默认不持久化正文。索引重建或策略改变时应删除并重建旧索引。
