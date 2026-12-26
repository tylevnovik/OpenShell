use super::*;

fn colors(kind: Kind, p: Palette) -> (Icon, u32) {
    let (glyph, light, dark) = match kind {
        Kind::Folder => (Icon::Folder, 0x009a9d, 0x46d2cb),
        Kind::Text => (Icon::FileText, 0x3774cc, 0x86b8ff),
        Kind::Code => (Icon::FileCode, 0x7850ba, 0xc2a1ff),
        Kind::Data => (Icon::FileSpreadsheet, 0x16865e, 0x5cd7a1),
        Kind::Image => (Icon::FileImage, 0xc84e86, 0xff91be),
        Kind::Video => (Icon::FilePlay, 0xbc4a43, 0xfda693),
        Kind::Music => (Icon::FileMusic, 0xb146a9, 0xe991ed),
        Kind::Archive => (Icon::FileArchive, 0xb4731a, 0xf3c579),
        Kind::Document => (Icon::FileText, 0xce5345, 0xff9488),
        Kind::App => (Icon::AppWindow, 0x5162bf, 0x91a6fd),
        Kind::Other => (Icon::File, 0x687989, 0xb8cadb),
    };
    (glyph, if p.dark { dark } else { light })
}

// 比例独立的文件夹图标。小尺寸保留纸张边缘，较大的预览增加折页和阴影。
pub(super) fn mark(kind: Kind, size: f32, p: Palette) -> Div {
    let (glyph, color) = colors(kind, p);
    let frame = row().size(px(size)).justify_center().flex_shrink_0();
    if kind != Kind::Folder {
        return frame
            .rounded(px(size * 0.245))
            .bg(tint(color, if p.dark { 41 } else { 24 }))
            .child(icon(glyph, size * 0.66, color));
    }
    let u = size / 100.;
    let slab = |x: f32, y: f32, width: f32, height: f32, r: f32| {
        div()
            .absolute()
            .left(px(x * u))
            .top(px(y * u))
            .w(px(width * u))
            .h(px(height * u))
            .rounded(px(r * u))
    };
    let lip = slab(1., 34., 98., 55., 10.)
        .bg(linear_gradient(
            167.,
            linear_color_stop(rgb(0x5cded5), 0.),
            linear_color_stop(rgb(0x0b98b1), 1.),
        ))
        .border(px(1.2 * u))
        .border_color(tint(0x087b91, 70));
    frame
        .relative()
        .child(slab(3., 12., 41., 25., 8.).bg(rgb(0x038696)))
        .child(
            slab(3., 20., 94., 64., 10.)
                .bg(linear_gradient(
                    150.,
                    linear_color_stop(rgb(0x058e99), 0.),
                    linear_color_stop(rgb(0x006b91), 1.),
                ))
                .when(size > 48., |d| d.shadow(p.floating_shadow(false))),
        )
        .child(slab(11., 27., 78., 32., 5.).bg(rgb(0xb4f4ee)))
        .child(slab(8., 30., 84., 29., 5.).bg(rgb(0xfcffff)))
        .child(lip)
        .when(size > 45., |d| {
            d.child(slab(12., 35., 75., 1.2, 0.6).bg(tint(0xffffff, 119)))
        })
}

