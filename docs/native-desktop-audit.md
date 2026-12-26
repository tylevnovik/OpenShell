# Windows 原生工作台迁移审计

基线为 2026-12-26 的 OpenShell `633ba92`，工作树干净。上游 `tylevnovik/gpui-liquid-glass` 为 `ee32ed7`（0.3.1）。过程、验收与缺陷复测见 [任务清单](native-desktop-tasks.md)。

## 迁移结果

Windows x64 默认启动 Rust 原生工作台。`openshell-gui.exe` 负责窗口及本地文件读取，`openshell-cli.exe` 保留命令会话、提供程序、文件写入和撤销。两者随包交付。Linux、macOS 和 Windows ARM64 继续使用兼容宿主。

- [上手指南和界面实拍](native-desktop.md)涵盖单栏、双栏、预览、回收区、命令面板及键盘操作。
- [架构决策](architecture/ADR-0060-native-desktop.md)说明运行边界。[本地读性能](#本地读取性能)给出逐项结果一致的耗时对照和复现命令。
- 单行路径组件 `CompactPath<T>` 已提交至 [gpui-liquid-glass 的 PR #3](https://github.com/tylevnovik/gpui-liquid-glass/pull/3)。本仓库的组件库和 D3D11 渲染器均锁定在 `4c9e81a7bb391a36c606c1989d97b6154fb0593a`。
- [验证范围](#集成环境与验证范围)说明跨卷与远程测试使用的环境。下面保留修复前的观察、失败案例和中间结果，最终数据以[验收记录](#最终验收记录)为准。

## 修复前的证据与风险

| ID | 级别 | 证据和影响 | 验收 |
| --- | --- | --- | --- |
| ND-001 | P0 | 首次 `dotnet build OpenShell.slnx` 在还原阶段失败。Directory.Packages.props 的 SixLabors.ImageSharp 3.1.12 触发 4 条 NU1903（GHSA-j3p4-wp97-rph4、GHSA-j9gm-c75j-xc9q、GHSA-jjfr-hcj7-qf5w、GHSA-v76p-62qx-wwq2）。 | 升级 3.x，保持审计与警告策略，跑预览测试及全套。 |
| ND-002 | P0 | Gui.Host 使用 Avalonia、ReactiveUI 和 XAML。Windows 与其他平台共用发布路径，直接删除会破坏非 Windows 发行与历史回归。上游液态玻璃使用 Windows D3D11，工作区需指向同一修订的 renderer。 | Windows 默认产物和运行入口改为原生 Rust，其他平台保留兼容宿主，构建、打包和文档一致。 |
| ND-003 | P0 | CLI 的 -Command 每次启动 Host，文本输出会丢失路径和错误结构。以字符串拼接文件名会混淆命令语法，重启进程还丢失撤销栈。 | 私有标准流、带版本与请求号的结构化协议，复用一套 CLI DI、命令注册与 IOperationEngine。独立验证含特殊字符路径和失败后续请求。 |
| ND-004 | P0 | MainViewModel、PaneViewModel、SessionTabsService 和 MainWindow 分别维护选择、路径、标签与键盘。旧版 LP-002 证明单测属性不足以证明真实交互。 | 按路径标识项目，按窗格和请求代次处理异步结果。测试排序、过滤、跨窗格、历史、恢复、删除取消、重名保护。 |
| ND-005 | P1 | 同时显示导航、文件、详情、预览、命令区时宽度有限。上游 path_control 自动换行，长路径会挤压文件区。 | 可折叠导航和详情，面包屑保持单行且所有祖先可达。实测明暗、紧凑尺寸、键盘和实色。 |
| ND-006 | P1 | 文件枚举和预览是打开工作区的关键路径。Core 还承载两套语法、插件、远程和文件日志，全面替换前要验证收益及兼容性。 | 先连通界面，再独立测量相同目录和结果集。把可验证的热点交给 Rust，记录仍由 .NET 负责的语义。 |

## 操作边界

界面动作必须在真实临时目录验收。输入命令、提供程序路径和文件操作分开发送。普通删除进回收区，永久删除另行确认。复制、移动和拖放不得静默覆盖。测试以独立 OPENSHELL_HOME 隔离用户历史、凭据、日志与会话。合成文件用于窗口截图。仓库原有内容不作为写操作的测试目标。

## 增量发现与复测

按任务 ID 追加。

T-800　仅在初次基线命令用 `-p:WarningsNotAsErrors=NU1903` 记录警告并继续编译。Get-Date 的既有 CLI 契约包括数量摘要，测试已校正。后续恢复常规构建参数。

ND-007 / P0　3.2.1 提示无 SixLaborsLicenseKey 时 Release 无法编译。T-812 改用与兼容宿主一致的 SkiaSharp，保留五种光栅格式的真实解码测试，并在分配像素前检查尺寸。

ND-001、007　移除 ImageSharp，改为 SkiaSharp 2.88.9，显式包含 Linux 运行库，保留旧 GUI 的 2.x ABI。合成五格式、损坏文件、像素上限与 SVG 已通过 Release 测试。

ND-008 / P0　FileTrashService 使用原名和 manifest.json 共用目录。重名原件会被元数据覆盖。InMemoryUndoService 重做删除后仍保留原 trashId，RestoreAsync 找不到记录时静默返回。T-813 用重复循环和原文件名覆盖这两个条件。

ND-009 / P0　OperationEngine.MoveCoreAsync 使用 IsSuccess 判断复制完整性，PartialSuccess 也算成功。JournalingOperationEngine 在部分成功时仍写可撤销记录，旧 Undo 可能递归删除已有内容。T-814 保护目标、来源及撤销范围。

ND-010 / P1　FileOperationJournal 释放时用本进程内存覆盖磁盘，多个窗口会覆盖新记录。T-815 让写入与标记在独占锁内合并，关闭不写回过期快照。

ND-011 / P1　CliProcessRunner 总优先 Debug。Release 进程测试在并存时会运行错误版本。T-816 以测试程序集配置定位，并对 UTF-8 输入显式编码。

ND-003、011　实测 `ops-red2.log` 记录 6 项桌面契约通过，5 项历史安全用例失败（回收缺失、重名恢复、多实例日志、非空目录撤销、部分移动）。额外发现回收目录在 Unix 下被设为 0600，目录遍历需要 owner execute，纳入 T-813。

ND-008 至 010　回收前先写元数据，保留同名原件。重做时替换持久化回收 ID。目标目录含新增内容时拒绝撤销新建动作，移动只有完整成功才能移除源，追加与合并日志共用跨进程锁。`ops-green.log` 的 31 项全部通过。

### T-808 · 上游复用

[CompactPath PR #3](https://github.com/tylevnovik/gpui-liquid-glass/pull/3) 仅提供带类型目标、可翻译标签和单行祖先菜单的导航组件。已验证默认、全特性与无默认特性测试、Clippy、组件搜索、示例检查和明暗/纯色原生导航回放。完整路径语法及文件交互留在 OpenShell。

ND-012 / P1　配置全部 SFTP 环境变量后 SftpIntegrationTests 可运行，但 SftpProviderContractTests 的两个 override 仍为永久 Skip + 空实现，无法证明原始契约。T-817 恢复基类断言，测试凭据仅在显式配置环境提供。

T-817 复测：原 6 项集成测试及 2 项真实基类契约在独立临时目录、随机端口、一次性凭据的本地 SFTP 服务器上执行。无环境配置时仍走标准 SftpIntegrationFact 条件发现。

ND-013 / P0　原有 AddPreviewRuntime 直接注册 PreviewService，但构造函数需要 IReadOnlyList<IPreviewer>，默认容器只能收集 IEnumerable。窗口回放复现无法激活预览器。T-818 在真实 Host 中验证中文 Markdown、代码、图片与搜索。

T-818 先在 previews-red.log 复现真实服务激活失败。显式收集预览器列表并去掉代码预览的 ANSI 色彩标记后，7 项进程级测试通过。frame03 真实窗口选择中文内容的 README，切换网格后仍保留选中项。组件库 PR #3 的 Windows CI 也已通过。

ND-014 / P0　FileNameSearchService 将任何 fs 绝对路径视为已索引。CLI 从目标目录启动的测试碰巧有索引，真实桌面子进程从程序目录启动，切换到其他根后没有搜索结果。字符串前缀还会误选同名兄弟目录，缓存中也没有隐藏属性。T-819 用空和部分覆盖的索引验证搜索结果。

ND-015 / P1　FileSystemProvider 递归未减少 MaxDepth，且默认跟随重解析目录。索引器的目录遍历同样会跟随链接。T-820 验证深度和目录链接边界。

ND-014、015 复测：索引预热只接受实体、范围和真实类型经核对的项目，用实时枚举去重补足。递归限制深度并阻止目录链接越界，三个原始失败均已解除。

ND-016 / P1　fast02 的真实输入回放发现键盘操作后 Windows 文件拖入未触发目标。上游 drop_zone 已处理 GPUI 0.3.0 在键盘模式抑制 hover 的问题。T-821 复用该保护，验证文件夹与空白目标，取消不得写入。

ND-017 / P1　ZipArchiveProvider.SplitPath 丢弃 Unix 根和 UNC 开头的斜杠，并把第一个 .zip 文本截成压缩包名，导致含 .zip 后缀片段的上级目录无法浏览。桌面层还可能把不存在的压缩包显示为空目录。T-822 用实际创建的压缩包验证列出、搜索、预览和复制。

ND-018 / P1　窗口回看发现详情长路径挤压正文、键盘焦点在选择器时全局 Enter 可能抢占、窄屏操作需要更多入口。T-823 增加英文和最小尺寸、下拉菜单、真实分栏拖动、地址失败与会话回读验收。

T-821 至 823　复用 drop_zone 后通过原生拖入空白、拖入子目录、拖出取消及鼠标跨栏拖放。ZIP 修正后经 zip-green.log 验证。首轮窗口 22 帧见 frame06，扩展的 fast04 在 720×470 最小尺寸与中英文配置下验证了选择器、切换主题、失败保留路径和会话落盘。选择器的方向键和 Enter 实测可用。接下来在相同输入下对比 Rust 与现有服务，不以更换后端语言作为单独的性能证据。

ND-019 / P1　原 TextPreviewer 和 CodePreviewer 使用 ReadLineAsync 持续读取到文件尾，预览行数限制不能限制超长单行或远端读取总量。T-824 覆盖单行超限、二进制、UTF-16、早停和取消。

ND-020 / P0　复制时先检查目标再用 FileMode.Create 打开，若其他窗口抢先创建则可能被截断。移动在同盘上仍拷贝再删除。T-825 引入文件系统独占创建、原生同盘移动并验证冲突、取消、日志。

ND-021 / P1　多个窗格和外部程序的变化目前只能手动刷新。T-826 让可见目录接收系统变化，合并事件，在确认操作时保持目标不变。

ND-022 / P1　子进程的响应读取线程退出与新请求注册存在竞态，单一通道还可能被长任务占用。T-827 通过模拟断线确保失败被通知并允许重新建立会话。本地浏览独立于命令进程。

ND-019、021　文本和代码共用按字节限流的读取器，默认统计最多 2 MiB，桌面不请求完整元数据时读取 128 KiB，额外探测一个字节。大文件行数只代表已读前缀。监听器只跟踪活动标签的本地非搜索目录，非递归、有界消息、180 ms 合并。窗口选择期间文件自动增删，README 及其预览保留。

ND-023 / P1　截图 25–28 可见旧操作提示跨语言残留并覆盖设置项，截图 01 末行被截断。由 T-828 处理。

ND-022　reconnect.log 包含 14 个模型/协议测试和 28 个窗口场景。回放在隔离会话结束其子进程，检查本地导航持续可用，再重新握手获得命令。

ND-024 / P0　跨盘文件夹移动或回收时 Directory.Move 不能跨卷。旧操作的复制后递归删除还可能带走拷贝后才出现的子项。T-829 使用真实不同盘符的独立测试目录，检查回收、还原、部分失败和移动中出现的新文件。

ND-025 / P0　移动使用 BufferSize=0 时 Stream.ReadAsync 立即返回 0，旧逻辑可能把空目标当成成功副本并删除原件。T-830 要求所有复制和移动入口先验证缓冲区，先前失败不改变路径。

ND-020、024、025　xdrive-red → xdrive-green3。在 Windows NTFS 的不同卷运行 OPENSHELL_TEST_SECOND_ROOT 指定的临时目录，未使用用户文件。复制到本地新路径在同目录暂存后改名，CLI 对已有文件夹的合并保持逐项语义。跨卷使用源文件清单、大小、时间、属性复查，发布后按清单移除源文件及空目录。跨盘链接拒绝移动，发布后如源清理失败则保留目标和可用还原信息。未宣称跨卷操作具备文件系统事务能力。

ND-026 / P1　排序在每次筛选中重复，视图的虚拟行回调仍复制全部选中的路径。十万行大目录中键入和拖动帧预算可能用尽。T-831 缓存顺序、类型和选择结果，回放须保证删除与重载后的缓存失效。

ND-027 / P1　UTF-16 中非换行字符也可能含 0x0A。若按字节预数换行，会提前停止且漏报截断。T-832 先识别 BOM，再按字符计行。

ND-023、026、027　release08 检出设置快捷键未清除回执，修正后 release09 通过。UTF-16 回归先红后绿。十万行合成数据筛选加清除的 11 次中位数初版 28.03 ms、优化后 1.59 ms。全选路径改为惰性缓存，重绘复用引用。compare2.log 在后台编译并行时受争用影响，四类输出逐项一致，最终性能记录将单独复测。

ND-028 / P1　default-tests1.log 中 5 个 GuiCliOptimizationGuiComplianceTests 通过 RepoFile 指向原宿主的 XAML。改读独立兼容项目，保留全部原断言。

ND-028　default-build1 Windows 默认入口收据与 PE 测试通过。window2、window3 通过。linux2 在 Linux 临时目录执行 .NET 10.0.400 全量构建、测试、跨挂载点移动和真实 SFTP，再发布 linux-x64 兼容 GUI 与 CLI。两份可执行文件均存在并已验证 CLI，未在 Linux 图形桌面交互。

ND-029 / P1　任务面板只有项目计数。大文件传输期间看不到字节进度，暂停能力只接在未经过日志的 BeginCopy 路径。读取目录的停止按钮与正在传输的停止按钮还复用了同一动作，容易取消错误的任务。T-834 通过真实双向进程测试和窗口回放覆盖暂停、恢复、停止以及撤销。

ND-030 / P1　位置面板需要手填 ZIP/SFTP 前缀，未提供已保存连接。T-835 采用文件选择器和仅包含用户、主机、端口的端点列表，断言不含秘密或密钥文件路径。

ND-031 / P1　剪切标记可能在剪贴板被外部替换后仍保留，逐行扫描大集合也会拖慢重绘。T-836 以系统序号使标记失效，核实原生剪贴板数据结构和批量选择。

ND-032 / P0　InMemoryCredentialProvider.GetDefaultFilePath 绕开 OpenShellPaths.Root，设置 OPENSHELL_HOME 后仍会去系统用户目录解析远程账户。T-837 在展现端点前先修复并以独立用户目录验证。不读取真实账户列表。

ND-032　SftpUsesIsolatedHome 原先未能读到隔离文件，sftp-home-red → sftp-home-green。以 CLI 进程读取 remote.invalid 的合成账户，未发起连接。

ND-029　transfer-red → transfer-green1，26 通过，1 个 T-835 基线跳过。Rust 端独立的进度队列保留最新值，对 500 次更新校验最终结果不丢失。传输时并发加载的停止动作已区分。

ND-033 / P1　transfer-ui1 在任务控制回放后按键排序未生效，单元测试无法发现。T-838 检查菜单遮挡和焦点，回放中阻止所有意外的系统打开动作。

ND-029、033　Windows 默认和操作暂停使用同一套 PauseSignal，Windows 跨卷复制在 CopyFileEx 的块检查点响应。transfer-ui2 的第 23 帧显示排序菜单未打开。点击即将移除的任务按钮后显式恢复长期存在的工作台焦点，transfer-ui3 新增按段断言通过。回放禁止启动文件关联应用或新的窗口，模拟剪贴板禁止落到真实文本复制。

ND-034 / P0　archive-ui1 报错路径含字面单引号。CLI 和 PipelineExecutor 各自切词，仅识别双引号。重定向和分号分流还会把单引号里的符号当作语法，字符串数组不区分引号内的逗号。T-839 统一快路径词法，保留现有参数绑定和 AST 执行。

ND-035 / P1　桌面命令分发未执行 REPL 对 #lang 指令和整行变量查询的处理，命令前全文插值也可能改写参数边界。T-840 用真实后台验证语言、当前位置、插值和上一条命令结果。

ND-034、035　quote-red 10 项中 8 项失败。quote-green1 仅剩 ZIP 创建器报错。桌面、CLI 与兼容宿主的单命令和管道共用词法，整行变量查询和 #lang 指令接入桌面。

ND-036 / P0　Compress-Archive 在 Create 模式调用 GetEntry 抛出 Cannot access entries in Create mode。创建前直接截断目标，缺失源和取消也可能留下不完整文件。T-841 先构造归档，再发布或更新，防止输出吸入自身。

ND-037 / P0　Expand-Archive 默认目录误取后台进程工作目录。路径边界和已存在的目录链接未统一校验，文件写入中断后不能恢复旧内容。T-842 以工作台的实际路径为基准，新目录一次发布，已有目录逐项暂存。

ND-038 / P1　桥接请求超过限制时在读取 id 前即拒绝，客户端收不到对应回复。T-843 增加客户端本地限制和同会话后续调用验证。

ND-039 / P1　ZIP 操作需手动输入命令。T-844 把压缩和解压接入文件菜单、进度、撤销和重做。

ND-030、034　archive-ui2 的 32 个场景通过，调用了真实命令进程和 ZIP 提供程序。位置面板的 SFTP 列表来自独立的假账户元数据。另以一次性 AsyncSSH 回环服务实测 UTF-8 目录名、搜索、预览、下载及用户目录下的凭据分离。选择器返回值由回放注入，未点击系统模态对话框。zip-red 的 5 个失败经 archive-green1 连同命令、进度与原生桥合规共 49 项通过。

ND-036 至 039　ZIP 新建使用 Create 并逐项写流，更新时复制未替换项。新目标以同目录改名发布，合并已有目录时逐文件暂存。桌面只新建目标，使用回收区支持重做。客户端先按协议检查 256 Ki UTF-16 码元的请求限制，sized-red → sized-green，Rust 模型 19 项通过。

ND-031　clip-new1 回放通过。系统剪贴板内容在自动检查期间保持原样。

ND-040 / P1　verify-linux3 实测同一包的两次事务在全局 downloads 目录共用文件，第二个写入与第一个读取冲突，回滚合规测试在进入激活阶段前失败。T-845 需按安装事务隔离临时包，保留原回滚断言并检查失败清理。

ND-041 / P1　此前回收仅能撤销最近动作。T-846 增加按原位置和时间选择还原，要求冲突保护、无效记录过滤和重启后撤销栈同步。

ND-042 / P1　网格中相似图片靠文件名区分，T-847 增加本地可见图片的有界缩略图及错误降级。ND-043 / P2　地址栏粘贴文件路径被当作目录，T-848 让本地文件在其父目录中选中，保留归档导航并避免执行文件。

ND-040　install-base 1 失败、1 待实现。install-red 复现相同目标名及回滚前文件占用，install-green 10 通过。安装阶段各自使用随机路径，成功激活后按已有的载荷哈希存入缓存，退出时清理中断文件。

ND-041　recovery-base 38 通过、4 待实现。recovery-red 4 失败，recovery-green1 42 通过。按 ID 而非名称还原，原位置被占用时不改动两个文件。回收载荷缺失、清单损坏或多个载荷不提供还原入口。独立还原后同步持久化日志与撤销栈。recovery-ui1 35 个真实窗口场景通过，其中包括鼠标打开、还原前取消、重新打开后刷新和键盘确认。verify-linux4 的 2,226 项测试均通过，另已发布 Linux 兼容包并启动 CLI。

ND-042　thumbs-ws 验证 192×108 合成像素、16 MiB 输入、链接与取消。自动解码最大 16 Mi 像素，窗口上限 2 个在途、160 个缓存，失败也缓存。thumb-ui1 实测切到网格时得到海岸线.png 的像素，切回列表停止预读。

ND-043　address-ui1 验证引号内脚本路径、相对 CSV 地址、后退及 ZIP 文件导航。路径分类在后台完成，普通文件仅定位。rust-thumbs2 的 6 项窗口逻辑和 21 项工作区测试通过。

ND-044 / P1　Snapshot::load 收到位置时清空已恢复标签，两个直接启动的窗口又能写同一命名布局。T-849 保留恢复标签并尽可能定位到已打开的窗格，同名窗口遇到占用时以临时模式运行。独立命名会话不受影响。

ND-044　session-red 复现 2 个标签缩减为 1 个，session-green 4 项通过。session-ui2 的 35 个回放场景通过。session-window1 在单独 Win32 桌面以中文 Markdown 路径启动原生窗口，关窗后核实活动标签和保留的旧标签。

ND-045 / P1　time-red 在 3,012 项排序后拒绝计时。T-847 新增修改时间的亚秒字段用于区别同大小图片，桥接条目缺少这一字段。T-850 保留完整比较和亚秒精度。

ND-046 / P2　回收库按编号后缀还原，但已有清单被改名后仍能进入列表。T-851 统一列举与还原的目录格式判断，覆盖旧版 8 位后缀和记录分页。

ND-047 / P2　文件视图存在两段 skipped > 0 的状态拼接，不能访问的项目会重复计数。T-852 用两种语言的测试固定计数和截断提示。

ND-046、047　stamp-red 对新字段与错名回收目录报错，stamp-green 全部通过，另验证 43 个同名版本跨页无重复和取消压缩、取消覆盖解压。两个语言的跳过和截断提示各一次。

ND-048 / P2　time-diagnostics2 捕获同一命令引擎对合成子目录的两次读数，后一次相差 1,004,300 纳秒。应把时间也纳入可复现的基准输入，完整保留前后与逐对相等检查。

ND-045、048　time-fixed 8 组 0 差异。measured-native1 在 CPU 无其他本项目构建的条件下使用便携包 CLI 进行 3 组正式测量，结果详见下表。T-810 便携发布通过原生入口 PE 检查、压缩包逐项校验和独立窗口启动，解压目录再验带路径启动、原标签保留、SFTP 回环及实际下载。

ND-049 / P1　fresh-tree 中 MSVC 的 RC.EXE 无法打开构建脚本在 .rc 中写入的 UTF-8 绝对图标路径。Windows SDK 10.0.22000.0 和 10.0.26100.0 均可复现。相同中文路径下以 ASCII 相对图标名和 /I 指向输出目录能生成 47,428 字节的图标资源。T-854 增加独立图标资源测试和含中文空格的源码导出复测。

ND-049　独立 RC 实验在两版 SDK 上验证三组目录，包括带空格的中文、希腊文与非 BMP 字符。六次使用相对资源名均成功，图标资源各 47,428 字节。

ND-050 / P0　fresh-tree2 中 MSBuild 的命令执行突然退出 -1，同时 Windows StartProcessCommandTests 遇到拒绝访问。StopProcessCommandTests 在 Windows 将通用 cmd 名字作为 Stop-Process 的目标，可能终止测试外同名进程。禁止复跑危险路径。改为隔离副本和只匹配当前测试子进程的名字，按 PID 清理。等待测试也不应等待不属于它的进程。

ND-051 / P1　verified-linux-release 在 MainWindowScreenshotTests 1200×800 用例的 HeadlessUnitTestSession.Dispose 抛出 NullReferenceException。Dispatch 的 Task 被丢弃，测试可能在实际绘制前结束，两项测试还会覆盖被 Git 跟踪的图片。T-856 等待真实渲染和输出，固定输入，将结果移至 artifacts，校验异常能被调用者观察。

ND-050、051　isolation-base 仅选择无进程参数及两项待实现契约。修复后先校验随机命名、进程标识及单独清理，再启用按名停止用例。

ND-050　isolated-identity 验证两次唯一名称与 PID 匹配。isolated-commands 初轮在 Windows 的复制程序退出后遇到映像文件短暂锁定，已为本测试独占的文件增加限时重试，失败仍报错。isolated-commands2 的 24 项测试全部通过。ND-051　screen-await 验证两个真实输出尺寸和保存异常返回测试，原文档图片未发生变更。

ND-051　verified-linux-both 中完成 Dispatch 后仍在 Dispose 触发空引用，说明只等待任务不足以隔离 Avalonia 的全局调度器。保留独立进程，使用程序集级 Skia 应用与同一个调度会话，重复运行并验证失败传递。

ND-049 至 051　fresh-tree3 的 Release 构建在独立中文目录成功，两个入口与 2,237 项测试通过。windows-all 与 linux-all 在 Debug 和 Release 均通过。Windows 另对截图和按名进程隔离连续复测 5 轮，WSL 截图连续复测 6 轮，均无失败。截图使用独立的 Avalonia xUnit 程序集会话，验证 PNG 尺寸和保存错误传播。原有文档截图保持不变。

ND-052 / P2　fresh-tree3 的同一日志中，MSBuild 输出正常的“源码 check”，Cargo 输出“婧愮爜 check”。T-857 要求 MSBuild 的 Exec 按 UTF-8 捕获 Rust 标准输出和错误流。以冷构建实际编译行再次验证。

ND-052　两项已实现的发行契约在修改构建参数前均通过。

ND-052　显式指定 UTF-8 命令文件和标准流，fresh-verified 日志中两个 Rust 包的源路径与 .NET 的中文目录一致。

## 本地读取性能

2026-12-26，Windows x64，Release，使用便携包的 `openshell-cli.exe`。同一台机器上独立启动三次基准进程，每次使用新临时目录，固定文件、目录时间与内容。建立命令会话并预热，两条路径交替先运行，各计时 11 次。下表每格均为组内中位数，单位毫秒，箭头左侧为常驻命令引擎经 JSON 管道返回，右侧为 Rust 直接读取。

| 任务 | 第一组 | 第二组 | 第三组 | 倍率范围 |
| --- | ---: | ---: | ---: | ---: |
| 列举并排序 3,012 项 | 7.649 → 3.881 | 9.891 → 4.100 | 9.702 → 5.192 | 1.87–2.41× |
| 搜索 4,012 项，匹配 1,000 项 | 7.846 → 4.263 | 9.955 → 6.704 | 10.055 → 6.831 | 1.47–1.84× |
| 读取 850 行 UTF-8 Markdown | 0.763 → 0.226 | 0.792 → 0.238 | 0.769 → 0.249 | 3.09–3.38× |
| 解码 1024 × 768 PNG 并取得像素 | 37.762 → 9.236 | 38.151 → 6.606 | 38.645 → 7.397 | 4.09–5.78× |

逐次校验排序后的条目及亚秒时间、文本和解码后的 BGRA 像素，发现差异会停止。图片组包含命令引擎的编码、传输、客户端还原和解码开销。命令引擎首次握手耗时 733–752 ms，单独记录。数据准备、结果比较、首次握手和窗口绘制均在读取计时之外。这些结果只反映本机热缓存下两条读取路径的差异，不能推算冷启动、传输或整窗的提速幅度。

另用 100,000 条乱序合成记录验证内存模型。筛选再清除的中位数为 3.832 ms，P90 为 3.915 ms。全选中位数为 1.109 ms，P90 为 1.503 ms。重复读取已缓存的拖拽路径耗时低于本次测量分辨率。该用例不访问十万个真实文件。

按[便携发布步骤](native-desktop.md#开发与复验)准备程序后，在仓库根目录运行以下命令。每次运行首次编译所需的时间不计入统计。

```powershell
$cli = (Resolve-Path .\artifacts\portable\OpenShell\openshell-cli.exe).Path
1..3 | ForEach-Object {
    cargo run --locked --release -p openshell-workspace --example compare_reads -- $cli
    if ($LASTEXITCODE) { throw "第 $_ 组比较未通过" }
}
cargo run --locked --release -p openshell-workspace --example large_listing
```

## 集成环境与验证范围

- 在测试进程中设置 `OPENSHELL_HOME` 指向独立临时目录，避免共用个人历史、回收区与会话。桌面回放使用合成文件和独立配置。
- `OPENSHELL_TEST_SECOND_ROOT` 可指向另一卷上允许写入的目录。测试在该目录下建立独立的随机子目录，用于跨卷移动和回收往返。未设置时仍执行同卷用例。本次 Windows 使用第二个盘符，WSL 使用 `/dev/shm`。
- SFTP 使用隔离的临时账号和可写测试根目录。通过进程环境传入 `OPENSHELL_TEST_SFTP_HOST`、`OPENSHELL_TEST_SFTP_PORT`、`OPENSHELL_TEST_SFTP_USER`、`OPENSHELL_TEST_SFTP_PASSWORD`、`OPENSHELL_TEST_SFTP_ROOT`。本地使用回环地址、临时端口与 AsyncSSH 服务端，根目录为 `/upload`。CI 独立作业见 [remote-integration](../.github/workflows/ci.yml)。请勿把测试指向实际资料目录，集成测试会进行写入和删除。
- Windows x64 的原生窗口回放使用真实 GPUI 和 D3D11。系统文件选择器、关联程序与系统剪贴板写入经过隔离，未改动用户剪贴板。解决方案内的两项 Avalonia 截图属于兼容桌面回归。Linux 兼容包在 WSL Ubuntu 验证构建与 CLI 启动。未在 macOS、ARM64 或真实 Linux 图形桌面上验收。

## 最终验收记录

2026-12-26，Windows x64 和 WSL Ubuntu x64。以下数值对应本轮源码与本地便携包。构建沿用解决方案的警告策略。

| 检查 | 实测结果 |
| --- | --- |
| Windows，Debug 与 Release | `dotnet build OpenShell.slnx` 及 Release 各 0 警告、0 错误。全解决方案各 2,238 项通过，0 跳过、0 失败。 |
| Windows，从源码独立构建 | 在含中文与空格的独立目录导出 882 个工作树文件，不带开发工作区的 `artifacts` 或 `target`。还原后 Release 冷构建，2,238 项全过，`dotnet run` 可定位中文文件、保留原标签并正常关窗。依赖使用本机包缓存。 |
| WSL Ubuntu，Debug 与 Release | 两次构建各 0 警告、0 错误，全解决方案各 2,238 项通过，0 跳过、0 失败。自包含 Linux x64 兼容包生成两个程序，CLI 执行 `Get-Date` 成功。 |
| 覆盖率 | Ubuntu Release 在 Core 测试项目使用仓库的 Coverlet 门禁。OpenShell.Core 行覆盖率 48.35%，本次所有被计入程序集总计 48.72%，高于 43% 门槛。 |
| Rust | 开发、Release 分别通过窗口 7 项、工作区 24 项，0 忽略。`cargo fmt --all -- --check`、默认和完整特性 Clippy 均通过，完整特性另运行 Release Clippy。 |
| 窗口与交互 | 含 `capture` 特性的 Release 验证版通过 35 个真实 D3D11 窗口场景。覆盖列表、网格、缩略图、双栏、窄屏、两种语言、明暗、命令、压缩解压、回收恢复、拖放、进度暂停、取消及断线重连。 |
| 正式程序 | 便携版没有编入回放功能。压缩包解压后通过 PE x64 GUI 子系统、链接图标和独立 Windows 桌面启动检查。验证同目录的 CLI 子进程、中文文件路径、会话与偏好写回、正常退出。 |
| 便携包内容 | ZIP 和 tar.gz 内的 13 个文件与实际启动目录逐个相符，附独立的 SHA-256 文件。命令引擎报告 157 条命令和 7 个提供程序。使用本地临时 SFTP 服务另验已配置连接、中文目录、预览、搜索及下载。 |

单次全解决方案统计由 Core 1,989 项、兼容界面和交付契约 88 项、兼容截图 3 项、集成 15 项、文件系统 39 项、远程 104 项组成。单独重跑的覆盖率、截图与 Rust 用例未重复计入该总数。

本地 `0.1.0-alpha` 的 Windows x64 便携包未经代码签名。每次重新构建可能因链接时间和压缩包元数据得到不同的摘要，校验时请使用当前包对应的 `.sha256`。

## 发布复验

ND-053 / P0　[CI #10 的 Ubuntu 任务](https://github.com/tylevnovik/OpenShell/actions/runs/51970775544/job/160684947096) 在提交 5694847 上运行，进程名称核对失败 3 项，2 秒超时测试约 0.2 秒即返回。Windows 和本机 Ubuntu 24.04 在相同用例通过。测试复制并改名系统 sleep 或 ping，无法确认这个副本已正常进入等待状态。改用只在测试项目编译的子进程，由子进程报告就绪 PID，保留唯一名称和所有权核验。

ND-053　处理范围限进程测试及其专用宿主，不修改 Stop-Process 和 Wait-Process 的用户行为。

ND-053　已将专属子进程加入测试依赖。启动时核验 PID，按名操作前再核对唯一匹配，父进程清理也只操作自己创建的进程与文件。Windows Debug、Release 构建均为 0 警告 0 错误，各 2,239 项通过。WSL Ubuntu 上相关 25 项通过。对应的 GitHub Ubuntu 作业由 main 推送触发，结果见[发布前的 CI](https://github.com/tylevnovik/OpenShell/actions/workflows/ci.yml)。
