# Linux x64 本地运行时

本目录保存 find+ 的 Linux x64 离线引擎、模型和字体。`env.sh` 把 PDF、OCR、媒体、语音、视觉模型和中文字体路径固定到本目录，`run.sh` 在设置这些路径后启动 Rust/GPUI 客户端。Word、PowerPoint、Excel 和 Access 解析器编译进主程序；Project 由独立 `find-plus-project-helper` 解析。应用不需要 LibreOffice。二进制和模型体积较大，已从 Git 排除；脚本、说明和校验清单可以提交。

## 快速启动

从 `rust` 目录运行：

```bash
./runtime/linux-x64/run.sh
```

已有 `target/debug/find-plus-gpui` 时，脚本直接启动该二进制。二进制不存在时，脚本运行 `cargo run -p find-plus-gpui`。也可以手动加载环境：

```bash
source runtime/linux-x64/env.sh
cargo build -p find-plus-project-helper
cargo run -p find-plus-gpui
```

`env.sh` 会把 `runtime/linux-x64/bin` 加入 `PATH`，设置 `LD_LIBRARY_PATH`、`TESSDATA_PREFIX`、`GGML_BACKEND_PATH`、`ORT_DYLIB_PATH` 以及应用读取的 `FIND_PLUS_*` 路径。

安装或刷新固定的 LGPL FFmpeg 构建：

```bash
./runtime/linux-x64/install-ffmpeg-lgpl.sh
```

脚本从 FFmpeg-Builds 的 `checksums.sha256` 解析当前归档 SHA-256，替换
`ffmpeg`、`ffplay` 和 `ffprobe`，并导出精确上游源码与 FFmpeg-Builds 构建脚本。

构建不带 JBIG 的 libtiff：

```bash
./runtime/linux-x64/install-libtiff-no-jbig.sh
```

脚本从固定 SHA-256 的官方源码构建 libtiff 4.7.2 和静态 zlib 1.4，拒绝
JBIG 依赖和符号，并保存两份源码归档。

## 体积方案

完整开发目录为 2.3 GB，其中约 747 MB 的 `libreoffice/` 是旧版夹具生成遗留，不参与应用运行，也不进入发布包。当前 Linux release 目录为 508 MB，`tar.gz` 归档为 205 MB；其中运行目录为 381 MB，保留文字搜索、PDF、OCR、字幕、LGPL FFmpeg 和模型推理运行库，不包含模型权重。最小包合并模型后约 1.1 GB。可选模型包为 785 MB，压缩归档为 536 MB。

最小包排除以下内容：

- `downloads/` 中的 463 MB 重新打包用源压缩包。
- `models/` 中的 733 MB SigLIP 2、CLAP 和 Whisper 权重。
- 未被应用调用的 `ffprobe`。
- 旧版 LibreOffice 目录及其下载源压缩包。

从 `rust` 目录生成最小包、包含模型的运行包和可选模型包：

```bash
./runtime/linux-x64/make-minimal-pack.sh /path/to/runtime-minimal-linux-x64
./runtime/linux-x64/make-lite-pack.sh /path/to/runtime-lite-linux-x64
./runtime/linux-x64/make-model-pack.sh /path/to/models-linux-x64
```

脚本拒绝覆盖已经存在的输出目录。需要重新生成时，先确认旧目录已经移走或不再需要。`make-lite-pack.sh` 生成约 1.1 GB 的最小运行时加模型权重目录；`make-model-pack.sh` 单独生成模型包，供设置页下载和离线拷贝复用。

可以进一步生成 gzip 归档：

```bash
tar -C /path/to/runtime-lite-parent -czf runtime-lite-linux-x64.tar.gz runtime-lite-linux-x64
tar -C /path/to/models-parent -czf models-linux-x64.tar.gz models-linux-x64
```

已验证最小包可以完成文字型 PDF、扫描型 PDF、Word、PowerPoint、Excel、Access、Project 和图片 OCR 的检索、查看与定位测试。Word 和 PowerPoint 预览不需要 LibreOffice。

### 运行时下载模型

模型下载器根据 `uname -s` 和 `uname -m` 选择资源。当前 Linux x86_64 环境支持按能力下载：

