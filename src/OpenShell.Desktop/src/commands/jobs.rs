use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::sync::Arc;

impl Workspace {
    pub fn preview(&mut self, cx: &mut Context<Self>) {
        self.detail_scroll = ScrollHandle::new();
        if let Some(image) = self.peek.image.take() {
            cx.drop_image(image, None);
        }
        self.peek = Peek::default();
        let state = &self.pane().listing;
        let Some(entry) = state.current() else {
            return;
        };
        let full = matches!(self.page, Page::QuickLook);
        let local = ws::local(&entry.path)
            .filter(|_| ws::preview::supported(entry))
            .map(std::path::PathBuf::from);
        // 虚拟、链接和按需下载的内容只在用户主动预览时读取。
        if entry.dir
            || state.selected.len() != 1
            || !full && (!self.prefs.inspector || local.is_none() || entry.on_demand)
        {
            return;
        }
        let path = entry.path.clone();
        let kind = entry.kind();
        self.peek.path = path.clone();
        let max = if full { (2200, 1600) } else { (680, 490) };
        let client = self.client.clone();
        let cancel = ws::local::Cancel::default();
        let guard = cancel.guard();
        self.peek.pending = Some(cx.spawn(async move |view, cx| {
            let _guard = guard;
            let result = if let Some(file) = local {
                cx.background_executor()
                    .spawn(async move { ws::preview::read(&file, kind, max, &cancel) })
                    .await
            } else {
                let result = client
                    .request(json!({"op":"preview","path":path}))
                    .wait()
                    .await;
                cx.background_executor()
                    .spawn(async move {
                        let data = result?.data;
                        if let Some(encoded) = data.png.filter(|png| !png.is_empty()) {
                            let mut preview =
                                ws::preview::decode(&STANDARD.decode(encoded)?, max, &cancel)?;
                            if !data.text.is_empty() {
                                preview.text = data.text;
                            }
                            Ok(preview)
                        } else {
                            Ok(ws::preview::Preview {
                                text: data.text,
                                frame: None,
                                truncated: data.truncated,
                            })
                        }
                    })
                    .await
            };
            let _ = view.update(cx, |this, cx| {
                if this.peek.path != path {
                    return;
                }
                match result {
                    Ok(ws::preview::Preview {
                        mut text,
                        frame,
                        truncated,
                    }) => {
                        if truncated {
                            text.push_str("\n…");
                        }
                        this.peek.text = text;
                        this.peek.image = frame.map(|f| Arc::new(RenderImage::new([f])));
                    }
                    Err(error) => {
                        this.peek.text = format!("{error:#}");
                        this.peek.error = true;
                    }
                }
                this.peek.pending = None;
                cx.notify();
            });
        }));
    }

    pub fn selected_paths(&self) -> Vec<String> {
        self.pane()
            .listing
            .chosen()
            .map(|e| e.path.clone())
            .collect()
    }

    pub fn sync_clip(&mut self) {
        #[cfg(feature = "capture")]
        if self.replay {
            return;
        }
        if self
            .clip
            .as_ref()
            .is_some_and(|clip| clip.stale(platform::sequence()))
        {
            self.clip = None;
        }
    }

    pub fn copy_files(&mut self, cut: bool) {
        let paths = self.selected_paths();
        self.pasted_cut = None;
        #[cfg(feature = "capture")]
        if self.replay {
            self.clip = Some(Clip::new(paths, cut, 0));
            return;
        }
        match platform::put_files(&paths, cut) {
            Ok(sequence) => {
                let label = if cut {
                    self.tr("已剪切", "Cut")
                } else {
                    self.tr("已复制", "Copied")
                };
                self.notice.done(format!("{label} · {}", paths.len()));
                self.clip = Some(Clip::new(paths, cut, sequence));
            }
            Err(e) => self.notice.error(format!("{e:#}")),
        }
    }

    pub fn paste(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.sync_clip();
        #[cfg(feature = "capture")]
        if self.replay && self.clip.is_none() {
            return;
        }
        let selection = self
            .clip
            .as_ref()
            .map(|c| (c.paths.clone(), c.cut, c.sequence));
        let (paths, cut, sequence) = match selection.map(Ok).unwrap_or_else(platform::files) {
            Ok(c) => c,
            Err(e) => {
                self.notice.error(format!("{e:#}"));
                return;
            }
        };
        if cut && sequence != 0 && self.pasted_cut == Some(sequence) {
            self.notice.attention(self.tr(
                "这些项目已经移动，请重新剪切",
                "Already moved. Cut a new selection.",
            ));
            return;
        }
        self.transfer(
            paths,
            self.path().into(),
            cut,
            cut.then_some(sequence),
            w,
            cx,
        );
    }

