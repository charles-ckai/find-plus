# find+

find+ 是一个基于 Rust 与 GPUI 的本地搜索桌面应用。工作区实现目录搜索、持久化全文索引、PDF 与 Word/PowerPoint 页面预览、Excel/Access/Project 表格查看、OCR、字幕时段、图片相似度和音频相似度检索。Word、PowerPoint、Excel 和 Access 在进程内解析；Project 由同目录的独立 helper 解析。Word 预览在进入 `rwml` 前按 OOXML 页面尺寸、图片尺寸、修订标记、表格边框和字体别名做兼容处理；PowerPoint 注册 Office 字体别名；Excel 查看器显示合并单元格、填充、字体、边框和真实行列尺寸，并按文本内容与字号自动确定最小列宽和行高，避免单元格文字被上下左右裁切；拖动列标题或行标题边界可像 Excel 一样调整列宽和行高，复制时沿用当前尺寸。应用不需要 LibreOffice。

界面支持简体中文、繁体中文、英文、西班牙语和日语，可在“设置 → 外观”或活动栏“设置”和主题按钮之间的语言按钮即时切换并持久化。

内容识别语言在“设置 → 内容识别”中独立配置。图片、扫描 PDF 和视频关键帧的 OCR 语言使用复选框，可多选简中、繁中、英文、西班牙文和日文；多选时按 Tesseract TSV 置信度比较候选模型并选择最佳结果。无字幕的音频与视频音轨可将 Whisper 限定为自动、中文、英文、西班牙文或日文。更改识别设置后，旧索引会明确标记为需要重建，实时扫描立即使用新设置。

搜索侧栏的包含与排除区域既可输入 glob 通配符或精确文件/文件夹路径，也可打开工作区递归树多选对话框：文件夹可展开查看子文件夹和文件，并支持按路径筛选、多选和逐项取消。侧栏已选范围固定为单行摘要，点击可展开 Popover 查看全部已选项并逐项移除；启动搜索时与手输规则合并，文件夹自动转换为递归 glob，文件名中的 `* ? [ ] { } ,` 按字面转义。

右侧查看器支持所有可见元素的选择与复制。文本可直接选区，表格可选择单元格、行、列或整表；PDF、Word 和 PowerPoint 页面中的文字、表格、图片、矢量图形、图表、占位符、批注以及无法细分解析的复合/厂商对象都进入同一页面对象选择层，支持单击、`Shift`/`Ctrl` 多选、拖动框选、`Ctrl+A` 和 `Ctrl+C`。工具栏、右键菜单和快捷键均复制当前选区。结构化文本、表格和矢量图形分别序列化为 HTML/RTF/TSV/SVG；Windows 系统剪贴板还会写入 `CF_HTML`、`Rich Text Format`、`CF_UNICODETEXT`、`CF_DIB`、`PNG` 和 `image/svg+xml`。复杂对象的可编辑语义无法从文件格式可靠恢复时，以对象级渲染裁剪作为视觉回退，保证元素仍可完整选择和复制。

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

“使用 find+ 打开”默认开启，可在“设置 → 文件浏览器”中关闭或重新开启；关闭后立即移除当前用户范围内的菜单入口。

- Windows Explorer：便携版通过 `HKCU` 的 `command` 键注册经典菜单；稀疏包和 Microsoft Store 完整 MSIX 通过 `desktop4:FileExplorerContextMenus` 注册 `IExplorerCommand`，同一套命令会同时显示在 Windows 11 新式菜单和“显示更多选项”传统菜单中。菜单标题、说明、图标和执行路径同步到 `%USERPROFILE%\.find-plus\shell-menu`，标题支持五种界面语言，完整包还会清理旧版残留的 HKCU 静态菜单注册。
- macOS Finder：注册接收文件夹的 Quick Action。
- Linux：安装 Nautilus 脚本、Nemo Action 和 Dolphin Service Menu。

激活入口后会启动 `find-plus <folder>`，将目录设为搜索根目录、加载文件树并切换到搜索页。
文件浏览器菜单名称和说明跟随当前界面语言；切换语言时旧语言入口会被替换。