```bash
./runtime/linux-x64/download-models.sh --dry-run
./runtime/linux-x64/download-models.sh --category image
./runtime/linux-x64/download-models.sh --category audio
./runtime/linux-x64/download-models.sh --category speech
./runtime/linux-x64/download-models.sh --category all
```

下载器先校验已有文件的 SHA-256，缺失时才使用 `curl` 断点续传。当前完整 runtime 的 18 个模型文件均通过校验，因此本机执行不会重复下载。最小包已经包含 ONNX Runtime、Whisper CLI 和 ggml CPU 后端，只下载权重即可。

设置页的“文档引擎”页面也提供同样能力的图形界面。图像、声音和语音模型分别显示大小、状态和进度条；点击下载后后台线程实时更新进度，进入 `.part` 文件后可断点续传，完成后逐文件校验 SHA-256。下载逻辑使用系统 `curl`，Windows 10/11 与 macOS 均自带该命令。模型默认写入 `FIND_PLUS_MODEL_DIR`，未设置时写入用户数据目录下的 `find-plus/models`；运行时只读模型目录仍可作为回退。当前只有 Linux x86_64 运行时完成实测，Windows 和 macOS 还需要对应的 ONNX Runtime、FFmpeg、OCR 和安装包。

体积更小的候选模型需要单独质量评估：

