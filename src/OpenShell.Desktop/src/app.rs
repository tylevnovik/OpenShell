use crate::{Launch, glass, platform, ws};
use glass::{
    Dialog, Notice,
    components::Labels,
    gpui::{
        component::input::{InputEvent, InputState},
        prelude::*,
        *,
    },
};
use serde_json::{Value, json};
use std::{collections::VecDeque, path::PathBuf, sync::Arc};
use ws::{Listing, Route, TabState, Travel};

pub struct Pane {
    pub id: u64,
    pub route: Route,
    pub listing: Listing,
    pub scroll: UniformListScrollHandle,
    pub columns: usize,
    pub error: Option<String>,
    pub loading: Option<Task<()>>,
    pub loaded: bool,
    watch: Option<(String, Task<()>)>,
    pub reveal: Option<String>,
}

impl Pane {
    fn new(id: u64, route: Route) -> Self {
        Self {
            id,
            route,
            listing: Listing::default(),
            scroll: UniformListScrollHandle::new(),
            columns: 1,
            error: None,
            loading: None,
            loaded: false,
            reveal: None,
            watch: None,
        }
    }
    pub fn show_cursor(&self) {
        let row = self.listing.position().unwrap_or(0) / self.columns;
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
    }
}

pub struct Tab {
    pub left: Pane,
    pub right: Option<Pane>,
    pub right_active: bool,
}