impl Workspace {
    pub(super) fn kind_name(&self, kind: Kind) -> &'static str {
        match kind {
            Kind::Folder => self.tr("文件夹", "Folder"),
            Kind::Text => self.tr("文本", "Text"),
            Kind::Code => self.tr("源代码", "Code"),
            Kind::Data => self.tr("数据", "Data"),
            Kind::Document => self.tr("文档", "Document"),
            Kind::Image => self.tr("图片", "Image"),
            Kind::Video => self.tr("视频", "Video"),
            Kind::Music => self.tr("音频", "Audio"),
            Kind::Archive => self.tr("压缩包", "Archive"),
            Kind::App => self.tr("应用", "App"),
            Kind::Other => self.tr("文件", "File"),
        }
    }
    pub(super) fn kind(&self, entry: &ws::Entry) -> String {
        if entry.dir || entry.extension().is_empty() || entry.extension().len() > 10 {
            return self.kind_name(entry.kind()).into();
        }
        match entry.extension().to_ascii_lowercase().as_str() {
            "md" => "Markdown".into(),
            "txt" => self.kind_name(Kind::Text).into(),
            "lnk" => self.tr("快捷方式", "Shortcut").into(),
            _ => entry.extension().to_uppercase(),
        }
    }
    pub(super) fn preview_content(&self, large: bool, p: Palette, cx: &Context<Self>) -> Div {
        let item = self.pane().listing.current();
        let kind = item.map_or(Kind::Folder, |e| e.kind());
        let mut frame = col()
            .w_full()
            .overflow_hidden()
            .items_center()
            .justify_center();
        if let Some(image) = &self.peek.image {
            let image = img(image.clone())
                .object_fit(ObjectFit::Contain)
                .size_full();
            return frame.rounded(px(12.)).bg(rgb(p.soft)).child(image);
        }
        if self.peek.pending.is_some() {
            return frame.child(glass::notice::activity(p.blue, cx.reduce_motion()));
        }
        if large && !self.peek.text.is_empty() {
            frame = frame
                .items_start()
                .justify_start()
                .p(px(13.))
                .bg(rgb(p.soft))
                .rounded(px(12.));
            let preview = text(
                self.peek.text.clone(),
                14.,
                if self.peek.error { p.minus } else { p.ink },
            )
            .line_height(px(22.))
            .font_family("Cascadia Mono")
            .whitespace_normal()
            .w_full();
            return frame.child(
                div()
                    .id("quick-text")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.detail_scroll)
                    .child(preview),
            );
        }
        let multiple = self.pane().listing.selected.len() > 1;
        frame.child(if multiple {
            row()
                .size(px(80.))
                .rounded(px(22.))
                .justify_center()
                .bg(tint(p.blue, 21))
                .child(icon(Icon::Files, 45., p.blue))
        } else {
            mark(kind, if large { 122. } else { 70. }, p)
        })
    }

    pub(super) fn detail_body(&self, p: Palette, cx: &Context<Self>) -> Div {
        let data = &self.pane().listing;
        let n = data.selected.len();
        let single = data.current().filter(|_| n == 1);
        let path = single.map_or(self.path(), |e| &e.path);
        let title = if n > 1 {
            format!("{n} {}", self.tr("个所选项目", "items selected"))
        } else {
            ws::label(path)
        };
        let subtitle = if let Some(entry) = single {
            self.kind(entry)
        } else if n == 0 {
            self.tr("当前目录", "Current folder").into()
        } else {
            self.tr("多项选择", "Multiple selection").into()
        };
        let stat = |key: &'static str, value: String| {
            row()
                .gap(px(12.))
                .flex_shrink_0()
                .w_full()
                .h(px(24.))
                .child(text(key, 12., p.muted).flex_shrink_0())
                .child(gap())
                .child(text(value, 12.5, p.ink).truncate().text_right())
        };
        let mut content = col()
            .w_full()
            .flex_shrink_0()
            .gap(px(5.))
            .child(
                self.preview_content(false, p, cx)
                    .h(px(if self.peek.image.is_some() { 155. } else { 72. }))
                    .flex_shrink_0(),
            )
            .child(bold(title, 16., p.ink).text_center().line_clamp(2))
            .child(text(subtitle, 12.5, p.muted).text_center().truncate())
            .child(hairline(p).my(px(5.)));
        let mut values = col().w_full().flex_shrink_0();
        if let Some(entry) = single {
            if !entry.dir {
                values = values.child(stat(self.tr("大小", "Size"), bytes(entry.size)));
            }
            values = values.child(stat(
                self.tr("修改时间", "Modified"),
                stamp(entry.modified, self.offset),
            ));
            if self.peek.image.is_some() && !self.peek.text.is_empty() {
                values = values.child(stat(self.tr("尺寸", "Dimensions"), self.peek.text.clone()));
            }
        } else {
            let (dirs, count, size) = if n > 1 {
                (data.selected_dirs, n, data.selected_bytes)
            } else {
                (data.dir_count, data.visible.len(), data.bytes)
            };
            values = values
                .child(stat(self.tr("文件夹", "Folders"), dirs.to_string()))
                .child(stat(
                    self.tr("文件", "Files"),
                    count.saturating_sub(dirs).to_string(),
                ))
                .child(stat(self.tr("文件大小", "File sizes"), bytes(size)));
        }
        let full = ws::display(&if n == 1 {
            ws::parent(path).unwrap_or_else(|| path.to_owned())
        } else {
            path.to_owned()
        });
        let tip = full.clone();
        let full = if full.chars().count() > 30 {
            let parts = full.rsplit(['\\', '/']).take(2).collect::<Vec<_>>();
            format!(
                "…  /  {}",
                parts.into_iter().rev().collect::<Vec<_>>().join("  /  ")
            )
        } else {
            full
        };
        content = content
            .child(values)
            .child(
                row()
                    .mt(px(3.))
                    .child(text(self.tr("位置", "Location"), 12., p.muted))
                    .child(gap())
                    .child(self.tool(CopyPath, p, cx).size(px(26.))),
            )
            .child(
                text(full, 12.5, p.ink)
                    .truncate()
                    .line_height(px(18.))
                    .id("full-path")
                    .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)),
            );
        if n == 0 && !data.visible.is_empty() {
            content = content
                .child(hairline(p).my(px(6.)))
                .child(bold(self.tr("内容分布", "Contents"), 13., p.ink))
                .child(self.breakdown(p));
        } else if n == 1 && self.peek.image.is_none() && !self.peek.text.is_empty() {
            let value = self.peek.text.chars().take(1200).collect::<String>();
            content = content
                .child(hairline(p).my(px(8.)))
                .child(
                    row()
                        .child(bold(self.tr("预览", "Preview"), 13., p.ink))
                        .child(gap())
                        .child(self.tool(QuickLook, p, cx).size(px(26.))),
                )
                .child(
                    div()
                        .w_full()
                        .rounded(px(10.))
                        .bg(rgb(p.soft))
                        .p(px(11.))
                        .child(
                            text(value, 12.5, if self.peek.error { p.minus } else { p.ink })
                                .line_height(px(19.))
                                .line_clamp(12),
                        ),
                );
        }
        content
    }
    fn breakdown(&self, p: Palette) -> Div {
        let state = &self.pane().listing;
        let mut rows = state
            .groups
            .iter()
            .filter(|(_, count)| **count > 0)
            .collect::<Vec<_>>();
        rows.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
        let mut bar = row()
            .gap(px(2.))
            .w_full()
            .h(px(6.))
            .my(px(6.))
            .flex_shrink_0();
        let mut details = col().gap(px(4.)).w_full();
        for (i, (&kind, &count)) in rows.into_iter().enumerate() {
            let color = colors(kind, p).1;
            bar = bar.child(
                div()
                    .h_full()
                    .rounded(px(3.))
                    .w(relative(count as f32 / state.visible.len() as f32))
                    .bg(rgb(color)),
            );
            if i < 5 {
                details = details.child(
                    row()
                        .gap(px(8.))
                        .child(glass::components::dot(color))
                        .child(text(self.kind_name(kind), 12.5, p.muted))
                        .child(gap())
                        .child(text(count.to_string(), 12.5, p.muted)),
                );
            }
        }
        col().child(bar).child(details)
    }
    pub(super) fn inspector(&self, l: Layout, p: Palette, cx: &mut Context<Self>) -> Div {
        let selected = self.pane().listing.selected.len();
        let top = row()
            .h(px(if l.compact { 47. } else { 58. }))
            .flex_shrink_0()
            .px(px(15.))
            .child(bold(self.tr("详细信息", "Details"), 15., p.ink))
            .child(gap())
            .child(
                control(
                    "close-inspector",
                    self.tr("关闭详情栏", "Close details"),
                    Icon::X,
                    false,
                    p,
                )
                .on_click(cx.listener(|this, _, w, cx| this.dispatch(Inspector, w, cx))),
            );
        let body = div()
            .id("detail-scroll")
            .size_full()
            .overflow_y_scroll()
            .px(px(17.))
            .track_scroll(&self.detail_scroll)
            .child(self.detail_body(p, cx).pb(px(16.)));
        let buttons = if selected == 0 {
            row()
                .child(self.button("detail-search", Search, false, p, cx))
                .child(gap())
                .child(self.tool(Favorite, p, cx))
        } else if selected == 1 {
            row()
                .child(self.button("detail-open", Open, true, p, cx))
                .child(gap())
                .child(self.tool(QuickLook, p, cx))
                .child(self.tool(Properties, p, cx))
        } else {
            row()
                .child(self.button("detail-copy", CopyTo, false, p, cx))
                .child(gap())
                .child(self.tool(Clear, p, cx))
        };
        surface(p)
            .flex_shrink_0()
            .w(px(l.detail))
            .h_full()
            .child(top)
            .child(
                div().flex_1().min_h_0().relative().child(body).child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(Scrollbar::vertical(&self.detail_scroll)),
                ),
            )
            .child(
                col()
                    .px(px(15.))
                    .flex_shrink_0()
                    .gap(px(11.))
                    .pb(px(13.))
                    .child(hairline(p))
                    .child(probe(buttons, "detail-actions")),
            )
    }
}
