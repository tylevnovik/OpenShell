use super::*;

impl Cmd {
    pub const ALL: &'static [Cmd] = &[
        Back,
        Forward,
        Up,
        Refresh,
        Address,
        Filter,
        Search,
        Console,
        Settings,
        Tasks,
        Recovery,
        Help,
        NewTab,
        CloseTab,
        NewWindow,
        Split,
        NextPane,
        Sidebar,
        Inspector,
        Grid,
        List,
        Hidden,
        Compact,
        NewFolder,
        NewFile,
        Open,
        OpenFolder,
        OpenZip,
        Compress,
        Extract,
        OpenWith,
        OpenInTab,
        Reveal,
        Favorite,
        QuickLook,
        Properties,
        Copy,
        Cut,
        Paste,
        CopyPath,
        CopyTo,
        MoveTo,
        Shortcut,
        Rename,
        Trash,
        Delete,
        Undo,
        Redo,
        SelectAll,
        Invert,
        Clear,
        SelectLocation,
        ClearOutput,
        CopyOutput,
        Pause,
        StopLoading,
        Cancel,
    ];

    pub fn strings(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Back => ("后退", "Back", "Alt+←"),
            Forward => ("前进", "Forward", "Alt+→"),
            Up => ("上一级", "Parent folder", "Alt+↑"),
            Refresh => ("刷新", "Refresh", "F5"),
            Address => ("编辑地址", "Edit path", "Ctrl+L"),
            Filter => ("筛选目录", "Filter folder", "Ctrl+F"),
            Search => ("搜索子目录", "Search folder tree", "Ctrl+Shift+F"),
            Palette => ("命令面板", "Command palette", "Ctrl+K"),
            Console => ("命令行", "Command line", "Ctrl+`"),
            Settings => ("设置", "Settings", "Ctrl+,"),
            Tasks => ("任务记录", "Activity", "Ctrl+J"),
            Recovery => ("回收站", "Trash", "Ctrl+Shift+R"),
            Help => ("快捷键", "Keyboard shortcuts", "F1"),
            NewTab => ("新建标签页", "New tab", "Ctrl+T"),
            CloseTab => ("关闭标签页", "Close tab", "Ctrl+W"),
            NewWindow => ("新建窗口", "New window", "Ctrl+N"),
            Split => ("双栏浏览", "Split view", "F6"),
            NextPane => ("切换窗格", "Switch pane", "Ctrl+F6"),
            Sidebar => ("切换侧栏", "Toggle sidebar", "Ctrl+B"),
            Inspector => ("切换详情栏", "Toggle details", "Alt+P"),
            Grid => ("网格视图", "Grid view", "Ctrl+2"),
            List => ("列表视图", "List view", "Ctrl+1"),
            Hidden => ("显示隐藏项目", "Show hidden items", "Ctrl+H"),
            Compact => ("紧凑布局", "Compact rows", ""),
            NewFolder => ("新建文件夹", "New folder", "Ctrl+Shift+N"),
            NewFile => ("新建文件", "New file", "Ctrl+Alt+N"),
            Open => ("打开", "Open", "Enter"),
            Compress => ("压缩为 ZIP", "Compress to ZIP", ""),
            Extract => ("解压到新文件夹", "Extract to new folder", ""),
            OpenZip => ("打开 ZIP", "Open ZIP", ""),
            OpenFolder => ("打开文件夹", "Open folder", "Ctrl+O"),
            OpenWith => ("打开方式", "Open with…", ""),
            OpenInTab => ("在新标签页中打开", "Open in new tab", "Ctrl+Enter"),
            Reveal => ("打开所在目录", "Show in folder", ""),
            Favorite => ("添加到收藏", "Add to favorites", "Ctrl+D"),
            QuickLook => ("快速预览", "Quick Look", "Space"),
            Properties => ("属性", "Properties", "Alt+Enter"),
            Copy => ("复制", "Copy", "Ctrl+C"),
            Cut => ("剪切", "Cut", "Ctrl+X"),
            Paste => ("粘贴", "Paste", "Ctrl+V"),
            CopyPath => ("复制路径", "Copy path", "Ctrl+Shift+C"),
            CopyTo => ("复制到…", "Copy to…", "Ctrl+Shift+Y"),
            MoveTo => ("移动到…", "Move to…", "Ctrl+Shift+M"),
            Shortcut => ("创建快捷方式", "Create shortcut", ""),
            Rename => ("重命名", "Rename", "F2"),
            Trash => ("移到回收站", "Move to trash", "Del"),
            Delete => ("永久删除", "Delete permanently", "Shift+Del"),
            Undo => ("撤销", "Undo", "Ctrl+Z"),
            Redo => ("重做", "Redo", "Ctrl+Y"),
            SelectAll => ("全选", "Select all", "Ctrl+A"),
            Invert => ("反选", "Invert selection", "Ctrl+I"),
            Clear => ("清除选择", "Clear selection", "Esc"),
            SelectLocation => ("更多位置", "More locations", "Ctrl+G"),
            ClearOutput => ("清空输出", "Clear output", ""),
            CopyOutput => ("复制输出", "Copy output", ""),
            Pause => ("暂停传输", "Pause transfer", ""),
            StopLoading => ("停止加载", "Stop loading", ""),
            Cancel => ("停止任务", "Stop task", "Ctrl+Break"),
        }
    }
    pub fn key(self) -> &'static str {
        self.strings().2
    }
}

impl Workspace {
    pub fn label(&self, cmd: Cmd) -> &'static str {
        match cmd {
            Pause if self.running.as_ref().is_some_and(|job| job.paused) => {
                self.tr("继续传输", "Resume transfer")
            }
            Split if self.tab().right.is_some() => self.tr("合并窗格", "Close split"),
            Hidden if self.prefs.hidden => self.tr("隐藏已隐藏的项目", "Hide hidden items"),
            Favorite if self.starred() => self.tr("从收藏移除", "Remove favorite"),
            Up if self.pane().route.search.is_some() => self.tr("结束搜索", "End search"),
            _ => {
                let (zh, en, _) = cmd.strings();
                self.tr(zh, en)
            }
        }
    }

    pub fn tip(&self, cmd: Cmd) -> String {
        let label = self.label(cmd);
        if cmd.key().is_empty() {
            label.into()
        } else {
            format!("{label}   {}", cmd.key())
        }
    }
}