- SigLIP 2 394 MB 可评估 [MobileCLIP2-S0 INT8](https://huggingface.co/felixhrdyn/mobileclip2-s0-onnx) 双塔约 73 MB，预计节省 321 MB。该社区转换需通过许可证、准确率和 Rust 适配验收。
- Whisper base 142 MB 可评估 [ggml-base-q5_1](https://huggingface.co/ggerganov/whisper.cpp/tree/main) 约 60 MB，预计节省 82 MB。
- CLAP 199 MB 可评估 [clap-htsat-unfused](https://huggingface.co/Xenova/clap-htsat-unfused) 量化版本，下载器和推理适配完成前不替换当前模型。

## 本地组件

| 组件 | 版本 | 入口 | 用途 |
|---|---|---|---|
| Tesseract OCR | 5.5.0 | `bin/tesseract` | 图片、扫描 PDF 和视频关键帧文字识别，包含 `chi_sim`、`chi_tra`、`eng`、`spa`、`jpn`、`osd` |
| PDFium | 160.0.8193 | `lib/libpdfium.so` | PDF 页面和文字层访问 |
| Noto Sans SC | Regular | `fonts/NotoSansSC-Regular.otf` | 中文富文本和 PDF 版面中的中文字形 |
| FFmpeg | `N-131011-gd65878e7c9-20261228`，LGPL | `bin/ffmpeg`、`bin/ffplay`、`bin/ffprobe` | 媒体探测、字幕提取、音轨读取和视频关键帧 |
| libtiff | 4.7.2，无 JBIG | `lib/libtiff.so.6` | Tesseract 和 Leptonica 的 TIFF 解码 |
| whisper.cpp | 1.9.6 | `bin/whisper-cli` | 本地语音识别 |
| Whisper base | `ggml-base.bin` | `models/ggml-base.bin` | Whisper 语音识别权重 |
| ONNX Runtime | 1.32.0 | `lib/libonnxruntime.so` | SigLIP 2 和 CLAP 本地推理 |
| Project helper | 0.1.0 | `find-plus-project-helper` | 独立进程读取 `.mpp` 任务、WBS、开始、完成和完成比例 |
| SigLIP 2 | revision `ba1f3b0` | `models/siglip2/` | 图片与文本的双编码器 |
| CLAP | revision `d78c399` | `models/clap/` | 音频与文本的双编码器 |

中文字体用于 `rwml` Word PDF 预览和 `betteroffice-pptx` 幻灯片渲染。Office 解析库直接编译进应用二进制。

## 模型接入范围

Rust 客户端已经能通过 `env.sh` 识别全部本地引擎和模型路径。PDF、Word、PowerPoint、Excel、Access、Project helper、OCR、字幕、媒体标签、视频关键帧 OCR，以及现有颜色/布局和能量包络相似度检索可直接离线运行。设置页的“内容识别”用复选框选择图像、扫描 PDF 和视频关键帧使用的简中、繁中、英文、西文或日文 OCR；多选时比较候选语言并按 TSV 置信度选择最佳结果。音频和视频音轨可把 Whisper 限定为中文、英文、西文、日文或自动检测。

SigLIP 2 已接入文字到图片和视频帧搜索，中文查询“狗”可以命中狗图片和狗视频帧。Whisper 已接入无字幕音频和视频音轨的自动转写，搜索实际说出的词语会返回时间码。CLAP 权重和运行时会话可用，但声音事件搜索仍使用基础音频指纹，CLAP 的声音标签和文本相似排序尚未接入默认查询。

## 验证命令

加载环境后可以复现主要探针：

```bash
source runtime/linux-x64/env.sh
tesseract --version
ffmpeg -version
whisper-cli --version
```

本机已验证 Tesseract 的 `chi_sim`、`chi_tra`、`eng`、`spa`、`jpn` 和 `osd` 数据；`rwml` Word 页面预览；`betteroffice-pptx` 幻灯片渲染；`calamine` Excel 工作表；`jetdb` Access 表和查询；Project helper 对 `mpxj-rs` 任务表的输出；Tesseract 对渲染页的多语言 OCR；LGPL FFmpeg 对 MP4 的探测和关键帧提取；Whisper 对本地语音的自动转写；SigLIP 2 对中文“狗”查询的图片和视频帧匹配。

完整哈希、文件大小和来源记录在 [`manifest.json`](manifest.json)。下载源压缩包保留在 `downloads/`，便于重新展开和校验。

## 宿主依赖

运行时在 Ubuntu 26.04.1 LTS x86_64 上验证。已观察到的最高 GLIBC 符号版本为 `2.38`，因此目标系统需要 glibc 2.38 或更高版本。

GPUI 客户端运行需要 X11 或 Wayland 会话及对应系统运行库。重新编译 GPUI 还需要 `xcb`、`xkbcommon`、`xkbcommon-x11` 的开发包或等效无版本链接库。这些图形系统开发文件不在本运行时目录中。

## 许可证

商业包只接受关闭 `--enable-gpl` 的 FFmpeg LGPL 构建。发布脚本执行
`ffmpeg -version`，发现 `--enable-gpl`、`--enable-nonfree` 或缺少
`--enable-version3` 时拒绝打包。Poppler 和 `libjbig` 不进入运行时或发布包。
运行 `./runtime/linux-x64/install-libtiff-no-jbig.sh` 可构建不带 JBIG 的
libtiff 4.7.2，并把 libtiff 与静态 zlib 1.4 的许可证和源码归档写入
`licenses/tiff/` 与 `licenses/zlib/`。运行
`./runtime/linux-x64/install-ffmpeg-lgpl.sh` 会保存 FFmpeg 上游源码、
FFmpeg-Builds 构建脚本和至少三年的免费源码交付声明。PDFium、ONNX Runtime、
whisper.cpp、Noto Sans SC 和模型许可证随对应目录保存或列在 `manifest.json`
中。Rust 解析库的完整许可证由发行脚本生成到 `THIRD_PARTY_NOTICES.txt`。

| 组件 | 许可证信息 |
|---|---|
| Tesseract | [`share/doc/tesseract-ocr/copyright`](share/doc/tesseract-ocr/copyright) |
| PDFium | [`licenses/pdfium/`](licenses/pdfium/) |
| FFmpeg | [`licenses/ffmpeg/LICENSE.txt`](licenses/ffmpeg/LICENSE.txt) |
| libtiff、zlib | [`licenses/tiff/`](licenses/tiff/)、[`licenses/zlib/`](licenses/zlib/) |
| whisper.cpp | [`licenses/whisper.cpp/LICENSE`](licenses/whisper.cpp/LICENSE) |
| ONNX Runtime | [`licenses/onnxruntime/LICENSE`](licenses/onnxruntime/LICENSE) |
| Noto Sans SC | [`licenses/fonts/OFL.txt`](licenses/fonts/OFL.txt) |
| SigLIP 2、CLAP、Whisper | [`licenses/models/NOTICE.txt`](licenses/models/NOTICE.txt) |

以上组件均允许免费商用。LGPL/MPL 组件按各自条款提供源码或源码提供承诺；
软件专利不属于这些版权许可的授权范围。
