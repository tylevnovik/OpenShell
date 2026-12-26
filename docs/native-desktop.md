# OpenShell 原生工作台

适用于 **Windows x64 · 0.1.0-alpha.2**。窗口、文件列表、预览和命令面板由 Rust 与 [GPUI Liquid Glass](https://github.com/tylevnovik/gpui-liquid-glass) 绘制。命令引擎随包提供。使用便携版无需安装 SDK。

![工作台左侧的常用位置、中间的文件列表、右侧的目录统计与底部命令行](screenshots/native-workspace.png)

## 第一次使用

1. 完整解压 `openshell-0.1.0-alpha.2-win-x64.zip`，双击 `openshell-gui.exe`。把 `openshell-cli.exe` 留在同一目录。原生窗口从这里启动命令引擎。
2. 按 **Ctrl+O** 选目录。也可以按 **Ctrl+L** 粘贴路径。输入目录会进入目录，输入普通文件会定位到父目录并选中它，输入 ZIP 会浏览包内内容。粘贴脚本路径不会运行脚本。
3. 按 **Ctrl+F** 输入文件名的一部分，按 Enter 选中首项。筛选只作用于当前列表。需要找下层文件时按 **Ctrl+Shift+F**，搜索结果会显示所在目录。按 **Alt+↑** 退出搜索。
4. 按空格查看内容，再按一次返回。**Ctrl+2** 切到网格，**Ctrl+1** 回列表。单击列标题可切换排序方向。窗口够宽时，右侧自动显示文件信息，**Alt+P** 控制详情栏。
5. 按 **Ctrl+K** 输入你想做的事。文件操作随选择变化。选中命令名后先填入底部命令行，确认参数并按 Enter 才执行。

| 网格与文本预览 | 筛选后的图片详情 |
| --- | --- |
| ![本地图片的缩略图和 Markdown 文件预览](screenshots/native-grid.png) | ![海岸线图片尺寸和预览](screenshots/native-image.png) |

## 用两栏整理文件

按 **F6** 分出第二栏。点击要操作的窗格或按 **Ctrl+F6** 切换。当前窗格用强调色描边。地址、筛选、选择、历史和排序跟随窗格。目标目录可以来自收藏、最近位置或地址栏。

![深色双栏，左侧为原目录，右侧为数据分析目录](screenshots/native-dark-split.png)

- 按住 Ctrl 单击可增减选择，Shift 可选连续范围。把选中内容拖到另一栏或目录上会复制，按住 Shift 拖动会请求移动，移动前需要确认。也可从资源管理器拖入文件。
- 用 **Ctrl+Shift+Y** 复制到指定目录，**Ctrl+Shift+M** 移动到指定目录。双栏时会预填另一栏路径。遇到同名目标会停止，已经完成的项目可逐项撤销。
- 右键选中项可压缩为新 ZIP。右键本地 ZIP 可以解压到新目录。双击 ZIP 可先查看内容，再选择要复制到本地的项目。
- **Ctrl+J** 查看任务。支持暂停的传输在任务面板里按空格暂停或继续，**Ctrl+Break** 请求停止。取消在读写检查点生效。看到错误时先检查任务详情和目标目录，再决定是否重试。
- **Delete** 经确认后移入 OpenShell 自己的回收站。按 **Ctrl+Z** 撤销，**Ctrl+Y** 重做。按 **Ctrl+Shift+R** 按原位置和时间选择旧记录，Enter 打开还原确认。每页 40 条，用 Page Up / Page Down 翻页。若原位置已有同名文件，先移走或改名再重试。
- **Shift+Delete 永久删除，无法撤销。** 命令行输入的写操作同样会真实生效。当前版本为 alpha，重要文件请另行备份。

## 位置与命令

**Ctrl+G** 打开更多位置。可进入已保存的 SFTP 连接、注册表、环境变量、会话变量和函数。地址栏接受 `fs::C:/工作区`、`zip::C:/资料/演示.zip`、`env::/`、`reg::HKCU` 和 `sftp::user@host:22/` 等路径。SFTP 需要命令引擎已有的连接配置。地址里只填账号、主机和端口，避免把密码写入路径历史。图形界面的写入目标限本地文件系统。

用 **Ctrl+K** 查找 `Get-Date`，选择后补上 `-Format yyyy`，按 Enter 查看当前年份。命令栏中 Tab 补全，Shift+Tab 反向切换，上下键回看本窗口输入。可以逐行尝试下面的命令。

```text
Get-ChildItem
Write-Output '观测记录 A, B'
#lang ps1
Get-Date -Format yyyy
#lang osh
```

命令使用当前窗格的位置。每个窗口共用一个独立的命令进程，切换标签会保留变量和语言模式。命令栏适用于单行命令。需要交互输入或完整终端的程序请在独立的 `openshell-cli.exe` 中运行。连接异常时按 F5 重连，未完成的操作不会自动重放，进程内变量需要重新设置。

| 命令面板 | 外观与工作区设置 |
| --- | --- |
| ![选中 Get-Date 后会先填入命令行](screenshots/native-palette.png) | ![中文、英文、主题、材质、动效与会话开关](screenshots/native-settings.png) |

## 常用快捷键

| 操作 | 按键 |
| --- | --- |
| 新建、关闭、切换标签 | Ctrl+T、Ctrl+W、Ctrl+Tab 或 Ctrl+Shift+Tab |
| 新窗口、在新标签打开目录 | Ctrl+N、Ctrl+Enter |
| 后退、前进、上一级、刷新 | Alt+←、Alt+→、Alt+↑、F5 |
| 收藏当前位置、折叠侧栏、显示隐藏项 | Ctrl+D、Ctrl+B、Ctrl+H |
| 新文件夹、新文件、重命名 | Ctrl+Shift+N、Ctrl+Alt+N、F2 |
| 复制、剪切、粘贴、复制路径 | Ctrl+C、Ctrl+X、Ctrl+V、Ctrl+Shift+C |
| 全选、反选、取消 | Ctrl+A、Ctrl+I、Esc |
| 文件属性、快速预览 | Alt+Enter、空格 |
| 命令面板、展开或收起命令行 | Ctrl+K 或 Ctrl+Shift+P、Ctrl+反引号 |
| 设置、快捷键帮助 | Ctrl+,、F1 |

![720 × 470 逻辑像素的双栏窗口，侧栏自动折叠为图标](screenshots/native-minimum.png)

## 保存布局

在 PowerShell 里进入解压目录，按需选择一种启动方式。

```powershell
.\openshell-gui.exe --session work "D:\Projects"
.\openshell-gui.exe --temporary --dark --english
.\openshell-gui.exe --session notes --light --solid --chinese
```

- 默认布局在 `%USERPROFILE%\.openshell\desktop\default.json`。启动前设置 `OPENSHELL_HOME` 可更换数据根目录。首次打开同名会话会尝试导入旧版 `sessions\<名称>.json` 的窗格和位置，保留原文件。
- 开启恢复后，指定目录会激活已有窗格或新建标签。同一布局只有一个窗口写入。需要分别保存时使用不同的 `--session` 名称。Ctrl+N 会打开临时窗口。
- `--temporary` 仅禁止保存窗口布局，文件操作、收藏和操作日志仍会生效。关闭“启动时恢复上次会话”后，下次从主页或指定位置开始。
- 设置支持简体中文与英文、系统或指定主题、玻璃、云母、纯色和减少动效。最终材质受 Windows 透明度和图形能力影响，可用 `--solid` 手动切换。

## 读取范围

本地单目录最多显示 100,000 项，递归名称搜索最多返回 2,000 项，文件名和路径有独立的内存限制。跳过的条目和截断状态显示在窗格底部。搜索不递归穿过目录链接。自动监听限当前标签的本地目录，搜索结果可按 F5 更新。

自动文字预览最多读取 128 KiB 和 1,000 行。本地图片预览限制为 64 MiB 输入、约 3,355 万像素，网格缩略图限制更小。固定本地磁盘上的可见图片按需解码，链接、离线占位文件和虚拟位置不自动生成缩略图。无法解码的项目保留文件类型图标。

## 开发与复验

Windows x64 需要 .NET SDK 10 或 11、运行测试所需的 .NET 8、rustup、Visual Studio C++ 桌面组件和包含 `fxc.exe` 的 Windows SDK。首次构建从仓库指定的修订拉取 UI 库及其渲染器。无需在相邻目录放一份 UI 库。以下命令从仓库根目录执行。

```powershell
dotnet build OpenShell.slnx
dotnet run --no-build --project src/OpenShell.Gui.Host
dotnet test OpenShell.slnx --no-build
cargo fmt --all -- --check
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-features --all-targets -- -D warnings
cargo clippy --locked --workspace --all-targets -- -D warnings
```

兼容桌面的截图测试输出到 `artifacts/screenshots/compat/`，独立检查两个窗口尺寸和截图失败传播。原生窗口回放使用下方单独的 Cargo 命令。

单独测试无窗口的 Rust 模块可用 `cargo test --locked -p openshell-workspace`。真实 SFTP 和跨卷测试的环境配置见 [审计](native-desktop-audit.md)。没有服务或第二卷时，相应集成测试可能跳过。

在带 D3D11 的 Windows 桌面会话复验交互。输出目录必须是新目录。回放使用独立数据目录和合成文件，系统选择器、文件关联和剪贴板写入由测试隔离。本页截图中的目录和容量均为示例数据。

```powershell
dotnet build src/OpenShell.Cli.Host -c Release
$out = Join-Path 'artifacts' ("desktop-" + [guid]::NewGuid().ToString("N"))
cargo run --locked --release -p openshell-gui --features capture -- --verify $out
```

便携发布需要 Python 3.11+。命令中的窗口检查另需 PowerShell 7，通过单独的 Win32 桌面启动解压好的正式程序，检查子进程、保存布局和退出状态。发行包不编入回放功能。

```powershell
python packaging/windows.py --verify-window --tar
pwsh -File packaging/Test-NativeWindow.ps1 -ViaProject -OpenFile
```

从 [GitHub Release](https://github.com/tylevnovik/OpenShell/releases/tag/v0.1.0-alpha.2) 下载后，将 `Get-FileHash` 的 SHA-256 结果与同一版本的 [SHA256SUMS](https://github.com/tylevnovik/OpenShell/releases/download/v0.1.0-alpha.2/SHA256SUMS) 对照。本地打包输出在 `artifacts/portable/`，每个压缩包附有对应的 `.sha256` 文件。实现取舍与复测数据见 [ADR-0060](architecture/ADR-0060-native-desktop.md)、[审计](native-desktop-audit.md) 和 [任务清单](native-desktop-tasks.md)。
