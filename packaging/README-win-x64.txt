OpenShell  ·  Windows x64

请先解压整个压缩包，双击 openshell-gui.exe 打开工作台。
请将 openshell-cli.exe 保留在同一目录，供命令、虚拟盘和带撤销的文件操作使用。
两个程序均可从本目录启动，无需另装 .NET SDK 或 Rust。

第一次使用
  Ctrl+O 打开文件夹，Ctrl+L 输入路径。Ctrl+T 新标签页，Ctrl+W 关闭标签页。
  Ctrl+F 筛选当前列表，Ctrl+Shift+F 在当前目录及子目录内按名称搜索。
  F6 切换双栏，Ctrl+F6 切换焦点。拖到另一栏复制，按住 Shift 拖动可申请移动。
  空格预览，F2 改名，Delete 移入 OpenShell 回收区，Ctrl+Z 撤销，Ctrl+Y 重做。
  Ctrl+Shift+R 打开 OpenShell 回收站，按原位置和时间选择还原。遇到重名会停止。
  Ctrl+J 查看任务，传输时按空格暂停或继续。右键可将本地项目压缩为 ZIP 或解压到新目录。
  Ctrl+K 查找操作或命令。选择命令后，还要按 Enter 才会执行。
  Ctrl+` 打开命令行，Tab 补全，上下键浏览本窗口的命令历史。
  Ctrl+, 调整主题、材质、语言和启动行为。F1 打开快捷键帮助。

从 PowerShell 启动
  .\openshell-gui.exe "D:\Projects" --session work
  .\openshell-gui.exe --temporary --dark --english
  .\openshell-cli.exe -Command "Get-Date -Format yyyy"

数据和限制
  启动前设置 OPENSHELL_HOME 可以自选数据目录。默认使用个人目录下的 .openshell。
  同名会话已有窗口写入时，新窗口不保存布局。使用不同的 --session 名称可分别保存。
  --temporary 禁止保存当前窗口的布局，文件和命令操作仍会真实生效。
  Shift+Delete 会永久删除所选内容。确认前请核对目标。
  批量操作遇到冲突会停止，已完成的项目按操作记录逐项撤销。
  命令输入框为 OpenShell 命令会话。需要交互提示的程序请使用独立 CLI。
  当前为 alpha 版本，处理重要文件前请另外备份。

Win64 · Extract the whole archive. Start openshell-gui.exe and keep openshell-cli.exe beside it.
Use Ctrl+, for English, F1 for shortcuts and Ctrl+K for the command palette.
The command engine is self-contained. See ThirdPartyNotices.md and licenses for third-party terms.
