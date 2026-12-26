use super::*;
use platform::Known;

impl Workspace {
    pub(super) fn header(
        &self,
        l: Layout,
        p: Palette,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let wide = l.width >= 970.;
        let left = if l.rail || !self.prefs.sidebar {
            if wide { 177. } else { 88. }
        } else {
            l.side + l.gutter
        };
        let brand = probe(
            row()
                .gap(px(9.))
                .w(px(left))
                .flex_shrink_0()
                .child(
                    img(self.logo.clone())
                        .size(px(if l.compact { 26. } else { 31. }))
                        .flex_shrink_0(),
                )
                .when(wide, |d| d.child(bold("OpenShell", 16., p.ink)))
                .child(gap())
                .child(self.tool(Sidebar, p, cx).occlude().mr(px(8.))),
            "brand",
        );
        let space = (l.width - left - 2. * l.margin - if wide { 390. } else { 244. }).max(144.);
        let capacity = ((space - 36.) / 131.).floor().max(1.) as usize;
        let more = self.tabs.len() > capacity;
        let count = self.tabs.len().min(capacity);
        let start = (self.active + 1).saturating_sub(count);
        let width = ((space - if more { 70. } else { 36. }) / count as f32).clamp(86., 185.);
        let mut tabs = row().gap(px(3.)).h_full();
        for i in start..start + count {
            let item = &self.tabs[i];
            let path = &item.active().route.path;
            let active = self.active == i;
            let title = ws::label(path);
            let tab = hint(tap(("tab", item.left.id as usize)), ws::display(path))
                .occlude()
                .h(px(34.))
                .w(px(width))
                .relative()
                .gap(px(8.))
                .pl(px(11.))
                .pr(px(6.))
                .rounded(p.radius(7., 13.))
                .when(active, |d| {
                    d.glass_surface(p, Glass::Regular, p.radius(7., 13.), p.control())
                        .shadow(p.floating_shadow(false))
                })
                .with_feedback(p.row_feedback())
                .child(icon(
                    if item.right.is_some() {
                        Icon::Columns2
                    } else {
                        Icon::Folder
                    },
                    16.,
                    if active { p.blue } else { p.muted },
                ))
                .child(
                    bold(title, 13., if active { p.ink } else { p.muted })
                        .flex_1()
                        .truncate(),
                )
                .when(self.tabs.len() > 1, |d| {
                    d.child(
                        hint(tap(("tab-close", i)), self.tip(CloseTab))
                            .size(px(21.))
                            .flex_shrink_0()
                            .justify_center()
                            .rounded_full()
                            .with_feedback(p.feedback())
                            .child(icon(Icon::X, 13., p.muted))
                            .on_click(cx.listener(move |this, _, w, cx| {
                                cx.stop_propagation();
                                this.close_tab(i, w, cx);
                            })),
                    )
                })
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _, w, cx| {
                        cx.stop_propagation();
                        this.close_tab(i, w, cx);
                    }),
                )
                .on_click(cx.listener(move |this, _, w, cx| this.switch(i, w, cx)));
            tabs = tabs.child(tab);
        }
        if more {
            let options = self
                .tabs
                .iter()
                .enumerate()
                .map(|(i, item)| {
                    Choice::command(
                        format!("{}  {}", i + 1, ws::label(&item.active().route.path)),
                        i,
                    )
                })
                .collect();
            tabs = tabs.child(
                row().occlude().child(
                    action_menu(
                        "all-tabs",
                        self.tr("所有标签页", "All tabs"),
                        options,
                        cx.listener(|this, i: &usize, w, cx| this.switch(*i, w, cx)),
                    )
                    .command_icon(Icon::ChevronDown),
                ),
            );
        }
        let tabs = probe(tabs.child(self.tool(NewTab, p, cx).occlude()), "tabs");
        let actions =
            probe(
                row()
                    .gap(px(4.))
                    .flex_shrink_0()
                    .mr(px(12.))
                    .when_else(
                        wide,
                        |d| {
                            d.child(
                                hint(tap("palette"), self.tip(Cmd::Palette))
                                    .occlude()
                                    .relative()
                                    .h(px(32.))
                                    .gap(px(7.))
                                    .px(px(10.))
                                    .rounded_full()
                                    .bg(tint(p.sheet, if p.dark { 185 } else { 138 }))
                                    .with_feedback(p.feedback())
                                    .child(icon(Icon::Command, 15., p.muted))
                                    .child(text(self.label(Cmd::Palette), 12.5, p.ink))
                                    .child(
                                        text("Ctrl K", 11., p.muted)
                                            .rounded(px(5.))
                                            .bg(tint(p.ink, 14))
                                            .px(px(4.)),
                                    )
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        this.dispatch(Cmd::Palette, w, cx)
                                    })),
                            )
                        },
                        |d| d.child(self.tool(Cmd::Palette, p, cx).occlude()),
                    )
                    .child(self.tool(Split, p, cx).occlude())
                    .child(self.tool(Settings, p, cx).occlude()),
                "header-tools",
            );
        let bar = row()
            .size_full()
            .pl(px(l.margin))
            .child(brand)
            .child(tabs)
            .child(gap())
            .child(actions)
            .child(caption_controls(w.is_maximized(), p, Labels::get(cx)));
        TitleBar::new()
            .window_controls(false)
            .h(px(l.title()))
            .pl_0()
            .pr_0()
            .bg(rgba(0))
            .border_color(rgba(0))
            .child(bar)
    }

    pub(super) fn navigation(&self, l: Layout, p: Palette, cx: &mut Context<Self>) -> Div {
        let query_width = (l.content * 0.23).clamp(158., 284.);
        let width = l.content - query_width - l.gutter;
        let budget = width - 4. * 35. - 3. * 35. - 19.;
        let loading = self.pane().loading.is_some();
        let tools = probe(
            toolbar(p)
                .flex_1()
                .min_w_0()
                .h(px(42.))
                .child(self.tool(Back, p, cx))
                .child(self.tool(Forward, p, cx))
                .child(self.tool(Up, p, cx))
                .child(self.tool(if loading { StopLoading } else { Refresh }, p, cx))
                .child(rule(p))
                .child(
                    row()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .pl(px(5.))
                        .when_else(
                            self.address_edit,
                            |d| {
                                d.child(
                                    Input::new(&self.address)
                                        .appearance(false)
                                        .text_size(px(13.))
                                        .w_full()
                                        .h(px(32.))
                                        .px(px(3.)),
                                )
                            },
                            |d| {
                                d.child(
                                    glass::CompactPath::new(
                                        "crumbs",
                                        ws::breadcrumbs(self.path())
                                            .into_iter()
                                            .map(|(title, path)| (title.into(), path)),
                                    )
                                    .more_label(self.tr("上级目录", "Earlier folders"))
                                    .build(
                                        p,
                                        budget.max(42.),
                                        cx.listener(|this, path: &String, w, cx| {
                                            this.navigate(Travel::Visit(path.clone()), w, cx)
                                        }),
                                    ),
                                )
                            },
                        ),
                )
                .child(self.tool(Address, p, cx))
                .child(self.tool(Favorite, p, cx))
                .child(self.tool(OpenFolder, p, cx)),
            "navigation",
        );
        let query = probe(
            toolbar(p)
                .w(px(query_width))
                .h(px(42.))
                .gap_0()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(search_field(p, &self.query).px(px(7.)).bg(rgba(0))),
                )
                .child(self.tool(Search, p, cx)),
            "query",
        );
        row()
            .w_full()
            .gap(px(l.gutter))
            .flex_shrink_0()
            .child(tools)
            .child(query)
    }

    pub(super) fn place(&self, kind: Known) -> (Icon, &'static str) {
        match kind {
            Known::Home => (Icon::House, self.tr("主目录", "Home")),
            Known::Desktop => (Icon::Monitor, self.tr("桌面", "Desktop")),
            Known::Downloads => (Icon::Download, self.tr("下载", "Downloads")),
            Known::Documents => (Icon::FileText, self.tr("文档", "Documents")),
            Known::Pictures => (Icon::Images, self.tr("图片", "Pictures")),
            Known::Music => (Icon::Music, self.tr("音乐", "Music")),
            Known::Videos => (Icon::Video, self.tr("视频", "Videos")),
        }
    }

    pub(super) fn sidebar(&self, l: Layout, p: Palette, cx: &mut Context<Self>) -> Div {
        let mut list = col().gap(px(2.)).w_full().flex_shrink_0();
        let rail = l.rail;
        let shortcut = |id: (&'static str, usize), glyph: Icon, name: &str, path: &str| {
            let target = path.to_string();
            let current = self.path().eq_ignore_ascii_case(path);
            let color = if current { p.blue } else { p.ink };
            let tip = if rail {
                name.to_owned()
            } else {
                ws::display(path)
            };
            hint(tap(id), tip)
                .relative()
                .flex_shrink_0()
                .w_full()
                .h(px(if l.compact { 32. } else { 36. }))
                .gap(px(11.))
                .rounded(p.radius(7., 12.))
                .when_else(rail, |d| d.justify_center(), |d| d.px(px(11.)))
                .when(current, |d| {
                    d.bg(if p.dark {
                        tint(p.blue, 41)
                    } else {
                        tint(0xffffff, 201)
                    })
                    .shadow(p.floating_shadow(false))
                })
                .with_feedback(p.row_feedback())
                .child(icon(glyph, 17.5, if current { p.blue } else { p.muted }))
                .when(!rail, |d| {
                    d.child(
                        text(name.to_owned(), 13.5, color)
                            .when(current, |t| t.font_weight(FontWeight::SEMIBOLD))
                            .truncate(),
                    )
                })
                .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                    if event.modifiers().control {
                        this.add_tab(target.clone(), w, cx);
                    } else {
                        this.navigate(Travel::Visit(target.clone()), w, cx);
                    }
                }))
        };
        if !rail {
            list = list.child(section(self.tr("快速访问", "Quick access"), p));
        }
        for (i, place) in self.places.iter().enumerate() {
            let (glyph, name) = self.place(place.kind);
            list = list.child(shortcut(("known", i), glyph, name, &place.path));
        }
        if !self.favorites.is_empty() && !rail {
            list = list.child(section(self.tr("收藏夹", "Favorites"), p).mt(px(8.)));
            for (i, fav) in self.favorites.iter().enumerate() {
                list = list.child(shortcut(("favorite", i), Icon::Star, &fav.name, &fav.path));
            }
        }
        if !self.drives.is_empty() {
            list = if rail {
                list.child(hairline(p).my(px(5.)))
            } else {
                list.child(section(self.tr("此电脑", "This PC"), p).mt(px(8.)))
            };
            for (i, drive) in self.drives.iter().enumerate() {
                let name = if rail {
                    drive.name.clone()
                } else {
                    format!("{} ({})", self.tr("磁盘", "Drive"), drive.name)
                };
                let link = shortcut(("drive", i), Icon::HardDrive, &name, &drive.path);
                list = if let Some((free, total)) = drive.space
                    && !rail
                {
                    let value = (total.saturating_sub(free)) as f32 / total as f32;
                    let color = if value > 0.93 { p.minus } else { p.blue };
                    let stats = col()
                        .pl(px(40.))
                        .pr(px(12.))
                        .pb(px(6.))
                        .gap(px(4.))
                        .child(
                            div()
                                .rounded_full()
                                .w_full()
                                .h(px(4.))
                                .bg(tint(p.muted, 45))
                                .child(
                                    div()
                                        .h_full()
                                        .rounded_full()
                                        .w(relative(value))
                                        .bg(tint(color, 193)),
                                ),
                        )
                        .child(
                            text(
                                format!(
                                    "{} {} / {}",
                                    bytes(free),
                                    self.tr("可用", "free"),
                                    bytes(total)
                                ),
                                11.,
                                p.muted,
                            )
                            .truncate(),
                        );
                    list.child(col().flex_shrink_0().child(link).child(stats))
                } else {
                    list.child(link)
                };
            }
        }
        let actions = |cmd: Cmd| {
            hint(tap(("side", cmd as usize)), self.tip(cmd))
                .relative()
                .w_full()
                .h(px(34.))
                .gap(px(10.))
                .when_else(rail, |d| d.justify_center(), |d| d.px(px(10.)))
                .rounded(px(10.))
                .with_feedback(p.row_feedback())
                .child(icon(
                    cmd.icon(),
                    17.,
                    if self.running.is_some() && cmd == Tasks {
                        p.blue
                    } else {
                        p.muted
                    },
                ))
                .when(!rail, |d| {
                    d.child(text(self.label(cmd), 13., p.ink))
                        .child(gap())
                        .child(icon(Icon::ChevronRight, 14., p.faint))
                })
                .on_click(cx.listener(move |this, _, w, cx| this.dispatch(cmd, w, cx)))
        };
        let links = probe(
            col()
                .gap(px(2.))
                .flex_shrink_0()
                .child(actions(Recovery))
                .child(actions(SelectLocation))
                .child(actions(Tasks)),
            "side-actions",
        );
        sidebar(p)
            .w(px(l.side))
            .h_full()
            .gap(px(7.))
            .p(px(if rail { 8. } else { 10. }))
            .child(
                div()
                    .min_h_0()
                    .flex_1()
                    .relative()
                    .child(
                        div()
                            .id("side-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.side_scroll)
                            .child(list),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .child(Scrollbar::vertical(&self.side_scroll)),
                    ),
            )
            .child(div().h(px(1.)).bg(tint(p.muted, 39)))
            .child(links)
    }
}