    pub fn transfer(
        &mut self,
        paths: Vec<String>,
        destination: String,
        moving: bool,
        clear_cut: Option<u32>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        if ws::local(&destination).is_none() {
            self.notice.error(self.tr(
                "写入目标须为本地目录",
                "Choose a local folder as destination",
            ));
            cx.notify();
            return;
        }
        let label = self.tr(
            if moving { "移动" } else { "复制" },
            if moving { "Move" } else { "Copy" },
        );
        let mut requests = vec![];
        for path in paths {
            let name = ws::label(&path);
            if !ws::valid_name(&name) {
                self.notice.error(format!(
                    "{} · {name}",
                    self.tr("不能作为本地文件名", "Invalid local name")
                ));
                cx.notify();
                return;
            }
            let target = ws::join(&destination, &name);
            if path.eq_ignore_ascii_case(&target) {
                self.notice
                    .attention(self.tr("请选择其他文件夹作为目标", "Choose a different folder"));
                cx.notify();
                return;
            }
            requests.push(json!({
                "op": if moving { "move" } else { "copy" },
                "path": path, "destination": target
            }));
        }
        let batch = Batch {
            label: label.into(),
            requests,
            clear_cut,
        };
        if moving {
            let title = self.tr("移动所选项目？", "Move selected items?");
            let message = format!(
                "{} {} → {}",
                batch.requests.len(),
                self.tr("项", "items"),
                ws::display(&destination)
            );
            self.confirm.open(
                Question::new(title, message, label).cancel_label(self.tr("取消", "Cancel")),
                batch,
                w,
                cx,
            );
            cx.notify();
        } else {
            self.batch(batch, w, cx);
        }
    }

    pub fn propose_delete(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        let permanent = cmd == Delete;
        let paths = self.selected_paths();
        let subject = if paths.len() == 1 {
            ws::display(&paths[0])
        } else {
            let mut text = format!("{} {}", paths.len(), self.tr("个项目", "items"));
            for path in paths.iter().take(3) {
                text.push_str(&format!("\n{}", ws::label(path)));
            }
            if paths.len() > 3 {
                text.push_str("\n…");
            }
            text
        };
        let (title, note) = if permanent {
            (
                self.tr("永久删除所选项目？", "Permanently delete selection?"),
                self.tr("这项操作无法撤销。", "This cannot be undone."),
            )
        } else {
            (
                self.tr("移到回收站？", "Move to trash?"),
                self.tr(
                    "可以在 OpenShell 回收站中还原。",
                    "Restore later from OpenShell trash.",
                ),
            )
        };
        let label = self.label(cmd);
        let op = if permanent { "delete" } else { "trash" };
        let requests = paths
            .into_iter()
            .map(|path| json!({"op": op, "path": path, "confirmed": permanent}))
            .collect();
        self.confirm.open(
            Question::new(title, format!("{subject}\n{note}"), label)
                .destructive()
                .cancel_label(self.tr("取消", "Cancel")),
            Batch {
                label: label.into(),
                requests,
                clear_cut: None,
            },
            w,
            cx,
        );
        cx.notify();
    }

