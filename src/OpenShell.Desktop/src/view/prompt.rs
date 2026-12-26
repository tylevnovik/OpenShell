use super::*;
impl Workspace {
    pub(super) fn task_status(&self, job: &Running) -> String {
        let state = if job.cancelled {
            self.tr("停止中", "Stopping")
        } else if job.paused {
            if job.transfer.as_ref().is_some_and(|p| p.paused) {
                self.tr("已暂停", "Paused")
            } else {
                self.tr("暂停中", "Pausing")
            }
        } else {
            ""
        };
        if state.is_empty() {
            job.title.clone()
        } else {
            format!("{} · {state}", job.title)
        }
    }

    fn task_summary(&self, job: &Running) -> String {
        let title = self.task_status(job);
        match job
            .transfer
            .as_ref()
            .and_then(ws::TransferProgress::fraction)
        {
            Some(value) => format!("{title}  {:.0}%", value * 100.),
            None if job.transfer.is_some() || job.total > 1 => {
                format!("{title}  {}/{}", job.done, job.total)
            }
            None => title,
        }
    }

    pub(super) fn prompt(&self, l: Layout, p: Palette, w: &Window, cx: &mut Context<Self>) -> Div {
        let running = self.running.as_ref();
        let input = self.shell.focus_handle(cx).is_focused(w);
        let mode = if self.language.to_ascii_lowercase().contains("ps") {
            "PS"
        } else {
            "osh"
        };
        let mut dock = col()
            .w_full()
            .relative()
            .flex_shrink_0()
            .glass_surface(p, Glass::Regular, p.radius(11., 21.), p.sheet_fill())
            .shadow(p.floating_shadow(false));
        if self.console_open {
            let height = (l.height * 0.285).clamp(136., 345.);
            let heading = probe(
                row()
                    .w_full()
                    .h(px(35.))
                    .flex_shrink_0()
                    .gap(px(5.))
                    .px(px(13.))
                    .child(icon(Icon::SquareTerminal, 16., p.blue))
                    .child(bold(self.tr("命令输出", "Output"), 13., p.ink))
                    .when(l.content > 740., |d| {
                        d.child(
                            text(ws::display(self.path()), 12., p.muted)
                                .truncate()
                                .ml(px(7.)),
                        )
                    })
                    .child(gap())
                    .child(self.tool(CopyOutput, p, cx))
                    .child(self.tool(ClearOutput, p, cx))
                    .child(
                        control(
                            "collapse-output",
                            self.tr("收起输出", "Collapse output"),
                            Icon::ChevronDown,
                            false,
                            p,
                        )
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.console_open = false;
                            this.dismiss(w, cx);
                        })),
                    ),
                "console-tools",
            );
            let mut output = col()
                .id("output")
                .track_scroll(&self.console_scroll)
                .overflow_y_scroll()
                .size_full()
                .bg(rgb(p.soft))
                .rounded(px(10.))
                .p(px(10.))
                .gap(px(7.))
                .font_family("Cascadia Mono");
            if self.log.is_empty() && running.is_none() {
                output = output.child(text(
                    self.tr(
                        "输入命令并按 Enter 执行。Tab 补全，↑ ↓ 浏览历史。",
                        "Enter runs a command. Tab completes it. ↑ and ↓ browse history.",
                    ),
                    13.,
                    p.muted,
                ));
            }
            for record in &self.log {
                let value = record.detail.chars().take(14000).collect::<String>();
                output = output.child(
                    col()
                        .gap(px(2.))
                        .flex_shrink_0()
                        .child(bold(format!("› {}", record.title), 13., p.blue))
                        .child(
                            text(value, 13., if record.error { p.minus } else { p.ink })
                                .line_height(px(19.)),
                        )
                        .when(record.detail.chars().count() > 14000, |d| {
                            d.child(text(
                                self.tr(
                                    "显示已截断，可复制完整输出",
                                    "Display trimmed. Copy to see all captured output.",
                                ),
                                12.,
                                p.muted,
                            ))
                        }),
                );
            }
            dock = dock.child(heading).child(
                div()
                    .mx(px(9.))
                    .h(px(height - 35.))
                    .relative()
                    .child(output)
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .child(Scrollbar::vertical(&self.console_scroll)),
                    ),
            );
        }
        let expand = hint(tap("prompt-toggle"), self.tip(Console))
            .relative()
            .h(px(32.))
            .flex_shrink_0()
            .gap(px(6.))
            .px(px(9.))
            .bg(tint(p.blue, 24))
            .rounded(p.radius(7., 12.))
            .with_feedback(p.feedback())
            .child(icon(Icon::SquareTerminal, 17., p.blue))
            .child(bold(mode, 13., p.blue).font_family("Cascadia Mono"))
            .on_click(cx.listener(|this, _, w, cx| {
                if this.console_open {
                    this.console_open = false;
                    this.dismiss(w, cx);
                } else {
                    this.dispatch(Console, w, cx);
                }
            }));
        let idle = self.shell.read(cx).value().is_empty();
        let footer = probe(
            row()
                .w_full()
                .gap(px(9.))
                .h(px(if l.compact { 42. } else { 51. }))
                .px(px(10.))
                .flex_shrink_0()
                .child(expand)
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(&self.shell)
                            .appearance(false)
                            .h(px(34.))
                            .px(px(3.))
                            .text_size(px(13.5))
                            .font_family("Cascadia Mono"),
                    ),
                )
                .when_else(
                    running.is_some(),
                    |d| {
                        let task = running.unwrap();
                        d.child(
                            hint(tap("active-job"), self.label(Tasks))
                                .gap(px(7.))
                                .max_w(px(l.content * 0.3))
                                .when_else(
                                    task.paused,
                                    |d| d.child(icon(Icon::CirclePause, 16., p.blue)),
                                    |d| {
                                        d.child(glass::notice::activity(p.blue, cx.reduce_motion()))
                                    },
                                )
                                .child(text(self.task_summary(task), 12., p.muted).truncate())
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.dispatch(Tasks, w, cx)),
                                ),
                        )
                        .child(self.tool(Cancel, p, cx))
                    },
                    |d| {
                        d.when(!input && idle && l.content > 715., |d| {
                            d.child(text(self.tr("Tab 补全", "Tab to complete"), 12., p.faint))
                        })
                        .child(rule(p))
                        .child(
                            control(
                                "run",
                                self.tr("执行命令  Enter", "Run command  Enter"),
                                Icon::CornerDownLeft,
                                !idle,
                                p,
                            )
                            .on_click(cx.listener(|this, _, w, cx| {
                                if this.shell.read(cx).value().is_empty() {
                                    this.dispatch(Console, w, cx);
                                } else {
                                    this.run_command(w, cx);
                                }
                            })),
                        )
                    },
                ),
            "prompt",
        );
        dock.child(footer)
    }
}
