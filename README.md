# find-plus

find-plus 是一个本地文字、文档、图片和媒体内容检索桌面应用。Rust/GPUI 客户端采用 VS Code 搜索页结构，支持持久化索引、PDF、Word、PowerPoint、Excel、Access、Project 只读查看、OCR、字幕时间码和本地相似检索。

Office 解析使用纯 Rust 库，不要求安装 LibreOffice、Java 或 Microsoft Office。文档正文可以跟随亮暗主题，扫描件与照片保持原色。

当前重构主入口是 Rust 工作区 [rust/](rust/README.md)。旧 WPF 工程 [find-plus.Desktop.csproj](src/find-plus.Desktop/find-plus.Desktop.csproj) 及 MAUI、Avalonia、Blazor、Xamarin 工程保留用于迁移对照。

## 项目文档

- [文档索引](docs/README.md)
- [项目需求](docs/01-requirements.md)
- [系统结构](docs/02-architecture.md)
- [功能说明](docs/03-features.md)
- [Rust/GPUI 重构需求](docs/04-rust-gpui-requirements.md)
- [Rust/GPUI 重构设计](docs/05-rust-gpui-design.md)
- [支持文件格式清单](docs/06-supported-file-formats.md)
- [音视频搜索设计](docs/07-media-search-design.md)
- [软件开发设计文档](docs/08-software-development-design.md)
- [Rust/GPUI 实现状态](docs/09-implementation-status.md)
- [依赖体积排序](docs/10-dependency-size-report.md)
- [Linux x64 本地运行时](rust/runtime/linux-x64/README.md)
- [最终 GPUI 截图测试集](screenshots/final-v2/README.md)
- [GitHub Release 跨平台构建](.github/workflows/release.yml)
- [全页面产品原型](prototype/product-prototype.html)