    pub fn load_recovery(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.page = Page::Recovery;
        self.palette_index = 0;
        self.overlay_scroll = ScrollHandle::new();
        self.form_error = None;
        self.recovery = ws::RecoveryPage::default();
        let call = self
            .client
            .request(json!({"op": "recovery", "offset": offset}));
        self.overlay_task = Some(cx.spawn(async move |view, cx| {
            let result = call.wait().await;
            let _ = view.update(cx, |this, cx| {
                match result {
                    Ok(reply) => this.recovery = reply.data.recovery,
                    Err(error) => this.form_error = Some(format!("{error:#}")),
                }
                this.overlay_task = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn restore_item(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.running.is_some() || self.confirm.active() {
            return;
        }
        let Some(entry) = self.recovery.recoverable.get(index) else {
            return;
        };
        self.palette_index = index;
        let label = self.tr("还原", "Restore");
        let note = self.tr(
            "若原位置已有同名项目，会保留两个版本并停止。",
            "If the name is taken, both versions will be kept in place.",
        );
        self.confirm.open(
            Question::new(
                self.tr("还原到原位置？", "Restore to the original location?"),
                format!("{}\n{note}", ws::display(&entry.path)),
                label,
            )
            .cancel_label(self.tr("取消", "Cancel")),
            Batch {
                label: label.into(),
                requests: vec![json!({"op":"restore", "trashId":entry.id, "path":entry.path})],
                clear_cut: None,
            },
            w,
            cx,
        );
        cx.notify();
    }

    pub fn answer(&mut self, accepted: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(batch) = self.confirm.answer(accepted, w, cx) {
            self.dismiss(w, cx);
            self.batch(batch, w, cx);
        }
        cx.notify();
    }

    pub fn stop_loading(&mut self) {
        let cancelled = self.tr("已取消", "Cancelled");
        let pane = self.pane_mut();
        pane.loading = None;
        pane.reveal = None;
        if !pane.loaded {
            pane.error = Some(cancelled.to_string());
        }
    }

    pub fn batch(&mut self, batch: Batch, w: &mut Window, cx: &mut Context<Self>) {
        if self.running.is_some() || batch.requests.is_empty() {
            return;
        }
        let total = batch.requests.len();
        let active = self.pane().id;
        let title = batch.label;
        let client = self.client.clone();
        let transfer = matches!(
            batch.requests[0]["op"].as_str(),
            Some("copy" | "move" | "compress" | "extract")
        );
        self.running = Some(Running {
            title: title.clone(),
            total,
            transfer: transfer.then(ws::TransferProgress::default),
            ..Default::default()
        });
        self.notice.clear();
        cx.notify();
        cx.spawn_in(w, async move |view, cx| {
            let mut done = 0;
            let mut last = String::new();
            let mut failure = None;
            let mut reveal = None;
            for request in batch.requests {
                let start = view.update(cx, |this, cx| {
                    let run = this.running.as_mut()?;
                    if run.cancelled {
                        return None;
                    }
                    let next = if transfer {
                        let name = request["path"]
                            .as_str()
                            .or_else(|| request["destination"].as_str())
                            .map(ws::label)
                            .unwrap_or_default();
                        run.transfer = Some(ws::TransferProgress {
                            name: name.clone(),
                            ..Default::default()
                        });
                        let (next, updates) = client.transfer(request.clone(), run.paused);
                        let id = next.id();
                        cx.spawn(async move |view, cx| {
                            while let Ok(mut update) = updates.recv().await {
                                if update.name.is_empty() {
                                    update.name = name.clone();
                                }
                                let _ = view.update(cx, |this, cx| {
                                    if let Some(job) = this.running.as_mut().filter(|r| r.id == id)
                                    {
                                        job.transfer = Some(update);
                                        cx.notify();
                                    }
                                });
                            }
                        })
                        .detach();
                        next
                    } else {
                        client.request(request.clone())
                    };
                    run.id = next.id();
                    run.done = done;
                    cx.notify();
                    Some(next)
                });
                let Ok(Some(call)) = start else {
                    failure = Some("取消 / Cancelled".to_owned());
                    break;
                };
                match call.wait().await {
                    Ok(reply) => {
                        done += 1;
                        last = if reply.data.path.is_empty() {
                            reply.data.operation
                        } else {
                            ws::display(&reply.data.path)
                        };
                        if request["op"] == "restore"
                            && let Some(path) = request["path"].as_str()
                        {
                            last = ws::display(path);
                            reveal = Some(path.to_owned());
                        }
                        if matches!(
                            request["op"].as_str(),
                            Some(
                                "mkdir"
                                    | "touch"
                                    | "rename"
                                    | "copy"
                                    | "move"
                                    | "compress"
                                    | "extract"
                            )
                        ) {
                            reveal = Some(reply.data.path);
                        }
                        let _ = view.update(cx, |this, cx| {
                            this.can_undo = reply.can_undo;
                            this.can_redo = reply.can_redo;
                            if let Some(task) = &mut this.running {
                                task.done = done;
                            }
                            cx.notify();
                        });
                    }
                    Err(error) => {
                        let path = request["path"]
                            .as_str()
                            .map(ws::display)
                            .unwrap_or_default();
                        failure = Some(format!("{path}\n{error:#}"));
                        break;
                    }
                }
            }
            let _ = view.update_in(cx, |this, w, cx| {
                let stopped =
                    this.running.take().is_some_and(|job| job.cancelled) && failure.is_some();
                let error = failure.is_some() && !stopped;
                let mut summary = format!("{title}  {done}/{total}");
                let detail = failure.unwrap_or(last);
                if done > 0
                    && let Some(sequence) = batch.clear_cut
                {
                    // 不改写系统剪贴板，尤其是其他应用已替换剪贴板的情况。
                    this.pasted_cut = Some(sequence);
                    if this
                        .clip
                        .as_ref()
                        .is_some_and(|clip| clip.sequence == sequence)
                    {
                        this.clip = None;
                    }
                }
                if stopped {
                    summary.push_str(this.tr(" · 已停止", " · Stopped"));
                    this.notice.attention(summary.clone());
                } else if error {
                    this.notice.error(format!("{summary} · {detail}"));
                } else {
                    this.notice.done(summary.clone());
                }
                if let Some(pane) = this.by_id_mut(active)
                    && pane.loading.is_none()
                    && let Some(path) = reveal
                    && ws::parent(&path).as_deref() == Some(&pane.route.path)
                {
                    pane.reveal = Some(path);
                }
                this.jobs.push_front(Record {
                    stopped,
                    title: summary,
                    detail,
                    error,
                });
                this.jobs.truncate(80);
                this.refresh_all(w, cx);
                cx.notify();
            });
        })
        .detach();
    }
}
