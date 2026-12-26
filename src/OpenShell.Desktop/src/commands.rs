use crate::{app::*, glass, platform, ws};
use glass::{
    Question,
    gpui::{component::input::InputState, prelude::*, *},
};
use serde_json::json;
use ws::Travel;

mod jobs;
mod keys;
mod labels;
mod terminal;

use Cmd::*;

#[derive(Clone)]
pub enum Action {
    Builtin(Cmd),
    Shell(String),
}

fn edit(
    field: &Entity<InputState>,
    value: Option<String>,
    select: bool,
    w: &mut Window,
    cx: &mut Context<Workspace>,
) {
    field.update(cx, |input, cx| {
        if let Some(value) = value {
            input.set_value(value, w, cx);
        }
        input.focus(w, cx);
        if select {
            input.select_all(w, cx);
        }
    });
}

impl Workspace {
    pub fn dismiss(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.page = Page::None;
        self.overlay_task = None;
        self.recovery = ws::RecoveryPage::default();
        self.form_error = None;
        self.address_edit = false;
        self.overlay_scroll = ScrollHandle::new();
        w.focus(&self.focus, cx);
        cx.notify();
    }

    pub fn open_page(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss(w, cx);
        if self.notice.failure().is_none() {
            self.notice.clear();
        }
        self.page = page;
        self.palette_index = 0;
        cx.notify();
    }

    pub fn other_path(&self) -> Option<String> {
        self.tab().right.as_ref().map(|right| {
            if self.tab().right_active {
                &self.tab().left
            } else {
                right
            }
            .route
            .path
            .clone()
        })
    }

    pub fn starred(&self) -> bool {
        self.favorites.iter().any(|f| f.path == self.path())
    }

    pub fn allowed(&self, cmd: Cmd) -> bool {
        let pane = self.pane();
        let state = &pane.listing;
        let count = state.selected.len();
        let local = ws::local(self.path()).is_some();
        let ready = self.running.is_none();
        let stable = pane.loading.is_none() && pane.loaded;
        match cmd {
            Back => pane.route.search.is_some() || !pane.route.back.is_empty(),
            Forward => !pane.route.forward.is_empty(),
            Up => ws::parent(self.path()).is_some() || pane.route.search.is_some(),
            CloseTab => self.tabs.len() > 1,
            NextPane => self.tab().right.is_some(),
            NewFolder | NewFile | Paste => local && ready && stable && pane.route.search.is_none(),
            Open | QuickLook => count == 1,
            Compress => count > 0 && ready && local && stable && pane.route.search.is_none(),
            Extract => {
                count == 1
                    && ready
                    && local
                    && stable
                    && pane.route.search.is_none()
                    && state
                        .current()
                        .is_some_and(|e| !e.dir && e.extension().eq_ignore_ascii_case("zip"))
            }
            OpenInTab => {
                count == 1
                    && state
                        .current()
                        .is_some_and(|e| e.dir || e.extension().eq_ignore_ascii_case("zip"))
            }
            OpenWith => local && count == 1 && state.current().is_some_and(|e| !e.dir),
            Reveal => {
                count == 1
                    && state
                        .current()
                        .is_some_and(|e| ws::parent(&e.path).is_some())
            }
            Rename | Shortcut => count == 1 && ready && stable && local,
            Delete | Trash | MoveTo => local && count > 0 && ready && stable,
            Cut | Copy => local && count > 0,
            CopyTo => ready && count > 0 && stable,
            SelectAll | Invert => !state.visible.is_empty(),
            Clear => count > 0 || !state.filter.is_empty(),
            Recovery => ready,
            Undo => ready && self.can_undo,
            Redo => ready && self.can_redo,
            ClearOutput | CopyOutput => !self.log.is_empty(),
            Pause => self
                .running
                .as_ref()
                .is_some_and(|r| r.transfer.is_some() && !r.cancelled),
            StopLoading => pane.loading.is_some(),
            Cancel => self.running.as_ref().is_some_and(|r| !r.cancelled),
            Search => stable,
            Favorite => stable,
            _ => true,
        }
    }