## 已验证命令

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p find-plus-core
cargo test -p find-plus-project-helper
cargo test -p find-plus-gpui --features test-support
cargo check --workspace --all-targets
```

GPUI 无头 UI 测试位于 [`tests/ui.rs`](crates/find-plus-gpui/tests/ui.rs)，覆盖搜索、结果打开、文本定位、标签关闭、设置页导航、五种界面语言即时切换、OCR 与语音识别语言切换、工作区递归树范围多选、单行已选摘要、全部已选 Popover 与手输 glob 合并、文本/表格/图片/页面对象的键盘选择复制，以及表格列宽/行高拖动调整。范围多选器截图见 [`screenshots/scope-picker/`](screenshots/scope-picker/README.md)，全元素选择与表格调整截图见 [`screenshots/final-v2/`](screenshots/final-v2/README.md)。

## 发行包

[`release.yml`](.github/workflows/release.yml) 在 GitHub Release 发布后构建并上传以下发行包：

- `find-plus-<version>-linux-x64.tar.gz`
- `find-plus-<version>-windows-x64.zip`
- `find-plus-<version>-windows-x64.msix`
- `find-plus-<version>-windows-x64.msixupload`
- `find-plus-<version>-macos-arm64.zip`
- `find-plus-<version>-macos-x64.zip`

工作流也支持手动触发，此时只保留 Actions artifacts，不修改 GitHub Release。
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
`FindPlus.Desktop`、`CN=FindPlus` 和 `find+` 作为本地开发默认值。包版本默认取发布
标签的前三段并补 `.0`；Microsoft Store 要求首段大于 `0` 且构建时第四段为 `0`，
因此 `0.x` 或非数字标签需通过 `FIND_PLUS_STORE_VERSION` 显式指定。
完整包声明 `unvirtualizedResources` 并关闭 HKCU 写入虚拟化，用于清理旧版残留的
`HKCU\Software\Classes` 静态菜单注册；提交 Partner Center 时需说明该受限能力用途。
Partner Center 提交仍需提供隐私政策，并为 `runFullTrust` 受限能力填写桌面应用用途说明。
Windows CI 需要包含 `MakeAppx.exe` 的 Windows SDK 10.0.22621 或更新版本；本地只需
打便携包时可给 `package-release.ps1` 传入 `-SkipMsix`。

## 本地运行时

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

## 当前检索实现

- Tantivy 保存持久化全文索引、页文本、媒体片段和定位元数据。
- 每次索引查询先执行增量文件对账，再读取已提交索引；实时扫描同时运行以覆盖未建库文件。
- 图片相似度使用本地颜色/布局指纹；音频相似度使用本地能量包络和过零率指纹。它们是完全离线的基础相似检索，可替换为 SigLIP/CLAP 本地模型。
- 关键字图片检索来自 OCR；媒体关键字检索来自字幕、转写 sidecar、媒体标签和视频关键帧 OCR。
- 包含与排除规则支持手输 glob/精确路径，以及从当前工作区递归树多选文件和文件夹；侧栏以单行摘要加 Popover 管理已选项，文件夹映射为 `<path>/**`，特殊字符按字面转义后与手输规则合并。同一规则约束实时文本搜索、持久化索引搜索、语义搜索和相似图片/相似音频搜索，且排除优先于包含。
- 自然语言图片/视频语义检索使用本地 SigLIP 2 模型；语音关键词使用 Whisper，并可显式指定中文、英文、西班牙文或日文；未配置模型时不会伪造语义相似结果。
- Tantivy 使用 Unicode 2–3 字 n-gram 和重音折叠，中文、繁体中文、日文和西班牙语正文可直接参与持久化索引检索；`espanola` 也能命中 `española`。
- 默认使用普通搜索，搜索页工具栏提供“普通 / 分词 / 正则”三态快速切换；分词模式使用 ICU4X 内置词典处理简体中文、繁体中文和日文，并按 Unicode 词边界处理英文和西班牙文。查询中的每个词都必须命中，词组可以在正文中分开出现；实时扫描和 Tantivy 索引共用同一语义，且无需重建已有索引。

## 数据位置

- 用户配置：平台配置目录下的 `find-plus/config.json`。
- 应用数据：平台本地数据目录下的 `find-plus/`。
- 工作区索引：`find-plus/workspaces/<workspace-hash>/`。
- 页面和媒体缓存：`find-plus/cache/`。

敏感文件默认不持久化正文。索引重建或策略改变时应删除并重建旧索引。

## 许可证与合规

- 主应用使用 Apache License 2.0，完整条款见 [`LICENSE`](LICENSE)。该许可允许免费商用、修改和再分发，不需要单独购买商业授权或接受附加 EULA。
- `find-plus-project-helper` 和 `mpxj-rs` 使用 LGPL-2.1-or-later，独立进程运行，发行包含完整源码归档和构建说明。
- 运行时许可证统一放在 [`packaging/licenses/`](packaging/licenses/) 并随发行包复制到 `runtime/licenses/`，覆盖 PDFium、ONNX Runtime、whisper.cpp、Tesseract、libtiff、zlib、FFmpeg LGPLv3、字体和模型通知。
- Windows Tesseract 5.5.6 使用不带 GPL JBIG-KIT 的 libtiff 构建，并随包提供官方安装器 SBOM、第三方通知、组件源码 URL 与校验和，以及至少三年的免费源码交付承诺；打包脚本会拒绝 `libjbig` 文件。
- Linux 使用 `runtime/linux-x64/install-libtiff-no-jbig.sh` 构建的 libtiff 4.7.2，关闭 JBIG、JPEG、LERC、LZMA、Zstandard、WebP 和 libdeflate，保留内置 TIFF 编解码器与静态 zlib 1.4；包内同时包含 libtiff 和 zlib 源码。
- FFmpeg 的 LGPLv3/GPLv3 文本、实际 configure 参数、上游源码和 FFmpeg-Builds 构建脚本归档见 [`packaging/licenses/ffmpeg/`](packaging/licenses/ffmpeg/)。发行包提供至少三年的免费源码交付承诺，不需要支付版权许可费；软件专利不属于 LGPL 授权范围，需按发行地区单独评估。
- 隐私政策见 [`PRIVACY.md`](PRIVACY.md)，Microsoft Store 的隐私政策地址和受限能力提交文本见 [`docs/11-microsoft-store-submission.md`](docs/11-microsoft-store-submission.md)。