impl Tab {
    pub fn active(&self) -> &Pane {
        self.right
            .as_ref()
            .filter(|_| self.right_active)
            .unwrap_or(&self.left)
    }
    pub fn active_mut(&mut self) -> &mut Pane {
        self.right
            .as_mut()
            .filter(|_| self.right_active)
            .unwrap_or(&mut self.left)
    }
    fn restore(tab: TabState, n: &mut u64) -> Self {
        let mut make = |route| {
            *n += 1;
            Pane::new(*n, route)
        };
        Self {
            left: make(tab.left),
            right: tab.right.map(make),
            right_active: tab.right_active,
        }
    }
    fn save(&self) -> TabState {
        TabState {
            left: self.left.route.clone(),
            right: self.right.as_ref().map(|pane| pane.route.clone()),
            right_active: self.right_active,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    Back,
    Forward,
    Up,
    Refresh,
    Address,
    Filter,
    Search,
    Palette,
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
}

#[derive(Clone)]
pub enum Page {
    None,
    Form(Cmd),
    QuickLook,
    Settings,
    Help,
    Jobs,
    Recovery,
    Places,
    Palette,
    Menu { point: Point<Pixels>, row: usize },
    Properties,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PickPath {
    Directory,
    TransferDestination,
    Archive,
}

#[derive(Clone)]
pub struct Batch {
    pub label: String,
    pub requests: Vec<Value>,
    pub clear_cut: Option<u32>,
}

#[derive(Default)]
pub struct Running {
    pub id: u64,
    pub title: String,
    pub done: usize,
    pub total: usize,
    pub cancelled: bool,
    pub paused: bool,
    pub transfer: Option<ws::TransferProgress>,
}

#[derive(Default)]
pub struct Peek {
    pub path: String,
    pub text: String,
    pub image: Option<Arc<RenderImage>>,
    pub pending: Option<Task<()>>,
    pub error: bool,
}

pub struct Record {
    pub stopped: bool,
    pub title: String,
    pub detail: String,
    pub error: bool,
}

pub struct Clip {
    pub paths: Vec<String>,
    pub cut: bool,
    pub sequence: u32,
    cut_order: Vec<usize>,
}

impl Clip {
    pub fn new(paths: Vec<String>, cut: bool, sequence: u32) -> Self {
        // 保持用户请求顺序，额外索引只保存整数，不重复存储长路径。
        let mut cut_order = Vec::new();
        if cut {
            cut_order.extend(0..paths.len());
            cut_order.sort_unstable_by(|&a, &b| paths[a].cmp(&paths[b]));
        }
        Self {
            paths,
            cut,
            sequence,
            cut_order,
        }
    }

    pub fn marks(&self, path: &str) -> bool {
        self.cut_order
            .binary_search_by(|&i| self.paths[i].as_str().cmp(path))
            .is_ok()
    }

    pub fn stale(&self, sequence: u32) -> bool {
        sequence == 0 || self.sequence != sequence
    }
}

pub struct Workspace {
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub serial: u64,
    pub client: ws::Client,
    pub prefs: ws::Preferences,
    pub session: String,
    pub save_file: Option<ws::SessionFile>,
    pub save_task: Option<Task<()>>,
    pub recent: Vec<String>,
    pub favorites: Vec<ws::Favorite>,
    pub providers: Vec<String>,
    pub recovery: ws::RecoveryPage,
    pub endpoints: Vec<String>,
    pub overlay_task: Option<Task<()>>,
    pub thumbnails: crate::thumbnails::Thumbnails,
    pub drives: Vec<platform::Drive>,
    pub places: Vec<platform::Place>,
    pub commands: Vec<String>,
    pub connected: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub query: Entity<InputState>,
    pub address: Entity<InputState>,
    pub form: Entity<InputState>,
    pub shell: Entity<InputState>,
    pub focus: FocusHandle,
    pub page: Page,
    pub address_edit: bool,
    pub form_error: Option<String>,
    pub palette_index: usize,
    pub console_open: bool,
    pub log: VecDeque<Record>,
    pub jobs: VecDeque<Record>,
    pub running: Option<Running>,
    pub history: Vec<String>,
    pub history_index: Option<usize>,
    pub language: String,
    pub completions: Vec<String>,
    pub completion_index: usize,
    pub completion_base: String,
    pub notice: Notice,
    pub confirm: Dialog<Batch>,
    pub clip: Option<Clip>,
    pub pasted_cut: Option<u32>,
    pub peek: Peek,
    pub detail_scroll: ScrollHandle,
    pub side_scroll: ScrollHandle,
    pub console_scroll: ScrollHandle,
    pub overlay_scroll: ScrollHandle,
    pub logo: Arc<Image>,
    pub backgrounds: [Arc<Image>; 2],
    pub offset: time::UtcOffset,
    #[cfg(feature = "capture")]
    pub replay: bool,
}

impl Workspace {
    pub fn new(launch: Launch, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut serial = 0;
        let state = launch.state;
        let tabs = state
            .tabs
            .into_iter()
            .map(|tab| Tab::restore(tab, &mut serial))
            .collect();
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let query = cx.new(|cx| InputState::new(w, cx));
        let address = cx.new(|cx| InputState::new(w, cx));
        let form = cx.new(|cx| InputState::new(w, cx));
        let shell = cx.new(|cx| InputState::new(w, cx));
        cx.observe(&query, |this, input, cx| {
            let query = input.read(cx).value().to_string();
            if this.pane().listing.filter != query {
                this.pane_mut().listing.refilter(query);
                this.pane().show_cursor();
                this.preview(cx);
                cx.notify();
            }
        })
        .detach();
        cx.subscribe_in(&query, w, |this, _, event, w, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                if let Some(&id) = this.pane().listing.visible.first() {
                    this.select(this.pane().id, id, ws::Pick::default(), w, cx);
                } else {
                    w.focus(&this.focus, cx);
                }
            }
        })
        .detach();
        cx.subscribe_in(&form, w, |this, _, event, w, cx| match event {
            InputEvent::PressEnter { .. } => this.submit_form(w, cx),
            InputEvent::Change => {
                this.form_error = None;
                this.palette_index = 0;
                cx.notify();
            }
            _ => (),
        })
        .detach();
        cx.subscribe_in(&address, w, |this, _, event, w, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.submit_address(w, cx);
            }
        })
        .detach();
        cx.subscribe_in(&shell, w, |this, _, event, w, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.run_command(w, cx);
            }
            cx.notify();
        })
        .detach();
        let mut app = Self {
            tabs,
            active: state.active,
            serial,
            client: launch.client,
            prefs: state.preferences,
            session: launch.session,
            save_file: launch.file,
            save_task: None,
            recent: state.recent,
            favorites: vec![],
            providers: vec![],
            recovery: ws::RecoveryPage::default(),
            endpoints: vec![],
            overlay_task: None,
            thumbnails: Default::default(),
            drives: vec![],
            places: vec![],
            commands: vec![],
            connected: false,
            can_undo: false,
            can_redo: false,
            query,
            address,
            form,
            shell,
            focus,
            page: Page::None,
            address_edit: false,
            form_error: None,
            palette_index: 0,
            console_open: false,
            log: VecDeque::new(),
            jobs: VecDeque::new(),
            running: None,
            history: vec![],
            history_index: None,
            language: "osh".into(),
            completions: vec![],
            completion_index: 0,
            completion_base: String::new(),
            notice: Notice::default(),
            confirm: Dialog::default(),
            clip: None,
            pasted_cut: None,
            peek: Peek::default(),
            detail_scroll: ScrollHandle::new(),
            side_scroll: ScrollHandle::new(),
            console_scroll: ScrollHandle::new(),
            overlay_scroll: ScrollHandle::new(),
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                include_bytes!("../assets/openshell.svg").to_vec(),
            )),
            backgrounds: [
                Arc::new(Image::from_bytes(
                    ImageFormat::Png,
                    include_bytes!(concat!(env!("OUT_DIR"), "/light.png")).to_vec(),
                )),
                Arc::new(Image::from_bytes(
                    ImageFormat::Png,
                    include_bytes!(concat!(env!("OUT_DIR"), "/dark.png")).to_vec(),
                )),
            ],
            offset: time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC),
            #[cfg(feature = "capture")]
            replay: false,
        };
        app.labels(w, cx);
        if let Some(message) = launch.message {
            app.notice.error(message);
        }
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, |this, cx| {
                if this.running.is_some() {
                    this.page = Page::Jobs;
                    cx.notify();
                    false
                } else {
                    true
                }
            })
            .unwrap_or(true)
        });
        cx.on_release(|this, cx| {
            this.thumbnails.release(cx);
            if let Some(image) = this.peek.image.take() {
                cx.drop_image(image, None);
            }
            this.flush();
        })
        .detach();
        let disconnected = app.client.disconnections();
        cx.spawn(async move |view, cx| {
            while disconnected.recv().await.is_ok() {
                if view
                    .update(cx, |app, cx| {
                        app.connected = false;
                        app.can_undo = false;
                        app.can_redo = false;
                        app.language = "osh".into();
                        app.commands.clear();
                        app.providers.clear();
                        app.endpoints.clear();
                        app.overlay_task = None;
                        app.completions.clear();
                        app.notice.error(app.tr(
                            "命令会话已断开。按 F5 重新连接。",
                            "Shell disconnected. Press F5 to reconnect.",
                        ));
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        app.connect(cx);
        app.ensure_loaded(w, cx);
        app
    }
    pub fn tr(&self, zh: &'static str, en: &'static str) -> &'static str {
        if self.prefs.english { en } else { zh }
    }
    pub fn labels(&self, w: &mut Window, cx: &mut Context<Self>) {
        cx.set_global(if self.prefs.english {
            Labels::default()
        } else {
            Labels::chinese()
        });
        for (field, label) in [
            (&self.query, self.tr("筛选当前目录", "Filter folder")),
            (
                &self.shell,
                self.tr("输入 OpenShell 命令", "Enter an OpenShell command"),
            ),
            (
                &self.address,
                self.tr("输入路径或提供程序地址", "Enter a path or provider address"),
            ),
        ] {
            field.update(cx, |input, cx| input.set_placeholder(label, w, cx));
        }
    }
    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }
    pub fn pane(&self) -> &Pane {
        self.tab().active()
    }
    pub fn pane_mut(&mut self) -> &mut Pane {
        self.tabs[self.active].active_mut()
    }
    pub fn by_id(&self, id: u64) -> Option<&Pane> {
        self.tabs
            .iter()
            .flat_map(|t| std::iter::once(&t.left).chain(&t.right))
            .find(|p| p.id == id)
    }
    pub fn by_id_mut(&mut self, id: u64) -> Option<&mut Pane> {
        self.tabs
            .iter_mut()
            .flat_map(|t| std::iter::once(&mut t.left).chain(&mut t.right))
            .find(|p| p.id == id)
    }
    pub fn path(&self) -> &str {
        &self.pane().route.path
    }
    fn snapshot(&self) -> ws::Snapshot {
        ws::Snapshot {
            tabs: self.tabs.iter().map(Tab::save).collect(),
            active: self.active,
            recent: self.recent.clone(),
            preferences: self.prefs.clone(),
        }
    }
    fn flush(&self) {
        if let Some(path) = &self.save_file {
            let _ = path.save(&self.snapshot());
        }
    }
    pub fn persist(&mut self, cx: &mut Context<Self>) {
        if self.save_file.is_none() {
            return;
        }
        self.save_task = Some(cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(350))
                .await;
            let _ = view.update(cx, |app, cx| {
                if let Some(path) = &app.save_file
                    && let Err(e) = path.save(&app.snapshot())
                {
                    app.notice.error(format!(
                        "{} · {e}",
                        app.tr("会话保存失败", "Could not save session")
                    ));
                    cx.notify();
                }
            });
        }));
    }

    pub fn connect(&mut self, cx: &mut Context<Self>) {
        let hello = self.client.request(json!({"op":"hello"}));
        let locations = cx
            .background_executor()
            .spawn(async { platform::locations() });
        cx.spawn(async move |view, cx| {
            let result = hello.wait().await;
            let _ = view.update(cx, |this, cx| {
                match result {
                    Ok(msg) if msg.data.version == 1 => {
                        this.connected = true;
                        this.can_undo = msg.can_undo;
                        this.can_redo = msg.can_redo;
                        this.providers = msg.data.providers;
                        this.commands = msg.data.commands;
                        this.favorites = msg.data.favorites;
                    }
                    Ok(_) => this
                        .notice
                        .error(this.tr("后台协议版本不匹配", "Backend version mismatch")),
                    Err(e) => this.notice.error(format!("{e:#}")),
                }
                cx.notify();
            });
        })
        .detach();
        cx.spawn(async move |view, cx| {
            let (places, drives) = locations.await;
            let _ = view.update(cx, |this, cx| {
                #[cfg(feature = "capture")]
                if this.replay {
                    return;
                }
                this.places = places;
                this.drives = drives;
                cx.notify();
            });
        })
        .detach();
    }
    pub fn ensure_loaded(&mut self, w: &Window, cx: &mut Context<Self>) {
        let ids: Vec<_> = std::iter::once(&self.tab().left)
            .chain(&self.tab().right)
            .filter(|p| !p.loaded && p.loading.is_none())
            .map(|p| p.id)
            .collect();
        for id in ids {
            self.load(id, Travel::Reload, w, cx);
        }
    }
    pub fn navigate(&mut self, travel: Travel, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss(w, cx);
        self.load(self.pane().id, travel, w, cx);
    }
    pub fn load(&mut self, id: u64, travel: Travel, w: &Window, cx: &mut Context<Self>) {
        let Some(pane) = self.by_id(id) else {
            return;
        };
        let Some((path, search)) = pane.route.target(&travel) else {
            return;
        };
        let order = pane.route.order;
        let hidden = self.prefs.hidden;
        let watch_path = pane.watch.as_ref().map(|(path, _)| path.clone());
        let initial = !pane.loaded && travel == Travel::Reload && pane.route.search.is_none();
        let inspect = (initial || matches!(travel, Travel::Visit(_))) && ws::local(&path).is_some();
        let client = self.client.clone();
        let filter = if travel == Travel::Reload {
            pane.listing.filter.clone()
        } else {
            String::new()
        };
        let cancel = ws::local::Cancel::default();
        let guard = cancel.guard();
        let task = cx.spawn_in(w, async move |view, cx| {
            // 取消导航时任务被丢弃，通知已调度的扫描停止。只让最新任务提交历史与列表。
            let _guard = guard;
            let (path, reveal) = if inspect {
                cx.background_executor()
                    .spawn(async move { ws::destination(path) })
                    .await
            } else {
                (path, None)
            };
            let travel = if inspect && !initial {
                Travel::Visit(path.clone())
            } else {
                travel
            };
            let listing = if let Some(root) = ws::local(&path).map(PathBuf::from) {
                let subscribe = search.is_none()
                    && !path.starts_with("fs:://")
                    && watch_path.as_ref() != Some(&path);
                let show = reveal.as_deref().map(ws::label);
                cx.background_executor()
                    .spawn(async move {
                        let watch = subscribe
                            .then(|| ws::watch::Changes::subscribe(&root).ok())
                            .flatten();
                        let mut data = ws::local::scan_revealing(
                            &root,
                            search.as_deref(),
                            hidden,
                            show.as_deref(),
                            &cancel,
                        )?
                        .sorted(order);
                        data.refilter(filter);
                        Ok((data, watch))
                    })
                    .await
            } else {
                let op = if search.is_some() { "search" } else { "list" };
                let call = client.request(json!({
                    "op": op, "path": path, "hidden": hidden, "text": search
                }));
                match call.wait().await {
                    Ok(response) => Ok(cx
                        .background_executor()
                        .spawn(async move {
                            let mut listing = Listing::from_items(response.data.items, order);
                            listing.truncated = response.data.truncated;
                            listing.refilter(filter);
                            (listing, None)
                        })
                        .await),
                    Err(e) => Err(e),
                }
            };
            let _ = view.update_in(cx, |this, w, cx| {
                let active = this.pane().id == id;
                let Some(pane) = this.by_id_mut(id) else {
                    return;
                };
                pane.loading = None;
                match listing {
                    Ok((mut data, watch)) => {
                        if pane.route.order != data.order {
                            data.order = pane.route.order;
                            data.rebuild();
                        }
                        if travel == Travel::Reload {
                            data.refilter(pane.listing.filter.clone());
                            data.restore_selection(&pane.listing);
                        } else {
                            pane.scroll = UniformListScrollHandle::new();
                        }
                        if let Some(target) = reveal.or(pane.reveal.take()) {
                            data.select_path(&target);
                        }
                        if initial {
                            pane.route.path = path.clone();
                        }
                        pane.listing = data;
                        pane.route.commit(&travel);
                        if pane.route.search.is_some()
                            || pane
                                .watch
                                .as_ref()
                                .is_some_and(|(current, _)| *current != path)
                        {
                            pane.watch = None;
                        }
                        pane.loaded = true;
                        pane.error = None;
                        if pane.listing.cursor.is_some() {
                            pane.show_cursor();
                        }
                        if let Some(watch) = watch {
                            this.watch_directory(id, path.clone(), watch, w, cx);
                        }
                        if matches!(travel, Travel::Visit(_)) {
                            this.recent.retain(|s| *s != path);
                            this.recent.insert(0, path);
                            this.recent.truncate(12);
                        }
                        if travel != Travel::Reload {
                            this.persist(cx);
                        }
                    }
                    Err(e) => {
                        pane.reveal = None;
                        let text = format!("{e:#}");
                        if pane.loaded {
                            this.notice.error(text);
                        } else {
                            pane.error = Some(text);
                        }
                    }
                }
                if active {
                    this.sync_filter(w, cx);
                    this.preview(cx);
                }
                cx.notify();
            });
        });
        let pane = self.by_id_mut(id).unwrap();
        pane.error = None;
        pane.loading = Some(task);
        cx.notify();
    }

    fn visible_pane(&self, id: u64) -> bool {
        self.tab().left.id == id || self.tab().right.as_ref().is_some_and(|pane| pane.id == id)
    }
    fn watch_directory(
        &mut self,
        id: u64,
        path: String,
        watch: ws::watch::Changes,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.visible_pane(id) {
            return;
        }
        let watched = path.clone();
        let task = cx.spawn_in(w, async move |view, cx| {
            while watch.next().await {
                // 合并一批通知。操作确认或表单未结束时，避免改变目标选择。
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(180))
                        .await;
                    watch.drain();
                    let again = view.update_in(cx, |this, w, cx| {
                        let pane = this.by_id(id)?;
                        if !this.visible_pane(id)
                            || pane.route.path != watched
                            || pane.route.search.is_some()
                        {
                            return None;
                        }
                        if pane.loading.is_some()
                            || this.running.is_some()
                            || this.confirm.active()
                            || !matches!(this.page, Page::None)
                        {
                            return Some(true);
                        }
                        this.load(id, Travel::Reload, w, cx);
                        Some(false)
                    });
                    match again {
                        Ok(Some(true)) => continue,
                        Ok(Some(false)) => break,
                        _ => return,
                    }
                }
            }
        });
        if let Some(pane) = self.by_id_mut(id) {
            pane.watch = Some((path, task));
        }
    }

    pub fn sync_filter(&self, w: &mut Window, cx: &mut Context<Self>) {
        let query = &self.pane().listing.filter;
        if self.query.read(cx).value().as_str() != query {
            self.query
                .update(cx, |input, cx| input.set_value(query.clone(), w, cx));
        }
    }
    pub fn activate(&mut self, id: u64, w: &mut Window, cx: &mut Context<Self>) {
        if self.pane().id == id {
            return;
        }
        let tab = &mut self.tabs[self.active];
        tab.right_active = tab.right.as_ref().is_some_and(|p| p.id == id);
        self.address_edit = false;
        self.sync_filter(w, cx);
        self.preview(cx);
        self.persist(cx);
        cx.notify();
    }
    pub fn switch(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.active = index.min(self.tabs.len() - 1);
        for (index, tab) in self.tabs.iter_mut().enumerate() {
            for pane in std::iter::once(&mut tab.left).chain(&mut tab.right) {
                if index != self.active {
                    pane.watch = None;
                } else if pane.watch.is_none()
                    && pane.route.search.is_none()
                    && ws::local(&pane.route.path).is_some()
                {
                    pane.loaded = false;
                }
            }
        }
        self.dismiss(w, cx);
        self.sync_filter(w, cx);
        self.ensure_loaded(w, cx);
        self.preview(cx);
        self.persist(cx);
        cx.notify();
    }
    pub fn add_tab(&mut self, path: String, w: &mut Window, cx: &mut Context<Self>) {
        let mut tab = TabState::new(path);
        tab.left.grid = self.pane().route.grid;
        self.tabs.push(Tab::restore(tab, &mut self.serial));
        self.switch(self.tabs.len() - 1, w, cx);
    }
    pub fn close_tab(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.len() == 1 {
            return;
        }
        self.tabs.remove(index);
        self.switch(
            if self.active > index {
                self.active - 1
            } else {
                self.active
            },
            w,
            cx,
        );
    }
    pub fn split(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let tab = &mut self.tabs[self.active];
        if let Some(other) = tab.right.take() {
            if tab.right_active {
                tab.left = other;
            }
        } else {
            self.serial += 1;
            let mut route = tab.left.route.clone();
            route.search = None;
            tab.right = Some(Pane::new(self.serial, route));
        }
        tab.right_active = false;
        self.switch(self.active, w, cx);
    }
    pub fn select(
        &mut self,
        pane: u64,
        id: usize,
        pick: ws::Pick,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.activate(pane, w, cx);
        self.pane_mut().listing.pick(id, pick);
        self.address_edit = false;
        self.page = Page::None;
        w.focus(&self.focus, cx);
        self.preview(cx);
        cx.notify();
    }
}
