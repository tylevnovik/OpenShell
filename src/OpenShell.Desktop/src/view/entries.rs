use super::*;
use std::{ops::Range, sync::Arc};

#[derive(Clone)]
struct Dragged {
    paths: Arc<[String]>,
    title: String,
}
impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        row()
            .px(px(12.))
            .h(px(37.))
            .rounded(px(14.))
            .gap(px(8.))
            .bg(rgb(p.sheet))
            .shadow(p.floating_shadow(true))
            .child(icon(Icon::Files, 17., p.blue))
            .child(
                text(self.title.clone(), 13., p.ink)
                    .max_w(px(210.))
                    .truncate(),
            )
    }
}

trait Target {
    fn destination(self, path: &str, p: Palette, cx: &Context<Workspace>) -> Self;
}
impl Target for Stateful<Div> {
    fn destination(self, path: &str, p: Palette, cx: &Context<Workspace>) -> Self {
        if ws::local(path).is_none() {
            return self;
        }
        let folder = path.to_owned();
        let second = folder.clone();
        self.drag_over::<Dragged>(move |style, _, _, _| {
            style.bg(rgb(p.selected)).border_color(rgb(p.blue))
        })
        .drag_over::<ExternalPaths>(move |style, _, _, _| {
            style.bg(rgb(p.selected)).border_color(rgb(p.blue))
        })
        .on_drop(cx.listener(move |this, drag: &Dragged, w, cx| {
            cx.stop_propagation();
            let moving = w.modifiers().shift && drag.paths.iter().all(|s| ws::local(s).is_some());
            this.transfer(drag.paths.to_vec(), folder.clone(), moving, None, w, cx);
        }))
        .on_drop(cx.listener(move |this, items: &ExternalPaths, w, cx| {
            cx.stop_propagation();
            let paths = items
                .paths()
                .iter()
                .map(|file| ws::qualified(file))
                .collect();
            this.transfer(paths, second.clone(), false, None, w, cx);
        }))
    }
}

#[derive(Clone, Copy)]
struct Columns {
    size: bool,
    kind: bool,
    stamp: bool,
    grid: bool,
}
impl Columns {
    fn new(width: f32, grid: bool) -> Self {
        Self {
            size: width >= 345.,
            kind: width >= 665.,
            stamp: width >= 520.,
            grid,
        }
    }
}

