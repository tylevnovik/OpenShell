use super::*;
use glass::{Switch, Tabs, appearance};

mod locations;
mod recovery;
mod settings;

impl Workspace {
    pub(super) fn overlay(&self, l: Layout, p: Palette, cx: &mut Context<Self>) -> Option<Div> {
        if matches!(self.page, Page::None) {
            return None;
        }
        let veil = div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center();
        let backdrop = div()
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    cx.stop_propagation();
                    this.dismiss(w, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, w, cx| {
                    cx.stop_propagation();
                    this.dismiss(w, cx);
                }),
            );
        if let Page::Menu { point, row } = self.page {
            return Some(
                veil.child(backdrop)
                    .child(self.context(point, row, l, p, cx)),
            );
        }
        let width = match self.page {
            Page::QuickLook => 868.,
            Page::Form(_) => 465.,
            Page::Properties => 414.,
            Page::Help => 655.,
            _ => 555.,
        };
        let height = match self.page {
            Page::Settings => 551.,
            Page::QuickLook => 656.,
            Page::Help => 626.,
            Page::Palette => {
                let n = self.matches(cx).len();
                if n == 0 {
                    284.
                } else {
                    (179. + 39. * n.min(8) as f32).min(493.)
                }
            }
            Page::Form(_) => 244.,
            Page::Properties => 619.,
            _ => 550.,
        };
        let max_h = l.height - l.title() - 28.;
        let h: f32 = f32::min(height, max_h);
        let content_w = f32::min(width, l.width - 46.);
        let title = match self.page {
            Page::Settings => self.label(Settings),
            Page::Form(NewFolder | NewFile) => self.tr("新建", "New"),
            Page::Form(cmd) => self.label(cmd),
            Page::Jobs => self.label(Tasks),
            Page::Recovery => self.tr("OpenShell 回收站", "OpenShell trash"),
            Page::Help => self.label(Help),
            Page::Palette => self.label(Cmd::Palette),
            Page::Places => self.label(SelectLocation),
            Page::Properties => self.label(Properties),
            Page::QuickLook => self.label(QuickLook),
            _ => "",
        };
        let heading = probe(
            row()
                .w_full()
                .h(px(36.))
                .flex_shrink_0()
                .child(bold(title, 18., p.ink))
                .child(gap())
                .when(
                    matches!(self.page, Page::Form(NewFolder | NewFile)),
                    |bar| {
                        let folder = matches!(self.page, Page::Form(NewFolder));
                        bar.child(div().mr(px(11.)).child(Tabs::segments(
                            "create-type",
                            p,
                            [
                                (self.tr("文件夹", "Folder"), folder, NewFolder),
                                (self.tr("文件", "File"), !folder, NewFile),
                            ],
                            false,
                            cx.listener(|this, cmd: &Cmd, w, cx| this.dispatch(*cmd, w, cx)),
                        )))
                    },
                )
                .child(
                    control(
                        "overlay-close",
                        self.tr("关闭  Esc", "Close  Esc"),
                        Icon::X,
                        false,
                        p,
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.dismiss(w, cx))),
                ),
            "overlay-title",
        );
        let body = match self.page {
            Page::Form(cmd) => self.edit_dialog(cmd, p, cx),
            Page::Palette => self.command_picker(p, cx),
            Page::Settings => self.preferences(p, cx),
            Page::QuickLook => self.quicklook(p, cx),
            Page::Properties => self.scroll_card(self.detail_body(p, cx)),
            Page::Jobs => self.job_list(p, cx),
            Page::Recovery => self.recovery_list(p, cx),
            Page::Places => self.location_list(p, cx),
            Page::Help => self.shortcuts(p),
            _ => return None,
        };
        let card = panel(p)
            .id("overlay")
            .occlude()
            .w(px(content_w))
            .h(px(h))
            .mt(px(l.title() * 0.7))
            .gap(px(13.))
            .p(px(20.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(heading)
            .child(body);
        Some(
            veil.child(backdrop.bg(tint(0x041621, if p.dark { 131 } else { 61 })))
                .child(card),
        )
    }

    fn scroll_card(&self, body: Div) -> Div {
        div()
            .relative()
            .min_h_0()
            .w_full()
            .flex_1()
            .child(
                div()
                    .id("scroll-card")
                    .size_full()
                    .track_scroll(&self.overlay_scroll)
                    .overflow_y_scroll()
                    .pr(px(5.))
                    .child(body),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.overlay_scroll)),
            )
    }

    fn edit_dialog(&self, cmd: Cmd, p: Palette, cx: &Context<Self>) -> Div {
        let field = Input::new(&self.form)
            .appearance(false)
            .h(px(40.))
            .px(px(12.))
            .text_size(px(14.))
            .rounded(px(11.))
            .bg(rgb(p.sheet));
        let verb = match cmd {
            Search => self.tr("搜索", "Search"),
            NewFile | NewFolder => self.tr("创建", "Create"),
            Rename => self.tr("重命名", "Rename"),
            Compress => self.tr("压缩", "Compress"),
            Extract => self.tr("解压", "Extract"),
            CopyTo => self.tr("复制", "Copy"),
            MoveTo => self.tr("继续", "Continue"),
            _ => self.tr("确定", "OK"),
        };
        let location = if matches!(cmd, CopyTo | MoveTo) {
            format!(
                "{} {}  ·  {}",
                self.pane().listing.selected.len(),
                self.tr("个所选项目", "selected"),
                self.tr("选择目标文件夹", "Choose a destination")
            )
        } else {
            ws::display(self.path())
        };
        let note = match cmd {
            Search => self.tr(
                "按名称查找，最多显示 2,000 项",
                "Match names in subfolders, up to 2,000 results",
            ),
            Compress => self.tr(
                "在当前目录创建 ZIP，保留原文件",
                "Create a ZIP here and keep all originals",
            ),
            Extract => self.tr(
                "新建文件夹并解压全部内容",
                "Extract all contents into a new folder",
            ),
            CopyTo | MoveTo => self.tr(
                "遇到同名项目时会停止，不覆盖文件",
                "Stops at the first naming conflict and keeps existing files",
            ),
            _ => self.tr(
                "名称不能包含路径分隔符",
                "Enter a single file or folder name",
            ),
        };
        let actions = probe(
            row()
                .w_full()
                .justify_end()
                .gap(px(10.))
                .child(
                    tap("form-cancel")
                        .relative()
                        .rounded_full()
                        .px(px(18.))
                        .h(px(35.))
                        .bg(rgb(p.soft))
                        .with_feedback(p.feedback())
                        .aria_label(self.tr("取消", "Cancel"))
                        .child(text(self.tr("取消", "Cancel"), 13.5, p.ink))
                        .on_click(cx.listener(|this, _, w, cx| this.dismiss(w, cx))),
                )
                .child(
                    tap("form-accept")
                        .relative()
                        .rounded_full()
                        .px(px(21.))
                        .h(px(35.))
                        .bg(rgb(0x007e7c))
                        .with_feedback(p.feedback())
                        .aria_label(verb)
                        .child(bold(verb, 13.5, 0xffffff))
                        .on_click(cx.listener(|this, _, w, cx| this.submit_form(w, cx))),
                ),
            "form-actions",
        );
        col()
            .flex_1()
            .w_full()
            .gap(px(9.))
            .child(text(location, 12.5, p.muted).truncate())
            .child(probe(
                row()
                    .gap(px(7.))
                    .child(div().flex_1().min_w_0().child(field))
                    .when(matches!(cmd, CopyTo | MoveTo), |d| {
                        d.child(
                            control(
                                "browse",
                                self.tr("浏览", "Browse"),
                                Icon::FolderOpen,
                                true,
                                p,
                            )
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.choose_path(PickPath::TransferDestination, w, cx)
                            })),
                        )
                    }),
                "form-field",
            ))
            .child(
                text(
                    self.form_error.clone().unwrap_or_else(|| note.into()),
                    12.5,
                    if self.form_error.is_some() {
                        p.minus
                    } else {
                        p.muted
                    },
                )
                .truncate(),
            )
            .child(gap())
            .child(actions)
    }

    fn command_picker(&self, p: Palette, cx: &Context<Self>) -> Div {
        let options = self.matches(cx);
        let mut items = col()
            .id("palette-list")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.overlay_scroll)
            .gap(px(2.))
            .pr(px(5.));
        let count = options.len();
        for (i, action) in options.into_iter().enumerate() {
            let selected = i == self.palette_index;
            let (glyph, title, detail) = match &action {
                Action::Builtin(cmd) => (cmd.icon(), self.label(*cmd).to_string(), cmd.key()),
                Action::Shell(name) => (
                    Icon::SquareTerminal,
                    name.clone(),
                    self.tr("填入命令行", "Insert command"),
                ),
            };
            let tile = tap(("match", i))
                .aria_label(title.clone())
                .aria_selected(selected)
                .h(px(37.))
                .w_full()
                .px(px(12.))
                .gap(px(11.))
                .rounded(px(10.))
                .flex_shrink_0()
                .when_else(
                    selected,
                    |d| d.bg(rgb(p.selected)),
                    |d| d.hover(move |s| s.bg(tint(p.ink, 15))),
                )
                .child(icon(glyph, 16., if selected { p.blue } else { p.muted }))
                .child(text(title, 13.5, p.ink).truncate())
                .child(gap())
                .child(text(detail, 12., p.muted))
                .on_click(
                    cx.listener(move |this, _, w, cx| this.choose_action(action.clone(), w, cx)),
                );
            items = items.child(tile);
        }
        let content = if count == 0 {
            self.empty(
                Icon::SearchX,
                self.tr("没有匹配的操作", "No matching actions"),
                self.tr("尝试输入命令名或快捷键", "Try a command name or shortcut"),
                p,
            )
        } else {
            div().flex_1().min_h_0().relative().child(items).child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.overlay_scroll)),
            )
        };
        col()
            .flex_1()
            .gap(px(9.))
            .child(search_field(p, &self.form).h(px(39.)).bg(rgb(p.sheet)))
            .child(content)
            .child(
                row()
                    .gap(px(12.))
                    .flex_shrink_0()
                    .child(text(
                        format!("{count} {}", self.tr("项", "results")),
                        12.,
                        p.muted,
                    ))
                    .child(gap())
                    .child(text(
                        self.tr(
                            "↑ ↓ 选择     Enter 确定     Esc 关闭",
                            "↑ ↓ Select     Enter Choose     Esc Close",
                        ),
                        12.,
                        p.muted,
                    )),
            )
    }

    fn quicklook(&self, p: Palette, cx: &Context<Self>) -> Div {
        let Some(item) = self.pane().listing.current() else {
            return self.empty(
                Icon::File,
                self.tr("没有选中项目", "Nothing selected"),
                "",
                p,
            );
        };
        let footer = row()
            .gap(px(12.))
            .h(px(38.))
            .flex_shrink_0()
            .child(icon(Icon::File, 18., p.blue))
            .child(bold(item.name.clone(), 14., p.ink).truncate())
            .child(gap())
            .when(!item.dir, |d| {
                d.child(text(bytes(item.size), 12.5, p.muted))
            })
            .child(self.tool(CopyPath, p, cx))
            .when(ws::local(&item.path).is_some() || item.dir, |d| {
                d.child(self.button("quick-open", Open, true, p, cx))
            });
        col()
            .flex_1()
            .w_full()
            .gap(px(10.))
            .child(self.preview_content(true, p, cx).flex_1())
            .child(footer)
    }

    fn job_list(&self, p: Palette, cx: &Context<Self>) -> Div {
        if self.running.is_none() && self.jobs.is_empty() {
            return self.empty(
                Icon::ListChecks,
                self.tr("还没有任务", "No activity yet"),
                self.tr(
                    "在这里查看文件操作的结果，或停止正在进行的任务。",
                    "See file operation results and stop active tasks here.",
                ),
                p,
            );
        }
        let mut records = col().flex_shrink_0().gap(px(9.));
        if let Some(job) = &self.running {
            let mut live = col()
                .gap(px(10.))
                .rounded(px(12.))
                .bg(rgb(p.selected))
                .p(px(13.));
            let status = self.task_status(job);
            let controls = probe(
                row()
                    .gap(px(5.))
                    .when(job.transfer.is_some(), |bar| {
                        bar.child(self.tool(Pause, p, cx))
                    })
                    .child(self.tool(Cancel, p, cx)),
                "job-controls",
            )
            .id("task-actions");
            live = live.child(
                row()
                    .gap(px(10.))
                    .when_else(
                        job.paused,
                        |d| d.child(icon(Icon::CirclePause, 18., p.blue)),
                        |d| d.child(glass::notice::activity(p.blue, cx.reduce_motion())),
                    )
                    .child(bold(status, 14., p.ink).truncate())
                    .child(gap())
                    .child(text(
                        format!("{} / {} {}", job.done, job.total, self.tr("已完成", "done")),
                        12.,
                        p.muted,
                    ))
                    .child(controls),
            );
            if let Some(progress) = &job.transfer {
                let amount = match progress.total {
                    Some(total) if total > 0 => {
                        format!("{} / {}", bytes(progress.completed), bytes(total))
                    }
                    _ if progress.completed > 0 => bytes(progress.completed),
                    _ => String::new(),
                };
                let fraction = if job.paused {
                    Some(progress.fraction().unwrap_or_default())
                } else {
                    progress.fraction()
                };
                live = live
                    .child(
                        row()
                            .gap(px(8.))
                            .child(text(progress.name.clone(), 13., p.ink).truncate())
                            .child(gap())
                            .child(text(amount, 12., p.muted).flex_shrink_0()),
                    )
                    .child(
                        glass::ProgressView::new(
                            "transfer-progress",
                            self.tr("当前文件", "Current file"),
                            fraction,
                        )
                        .color(p.blue),
                    )
                    .child(text(
                        self.tr(
                            "空格暂停或继续   ·   Ctrl+Break 停止",
                            "Space to pause or resume   ·   Ctrl+Break to stop",
                        ),
                        11.5,
                        p.muted,
                    ));
            }
            records = records.child(live);
        }
        if self.can_undo || self.can_redo {
            records = records.child(
                row()
                    .gap(px(10.))
                    .child(self.tool(Undo, p, cx))
                    .child(self.tool(Redo, p, cx))
                    .child(text(
                        self.tr("每次撤销一个文件操作", "Undo one file operation at a time"),
                        12.,
                        p.muted,
                    )),
            );
        }
        for job in &self.jobs {
            let (glyph, color) = if job.stopped {
                (Icon::CircleStop, p.muted)
            } else if job.error {
                (Icon::CircleAlert, p.minus)
            } else {
                (Icon::CircleCheck, p.blue)
            };
            records = records.child(
                row()
                    .gap(px(11.))
                    .rounded(px(11.))
                    .bg(rgb(p.sheet))
                    .p(px(12.))
                    .child(icon(glyph, 18., color))
                    .child(
                        col()
                            .flex_1()
                            .gap(px(4.))
                            .child(bold(job.title.clone(), 13.5, color))
                            .child(text(job.detail.clone(), 12.5, p.muted).line_height(px(18.))),
                    ),
            );
        }
        self.scroll_card(records)
    }

    fn shortcuts(&self, p: Palette) -> Div {
        let mut body = col().w_full().gap(px(7.));
        for (name, binding) in [
            (self.tr("切换标签页", "Cycle tabs"), "Ctrl+Tab"),
            (self.tr("选择连续项目", "Select a range"), "Shift+↑ / ↓"),
            (
                self.tr("选择多个项目", "Toggle selection"),
                self.tr("Ctrl+单击", "Ctrl+click"),
            ),
            (
                self.tr(
                    "拖放复制，按住 Shift 移动",
                    "Drop to copy, hold Shift to move",
                ),
                self.tr("窗格间拖放", "Drag between panes"),
            ),
            (
                self.tr("命令补全和历史", "Completion and history"),
                "Tab / ↑ / ↓",
            ),
        ]
        .into_iter()
        .chain(
            std::iter::once(Cmd::Palette)
                .chain(Cmd::ALL.iter().copied())
                .filter(|cmd| !cmd.key().is_empty())
                .map(|cmd| (self.label(cmd), cmd.key())),
        ) {
            body = body.child(
                row()
                    .h(px(30.))
                    .gap(px(8.))
                    .child(text(name, 13.5, p.ink).truncate())
                    .child(gap())
                    .child(
                        bold(binding, 12., p.muted)
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(5.))
                            .bg(rgb(p.soft)),
                    ),
            );
        }
        self.scroll_card(body)
    }

    fn context(
        &self,
        point: Point<Pixels>,
        index: usize,
        l: Layout,
        p: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let commands = self.menu_items();
        let width = 247.;
        let height = ((commands.len() as f32) * 33. + 17.).min(l.height - 18.);
        let left = f32::from(point.x).min(l.width - width - 8.).max(8.);
        let top = f32::from(point.y).min(l.height - height - 8.).max(8.);
        let mut list = col()
            .id("menu-list")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.overlay_scroll);
        for (i, cmd) in commands.into_iter().enumerate() {
            let label = self.label(cmd);
            let color = if matches!(cmd, Trash | Delete) {
                p.minus
            } else {
                p.ink
            };
            let choice = tap(("context", i))
                .role(Role::MenuItem)
                .aria_label(label)
                .aria_selected(index == i)
                .w_full()
                .h(px(33.))
                .gap(px(9.))
                .rounded(px(8.))
                .px(px(10.))
                .flex_shrink_0()
                .when(index == i, |d| d.bg(rgb(p.selected)))
                .hover(move |s| s.bg(tint(p.blue, 29)))
                .child(icon(cmd.icon(), 15.5, color))
                .child(text(label, 13., color).truncate())
                .child(gap())
                .child(text(cmd.key(), 11.5, p.muted))
                .on_click(cx.listener(move |this, _, w, cx| this.dispatch(cmd, w, cx)));
            list = list.child(choice);
        }
        panel(p)
            .absolute()
            .occlude()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .h(px(height))
            .gap_0()
            .p(px(8.))
            .child(list)
    }
}
