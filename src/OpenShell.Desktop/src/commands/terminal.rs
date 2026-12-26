use super::*;

impl Workspace {
    pub fn output_text(&self) -> String {
        self.log
            .iter()
            .map(|record| format!("> {}\r\n{}", record.title, record.detail))
            .collect::<Vec<_>>()
            .join("\r\n")
    }

    pub fn run_command(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.running.is_some() {
            self.notice.attention(self.tr(
                "请等当前任务完成或先停止任务",
                "Finish or stop the current task first",
            ));
            cx.notify();
            return;
        }
        let line = self.shell.read(cx).value().trim().to_string();
        if line.is_empty() {
            return;
        }
        let pane = self.pane().id;
        let path = self.path().to_owned();
        let call = self
            .client
            .request(json!({"op":"command","text":line,"path":path}));
        self.running = Some(Running {
            id: call.id(),
            title: self.tr("执行命令", "Running command").into(),
            total: 1,
            ..Default::default()
        });
        self.history_index = None;
        if self.history.last() != Some(&line) {
            self.history.push(line.clone());
        }
        if self.history.len() > 250 {
            self.history.remove(0);
        }
        self.completions.clear();
        self.console_open = true;
        self.notice.clear();
        edit(&self.shell, Some(String::new()), false, w, cx);
        cx.notify();
        cx.spawn_in(w, async move |view, cx| {
            let result = call.wait().await;
            let _ = view.update_in(cx, |this, w, cx| {
                this.running = None;
                let (detail, error) = match result {
                    Ok(reply) => {
                        this.can_undo = reply.can_undo;
                        this.can_redo = reply.can_redo;
                        this.connected = true;
                        let data = reply.data;
                        this.language = data.language;
                        // 等待命令时用户可能切换窗格或另行导航。只更新发起命令且未离开的目录。
                        if !data.location.is_empty()
                            && data.location != path
                            && this
                                .by_id(pane)
                                .is_some_and(|p| p.route.path == path && p.loading.is_none())
                        {
                            this.load(pane, Travel::Visit(data.location), w, cx);
                        }
                        let mut text = data.output.trim_end().to_string();
                        if !data.error.is_empty() {
                            if !text.is_empty() {
                                text.push('\n');
                            }
                            text.push_str(data.error.trim_end());
                        }
                        if text.is_empty() {
                            text = format!("{} {}", this.tr("退出码", "Exit code"), data.exit_code);
                        }
                        (text, data.exit_code != 0 || !data.error.is_empty())
                    }
                    Err(err) => (format!("{err:#}"), true),
                };
                this.log.push_back(Record {
                    stopped: false,
                    title: line,
                    detail,
                    error,
                });
                if this.log.len() > 60 {
                    this.log.pop_front();
                }
                this.console_scroll.scroll_to_bottom();
                this.refresh_all(w, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn history_move(&mut self, prev: bool, w: &mut Window, cx: &mut Context<Self>) {
        let count = self.history.len();
        let last = self.history_index.unwrap_or(count);
        let index = if prev {
            last.saturating_sub(1)
        } else {
            (last + 1).min(count)
        };
        self.history_index = (index < count).then_some(index);
        self.completions.clear();
        edit(
            &self.shell,
            Some(self.history.get(index).cloned().unwrap_or_default()),
            false,
            w,
            cx,
        );
    }

    pub fn complete(&mut self, back: bool, w: &mut Window, cx: &mut Context<Self>) {
        let line = self.shell.read(cx).value().to_string();
        if self
            .completions
            .get(self.completion_index)
            .is_some_and(|s| self.completion_base.clone() + s == line)
        {
            let n = self.completions.len();
            self.completion_index = (self.completion_index + if back { n - 1 } else { 1 }) % n;
            self.apply_completion(w, cx);
            return;
        }
        let request = self
            .client
            .request(json!({"op":"complete","path":self.path(),"text":line}));
        cx.spawn_in(w, async move |view, cx| {
            let res = request.wait().await;
            let _ = view.update_in(cx, |this, w, cx| {
                if !this.shell.focus_handle(cx).is_focused(w)
                    || this.shell.read(cx).value().as_str() != line
                {
                    return;
                }
                match res {
                    Ok(reply) if !reply.data.suggestions.is_empty() => {
                        this.completions = reply.data.suggestions;
                        this.completion_index = if back { this.completions.len() - 1 } else { 0 };
                        this.completion_base = line
                            .rsplit_once(' ')
                            .map(|(base, _)| format!("{base} "))
                            .unwrap_or_default();
                        this.apply_completion(w, cx);
                    }
                    Ok(_) => this
                        .notice
                        .attention(this.tr("没有补全候选", "No completions")),
                    Err(e) => this.notice.error(format!("{e:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn apply_completion(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let value = format!(
            "{}{}",
            self.completion_base, self.completions[self.completion_index]
        );
        edit(&self.shell, Some(value), false, w, cx);
        cx.notify();
    }
}
