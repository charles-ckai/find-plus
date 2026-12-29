# find+ 隐私政策

生效日期：2026-12-29

本政策适用于 find+ Windows 桌面应用。find+ 在本地处理用户选择的工作区、文件内容、搜索结果和识别结果。

## 本地数据处理

find+ 不要求创建账户，不包含遥测、广告或使用分析，也不包含自动上传文件内容的功能。文件名、路径、查询词、页面文本、OCR 结果、媒体识别结果和索引数据均保存在用户设备上。

应用会写入以下本地数据：

- 用户配置：平台配置目录下的 `find-plus/config.json`。
- 应用数据：平台本地数据目录下的 `find-plus/`。
- 工作区索引：`find-plus/workspaces/<workspace-hash>/`。
- 页面和媒体缓存：`find-plus/cache/`。
- 可选模型权重：用户配置的模型目录，默认位于应用数据目录。
- Explorer 菜单状态：`%USERPROFILE%\.find-plus\shell-menu` 和当前用户的 `HKCU` 注册表项。

用户可以删除上述应用数据目录，以移除本地配置、索引、缓存和已下载模型。

## 网络访问

应用只在用户主动下载可选模型时访问网络。模型请求使用 HTTPS，目标主机包括 `huggingface.co`、`hf-mirror.com` 和 `hf-mirror.net`。

这些请求会向目标服务提供完成下载所需的 URL，并可能暴露 IP 地址、请求时间、TLS/HTTP 客户端信息和标准网络日志。find+ 不向这些服务发送工作区内容、查询词、OCR 结果或用户文件。

模型服务的数据处理规则由对应服务提供方发布。

## 权限和本机集成

find+ 只扫描用户明确选择的工作区，或通过 Explorer 菜单和文件关联入口打开的文件。可选的 Explorer 右键菜单在遍历目录时使用当前用户权限，并将菜单状态保存在本机。

应用不申请管理员权限。Microsoft Store 版本声明 `runFullTrust` 以运行本地 OCR、媒体处理和索引功能；声明 `unvirtualizedResources` 并关闭 HKCU 写入虚拟化，以在升级和卸载时清理旧版右键菜单注册。

## 联系

隐私问题可通过项目问题跟踪页提交：

https://github.com/charles-ckai/find-plus/issues

本政策更新后，以 `main` 分支中的 `PRIVACY.md` 为准。
