# uTools Lite 0.2.8 原生版

Windows x64。程序使用 Rust、egui、Win32、Windows OCR 和系统 SQLite，运行时不需要 Electron、Node.js、WebView2 或本地 Rust 工具链。窗口使用 OpenGL。若显卡驱动不提供相应支持，窗口可能无法初始化。

## 首次运行

请先退出旧版，包括托盘中的实例。运行 release 下的 uTools Lite Setup 0.2.8.exe，当前用户安装路径为 %LOCALAPPDATA%\Programs\uTools Lite。更新时已识别的旧版目录会被保留为旁边的 uTools Lite.backup-*。安装程序会更新桌面与开始菜单快捷方式，沿用原来的开机启动选择。卸载时保留数据目录。

默认 Alt + Space，冲突时尝试 Ctrl + Shift + Space。Esc 从工具返回首页，再按一次最小化。点击右上角齿轮可以更改快捷键、外观、开机启动和常用工具。可从设置或托盘退出。工具页点击“独立窗口”可将其分离，同时打开其他工具。再次选择已分离的工具会聚焦原窗口。

首次运行在 %APPDATA%\uTools Native\data 创建独立数据库。如果此目录没有 utools-lite.db，会在 %APPDATA%\uTools Lite\data 和 %APPDATA%\utools-lite\data 中选取修改时间最近的旧版同名数据库，复制后检查完整性。原文件不修改。新旧版本此后分别保存，互不同步。若有多个旧库，请先确认需要的库及备份。旧版自定义数据目录和早期独立 JSON 文件不自动导入。

## 首页与工具

- 搜索应用名、快捷方式、商店应用和本地文件。右键结果定位，输入算式回车复制。Everything SDK 通过独立子进程查询，失败时才启动本地文件名扫描（上限 60 万项）。
- 待办支持多行新增、日期筛选、计划日期、备注、完成、删除和一步撤销。输入“待办 买牛奶”可以快速新增。
- 金额支持中文大写、人民币前缀和千分位。稿纸按行计算。时间转换支持秒、毫秒和本地日期时间。
- JSON 支持 2 或 4 空格、压缩、字符串转义与反转义、校验、重复键提示和一步撤销。Ctrl + Enter 格式化。离开页面清除内容。
- 笔记保存 Markdown 原文，支持编辑、富文本预览、目录跳转、全文搜索、Ctrl + B 加粗、Ctrl + I 斜体、Ctrl + S 保存。切换或退出自动保存，可恢复上一版。
- OCR 可通过选图、拖图、剪贴板、系统截图或 EXE 文件参数启动。需对应 Windows OCR 语言包。截图会等待最多 30 秒并读取下一张剪贴板位图，期间请勿复制其他图片。识别结果可以编辑后复制，请核对数字和标点。
- 密码本沿用旧版 scrypt 和 AES-256-GCM 格式，支持网站与服务器、生成密码、加密备份和恢复。恢复会替换全部记录，保留当前主密码。导出到数据目录。离开页面后锁定。复制凭据后会尝试在 30 秒后清除仍相同的剪贴板文本，退出应用后该计时会停止。
- 软件管理调用系统 WinGet。查询列表、详情、安装、更新和卸载需要本机可用的 winget.exe。变更软件前会显示确认，任务在当前进程内排队。为避免多架构误操作，.NET 包请通过 Windows 设置管理。

## 迁移边界

十个内置工具均为原生 Rust 界面。数据库复制保留旧插件的数据，运行时不加载第三方 JS 插件。搜索排序与旧版存在差异，软件管理对不同 WinGet 语言和列宽的兼容仍需验证。请保留旧版和数据备份。

## 构建与验证

在仓库根目录使用 PowerShell 7。环境需要 Windows x64 Rust 工具链。此工作区 local.ps1 优先选用 .tools 下的隔离工具链，其他机器通过 PATH 调用 Cargo。使用 GNU 目标时需具备 MinGW 汇编和链接工具。构建 Everything SDK 及 zstd 需要 C 编译器；此工作区使用 LLVM-MinGW。

```powershell
pwsh -File native/local.ps1 build --release --locked
pwsh -File native/local.ps1 test --release --locked
pwsh -File native/verify-vault.ps1
pwsh -File native/smoke.ps1 -All
pwsh -File native/smoke.ps1 -Verify
pwsh -File native/smoke.ps1 -Notes
pwsh -File native/smoke.ps1 -Image tmp-ocr-test.png
pwsh -File native/package.ps1 -Stage
pwsh -File native/package.ps1
```

打包脚本使用本机 electron-builder 缓存中的 NSIS、nsProcess、rcedit 和原项目的 ICO。Stage 模式只在隔离目录验证覆盖、启动和卸载，不写入正式安装项。无参数时生成未签名的正式安装包。

本机产物位于 native\target\x86_64-pc-windows-gnu\release\utools-native.exe。其他工具链使用默认 target\release。verify-vault.ps1 仅在测试中使用旧版 Node 依赖，验证密码库双向互读、独立数据库复制和旧库不变。smoke.ps1 使用 ui-smoke 功能编译测试版，在隔离目录创建数据并向测试窗口传递固定输入，截图保存于 native\target\screens，供目视复核。测试时关闭托盘、商店和磁盘扫描。-Search 另启用真实 Everything SDK 和独立的正文样本目录。测试完成后重新执行不带 ui-smoke 的 release 构建再分发。

## 中英翻译

首页搜索「翻译」「fy」或「翻译 hello」可打开双栏翻译。粘贴并翻译会读取一次剪贴板文字并立即提交。普通输入或 Ctrl+V 后按 Ctrl+Enter 提交。自动模式遇到汉字时译成英语，否则译成简体中文，混合文本可手动指定方向。反向翻译会把当前译文作为原文再提交。

使用 WinHTTP 通过 HTTPS 请求 MyMemory，原文会出现在请求的查询参数中，请勿提交敏感信息。免费服务受网络、配额和词义歧义影响。每次最多 4800 UTF-8 字节、24 个分段，按段请求。程序不写入翻译历史。

## 文件与正文检索

普通输入合并应用、文件名和所选目录中的正文。可用「合同 pdf」「本周修改」「ext:java」「内容:付款方式」「图片:发票」，或用「everything:」前缀直接传入 Everything 表达式。SDK 取前 200 条，界面每页增加 20 条，文件名精确匹配和本次运行中打开过的结果优先。SDK 等待超过 1.8 秒会结束独立查询进程并回退。直接传给 Everything 的 content: 可能很慢。

设置 → 全文检索，添加或移除本地目录。只建议索引可信文件夹。Tantivy 使用单字、双字索引和原文复核，内存中保存文本及片段；重启或手动刷新时更新。支持 UTF-8、带 BOM 的 UTF-16、GB18030，常用文本、部分源码、PDF 文字层和 DOCX 主体。图片 OCR 单独开启。扫描跳过隐藏、重解析、系统目录及部分敏感名称，不能保证识别所有敏感文档。单文件上限 8 MiB，每份最多提取前 512 KiB，总计约 64 MiB 或 1 万份文档。前 5 万个中文文件和目录名支持拼音及首字母。内容候选取前 400 条进行精确复核，最多返回 200 条。