    pub fn dispatch(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        #[cfg(feature = "capture")]
        if self.replay
            && matches!(
                cmd,
                NewWindow | OpenZip | OpenFolder | OpenWith | CopyPath | CopyOutput
            )
        {
            panic!("回放禁止调用真实系统动作 {cmd:?}");
        }
        if self.confirm.active() || !self.allowed(cmd) {
            return;
        }
        if matches!(self.page, Page::Jobs) && matches!(cmd, Pause | Cancel) {
            // 传输结束后操作按钮会被移除，焦点留在仍然存在的工作台上。
            w.focus(&self.focus, cx);
        } else {
            self.dismiss(w, cx);
        }
        if self.notice.failure().is_none() {
            self.notice.clear();
        }
        let path = self.path().to_string();
        match cmd {
            Back => self.navigate(Travel::Back, w, cx),
            Forward => self.navigate(Travel::Forward, w, cx),
            Up => {
                if self.pane().route.search.is_some() {
                    self.navigate(Travel::EndSearch, w, cx);
                } else if let Some(parent) = ws::parent(&path) {
                    self.pane_mut().reveal = Some(path);
                    self.navigate(Travel::Visit(parent), w, cx);
                }
            }
            Refresh => {
                self.notice.clear();
                if !self.connected {
                    self.connect(cx);
                }
                self.navigate(Travel::Reload, w, cx);
            }
            Address => {
                self.address_edit = true;
                edit(&self.address, Some(ws::display(&path)), true, w, cx);
            }
            Filter => edit(&self.query, None, true, w, cx),
            Palette | Search | NewFolder | NewFile | Rename | CopyTo | MoveTo | Compress
            | Extract => self.form(cmd, w, cx),
            Console => {
                self.console_open = true;
                edit(&self.shell, None, false, w, cx);
            }
            Help => self.page = Page::Help,
            Settings => self.page = Page::Settings,
            Tasks => self.page = Page::Jobs,
            Recovery => self.load_recovery(0, cx),
            SelectLocation => self.show_places(cx),
            NewTab => self.add_tab(path, w, cx),
            CloseTab => self.close_tab(self.active, w, cx),
            NewWindow => {
                let result = std::env::current_exe().and_then(|exe| {
                    std::process::Command::new(exe)
                        .arg("--session")
                        .arg(&self.session)
                        .arg("--temporary")
                        .arg(path)
                        .spawn()
                });
                if let Err(err) = result {
                    self.notice.error(err.to_string());
                }
            }
            Split => self.split(w, cx),
            NextPane => {
                let tab = self.tab();
                let id = if tab.right_active {
                    tab.left.id
                } else {
                    tab.right.as_ref().unwrap().id
                };
                self.activate(id, w, cx);
            }
            Sidebar | Inspector | Grid | List | Hidden | Compact => {
                match cmd {
                    Sidebar => self.prefs.sidebar = !self.prefs.sidebar,
                    Inspector => {
                        self.prefs.inspector = !self.prefs.inspector;
                        self.preview(cx);
                    }
                    Grid | List => {
                        self.pane_mut().route.grid = cmd == Grid;
                        self.pane().show_cursor();
                    }
                    Hidden => {
                        self.prefs.hidden = !self.prefs.hidden;
                        self.refresh_all(w, cx);
                    }
                    Compact => self.prefs.dense = !self.prefs.dense,
                    _ => unreachable!(),
                }
                self.persist(cx);
            }
            Open | OpenInTab | OpenWith | Reveal => {
                let item = self.pane().listing.current().unwrap().clone();
                if cmd == Reveal {
                    if let Some(parent) = ws::parent(&item.path) {
                        self.pane_mut().reveal = Some(item.path);
                        self.navigate(Travel::Visit(parent), w, cx);
                    }
                } else if item.dir
                    || cmd != OpenWith
                        && item.extension().eq_ignore_ascii_case("zip")
                        && ws::local(&item.path).is_some()
                {
                    let target = if item.dir {
                        item.path
                    } else {
                        format!("zip::{}", item.path.trim_start_matches("fs::"))
                    };
                    if cmd == OpenInTab {
                        self.add_tab(target, w, cx);
                    } else {
                        self.navigate(Travel::Visit(target), w, cx);
                    }
                } else if ws::local(&item.path).is_some() {
                    #[cfg(feature = "capture")]
                    assert!(!self.replay, "回放禁止启动文件关联应用");
                    if let Err(error) = platform::open(&item.path, cmd == OpenWith) {
                        self.notice.error(format!("{error:#}"));
                    }
                } else {
                    self.dispatch(QuickLook, w, cx);
                }
            }
            OpenFolder => self.choose_path(PickPath::Directory, w, cx),
            OpenZip => self.choose_path(PickPath::Archive, w, cx),
            Favorite => self.favorite(path, cx),
            Properties => self.page = Page::Properties,
            QuickLook => {
                self.page = Page::QuickLook;
                self.preview(cx);
            }
            SelectAll | Invert | Clear => {
                if cmd == Clear {
                    if self.pane().listing.selected.is_empty() {
                        self.query
                            .update(cx, |input, cx| input.set_value("", w, cx));
                    } else {
                        self.pane_mut().listing.clear();
                    }
                } else {
                    self.pane_mut().listing.choose_all(cmd == Invert);
                }
                self.preview(cx);
            }
            CopyPath | CopyOutput => {
                let text = if cmd == CopyOutput {
                    self.output_text()
                } else if self.pane().listing.selected.is_empty() {
                    ws::display(&path)
                } else {
                    self.pane()
                        .listing
                        .chosen()
                        .map(|e| ws::display(&e.path))
                        .collect::<Vec<_>>()
                        .join("\r\n")
                };
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.notice
                    .done(self.tr("已复制到剪贴板", "Copied to clipboard"));
            }
            ClearOutput => self.log.clear(),
            Copy | Cut => self.copy_files(cmd == Cut),
            Paste => self.paste(w, cx),
            Shortcut => {
                let item = self.pane().listing.current().unwrap().clone();
                let dest = ws::join(
                    &path,
                    &format!("{} - {}.lnk", item.name, self.tr("快捷方式", "Shortcut")),
                );
                match platform::shortcut(&item.path, ws::local(&dest).unwrap()) {
                    Ok(()) => {
                        self.pane_mut().reveal = Some(dest);
                        self.refresh_all(w, cx);
                    }
                    Err(e) => self.notice.error(format!("{e:#}")),
                }
            }
            Trash | Delete => self.propose_delete(cmd, w, cx),
            Undo | Redo => self.batch(
                Batch {
                    label: self.label(cmd).into(),
                    requests: vec![json!({"op": if cmd == Undo { "undo" } else { "redo" }})],
                    clear_cut: None,
                },
                w,
                cx,
            ),
            Pause => {
                if let Some(job) = self.running.as_mut() {
                    job.paused = !job.paused;
                    if job.id != 0 {
                        self.client.pause(job.id, job.paused);
                    }
                }
            }
            StopLoading => self.stop_loading(),
            Cancel => {
                if let Some(job) = self.running.as_mut() {
                    job.cancelled = true;
                    self.client.cancel(job.id);
                }
            }
        }
        cx.notify();
    }

