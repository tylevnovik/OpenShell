use super::*;

impl Workspace {
    pub(super) fn location_list(&self, p: Palette, cx: &Context<Self>) -> Div {
        let link =
            |id: (&'static str, usize), glyph: Icon, title: String, path: String, edit: bool| {
                let detail = if path == "sftp::" {
                    "sftp::user@host:22/".into()
                } else {
                    ws::display(&path)
                };
                tap(id)
                    .h(px(41.))
                    .w_full()
                    .rounded(px(10.))
                    .gap(px(9.))
                    .px(px(10.))
                    .aria_label(title.clone())
                    .hover(move |s| s.bg(rgb(p.selected)))
                    .child(icon(glyph, 17., p.blue))
                    .child(text(title, 13.5, p.ink).flex_shrink_0())
                    .child(gap())
                    .child(text(detail, 12., p.muted).truncate())
                    .child(icon(
                        if edit {
                            Icon::Pencil
                        } else {
                            Icon::ChevronRight
                        },
                        15.,
                        p.faint,
                    ))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if edit {
                            this.address_value(path.clone(), w, cx);
                        } else {
                            this.navigate(Travel::Visit(path.clone()), w, cx);
                        }
                    }))
            };
        let mut list = col().w_full().flex_shrink_0().gap(px(2.)).child(
            row()
                .px(px(5.))
                .gap(px(10.))
                .child(self.button("loc-open", OpenFolder, true, p, cx))
                .child(self.button("loc-zip", OpenZip, false, p, cx))
                .child(self.button("loc-edit", Address, false, p, cx)),
        );
        if !self.endpoints.is_empty() {
            list = list.child(section(self.tr("SFTP 连接", "SFTP connections"), p).mt(px(8.)));
            for (index, endpoint) in self.endpoints.iter().enumerate() {
                let title = endpoint
                    .trim_start_matches("sftp::")
                    .split('/')
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                let title = title
                    .split_once('@')
                    .map_or_else(|| title.clone(), |(_, host)| host.to_owned());
                list = list.child(probe(
                    row().w_full().child(link(
                        ("endpoint", index),
                        Icon::Server,
                        title,
                        endpoint.clone(),
                        false,
                    )),
                    format!("endpoint-{index}"),
                ));
            }
        }
        list = list.child(section(self.tr("提供程序", "Providers"), p).mt(px(9.)));
        for (index, provider) in self.providers.iter().enumerate() {
            let (glyph, title, path, edit) = match provider.as_str() {
                "env" => (
                    Icon::Braces,
                    self.tr("环境变量", "Environment"),
                    "env::/",
                    false,
                ),
                "variable" => (
                    Icon::CodeXml,
                    self.tr("会话变量", "Session variables"),
                    "variable::/",
                    false,
                ),
                "function" => (
                    Icon::SquareTerminal,
                    self.tr("函数与别名", "Functions and aliases"),
                    "function::/",
                    false,
                ),
                "reg" => (
                    Icon::Database,
                    self.tr("当前用户注册表", "User registry"),
                    "reg::HKCU",
                    false,
                ),
                "sftp" => (
                    Icon::Globe,
                    self.tr("SFTP 地址", "SFTP address"),
                    "sftp::",
                    true,
                ),
                "zip" | "fs" => continue,
                _ => {
                    list = list.child(link(
                        ("provider", index),
                        Icon::Box,
                        provider.clone(),
                        format!("{provider}::"),
                        true,
                    ));
                    continue;
                }
            };
            list = list.child(link(
                ("provider", index),
                glyph,
                title.into(),
                path.into(),
                edit,
            ));
        }
        if !self.favorites.is_empty() {
            list = list.child(section(self.tr("收藏夹", "Favorites"), p).mt(px(8.)));
            for (i, fav) in self.favorites.iter().enumerate() {
                list = list.child(link(
                    ("fav", i),
                    Icon::Star,
                    fav.name.clone(),
                    fav.path.clone(),
                    false,
                ));
            }
        }
        list = list.child(section(self.tr("快速访问", "Quick access"), p).mt(px(8.)));
        for (index, place) in self.places.iter().enumerate() {
            let (glyph, name) = self.place(place.kind);
            list = list.child(link(
                ("location", index),
                glyph,
                name.into(),
                place.path.clone(),
                false,
            ));
        }
        for (index, drive) in self.drives.iter().enumerate() {
            list = list.child(link(
                ("drive", index),
                Icon::HardDrive,
                drive.name.clone(),
                drive.path.clone(),
                false,
            ));
        }
        if !self.recent.is_empty() {
            list = list.child(section(self.tr("最近访问", "Recent folders"), p).mt(px(8.)));
            for (index, path) in self.recent.iter().enumerate() {
                list = list.child(link(
                    ("recent", index),
                    Icon::Clock,
                    ws::label(path),
                    path.clone(),
                    false,
                ));
            }
        }
        self.scroll_card(list)
    }
}
