# find+ privacy statement

[简体中文](#简体中文) | [繁體中文](#繁體中文) | [English](#english) | [Español](#español) | [日本語](#日本語)

## 简体中文

### 生效日期

2026-12-29

### 概述

find+ 是一款在本机运行的桌面搜索应用。它仅处理你选择的工作区，并在你的设备上生成搜索结果、预览、索引、OCR 文本和媒体分析结果。find+ 项目不运营账户服务、云存储、分析后端或广告服务，也不会从应用接收工作区内容。

本声明适用于由本仓库构建的 find+ 桌面应用，包括发布包中分发的文件。操作系统、浏览器、Microsoft Store 或其他分发服务、GitHub 以及模型托管服务属于独立产品，分别受其自身的隐私声明约束。

### 在本机处理的数据

find+ 只处理提供你所使用功能所需的数据。根据你启用的功能，这些数据可能包括：

- 你所选工作区中的文件夹和文件名、路径、文件元数据和文件内容。
- 应用运行期间的搜索词、筛选条件、选中的结果行和查看器选区。
- 提取的页面文本、表格数据、OCR 文本、字幕、转录文本、媒体片段、图像与音频指纹，以及相似度向量。
- 为预览和识别生成的页面渲染图像、临时转换文件和分析文件。
- 主题、语言、OCR 与语音识别选项、搜索默认值和敏感文件持久化选项等设置。
- 你主动执行复制操作后写入操作系统剪贴板的内容。

应用不创建账户，不要求提供凭据，也不要求提供姓名、电子邮件地址、联系人、位置或付款信息。应用不会扫描你未选择的工作区。

### find+ 如何使用数据

find+ 仅在你的设备上使用上述数据来提供你要求的功能：

- 扫描所选工作区，并显示文件名、路径、预览和搜索结果。
- 创建、更新、搜索、清除或重建本地全文索引与向量索引。
- 提取文档文本和表格、渲染页面、执行 OCR、提取字幕、转录音频，并计算图像或音频相似度。
- 保存你选择的语言、主题、搜索默认值、识别选项和文件浏览器集成设置。
- 在你主动执行复制操作时，将选区写入操作系统剪贴板。
- 在你明确确认后下载可选模型。

### 本地存储与保留

“持久化敏感文件正文”选项默认关闭。关闭时，find+ 不会将匹配文件的正文写入持久索引。匹配文件包括 `.env` 文件、凭据与密钥文件，以及常见私钥或证书格式。应用仍会在你搜索所选工作区时，将相关内容临时读入内存。

启用敏感文件持久化后，这些文件的提取文本可能写入本地索引。find+ 允许你清除或重建索引。更改该设置后，请清除或重建现有索引，以移除在先前设置下保存的内容。

find+ 将本地数据保存在平台的配置目录和本地数据目录中：

- 配置：平台配置目录中的 `find-plus/config.json`。
- 应用数据：平台本地数据目录中的 `find-plus/`。
- 工作区索引：`find-plus/workspaces/<workspace-hash>/`，包含路径、提取文本、页面与媒体数据以及本地向量索引。
- 页面和媒体缓存：`find-plus/cache/`，包含渲染后的页面。OCR、转录、媒体分析和文档转换还可能使用操作系统临时目录；应用会在操作完成后清理这些临时文件。
- 可选模型权重：配置的模型目录，默认是应用数据目录下的 `find-plus/models/`。
- 文件浏览器集成：启用“使用 find+ 打开”后创建的菜单文件和注册数据。Windows 上位于 `%USERPROFILE%\.find-plus\shell-menu` 和当前用户的注册表项；macOS 上位于 `~/Library/Services` 和 `~/Library/Application Support/find+`；Linux 上位于 `$XDG_DATA_HOME` 或 `~/.local/share`。

本地数据会保留在你的设备上，直到 find+ 或你将其移除。清除工作区索引会从活动全文索引中移除可搜索文档。删除工作区的索引目录会删除该目录下的全部索引文件，包括向量索引。从设置中移除模型会删除应用管理的模型文件。关闭“使用 find+ 打开”会移除文件浏览器集成。你也可以删除配置文件、应用程序数据目录以及上列残留的文件浏览器集成状态，以移除本地设置、索引、缓存、已下载模型和集成状态。删除这些文件或卸载应用不会删除工作区中的源文件。

find+ 不对本地配置、索引、缓存或复制到剪贴板的内容增加应用层加密。其保护取决于操作系统账户权限、磁盘加密、剪贴板历史或同步设置，以及你在操作系统中启用的其他功能。

### 网络访问与第三方服务

find+ 应用本身仅在你明确开始下载可选模型时发起网络请求。模型下载使用 HTTPS，并尝试连接 `huggingface.co`、`hf-mirror.com` 和 `hf-mirror.net`。下载开始时，应用会探测这些端点以选择可用线路。每个请求包含模型 URL 和完成下载所需的标准协议数据。

这些主机可能看到 IP 地址、请求时间、HTTP 标头和 TLS 连接元数据等标准网络信息。find+ 不会向这些主机发送工作区文件、文件内容、搜索词、OCR 结果、转录文本或模型输入。各主机按照其自身的隐私政策处理网络数据。

find+ 不在后台检查更新，也不发送使用统计。如果你激活受支持文档中的超链接，find+ 会请求默认浏览器或操作系统打开目标地址。后续网络请求由该浏览器或服务按照其自身条款发起。如果你使用内置模型或本地提供的模型，则无需发起模型下载请求。

### 共享与披露

find+ 项目不会出售、出租或为广告目的分享你的个人数据。应用不会将工作区内容上传至项目，因此项目不持有服务器端副本。

只有当你选择将信息发送到其他位置时，信息才会离开设备，例如打开外部超链接、将选区复制到系统剪贴板、下载模型，或在公开的 GitHub Issues 页面发帖。你提交的 GitHub Issue 可由 GitHub 和项目维护者按照 GitHub 的条款与隐私政策查看。请勿在公开 Issue 中包含敏感的工作区内容。

### AI、OCR 与内容识别

find+ 使用本地 OCR、图像与音频相似度模型以及可选语音识别模型来识别内容并生成搜索结果。这些模型在你的设备上运行。模型输入、输出、转录文本、特征向量和相似度结果均保留在本机，并适用本声明中的存储规则。

find+ 不会使用你的文件、查询词或识别结果来训练模型、建立用户画像或用于广告。find+ 不通过云端服务执行模型推理。如果缺少所需可选模型，find+ 会在下载前征求你的同意。

### 你的选择与控制

- 拒绝下载模型，或只使用内置模型、本地提供的模型文件，让 find+ 保持离线。
- 选择 find+ 可以扫描的工作区。
- 开启或关闭敏感文件持久化。除非你需要持久搜索这些文件，否则请保持关闭。
- 清除或重建工作区的全文索引，或删除工作区的索引目录。
- 在设置中移除已下载的模型。
- 关闭“使用 find+ 打开”，以移除当前用户的文件浏览器集成。

由于项目方不持有账户数据或应用数据的服务器端副本，因此不存在需要删除的账户，也无需申请导出服务器端个人数据。你可以按上文直接检查和删除本地数据。对于提交至 GitHub Issues 的内容，可使用 GitHub 的编辑或删除功能，或联系项目维护者。

### 安全与国际处理

find+ 使用当前用户权限读取文件，不要求管理员权限。本地数据使用操作系统的文件权限保存。如果索引内容属于敏感信息，请启用设备访问控制和磁盘加密。

find+ 项目不会将应用数据传输到服务器。用于模型下载或外部链接的第三方主机可能按照其自身政策，在其他司法管辖区处理网络请求。Microsoft Store 版本声明 `runFullTrust` 受限功能，用于运行本地 OCR、媒体处理和索引。它还声明 `unvirtualizedResources` 并关闭 HKCU 写入虚拟化，以便应用注册并清理当前用户的文件浏览器集成。这些声明用于支持本声明所述的本地功能。

### 儿童隐私

find+ 不要求账户，也不有意向任何年龄的用户索取个人信息。由于应用不会向项目方发送个人数据，项目方不会通过应用有意收集儿童的个人数据。在 GitHub Issues 发帖时，未经适当许可，请勿包含儿童的个人信息。

### Cookie、广告与跟踪

find+ 是桌面应用，不使用浏览器 Cookie、Web 信标、像素、广告标识符、使用分析或崩溃报告服务。应用不会设置 Cookie 或跟踪技术。

### 本声明的变更

本声明由仓库中的 `PRIVACY.md` 维护。变更会写入该文件并更新生效日期，适用于之后的版本。发布包中附带的版本适用于该发布包。更新后，以 `main` 分支中的 `PRIVACY.md` 为准。

### 联系方式

隐私问题可通过公开的项目问题跟踪页提交：

https://github.com/charles-ckai/find-plus/issues

问题跟踪页中的内容是公开的，请勿包含私人文件、凭据或其他敏感信息。

## 繁體中文

### 生效日期

2026-12-29

### 概覽

find+ 是一款在本機執行的桌面搜尋應用程式。它只處理你選取的工作區，並在你的裝置上產生搜尋結果、預覽、索引、OCR 文字和媒體分析結果。find+ 專案不營運帳戶服務、雲端儲存、分析後端或廣告服務，也不會從應用程式接收工作區內容。

本聲明適用於由本儲存庫建置的 find+ 桌面應用程式，包括發布套件中提供的檔案。作業系統、瀏覽器、Microsoft Store 或其他發佈服務、GitHub 與模型裝載服務屬於獨立產品，分別受其自身的隱私聲明規範。

### 在本機處理的資料

find+ 只處理提供你所使用功能所需的資料。根據你啟用的功能，這些資料可能包括：

- 你選取的工作區中的資料夾與檔案名稱、路徑、檔案中繼資料和檔案內容。
- 應用程式執行期間的搜尋詞、篩選條件、選取的結果列和檢視器選取範圍。
- 擷取的頁面文字、表格資料、OCR 文字、字幕、轉錄文字、媒體區段、影像與音訊指紋，以及相似度向量。
- 為預覽和辨識產生的頁面轉譯影像、暫存轉換檔和分析檔。
- 主題、語言、OCR 與語音辨識選項、搜尋預設值及敏感檔案保存選項等設定。
- 你主動執行複製動作後寫入作業系統剪貼簿的內容。

應用程式不建立帳戶，不要求提供認證資訊，也不要求提供姓名、電子郵件地址、聯絡人、位置或付款資訊。應用程式不會掃描你未選取的工作區。

### find+ 如何使用資料

find+ 僅在你的裝置上使用上述資料來提供你要求的功能：

- 掃描所選工作區，並顯示檔案名稱、路徑、預覽和搜尋結果。
- 建立、更新、搜尋、清除或重建本機全文索引與向量索引。
- 擷取文件文字和表格、轉譯頁面、執行 OCR、擷取字幕、轉錄音訊，並計算影像或音訊相似度。
- 儲存你選擇的語言、主題、搜尋預設值、辨識選項與檔案瀏覽器整合設定。
- 在你主動執行複製動作時，將選取範圍寫入作業系統剪貼簿。
- 在你明確確認後下載選用模型。

### 本機儲存與保留

「保存敏感檔案本文」選項預設關閉。關閉時，find+ 不會將相符檔案的本文寫入永久索引。相符檔案包括 `.env` 檔案、認證與密碼檔案，以及常見的私密金鑰或憑證格式。當你搜尋所選工作區時，應用程式仍會暫時將相關內容讀入記憶體。

啟用敏感檔案保存後，這些檔案的擷取文字可能寫入本機索引。find+ 允許你清除或重建索引。更改此設定後，請清除或重建現有索引，以移除在先前設定下儲存的內容。

find+ 將本機資料儲存在平台的設定目錄和本機資料目錄中：

- 設定：平台設定目錄中的 `find-plus/config.json`。
- 應用程式資料：平台本機資料目錄中的 `find-plus/`。
- 工作區索引：`find-plus/workspaces/<workspace-hash>/`，包含路徑、擷取文字、頁面與媒體資料以及本機向量索引。
- 頁面與媒體快取：`find-plus/cache/`，包含轉譯後的頁面。OCR、轉錄、媒體分析和文件轉換也可能使用作業系統暫存目錄；應用程式會在作業完成後清除這些暫存檔。
- 選用模型權重：設定的模型目錄，預設為應用程式資料目錄下的 `find-plus/models/`。
- 檔案瀏覽器整合：啟用「使用 find+ 開啟」後建立的選單檔案和登錄資料。Windows 上位於 `%USERPROFILE%\.find-plus\shell-menu` 和目前使用者的登錄機碼；macOS 上位於 `~/Library/Services` 和 `~/Library/Application Support/find+`；Linux 上位於 `$XDG_DATA_HOME` 或 `~/.local/share`。

本機資料會保留在你的裝置上，直到 find+ 或你將其移除。清除工作區索引會從使用中的全文索引移除可搜尋文件。刪除工作區的索引目錄會刪除該目錄下的所有索引檔案，包括向量索引。從設定移除模型會刪除應用程式管理的模型檔案。關閉「使用 find+ 開啟」會移除檔案瀏覽器整合。你也可以刪除設定檔、應用程式資料目錄以及上列殘留的檔案瀏覽器整合狀態，以移除本機設定、索引、快取、已下載模型和整合狀態。刪除這些檔案或解除安裝應用程式不會刪除工作區中的來源檔案。

find+ 不會為本機設定、索引、快取或複製到剪貼簿的內容加上應用程式層級加密。其保護取決於作業系統帳戶權限、磁碟加密、剪貼簿歷程或同步設定，以及你在作業系統中啟用的其他功能。

### 網路存取與第三方服務

find+ 應用程式本身只在你明確開始下載選用模型時發起網路要求。模型下載使用 HTTPS，並嘗試連線至 `huggingface.co`、`hf-mirror.com` 和 `hf-mirror.net`。下載開始時，應用程式會探測這些端點以選擇可用路線。每個要求包含模型 URL 和完成下載所需的標準通訊協定資料。

這些主機可能看到 IP 位址、要求時間、HTTP 標頭和 TLS 連線中繼資料等標準網路資訊。find+ 不會向這些主機傳送工作區檔案、檔案內容、搜尋詞、OCR 結果、轉錄文字或模型輸入。各主機依其自身的隱私權政策處理網路資料。

find+ 不會在背景檢查更新，也不會傳送使用統計。如果你啟用受支援文件中的超連結，find+ 會要求預設瀏覽器或作業系統開啟目標位址。後續網路要求由該瀏覽器或服務依其自身條款發起。如果你使用內建模型或本機提供的模型，則無需發起模型下載要求。

### 分享與揭露

find+ 專案不會出售、出租或為廣告目的分享你的個人資料。應用程式不會將工作區內容上傳至專案，因此專案不保有伺服器端副本。

只有當你選擇將資訊傳送到其他位置時，資訊才會離開裝置，例如開啟外部超連結、將選取範圍複製到系統剪貼簿、下載模型，或在公開的 GitHub Issues 頁面發文。你提交的 GitHub Issue 可由 GitHub 和專案維護者依 GitHub 的條款與隱私權政策查看。請勿在公開 Issue 中包含敏感的工作區內容。

### AI、OCR 與內容辨識

find+ 使用本機 OCR、影像與音訊相似度模型以及選用語音辨識模型來辨識內容並產生搜尋結果。這些模型在你的裝置上執行。模型輸入、輸出、轉錄文字、特徵向量和相似度結果均保留在本機，並適用本聲明中的儲存規則。

find+ 不會使用你的檔案、搜尋詞或辨識結果來訓練模型、建立使用者設定檔或用於廣告。find+ 不透過雲端服務執行模型推論。如果缺少必要的選用模型，find+ 會在下載前徵求你的同意。

### 你的選擇與控制

- 拒絕下載模型，或只使用內建模型、本機提供的模型檔案，讓 find+ 保持離線。
- 選擇 find+ 可以掃描的工作區。
- 開啟或關閉敏感檔案保存。除非你需要永久搜尋這些檔案，否則請保持關閉。
- 清除或重建工作區的全文索引，或刪除工作區的索引目錄。
- 在設定中移除已下載的模型。
- 關閉「使用 find+ 開啟」，以移除目前使用者的檔案瀏覽器整合。

由於專案不持有帳戶資料或應用程式資料的伺服器端副本，因此沒有需要刪除的帳戶，也無需申請匯出伺服器端個人資料。你可以依上文直接檢查和刪除本機資料。對於提交至 GitHub Issues 的內容，可使用 GitHub 的編輯或刪除功能，或聯絡專案維護者。

### 安全性與國際處理

find+ 使用目前使用者權限讀取檔案，不要求系統管理員權限。本機資料依作業系統的檔案權限儲存。如果索引內容屬於敏感資訊，請啟用裝置存取控制和磁碟加密。

find+ 專案不會將應用程式資料傳輸到伺服器。用於模型下載或外部連結的第三方主機可能依其自身政策，在其他司法管轄區處理網路要求。Microsoft Store 版本宣告 `runFullTrust` 受限功能，用於執行本機 OCR、媒體處理和索引。它還宣告 `unvirtualizedResources` 並關閉 HKCU 寫入虛擬化，以便應用程式註冊並清理目前使用者的檔案瀏覽器整合。這些宣告用於支援本聲明所述的本機功能。

### 兒童隱私

find+ 不要求帳戶，也不有意向任何年齡的使用者索取個人資訊。由於應用程式不會向專案傳送個人資料，專案不會透過應用程式有意收集兒童的個人資料。在 GitHub Issues 發文時，未經適當許可，請勿包含兒童的個人資訊。

### Cookie、廣告與追蹤

find+ 是桌面應用程式，不使用瀏覽器 Cookie、Web 信標、像素、廣告識別碼、使用分析或當機報告服務。應用程式不會設定 Cookie 或追蹤技術。

### 本聲明的變更

本聲明由儲存庫中的 `PRIVACY.md` 維護。變更會寫入該檔案並更新生效日期，適用於之後的版本。發布套件中附帶的版本適用於該發布套件。更新後，以 `main` 分支中的 `PRIVACY.md` 為準。

### 聯絡方式

隱私問題可透過公開的專案問題追蹤頁面提交：

https://github.com/charles-ckai/find-plus/issues

問題追蹤頁面中的內容是公開的，請勿包含私人檔案、認證資訊或其他敏感資訊。

## English

### Effective date

2026-12-29

### Overview

find+ is a local desktop search application. It processes only the workspace you select and creates search results, previews, indexes, OCR text, and media analysis on your device. The find+ project does not operate an account service, cloud storage, analytics backend, or advertising service, and it does not receive workspace content from the application.

This statement applies to the find+ desktop application built from this repository, including files distributed in its release packages. Your operating system, browser, Microsoft Store or another distribution service, GitHub, and model-hosting services are separate products governed by their own privacy statements.

### Data processed on this device

find+ processes only the data needed for the features you use. Depending on the features you enable, this data can include:

- Folder and file names, paths, file metadata, and file contents in the workspace you select.
- Search queries, filters, selected result rows, and viewer selections while the application is running.
- Extracted page text, table data, OCR text, subtitles, transcripts, media segments, image and audio fingerprints, and similarity vectors.
- Rendered page images and temporary conversion or analysis files created for previews and recognition.
- Settings such as theme, language, OCR and speech-recognition options, search defaults, and the sensitive-file persistence option.
- Content written to the operating-system clipboard after you invoke a copy action.

The application does not create accounts, ask for credentials, or request your name, email address, contacts, location, or payment information. It does not scan folders that you have not selected.

### How find+ uses data

find+ uses this data on your device only to provide the features you request:

- Scan the selected workspace and show file names, paths, previews, and search results.
- Create, update, search, clear, or rebuild local full-text and vector indexes.
- Extract document text and tables, render pages, run OCR, extract subtitles, transcribe audio, and calculate image or audio similarity.
- Store your language, theme, search defaults, recognition options, and file-browser integration settings.
- Write a selection to the operating-system clipboard when you invoke a copy action.
- Download optional models after you explicitly confirm the download.

### Local storage and retention

The sensitive-file persistence option is off by default. When it is off, find+ does not write the contents of matching files to its persistent index. Matching files include `.env` files, credential and secret files, and common private-key and certificate formats. The application can still read them temporarily in memory when you search the selected workspace.

If you enable persistence for sensitive files, their extracted text can be stored in the local index. find+ lets you clear or rebuild an index. After changing this option, clear or rebuild existing indexes to remove content stored under the earlier setting.

find+ stores local data in the platform configuration and local-data directories:

- Configuration: `find-plus/config.json` in the platform configuration directory.
- Application data: `find-plus/` in the platform local-data directory.
- Workspace indexes: `find-plus/workspaces/<workspace-hash>/`, containing paths, extracted text, page and media data, and local vector indexes.
- Page and media cache: `find-plus/cache/`, containing rendered pages. OCR, transcription, media analysis, and document conversion can also use the operating-system temporary directory; the application removes those temporary files when processing finishes.
- Optional model weights: the configured model directory, by default `find-plus/models/` under the application data directory.
- File-browser integration: menu files and registration data created when "Open with find+" is enabled. On Windows these are stored in `%USERPROFILE%\.find-plus\shell-menu` and current-user registry keys. On macOS they are stored under `~/Library/Services` and `~/Library/Application Support/find+`. On Linux they are stored under `$XDG_DATA_HOME` or `~/.local/share`.

Local data remains on the device until find+ or you remove it. Clearing a workspace index removes searchable documents from the active full-text index. Deleting the workspace's index directory removes all index files in that directory, including vector indexes. Removing a model from Settings deletes the model files managed by the application. Disabling "Open with find+" removes the file-browser integration. You can also delete the configuration file, application data directory, and any remaining file-browser integration state listed above to remove local settings, indexes, caches, downloaded models, and integration state. Deleting those files or uninstalling the application does not delete the original files in your workspace.

find+ does not add application-level encryption to local configuration, indexes, caches, or content copied to the clipboard. Protection depends on your operating-system account permissions, disk encryption, clipboard history or sync settings, and any other features you enable in the operating system.

### Network access and third-party services

The find+ application itself makes network requests only after you explicitly start an optional model download. Model downloads use HTTPS and try these hosts: `huggingface.co`, `hf-mirror.com`, and `hf-mirror.net`. At the start of a download, the application probes those endpoints to choose a reachable route. Each request includes the model URL and standard protocol data needed to complete the download.

Those hosts can see standard network information such as your IP address, request time, HTTP headers, and TLS connection metadata. find+ does not send workspace files, file contents, search queries, OCR results, transcripts, or model inputs to those hosts. Each host processes network data under its own privacy policy.

find+ does not check for updates in the background or send usage statistics. If you activate a hyperlink inside a supported document, find+ asks your default browser or operating system to open the destination. Any network request is then made by that browser or service under its own terms. If you use a bundled or locally supplied model, no model-download request is needed.

### Sharing and disclosure

The find+ project does not sell, rent, or share your personal data for advertising. The application does not upload workspace content to the project, so the project does not hold a server-side copy.

Information leaves your device only when you choose to send it elsewhere, such as when you open an external hyperlink, copy a selection to the system clipboard, download a model, or post to the public GitHub issue tracker. A GitHub issue you submit is visible to GitHub and project maintainers under GitHub's terms and privacy policy. Do not include sensitive workspace content in a public issue.

### AI, OCR, and content recognition

find+ uses local OCR, image and audio similarity models, and optional speech-recognition models to recognize content and produce search results. These models run on your device. Model inputs, outputs, transcripts, feature vectors, and similarity results remain local and are handled under the storage rules in this statement.

find+ does not use your files, queries, or recognition results to train models, create user profiles, or serve advertising. No model inference is performed by a find+ cloud service. If a required optional model is not installed, find+ asks for your consent before downloading it.

### Your choices and controls

- Keep find+ offline by declining model downloads or by using bundled or locally supplied model files.
- Choose which workspace find+ may scan.
- Turn sensitive-file persistence on or off. Keep it off unless you need persistent searching of those files.
- Clear or rebuild a workspace's full-text index, or delete its index directory.
- Remove downloaded models from Settings.
- Disable "Open with find+" to remove the current user's file-browser integration.

Because the project does not hold account data or server-side copies of your application data, there is no account to delete and no server-side personal data to export. You can inspect and delete local data directly as described above. For content you submitted to GitHub Issues, use GitHub's edit or delete controls or contact the project maintainers.

### Security and international processing

find+ reads files with your current user permissions and does not require administrator privileges. Local data is stored using the operating system's file permissions. If indexed content is sensitive, use device access controls and disk encryption.

The find+ project does not transfer application data to a server. Third-party hosts used for model downloads or external links may process network requests in other jurisdictions under their own policies. Microsoft Store packages declare the `runFullTrust` restricted capability for local OCR, media processing, and indexing. They also declare `unvirtualizedResources` and disable HKCU write virtualization so the application can register and remove its current-user file-browser integration cleanly. These declarations support the local functions described in this statement.

### Children's privacy

find+ does not require an account or intentionally ask users of any age for personal information. The project does not knowingly collect personal data from children through the application because the application does not send personal data to the project. When posting to GitHub Issues, do not include personal information about a child without appropriate permission.

### Cookies, advertising, and tracking

find+ is a desktop application and does not use browser cookies, web beacons, pixels, advertising identifiers, usage analytics, or crash-reporting services. The application does not set cookies or tracking technologies.

### Changes to this statement

This statement is maintained in the repository's `PRIVACY.md` file. Changes are published in that file with a new effective date and apply to later releases. The version included with a release package applies to that package. After an update, the version in the `main` branch is authoritative.

### Contact

For privacy questions, use the public project issue tracker:

https://github.com/charles-ckai/find-plus/issues

Posts to the issue tracker are public, so do not include private files, credentials, or other sensitive information.

## Español

### Fecha de entrada en vigor

2026-12-29

### Resumen

find+ es una aplicación de escritorio de búsqueda local. Solo procesa el espacio de trabajo que seleccionas y genera resultados de búsqueda, vistas previas, índices, texto OCR y análisis multimedia en tu dispositivo. El proyecto find+ no opera servicios de cuentas, almacenamiento en la nube, análisis de uso ni publicidad, y no recibe contenido de tus espacios de trabajo desde la aplicación.

Esta declaración se aplica a la aplicación de escritorio find+ compilada a partir de este repositorio, incluidos los archivos distribuidos en sus paquetes de publicación. Los sistemas operativos, navegadores, Microsoft Store u otro servicio de distribución, GitHub y servicios de alojamiento de modelos son productos independientes y se rigen por sus propios avisos de privacidad.

### Datos procesados en este dispositivo

find+ solo procesa los datos necesarios para las funciones que utilizas. Según las funciones que actives, estos datos pueden incluir:

- Nombres de carpetas y archivos, rutas, metadatos y contenido de los archivos del espacio de trabajo que seleccionas.
- Consultas de búsqueda, filtros, filas de resultados seleccionadas y selecciones del visor mientras la aplicación está en ejecución.
- Texto extraído de páginas, datos de tablas, texto OCR, subtítulos, transcripciones, segmentos multimedia, huellas de imágenes y audio, y vectores de similitud.
- Imágenes renderizadas de páginas y archivos temporales de conversión o análisis creados para vistas previas y reconocimiento.
- Ajustes como tema, idioma, opciones de OCR y reconocimiento de voz, valores predeterminados de búsqueda y la opción de conservar archivos sensibles.
- Contenido que se escribe en el portapapeles del sistema operativo después de ejecutar una acción de copia.

La aplicación no crea cuentas, no solicita credenciales y no pide tu nombre, dirección de correo electrónico, contactos, ubicación ni información de pago. No examina carpetas que no hayas seleccionado.

### Cómo utiliza find+ los datos

find+ utiliza estos datos en tu dispositivo únicamente para prestar las funciones que solicitas:

- Examinar el espacio de trabajo seleccionado y mostrar nombres de archivos, rutas, vistas previas y resultados de búsqueda.
- Crear, actualizar, buscar, borrar o reconstruir índices locales de texto completo y vectoriales.
- Extraer texto y tablas de documentos, renderizar páginas, ejecutar OCR, extraer subtítulos, transcribir audio y calcular la similitud de imágenes o audio.
- Guardar tu idioma, tema, valores predeterminados de búsqueda, opciones de reconocimiento e integración con el explorador de archivos.
- Escribir una selección en el portapapeles del sistema operativo cuando ejecutas una acción de copia.
- Descargar modelos opcionales después de que confirmes explícitamente la descarga.

### Almacenamiento local y conservación

La opción para conservar el contenido de archivos sensibles está desactivada de forma predeterminada. Cuando está desactivada, find+ no escribe en el índice persistente el contenido de los archivos que coincidan con esa política. Esos archivos incluyen archivos `.env`, credenciales y secretos, y formatos comunes de claves privadas o certificados. La aplicación aún puede leerlos temporalmente en memoria al buscar en el espacio de trabajo seleccionado.

Si activas esta opción, el texto extraído puede guardarse en el índice local. find+ te permite borrar o reconstruir un índice. Después de cambiar esta opción, borra o reconstruye los índices existentes para eliminar el contenido guardado con la configuración anterior.

find+ guarda datos locales en los directorios de configuración y datos locales de la plataforma:

- Configuración: `find-plus/config.json` en el directorio de configuración de la plataforma.
- Datos de la aplicación: `find-plus/` en el directorio de datos locales de la plataforma.
- Índices del espacio de trabajo: `find-plus/workspaces/<workspace-hash>/`, que contienen rutas, texto extraído, datos de páginas y archivos multimedia e índices vectoriales locales.
- Caché de páginas y medios: `find-plus/cache/`, que contiene las páginas renderizadas. El OCR, la transcripción, el análisis multimedia y la conversión de documentos también pueden usar el directorio temporal del sistema operativo; la aplicación elimina esos archivos temporales cuando termina el procesamiento.
- Pesos de modelos opcionales: el directorio de modelos configurado, por defecto `find-plus/models/` dentro del directorio de datos de la aplicación.
- Integración con el explorador de archivos: archivos de menú y datos de registro creados al activar «Abrir con find+». En Windows se guardan en `%USERPROFILE%\.find-plus\shell-menu` y en claves del Registro del usuario actual. En macOS se guardan en `~/Library/Services` y `~/Library/Application Support/find+`. En Linux se guardan en `$XDG_DATA_HOME` o `~/.local/share`.

Los datos locales permanecen en tu dispositivo hasta que find+ o tú los eliminéis. Borrar el índice de un espacio de trabajo elimina los documentos buscables del índice de texto completo activo. Eliminar el directorio de índice de un espacio de trabajo borra todos los archivos de índice de ese directorio, incluidos los índices vectoriales. Quitar un modelo desde Ajustes elimina los archivos del modelo gestionados por la aplicación. Desactivar «Abrir con find+» elimina la integración con el explorador de archivos. También puedes eliminar el archivo de configuración, el directorio de datos de la aplicación y los datos de integración restantes indicados arriba para borrar ajustes locales, índices, cachés, modelos descargados y el estado de la integración. Eliminar esos archivos o desinstalar la aplicación no elimina los archivos de origen de tu espacio de trabajo.

find+ no añade cifrado propio a su configuración local, índices, cachés ni al contenido copiado al portapapeles. Su protección depende de los permisos de tu cuenta del sistema operativo, del cifrado del disco, de la configuración del historial o la sincronización del portapapeles y de otras funciones que actives en el sistema operativo.

### Acceso a la red y servicios de terceros

La aplicación find+ solo realiza solicitudes de red cuando inicias explícitamente la descarga de un modelo opcional. Las descargas usan HTTPS y prueban estos hosts: `huggingface.co`, `hf-mirror.com` y `hf-mirror.net`. Al comenzar una descarga, la aplicación sondea esos puntos de conexión para elegir una ruta disponible. Cada solicitud incluye la URL del modelo y los datos de protocolo estándar necesarios para completar la descarga.

Esos hosts pueden ver información estándar de red, como tu dirección IP, la hora de la solicitud, las cabeceras HTTP y los metadatos de la conexión TLS. find+ no envía a esos hosts archivos del espacio de trabajo, contenido de archivos, consultas de búsqueda, resultados OCR, transcripciones ni entradas de modelos. Cada host procesa los datos de red según su propia política de privacidad.

find+ no busca actualizaciones en segundo plano ni envía estadísticas de uso. Si activas un hipervínculo dentro de un documento compatible, find+ pide al navegador predeterminado o al sistema operativo que abra el destino. Cualquier solicitud de red posterior la realiza ese navegador o servicio según sus propias condiciones. Si usas un modelo incluido o suministrado localmente, no se necesita ninguna solicitud de descarga de modelos.

### Uso compartido y divulgación

El proyecto find+ no vende, alquila ni comparte tus datos personales con fines publicitarios. La aplicación no carga contenido de tus espacios de trabajo al proyecto, por lo que el proyecto no conserva ninguna copia en servidores.

La información solo sale de tu dispositivo cuando eliges enviarla a otro lugar, por ejemplo al abrir un hipervínculo externo, copiar una selección al portapapeles, descargar un modelo o publicar en el sistema público de incidencias de GitHub. Lo que envías a GitHub Issues puede verlo GitHub y los mantenedores del proyecto conforme a las condiciones y la política de privacidad de GitHub. No incluyas contenido sensible del espacio de trabajo en una incidencia pública.

### IA, OCR y reconocimiento de contenido

find+ usa OCR local, modelos de similitud de imágenes y audio y modelos opcionales de reconocimiento de voz para reconocer contenido y generar resultados de búsqueda. Estos modelos se ejecutan en tu dispositivo. Las entradas y salidas de los modelos, transcripciones, vectores de características y resultados de similitud permanecen locales y se rigen por las reglas de almacenamiento de esta declaración.

find+ no usa tus archivos, consultas ni resultados de reconocimiento para entrenar modelos, crear perfiles de usuario ni para publicidad. No se realiza ninguna inferencia de modelos mediante un servicio en la nube de find+. Si falta un modelo opcional necesario, find+ pide permiso antes de descargarlo.

### Tus opciones y controles

- Mantén find+ sin conexión rechazando las descargas de modelos o usando archivos de modelos incluidos o suministrados localmente.
- Elige qué espacio de trabajo puede examinar find+.
- Activa o desactiva la conservación de archivos sensibles. Déjala desactivada salvo que necesites buscar de forma persistente en esos archivos.
- Borra o reconstruye el índice de texto completo de un espacio de trabajo, o elimina su directorio de índice.
- Quita los modelos descargados desde Ajustes.
- Desactiva «Abrir con find+» para eliminar la integración del explorador de archivos del usuario actual.

Como el proyecto no mantiene cuentas ni copias en servidores de tus datos de la aplicación, no hay ninguna cuenta que eliminar ni datos personales en servidores que exportar. Puedes revisar y eliminar los datos locales directamente como se describe arriba. Para el contenido publicado en GitHub Issues, usa los controles de edición o eliminación de GitHub o contacta con los mantenedores del proyecto.

### Seguridad y procesamiento internacional

find+ lee archivos con los permisos de tu usuario actual y no requiere privilegios de administrador. Los datos locales se guardan con los permisos de archivos del sistema operativo. Si tu contenido indexado es sensible, utiliza controles de acceso del dispositivo y cifrado de disco.

El proyecto find+ no transfiere datos de la aplicación a un servidor. Los hosts de terceros usados para descargas de modelos o enlaces externos pueden procesar solicitudes de red en otras jurisdicciones conforme a sus propias políticas. Los paquetes de Microsoft Store declaran la funcionalidad restringida `runFullTrust` para OCR, procesamiento multimedia e indexación local. También declaran `unvirtualizedResources` y desactivan la virtualización de escritura de HKCU para que la aplicación pueda registrar y quitar limpiamente su integración con el explorador de archivos del usuario actual. Estas declaraciones respaldan las funciones locales descritas en esta declaración.

### Privacidad de menores

find+ no requiere una cuenta ni solicita intencionadamente información personal a usuarios de ninguna edad. El proyecto no recopila intencionadamente datos personales de menores a través de la aplicación porque la aplicación no envía datos personales al proyecto. Al publicar en GitHub Issues, no incluyas información personal sobre un menor sin el permiso correspondiente.

### Cookies, publicidad y seguimiento

find+ es una aplicación de escritorio y no utiliza cookies del navegador, balizas web, píxeles, identificadores publicitarios, análisis de uso ni servicios de informes de fallos. La aplicación no establece cookies ni tecnologías de seguimiento.

### Cambios en esta declaración

Esta declaración se mantiene en el archivo `PRIVACY.md` del repositorio. Los cambios se publican en ese archivo con una nueva fecha de entrada en vigor y se aplican a versiones posteriores. La versión incluida en un paquete de publicación es la que se aplica a ese paquete. Tras una actualización, prevalece la versión de `PRIVACY.md` de la rama `main`.

### Contacto

Para preguntas de privacidad, utiliza el sistema público de incidencias del proyecto:

https://github.com/charles-ckai/find-plus/issues

Las publicaciones en el sistema de incidencias son públicas, así que no incluyas archivos privados, credenciales ni otra información sensible.

## 日本語

### 発効日

2026-12-29

### 概要

find+ はデバイス上で動作するデスクトップ検索アプリケーションです。選択したワークスペースのみを処理し、検索結果、プレビュー、インデックス、OCR テキスト、メディア分析結果をこのデバイス上で生成します。find+ プロジェクトは、アカウント サービス、クラウド ストレージ、分析バックエンド、広告サービスを運営しておらず、アプリからワークスペースの内容を受け取ることもありません。

本ステートメントは、このリポジトリからビルドされた find+ デスクトップ アプリケーションに適用されます。リリース パッケージに含まれるファイルも対象です。オペレーティング システム、ブラウザー、Microsoft Store などの配布サービス、GitHub、モデル ホスティング サービスは独立した製品であり、それぞれのプライバシー ステートメントに従います。

### このデバイスで処理されるデータ

find+ は、使用する機能に必要なデータのみを処理します。有効にする機能に応じて、次のデータが含まれる場合があります。

- 選択したワークスペース内のフォルダー名とファイル名、パス、ファイル メタデータ、ファイルの内容。
- アプリの実行中の検索クエリ、フィルター、選択した結果行、ビューアーの選択範囲。
- 抽出されたページ テキスト、表データ、OCR テキスト、字幕、文字起こし、メディア セグメント、画像と音声のフィンガープリント、類似度ベクトル。
- プレビューと認識のために作成されるページのレンダリング画像、一時的な変換ファイルと分析ファイル。
- テーマ、言語、OCR と音声認識の設定、検索の既定値、機密ファイルの保存設定などの設定。
- コピー操作を実行した後にオペレーティング システムのクリップボードへ書き込まれる内容。

アプリはアカウントを作成せず、認証情報を要求せず、氏名、メール アドレス、連絡先、位置情報、支払い情報も求めません。選択していないフォルダーをスキャンすることはありません。

### find+ によるデータの使用

find+ は、要求した機能を提供するため、これらのデータをデバイス上でのみ使用します。

- 選択したワークスペースをスキャンし、ファイル名、パス、プレビュー、検索結果を表示する。
- ローカルの全文インデックスとベクター インデックスを作成、更新、検索、クリア、再構築する。
- ドキュメントのテキストと表を抽出してページをレンダリングし、OCR を実行して字幕を抽出し、音声を文字起こしして画像または音声の類似度を計算する。
- 言語、テーマ、検索の既定値、認識オプション、ファイル ブラウザーの統合設定を保存する。
- ユーザーがコピー操作を実行したときに、選択範囲をオペレーティング システムのクリップボードへ書き込む。
- ユーザーがダウンロードを明示的に確認した後に、オプションのモデルをダウンロードする。

### ローカル ストレージと保持

機密ファイルの内容を保存するオプションは既定でオフです。オフの場合、find+ は対象となるファイルの内容を永続インデックスに書き込みません。対象には `.env` ファイル、認証情報とシークレット、一般的な秘密鍵と証明書形式が含まれます。アプリは、選択したワークスペースを検索するときに、これらの内容をメモリ内で一時的に読み取る場合があります。

オプションを有効にすると、抽出されたテキストがローカル インデックスに保存される場合があります。find+ ではインデックスの削除または再構築ができます。この設定を変更した後は、以前の設定で保存された内容を削除するために、既存のインデックスを削除または再構築してください。

find+ は、プラットフォームの構成ディレクトリとローカル データ ディレクトリにローカル データを保存します。

- 設定: プラットフォームの構成ディレクトリにある `find-plus/config.json`。
- アプリケーション データ: プラットフォームのローカル データ ディレクトリにある `find-plus/`。
- ワークスペース インデックス: `find-plus/workspaces/<workspace-hash>/`。パス、抽出テキスト、ページとメディアのデータ、ローカル ベクター インデックスが含まれます。
- ページとメディアのキャッシュ: `find-plus/cache/`。レンダリングされたページが含まれます。OCR、文字起こし、メディア分析、ドキュメント変換では、オペレーティング システムの一時ディレクトリも使用される場合があります。アプリは処理完了後にこれらの一時ファイルを削除します。
- オプションのモデル ウェイト: 構成されたモデル ディレクトリ。既定ではアプリケーション データ ディレクトリの下の `find-plus/models/` です。
- ファイル ブラウザーの統合: 「find+ で開く」を有効にすると作成されるメニュー ファイルと登録データ。Windows では `%USERPROFILE%\.find-plus\shell-menu` と現在のユーザーのレジストリ キー、macOS では `~/Library/Services` と `~/Library/Application Support/find+`、Linux では `$XDG_DATA_HOME` または `~/.local/share` に保存されます。

ローカル データは、find+ またはユーザーが削除するまでデバイスに保持されます。ワークスペース インデックスをクリアすると、アクティブな全文インデックスから検索可能なドキュメントが削除されます。ワークスペースのインデックス ディレクトリを削除すると、ベクター インデックスを含むそのディレクトリ内のすべてのインデックス ファイルが削除されます。設定からモデルを削除すると、アプリが管理するモデル ファイルが削除されます。「find+ で開く」を無効にすると、ファイル ブラウザーの統合が削除されます。構成ファイル、アプリケーション データ ディレクトリ、および上記の残っているファイル ブラウザー統合データを削除して、ローカル設定、インデックス、キャッシュ、ダウンロード済みモデル、統合状態を削除することもできます。これらのファイルの削除やアプリのアンインストールによって、ワークスペース内の元のファイルは削除されません。

find+ は、ローカル設定、インデックス、キャッシュ、クリップボードへコピーされた内容にアプリ レベルの暗号化を追加しません。保護は、オペレーティング システムのアカウント権限、ディスク暗号化、クリップボードの履歴または同期設定、およびオペレーティング システムで有効にしたその他の機能によって異なります。

### ネットワーク アクセスと第三者サービス

find+ アプリ自体がネットワーク リクエストを行うのは、ユーザーがオプションのモデルのダウンロードを明示的に開始したときだけです。モデルのダウンロードは HTTPS を使用し、`huggingface.co`、`hf-mirror.com`、`hf-mirror.net` に接続を試みます。ダウンロードの開始時に、使用可能なルートを選択するため、これらのエンドポイントをプローブします。各リクエストには、モデルの URL とダウンロード完了に必要な標準プロトコル データが含まれます。

これらのホストは、IP アドレス、リクエスト時刻、HTTP ヘッダー、TLS 接続のメタデータなど、標準的なネットワーク情報を確認できます。find+ は、ワークスペースのファイル、ファイルの内容、検索クエリ、OCR の結果、文字起こし、モデルへの入力データをこれらのホストへ送信しません。各ホストは、独自のプライバシー ポリシーに従ってネットワーク データを処理します。

find+ はバックグラウンドで更新を確認せず、利用統計も送信しません。サポート対象のドキュメント内のハイパーリンクを開くと、find+ は既定のブラウザーまたはオペレーティング システムにリンク先を開くよう要求します。その後のネットワーク リクエストは、そのブラウザーまたはサービスが独自の条件に従って実行します。同梱モデルまたはローカルで指定したモデルを使用する場合、モデルのダウンロード リクエストは発生しません。

### 共有と開示

find+ プロジェクトは、ユーザーの個人データを販売、貸与、または広告目的で共有しません。アプリはワークスペースの内容をプロジェクトへアップロードしないため、プロジェクトはサーバー側のコピーを保持しません。

情報がデバイス外へ出るのは、ユーザーが外部ハイパーリンクを開く、選択内容をシステム クリップボードへコピーする、モデルをダウンロードする、公開 GitHub Issue へ投稿するなど、自ら送信先へ送る場合だけです。GitHub Issue へ投稿した内容は、GitHub の規約とプライバシー ポリシーに従って GitHub とプロジェクトのメンテナーが閲覧できます。公開 Issue に機密ワークスペースの内容を含めないでください。

### AI、OCR、コンテンツ認識

find+ は、ローカル OCR、画像と音声の類似度モデル、オプションの音声認識モデルを使用してコンテンツを認識し、検索結果を生成します。これらのモデルはデバイス上で実行されます。モデルへの入力、出力、文字起こし、特徴ベクトル、類似度の結果はローカルに保持され、本ステートメントの保存ルールに従って処理されます。

find+ は、ユーザーのファイル、クエリ、認識結果をモデルのトレーニング、ユーザー プロファイルの作成、広告に使用しません。find+ のクラウド サービスでモデル推論を行うことはありません。必要なオプション モデルがインストールされていない場合、find+ はダウンロード前に確認します。

### 選択と管理

- モデルのダウンロードを拒否するか、同梱またはローカルで提供されたモデル ファイルのみを使用して、find+ をオフラインのまま使用する。
- find+ がスキャンするワークスペースを選択する。
- 機密ファイルの保存をオンまたはオフにする。これらのファイルを永続的に検索する必要がない場合はオフのままにしてください。
- ワークスペースの全文インデックスをクリアまたは再構築するか、ワークスペースのインデックス ディレクトリを削除する。
- ダウンロードしたモデルを設定から削除する。
- 「find+ で開く」を無効にして、現在のユーザーのファイル ブラウザー統合を削除する。

プロジェクトはアカウント データやアプリケーション データのサーバー側コピーを保持していないため、削除するアカウントはなく、サーバー側の個人データのエクスポートを申請する必要もありません。上記の手順でローカル データを直接確認および削除できます。GitHub Issues へ投稿した内容については、GitHub の編集機能や削除機能を使用するか、プロジェクトのメンテナーへお問い合わせください。

### セキュリティと国際的な処理

find+ は現在のユーザー権限でファイルを読み取り、管理者権限を必要としません。ローカル データはオペレーティング システムのファイル権限で保存されます。インデックス作成対象の内容が機密である場合は、デバイスのアクセス制御とディスク暗号化を使用してください。

find+ プロジェクトはアプリケーション データをサーバーへ転送しません。モデルのダウンロードや外部リンクに使用される第三者のホストは、独自のポリシーに従って別の法域でネットワーク リクエストを処理する場合があります。Microsoft Store パッケージは、ローカル OCR、メディア処理、インデックス作成のために制限付き機能 `runFullTrust` を宣言します。また、現在のユーザーのファイル ブラウザー統合を適切に登録および削除できるように、`unvirtualizedResources` を宣言し、HKCU の書き込み仮想化を無効にします。これらの宣言は、本ステートメントで説明するローカル機能をサポートします。

### 子どものプライバシー

find+ はアカウントを必要とせず、年齢を問わずユーザーに個人情報を求めることを意図していません。アプリはプロジェクトへ個人データを送信しないため、プロジェクトがアプリを通じて子どもの個人データを意図的に収集することはありません。GitHub Issues へ投稿する際は、適切な許可なく子どもの個人情報を含めないでください。

### Cookie、広告、追跡

find+ はデスクトップ アプリケーションであり、ブラウザー Cookie、Web ビーコン、ピクセル、広告 ID、利用状況分析、クラッシュ レポート サービスを使用しません。アプリによって Cookie や追跡技術が設定されることはありません。

### 本ステートメントの変更

本ステートメントは、リポジトリの `PRIVACY.md` ファイルで管理されます。変更はそのファイルに新しい発効日とともに掲載され、以降のリリースに適用されます。リリース パッケージに同梱されたバージョンは、そのパッケージに適用されます。更新後は、`main` ブランチの `PRIVACY.md` を正とします。

### お問い合わせ

プライバシーに関するご質問は、公開されているプロジェクトの Issue トラッカーからお送りください。

https://github.com/charles-ckai/find-plus/issues

Issue トラッカーへの投稿は公開されます。個人ファイル、認証情報、その他の機密情報を含めないでください。