impl Workspace {
    pub(super) fn folder(
        &self,
        pane: &Pane,
        l: Layout,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = pane.id == self.pane().id;
        let split = self.tab().right.is_some();
        let id = pane.id;
        let data = &pane.listing;
        let columns = Columns::new(l.pane, pane.route.grid);
        let heading = self.folder_header(pane, active, l, p, cx);
        let count = data.visible.len().div_ceil(pane.columns);
        let border = if active && split {
            tint(p.blue, 144)
        } else {
            tint(p.border, 25)
        };
        let mut sheet = surface(p)
            .id(("folder", id as usize))
            .border_1()
            .border_color(border)
            .relative()
            .h_full()
            .flex_1()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, w, cx| {
                    if this.pane().id != id {
                        this.activate(id, w, cx);
                    }
                    if this.address_edit {
                        this.dismiss(w, cx);
                    }
                }),
            )
            .child(heading);
        if !columns.grid && pane.error.is_none() {
            sheet = sheet.child(self.headings(pane, columns, p, cx));
        }
        // 使用组件库的原生接收区，保证从键盘导航切回系统拖放时也能命中嵌套目录。
        let path = pane.route.path.clone();
        let accepting = pane.route.search.is_none() && ws::local(&path).is_some();
        let area = glass::drop_zone(
            ("area", id as usize),
            ws::display(&path),
            p,
            cx.listener(move |this, data: &glass::DropContent, w, cx| {
                if !accepting {
                    return;
                }
                if let glass::DropContent::Paths(items) = data {
                    let paths = items
                        .paths()
                        .iter()
                        .map(|file| ws::qualified(file))
                        .collect();
                    this.transfer(paths, path.clone(), false, None, w, cx);
                }
            }),
        )
        .border_0()
        .rounded_none()
        .min_h_0()
        .relative()
        .flex_1()
        .w_full()
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, w, cx| {
                cx.stop_propagation();
                this.activate(id, w, cx);
                this.pane_mut().listing.clear();
                this.preview(cx);
                this.open_page(
                    Page::Menu {
                        point: event.position,
                        row: 0,
                    },
                    w,
                    cx,
                );
            }),
        )
        .on_click(cx.listener(move |this, _, w, cx| {
            this.activate(id, w, cx);
            this.dismiss(w, cx);
            this.pane_mut().listing.clear();
            this.preview(cx);
        }));
        let area = if let Some(err) = &pane.error {
            area.child(self.empty(
                Icon::TriangleAlert,
                self.tr("无法打开这个位置", "Unable to open location"),
                err.clone(),
                p,
            ))
            .child(
                row()
                    .justify_center()
                    .gap(px(8.))
                    .pb(px(14.))
                    .child(
                        hint(tap("retry"), self.tip(Refresh))
                            .rounded(px(14.))
                            .px(px(12.))
                            .h(px(30.))
                            .bg(rgb(p.selected))
                            .child(bold(self.tr("重试", "Retry"), 13., p.blue))
                            .on_click(cx.listener(move |this, _, w, cx| {
                                cx.stop_propagation();
                                this.activate(id, w, cx);
                                this.dispatch(Refresh, w, cx);
                            })),
                    )
                    .child(
                        hint(tap("change"), self.tip(Address))
                            .rounded(px(14.))
                            .px(px(12.))
                            .h(px(30.))
                            .bg(rgb(p.soft))
                            .child(text(self.tr("更改位置", "Edit path"), 13., p.ink))
                            .on_click(cx.listener(move |this, _, w, cx| {
                                cx.stop_propagation();
                                this.activate(id, w, cx);
                                this.dispatch(Address, w, cx);
                            })),
                    ),
            )
        } else if count == 0 && pane.loading.is_some() {
            area.child(
                row()
                    .flex_1()
                    .justify_center()
                    .gap(px(9.))
                    .child(glass::notice::activity(p.blue, cx.reduce_motion()))
                    .child(text(self.tr("正在读取…", "Loading…"), 13., p.muted)),
            )
        } else if count == 0 {
            area.child(if !data.filter.is_empty() || pane.route.search.is_some() {
                self.empty(
                    Icon::SearchX,
                    self.tr("没有匹配项", "No matches"),
                    self.tr(
                        "更换关键词或按 Esc 清除筛选",
                        "Try another name or press Esc to clear",
                    ),
                    p,
                )
            } else if ws::local(&pane.route.path).is_some() {
                self.empty(
                    Icon::FolderOpen,
                    self.tr("文件夹为空", "This folder is empty"),
                    self.tr(
                        "拖入文件来复制，或按 Ctrl+Shift+N 新建文件夹",
                        "Drop files to copy or press Ctrl+Shift+N for a folder",
                    ),
                    p,
                )
            } else {
                self.empty(Icon::FolderOpen, self.tr("暂无项目", "No items"), "", p)
            })
        } else {
            let list = uniform_list(
                ("list", id as usize),
                count,
                cx.processor(move |this, range: Range<usize>, _, cx| {
                    if columns.grid {
                        this.prepare_tiles(id, range.clone(), cx);
                    }
                    let Some(pane) = this.by_id(id) else {
                        return vec![];
                    };
                    let selected = pane.listing.drag_paths();
                    range
                        .map(|i| {
                            let mut line = row().w_full().px(px(9.)).gap(px(4.)).py(px(1.));
                            for j in 0..pane.columns {
                                let index = i * pane.columns + j;
                                line = if let Some(&key) = pane.listing.visible.get(index) {
                                    line.child(this.cell(pane, key, columns, &selected, p, cx))
                                } else {
                                    line.child(gap())
                                };
                            }
                            probe(line, format!("line-{id}-{i}"))
                        })
                        .collect()
                }),
            )
            .track_scroll(&pane.scroll)
            .size_full();
            area.child(
                div().relative().size_full().py(px(3.)).child(list).child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(Scrollbar::vertical(&pane.scroll)),
                ),
            )
        };
        let target = pane.route.path.clone();
        let area = area.when(accepting, |d| {
            d.drag_over::<Dragged>(move |style, _, _, _| style.bg(rgb(p.selected)))
                .on_drop(cx.listener(move |this, items: &Dragged, w, cx| {
                    let moving =
                        w.modifiers().shift && items.paths.iter().all(|s| ws::local(s).is_some());
                    this.transfer(items.paths.to_vec(), target.clone(), moving, None, w, cx);
                }))
        });
        sheet.child(area).child(self.status(pane, l, p, cx))
    }

    fn folder_header(
        &self,
        pane: &Pane,
        active: bool,
        l: Layout,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = pane.id;
        let selected = pane.listing.selected.len();
        let search = pane.route.search.as_deref();
        let title = search
            .map(|s| format!("{} · {s}", self.tr("搜索", "Search")))
            .unwrap_or_else(|| ws::label(&pane.route.path));
        let tight = l.pane < 485.;
        let split = self.tab().right.is_some();
        let mut bar = row()
            .h(px(if l.compact { 47. } else { 61. }))
            .flex_shrink_0()
            .px(px(if tight { 10. } else { 15. }))
            .gap(px(5.));
        if split {
            let parent = ws::parent(&pane.route.path);
            if let Some(path) = parent {
                bar = bar.child(
                    control("pane-up", self.label(Up), Icon::ArrowUp, false, p).on_click(
                        cx.listener(move |this, _, w, cx| {
                            this.activate(id, w, cx);
                            this.navigate(Travel::Visit(path.clone()), w, cx);
                        }),
                    ),
                );
            }
        }
        bar = bar.child(
            hint(tap("folder-title"), ws::display(&pane.route.path))
                .min_w_0()
                .flex_1()
                .gap(px(8.))
                .h(px(34.))
                .child(
                    bold(
                        title,
                        if tight { 16. } else { 19.5 },
                        if active && split { p.blue } else { p.ink },
                    )
                    .truncate(),
                )
                .when(pane.loading.is_some(), |d| {
                    d.child(glass::notice::activity(p.blue, cx.reduce_motion()))
                })
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.activate(id, w, cx);
                    this.dispatch(Address, w, cx);
                })),
        );
        if !active {
            let text = self.tr("切换到此栏", "Focus pane");
            return bar.child(
                hint(tap("focus-pane"), text)
                    .gap(px(6.))
                    .px(px(8.))
                    .h(px(31.))
                    .rounded_full()
                    .with_feedback(p.feedback())
                    .child(icon(Icon::ArrowLeftRight, 16., p.muted))
                    .child(super::text(text, 12., p.muted))
                    .on_click(cx.listener(move |this, _, w, cx| this.activate(id, w, cx))),
            );
        }
        if search.is_some() {
            bar = bar.child(
                control(
                    "clear-search",
                    self.tr("结束搜索", "End search"),
                    Icon::X,
                    true,
                    p,
                )
                .on_click(cx.listener(|this, _, w, cx| this.navigate(Travel::EndSearch, w, cx))),
            );
        }
        if selected > 0 {
            if !tight {
                bar = bar
                    .child(self.tool(Cut, p, cx))
                    .child(self.tool(Copy, p, cx));
            }
            if l.pane >= 595. {
                bar = bar.child(self.tool(Rename, p, cx));
            }
            bar = bar.child(self.tool(Trash, p, cx));
        } else if self.allowed(NewFolder) {
            let label = self.tr("新建", "New");
            let add = hint(
                tap("create-folder"),
                self.tr("新建文件夹或文件", "Create a folder or file"),
            )
            .relative()
            .h(px(31.))
            .px(px(if tight { 8. } else { 12. }))
            .gap(px(5.))
            .flex_shrink_0()
            .rounded(p.radius(7., 16.))
            .bg(rgb(0x007e7c))
            .with_feedback(p.feedback())
            .child(icon(Icon::Plus, 16., 0xffffff))
            .when(!tight, |d| d.child(bold(label, 13., 0xffffff)))
            .on_click(cx.listener(|this, _, w, cx| this.dispatch(NewFolder, w, cx)));
            bar = bar.child(probe(row().flex_shrink_0().child(add), "create-action"));
        }
        let mode = if pane.route.grid { List } else { Grid };
        if !tight {
            let choice = probe(
                row()
                    .gap(px(2.))
                    .rounded(p.radius(8., 18.))
                    .p(px(2.))
                    .bg(rgb(p.soft))
                    .child(self.tool(List, p, cx))
                    .child(self.tool(Grid, p, cx)),
                "display-mode",
            );
            bar = bar.child(div().px(px(3.)).child(rule(p))).child(choice);
        } else {
            bar = bar.child(self.tool(mode, p, cx));
        }
        if l.pane > 510. {
            let options = [Field::Name, Field::Changed, Field::Size, Field::Type]
                .into_iter()
                .map(|f| Choice::command(self.field_name(f), f))
                .collect();
            bar = bar.child(
                action_menu(
                    "sort",
                    self.tr("排序", "Sort"),
                    options,
                    cx.listener(|this, f: &Field, _, cx| this.sort(*f, cx)),
                )
                .command_icon(Icon::ArrowDownWideNarrow),
            );
        }
        if l.pane > 580. {
            if l.detail > 0. || l.content >= 850. && !split {
                bar = bar.child(self.tool(Inspector, p, cx));
            } else {
                bar = bar.child(self.tool(Properties, p, cx));
            }
        }
        let choices = if selected > 0 {
            &[
                QuickLook, OpenInTab, OpenWith, Extract, Compress, Rename, Copy, Cut, CopyPath,
                CopyTo, MoveTo, Shortcut, Reveal, Properties, Trash, Delete,
            ][..]
        } else {
            &[
                NewFolder, NewFile, Paste, Undo, Redo, SelectAll, Hidden, Compact, CopyPath,
                Search, Properties, Settings, Help,
            ][..]
        };
        bar = bar.child(self.menu(
            "file-tools",
            self.tr("更多操作", "More actions"),
            choices,
            p,
            cx,
        ));
        probe(bar, "folder-header")
    }

    fn field_name(&self, field: Field) -> &'static str {
        match field {
            Field::Name => self.tr("名称", "Name"),
            Field::Changed => self.tr("修改时间", "Modified"),
            Field::Type => self.tr("类型", "Type"),
            Field::Size => self.tr("大小", "Size"),
        }
    }

    fn headings(&self, pane: &Pane, columns: Columns, p: Palette, cx: &Context<Self>) -> Div {
        let id = pane.id;
        let order = pane.route.order;
        let heading = |field: Field| {
            let color = if order.field == field {
                p.blue
            } else {
                p.muted
            };
            let name = self.field_name(field);
            tap(("column", field as usize))
                .aria_label(name)
                .gap(px(4.))
                .h(px(27.))
                .rounded(px(4.))
                .hover(move |s| s.bg(tint(p.ink, 11)))
                .child(bold(name, 12., color))
                .when(order.field == field, |d| {
                    d.child(icon(
                        if order.reverse {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronUp
                        },
                        13.,
                        p.blue,
                    ))
                })
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.activate(id, w, cx);
                    this.sort(field, cx);
                }))
        };
        probe(
            row()
                .mx(px(9.))
                .px(px(11.))
                .gap(px(11.))
                .h(px(31.))
                .rounded(px(8.))
                .bg(rgb(p.soft))
                .flex_shrink_0()
                .child(heading(Field::Name).flex_1())
                .when(columns.stamp, |d| {
                    d.child(heading(Field::Changed).w(px(135.)).flex_shrink_0())
                })
                .when(columns.kind, |d| {
                    d.child(heading(Field::Type).w(px(81.)).flex_shrink_0())
                })
                .when(columns.size, |d| {
                    d.child(
                        heading(Field::Size)
                            .w(px(75.))
                            .justify_end()
                            .flex_shrink_0(),
                    )
                }),
            format!("headings-{id}"),
        )
    }

    fn cell(
        &self,
        pane: &Pane,
        id: usize,
        columns: Columns,
        selection: &Arc<[String]>,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let state = &pane.listing;
        let entry = &state.items[id];
        let selected = state.selected.contains(&id);
        let paths = if selected {
            selection.clone()
        } else {
            Arc::from([entry.path.clone()])
        };
        let title = if paths.len() > 1 {
            format!("{} {}", paths.len(), self.tr("项", "items"))
        } else {
            entry.name.clone()
        };
        let drag = Dragged { paths, title };
        let pane_id = pane.id;
        let grid = columns.grid;
        let name = entry.name.clone();
        let dense = self.prefs.dense;
        let chosen = if self.pane().id == pane_id {
            p.selected
        } else {
            p.soft
        };
        let cut = self.clip.as_ref().is_some_and(|c| c.marks(&entry.path));
        let mut cell = row()
            .id(SharedString::from(entry.path.clone()))
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_selected(selected)
            .relative()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .rounded(p.radius(6., 10.))
            .border_1()
            .border_color(if selected { tint(p.blue, 66) } else { rgba(0) })
            .when_else(
                selected,
                |d| d.bg(rgb(chosen)),
                |d| d.hover(move |s| s.bg(rgb(p.hover))),
            )
            .when(entry.hidden || cut, |d| d.opacity(0.58))
            .when_else(
                grid,
                |d| {
                    d.h(px(if dense { 94. } else { 115. }))
                        .flex_col()
                        .justify_center()
                        .gap(px(9.))
                        .px(px(6.))
                },
                |d| {
                    d.h(px(if dense {
                        32.
                    } else if pane.route.search.is_some() {
                        54.
                    } else {
                        38.
                    }))
                    .gap(px(11.))
                    .px(px(10.))
                },
            )
            .child(if grid && let Some(image) = self.thumbnails.image(entry) {
                div()
                    .w(px(92.))
                    .h(px(if dense { 50. } else { 62. }))
                    .rounded(px(7.))
                    .overflow_hidden()
                    .flex_shrink_0()
                    .child(img(image).object_fit(ObjectFit::Contain).size_full())
            } else {
                mark(
                    entry.kind(),
                    if grid {
                        50.
                    } else if dense {
                        23.
                    } else {
                        27.
                    },
                    p,
                )
            });
        let label = text(name, if grid { 13. } else { 13.5 }, p.ink)
            .truncate()
            .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD));
        cell = if grid {
            cell.child(label.w_full().text_center())
        } else {
            cell.child(col().flex_1().gap(px(1.)).child(label).when(
                pane.route.search.is_some() && !dense,
                |d| {
                    d.child(
                        text(
                            ws::display(&ws::parent(&entry.path).unwrap_or_default()),
                            11.5,
                            p.muted,
                        )
                        .truncate(),
                    )
                },
            ))
            .when(columns.stamp, |d| {
                d.child(
                    text(stamp(entry.modified, self.offset), 12.5, p.muted)
                        .truncate()
                        .w(px(135.))
                        .flex_shrink_0(),
                )
            })
            .when(columns.kind, |d| {
                d.child(
                    text(self.kind(entry), 12.5, p.muted)
                        .truncate()
                        .w(px(81.))
                        .flex_shrink_0(),
                )
            })
            .when(columns.size, |d| {
                d.child(
                    text(
                        if entry.dir {
                            "—".into()
                        } else {
                            bytes(entry.size)
                        },
                        12.5,
                        p.muted,
                    )
                    .text_right()
                    .w(px(75.))
                    .flex_shrink_0()
                    .truncate(),
                )
            })
        };
        let tooltip = ws::display(&entry.path);
        if entry.dir {
            cell = cell.destination(&entry.path, p, cx);
        }
        cell.tooltip(move |w, cx| Tooltip::new(tooltip.clone()).build(w, cx))
            .on_drag(drag, |value, _, _, cx| cx.new(|_| value.clone()))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    this.activate(pane_id, w, cx);
                    if !this.pane().listing.selected.contains(&id) {
                        this.select(pane_id, id, ws::Pick::default(), w, cx);
                    }
                    this.open_page(
                        Page::Menu {
                            point: e.position,
                            row: 0,
                        },
                        w,
                        cx,
                    );
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                cx.stop_propagation();
                let modifiers = event.modifiers();
                this.select(
                    pane_id,
                    id,
                    ws::Pick {
                        toggle: modifiers.control,
                        extend: modifiers.shift,
                    },
                    w,
                    cx,
                );
                if event.click_count() == 2 && !modifiers.control && !modifiers.shift {
                    this.dispatch(Open, w, cx);
                }
            }))
    }

    fn status(&self, pane: &Pane, l: Layout, p: Palette, cx: &Context<Self>) -> Div {
        let state = &pane.listing;
        let count = state.visible.len();
        let chosen = state.selected.len();
        let mut summary = if chosen > 0 {
            if self.prefs.english {
                format!("{chosen} of {count} selected")
            } else {
                format!("已选 {chosen} / {count} 项")
            }
        } else if !state.filter.is_empty() {
            format!("{count} / {} {}", state.items.len(), self.tr("项", "items"))
        } else if self.prefs.english {
            format!("{count} items")
        } else {
            format!("共 {count} 项")
        };
        append_limits(
            &mut summary,
            state.skipped,
            state.truncated,
            self.prefs.english,
        );
        let size = if chosen > 0 {
            state.selected_bytes
        } else {
            state.bytes
        };
        let active = self.pane().id == pane.id;
        let label = if ws::local(&pane.route.path).is_some() {
            self.tr("本地", "Local").to_string()
        } else {
            ws::provider(&pane.route.path).to_uppercase()
        };
        col().flex_shrink_0().mx(px(15.)).child(hairline(p)).child(
            row()
                .h(px(if l.compact { 30. } else { 38. }))
                .gap(px(9.))
                .child(text(summary, 12., if chosen > 0 { p.blue } else { p.muted }).truncate())
                .when(size > 0 && l.pane > 380., |d| {
                    d.child(text("·", 12., p.faint))
                        .child(text(bytes(size), 12., p.muted))
                })
                .child(gap())
                .when(active && self.can_undo && l.pane > 465., |d| {
                    d.child(self.tool(Undo, p, cx).size(px(26.)))
                })
                .when(active && self.can_redo && l.pane > 465., |d| {
                    d.child(self.tool(Redo, p, cx).size(px(26.)))
                })
                .when(!state.filter.is_empty() && active, |d| {
                    d.child(
                        hint(tap("clear-filter"), self.tr("清除筛选", "Clear filter"))
                            .child(icon(Icon::X, 13., p.blue))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.query.update(cx, |i, cx| i.set_value("", w, cx));
                                this.dismiss(w, cx);
                            })),
                    )
                })
                .child(text(label, 12., p.faint).truncate()),
        )
    }
}

fn append_limits(summary: &mut String, skipped: usize, truncated: bool, english: bool) {
    if skipped > 0 {
        let label = if english { "Skipped" } else { "已跳过" };
        summary.push_str(&format!(" · {label} {skipped}"));
    }
    if truncated {
        summary.push_str(if english {
            " · limit reached"
        } else {
            " · 已达显示上限"
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn skipped_count_and_limit_are_reported_once() {
        for (en, expected) in [
            (false, " · 已跳过 3 · 已达显示上限"),
            (true, " · Skipped 3 · limit reached"),
        ] {
            let mut summary = String::new();
            super::append_limits(&mut summary, 0, false, en);
            assert!(summary.is_empty());
            super::append_limits(&mut summary, 3, true, en);
            assert_eq!(summary, expected);
        }
    }
}
