use super::*;

impl Workspace {
    pub(super) fn recovery_list(&self, p: Palette, cx: &Context<Self>) -> Div {
        let page = &self.recovery;
        let end = page.offset + page.recoverable.len();
        let label = if page.total > 0 {
            format!("{}–{} / {}", page.offset + 1, end, page.total)
        } else {
            String::new()
        };
        let mut toolbar = row()
            .w_full()
            .gap(px(7.))
            .flex_shrink_0()
            .child(text(
                self.tr("按移入时间排序", "Newest first"),
                13.,
                p.muted,
            ))
            .child(gap())
            .child(text(label, 12.5, p.muted));
        if page.total > page.page_size {
            for (id, title, glyph, offset) in [
                (
                    "older",
                    self.tr("上一页", "Previous page"),
                    Icon::ChevronLeft,
                    page.offset.checked_sub(page.page_size),
                ),
                (
                    "newer",
                    self.tr("下一页", "Next page"),
                    Icon::ChevronRight,
                    (end < page.total).then_some(end),
                ),
            ] {
                toolbar = toolbar.child(
                    control(id, title, glyph, false, p)
                        .when_some(offset, |b, offset| {
                            b.on_click(
                                cx.listener(move |this, _, _, cx| this.load_recovery(offset, cx)),
                            )
                        })
                        .when(offset.is_none(), |b| b.opacity(0.3)),
                );
            }
        }
        let header = toolbar.child(
            control(
                "recover-refresh",
                self.tip(Refresh),
                Icon::RefreshCw,
                false,
                p,
            )
            .on_click(cx.listener(|this, _, _, cx| this.load_recovery(this.recovery.offset, cx))),
        );
        let content = if self.overlay_task.is_some() {
            self.empty(
                Icon::Trash,
                self.tr("正在读取回收记录", "Loading trash"),
                "",
                p,
            )
        } else if let Some(error) = &self.form_error {
            self.empty(
                Icon::CircleAlert,
                self.tr("无法读取回收记录", "Cannot load trash"),
                error.clone(),
                p,
            )
        } else if page.recoverable.is_empty() {
            self.empty(
                Icon::Trash,
                self.tr("回收站为空", "Trash is empty"),
                self.tr(
                    "在 OpenShell 中按 Delete 移入的本地项目会显示在这里。",
                    "Local items moved to trash using Delete in OpenShell appear here.",
                ),
                p,
            )
        } else {
            let mut list = col()
                .id("recovery-scroll")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.overlay_scroll)
                .gap(px(4.))
                .pr(px(5.));
            for (index, item) in page.recoverable.iter().enumerate() {
                let selected = index == self.palette_index;
                let full = ws::display(&item.path);
                let restore = self.tr("还原", "Restore");
                let size = item.size.map(bytes).unwrap_or_default();
                let location = ws::parent(&item.path)
                    .map(|v| ws::display(&v))
                    .unwrap_or_default();
                let tile = hint(tap(("recover", index)), format!("{restore}  {full}"))
                    .aria_selected(selected)
                    .w_full()
                    .h(px(70.))
                    .flex_shrink_0()
                    .px(px(11.))
                    .gap(px(11.))
                    .rounded(px(11.))
                    .when_else(
                        selected,
                        |b| b.bg(rgb(p.selected)),
                        |b| b.hover(move |s| s.bg(rgb(p.hover))),
                    )
                    .child(icon(
                        if item.dir { Icon::Folder } else { Icon::File },
                        21.,
                        p.blue,
                    ))
                    .child(
                        col()
                            .min_w_0()
                            .flex_1()
                            .gap(px(2.))
                            .child(
                                row()
                                    .w_full()
                                    .gap(px(10.))
                                    .child(bold(ws::label(&item.path), 14., p.ink).truncate())
                                    .child(text(size, 12., p.muted).flex_shrink_0()),
                            )
                            .child(text(location, 12., p.muted).truncate())
                            .child(text(stamp(Some(item.time), self.offset), 11.5, p.muted)),
                    )
                    .child(icon(Icon::ArchiveRestore, 15., p.blue))
                    .child(bold(restore, 13., p.blue).flex_shrink_0())
                    .on_click(cx.listener(move |this, _, w, cx| this.restore_item(index, w, cx)));
                list = list.child(tile);
            }
            probe(
                div().flex_1().min_h_0().relative().child(list).child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(Scrollbar::vertical(&self.overlay_scroll)),
                ),
                "recovery-list",
            )
        };
        col()
            .min_h_0()
            .flex_1()
            .gap(px(8.))
            .child(header)
            .child(content)
            .child(text(
                self.tr(
                    "↑ ↓ 选择    Enter 还原到原位置    F5 刷新",
                    "↑ ↓ Select    Enter Restore to original location    F5 Refresh",
                ),
                12.,
                p.muted,
            ))
    }
}