    pub fn sort(&mut self, field: ws::Field, cx: &mut Context<Self>) {
        let pane = self.pane_mut();
        pane.listing.sort(field);
        pane.route.order = pane.listing.order;
        pane.show_cursor();
        self.persist(cx);
        cx.notify();
    }

    pub fn refresh_all(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        for tab in &mut self.tabs {
            for pane in std::iter::once(&mut tab.left).chain(&mut tab.right) {
                if pane.loading.is_none() {
                    pane.loaded = false;
                }
            }
        }
        self.ensure_loaded(w, cx);
    }

    fn show_places(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Places;
        if !self.providers.iter().any(|s| s == "sftp") {
            return;
        }
        let call = self.client.request(json!({"op":"endpoints"}));
        self.overlay_task = Some(cx.spawn(async move |view, cx| {
            let result = call.wait().await;
            let _ = view.update(cx, |this, cx| {
                match result {
                    Ok(reply) => this.endpoints = reply.data.endpoints,
                    Err(e) => {
                        this.endpoints.clear();
                        this.notice.error(format!("{e:#}"));
                    }
                }
                this.overlay_task = None;
                cx.notify();
            });
        }));
    }

    pub fn choose_path(&mut self, purpose: PickPath, w: &mut Window, cx: &mut Context<Self>) {
        #[cfg(feature = "capture")]
        assert!(!self.replay, "回放不能打开真实系统选择器");
        let file = purpose == PickPath::Archive;
        let title = if file {
            self.tr("打开 ZIP 压缩包", "Open ZIP archive")
        } else {
            self.tr("选择文件夹", "Select folder")
        };
        let request = cx.prompt_for_paths(PathPromptOptions {
            files: file,
            directories: !file,
            multiple: false,
            prompt: Some(title.into()),
        });
        cx.spawn_in(w, async move |view, cx| {
            let response = request.await;
            let _ = view.update_in(cx, |this, w, cx| {
                match response {
                    Ok(Ok(Some(paths))) if !paths.is_empty() => {
                        this.accept_path(purpose, &paths[0], w, cx)
                    }
                    Ok(Ok(_)) => (),
                    _ => this
                        .notice
                        .error(this.tr("无法打开系统选择器", "System picker unavailable")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn accept_path(
        &mut self,
        purpose: PickPath,
        path: &std::path::Path,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = ws::qualified(path);
        match purpose {
            PickPath::TransferDestination => {
                edit(&self.form, Some(ws::display(&target)), false, w, cx)
            }
            PickPath::Directory => self.navigate(Travel::Visit(target), w, cx),
            PickPath::Archive
                if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("zip")) =>
            {
                self.navigate(
                    Travel::Visit(format!("zip::{}", target.trim_start_matches("fs::"))),
                    w,
                    cx,
                )
            }
            PickPath::Archive => self
                .notice
                .error(self.tr("请选择 ZIP 压缩包", "Choose a ZIP archive")),
        }
    }

    fn favorite(&mut self, path: String, cx: &mut Context<Self>) {
        let request = self.client.request(json!({"op":"favorite","path":path}));
        cx.spawn(async move |view, cx| {
            let result = request.wait().await;
            let _ = view.update(cx, |this, cx| {
                match result {
                    Ok(reply) => {
                        this.favorites = reply.data.favorites;
                        this.notice
                            .done(if this.favorites.iter().any(|f| f.path == path) {
                                this.tr("已添加到收藏", "Added to favorites")
                            } else {
                                this.tr("已从收藏移除", "Removed from favorites")
                            });
                    }
                    Err(e) => this.notice.error(format!("{e:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn address_value(&mut self, value: String, w: &mut Window, cx: &mut Context<Self>) {
        self.dispatch(Address, w, cx);
        edit(&self.address, Some(value), false, w, cx);
    }

    pub fn submit_address(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let value = self.address.read(cx).value().to_string();
        match ws::resolve(&value, self.path()) {
            Ok(path) => self.navigate(Travel::Visit(path), w, cx),
            Err(err) => {
                self.notice.error(err.to_string());
                cx.notify();
            }
        }
    }

    fn form(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        self.open_page(
            if cmd == Palette {
                Page::Palette
            } else {
                Page::Form(cmd)
            },
            w,
            cx,
        );
        let value = match cmd {
            Rename => self.pane().listing.current().unwrap().name.clone(),
            CopyTo | MoveTo => self
                .other_path()
                .map_or_else(|| ws::display(self.path()), |path| ws::display(&path)),
            Search => self
                .pane()
                .route
                .search
                .clone()
                .unwrap_or_else(|| self.pane().listing.filter.clone()),
            Compress | Extract => {
                let listing = &self.pane().listing;
                let base = listing
                    .current()
                    .filter(|_| listing.selected.len() == 1)
                    .map(|entry| {
                        if entry.dir {
                            entry.name.clone()
                        } else {
                            std::path::Path::new(&entry.name)
                                .file_stem()
                                .and_then(|n| n.to_str())
                                .unwrap_or(&entry.name)
                                .to_owned()
                        }
                    })
                    .unwrap_or_else(|| self.tr("归档", "Archive").to_owned());
                let ext = if cmd == Compress { ".zip" } else { "" };
                let mut name = format!("{base}{ext}");
                let names: std::collections::HashSet<_> = listing
                    .items
                    .iter()
                    .map(|e| e.name.to_lowercase())
                    .collect();
                for count in 2.. {
                    if !names.contains(&name.to_lowercase()) {
                        break;
                    }
                    name = format!("{base} ({count}){ext}");
                }
                name
            }
            NewFolder => self.tr("新建文件夹", "New folder").into(),
            NewFile => self.tr("新建文件.txt", "New file.txt").into(),
            _ => String::new(),
        };
        let hint = match cmd {
            Palette => self.tr(
                "搜索操作或 OpenShell 命令",
                "Find an action or OpenShell command",
            ),
            CopyTo | MoveTo => self.tr("目标文件夹路径", "Destination folder"),
            Search => self.tr("按名称搜索此目录及子目录", "Search file names in this tree"),
            _ => self.tr("名称", "Name"),
        };
        self.form.update(cx, |i, cx| i.set_placeholder(hint, w, cx));
        let file = matches!(cmd, NewFile | Compress)
            || cmd == Rename && self.pane().listing.current().is_some_and(|e| !e.dir);
        let end = if file {
            std::path::Path::new(&value)
                .file_stem()
                .and_then(|s| s.to_str())
                .map_or(value.len(), str::len)
        } else {
            value.len()
        };
        edit(&self.form, Some(value), false, w, cx);
        self.form
            .update(cx, |i, cx| i.set_selected_range(0..end, cx));
    }

    pub fn submit_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.confirm.active() {
            return;
        }
        if matches!(self.page, Page::Palette) {
            if let Some(action) = self.matches(cx).get(self.palette_index) {
                self.choose_action(action.clone(), w, cx);
            }
            return;
        }
        let Page::Form(cmd) = self.page else {
            return;
        };
        let value = self.form.read(cx).value().to_string();
        let label = self.label(cmd).to_string();
        match cmd {
            Search if !value.trim().is_empty() => {
                self.navigate(Travel::Search(value.trim().to_string()), w, cx)
            }
            Search => {
                self.form_error = Some(
                    self.tr("请输入要查找的名称", "Enter a name to search for")
                        .into(),
                )
            }
            NewFolder | NewFile | Rename | Compress | Extract => {
                if !ws::valid_name(&value) {
                    self.form_error = Some(
                        self.tr(
                            "请输入有效的单个名称，不能包含路径分隔符",
                            "Enter one valid name without path separators",
                        )
                        .into(),
                    );
                } else {
                    let request = if matches!(cmd, Compress | Extract) {
                        let name =
                            if cmd == Compress && !value.to_ascii_lowercase().ends_with(".zip") {
                                format!("{value}.zip")
                            } else {
                                value
                            };
                        let destination = ws::join(self.path(), &name);
                        if self
                            .pane()
                            .listing
                            .items
                            .iter()
                            .any(|e| e.name.eq_ignore_ascii_case(&name))
                        {
                            self.form_error = Some(
                                self.tr(
                                    "该名称已存在，请换一个名称",
                                    "This name is already in use",
                                )
                                .into(),
                            );
                            cx.notify();
                            return;
                        }
                        if cmd == Compress {
                            json!({"op":"compress","paths":self.selected_paths(),"destination":destination})
                        } else {
                            json!({"op":"extract","path":self.pane().listing.current().unwrap().path,"destination":destination})
                        }
                    } else if cmd == Rename {
                        let Some(item) = self.pane().listing.current() else {
                            return;
                        };
                        if item.name == value {
                            self.dismiss(w, cx);
                            return;
                        }
                        json!({"op":"rename","path":item.path,"name":value})
                    } else {
                        json!({
                            "op": if cmd == NewFolder { "mkdir" } else { "touch" },
                            "path": ws::join(self.path(), &value)
                        })
                    };
                    self.dismiss(w, cx);
                    self.batch(
                        Batch {
                            label,
                            requests: vec![request],
                            clear_cut: None,
                        },
                        w,
                        cx,
                    );
                }
            }
            CopyTo | MoveTo => match ws::resolve(&value, self.path()) {
                Ok(folder) if ws::local(&folder).is_some() => {
                    let paths = self.selected_paths();
                    self.dismiss(w, cx);
                    self.transfer(paths, folder, cmd == MoveTo, None, w, cx);
                }
                _ => {
                    self.form_error = Some(
                        self.tr("请选择本地目标文件夹", "Choose a local destination folder")
                            .into(),
                    )
                }
            },
            _ => (),
        }
        cx.notify();
    }

    pub fn choose_action(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss(w, cx);
        match action {
            Action::Builtin(cmd) => self.dispatch(cmd, w, cx),
            Action::Shell(command) => {
                self.console_open = true;
                edit(&self.shell, Some(format!("{command} ")), false, w, cx);
            }
        }
    }

    pub fn matches(&self, cx: &App) -> Vec<Action> {
        let query = self.form.read(cx).value().trim().to_lowercase();
        let mut choices = Vec::new();
        for &cmd in Cmd::ALL {
            let (zh, en, key) = cmd.strings();
            if self.allowed(cmd)
                && [zh, en, key, self.label(cmd)]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&query))
            {
                choices.push(Action::Builtin(cmd));
            }
        }
        choices.extend(
            self.commands
                .iter()
                .filter(|s| s.to_lowercase().contains(&query))
                .cloned()
                .map(Action::Shell),
        );
        choices
    }
}
