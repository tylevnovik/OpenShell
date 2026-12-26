use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Pref {
    Theme,
    Material,
    Motion,
    English,
    Hidden,
    Dense,
    Restore,
    Side,
    Details,
}

impl Workspace {
    pub(super) fn preferences(&self, p: Palette, cx: &Context<Self>) -> Div {
        let current = &self.prefs;
        let line = |title: &'static str| {
            row()
                .w_full()
                .gap(px(8.))
                .h(px(42.))
                .flex_shrink_0()
                .child(text(title, 13.5, p.ink))
                .child(gap())
        };
        let select = |id,
                      category: Pref,
                      title,
                      choices: Vec<(&'static str, &'static str)>,
                      selected: &str| {
            let items = choices
                .into_iter()
                .map(|(value, label)| (label, value == selected, value));
            line(title).child(Tabs::segments(
                id,
                p,
                items,
                false,
                cx.listener(move |this, value: &&str, w, cx| {
                    this.apply_preference(category, value, w, cx);
                }),
            ))
        };
        let toggle = |id, category: Pref, title, value| {
            line(title).child(
                Switch::new(
                    id,
                    title,
                    value,
                    cx.listener(move |this, &(), w, cx| this.apply_preference(category, "", w, cx)),
                )
                .accessory(),
            )
        };
        let auto = self.tr("系统", "System");
        let language = if current.english { "en" } else { "zh" };
        let mut entries = col()
            .w_full()
            .flex_shrink_0()
            .child(select(
                "pref-language",
                Pref::English,
                self.tr("语言", "Language"),
                vec![("zh", "简体中文"), ("en", "English")],
                language,
            ))
            .child(select(
                "pref-theme",
                Pref::Theme,
                self.tr("外观", "Theme"),
                vec![
                    ("system", auto),
                    ("light", self.tr("浅色", "Light")),
                    ("dark", self.tr("深色", "Dark")),
                ],
                &current.theme,
            ))
            .child(select(
                "pref-material",
                Pref::Material,
                self.tr("窗口材质", "Material"),
                vec![
                    ("glass", self.tr("玻璃", "Glass")),
                    ("mica", self.tr("云母", "Mica")),
                    ("solid", self.tr("纯色", "Solid")),
                ],
                &current.material,
            ))
            .child(select(
                "pref-motion",
                Pref::Motion,
                self.tr("动效", "Motion"),
                vec![
                    ("system", auto),
                    ("full", self.tr("完整", "Full")),
                    ("reduced", self.tr("减少", "Reduced")),
                ],
                &current.motion,
            ));
        if current.material == "glass" && !p.glass {
            entries = entries.child(text(
                self.tr(
                    "当前环境不支持玻璃效果，已切换至实色。",
                    "Glass unavailable on this system. Using solid surfaces.",
                ),
                12.,
                p.muted,
            ));
        }
        let status = if self.connected {
            format!(
                "{} · {} {} · {} {}",
                self.session,
                self.commands.len(),
                self.tr("个命令", "commands"),
                self.providers.len(),
                self.tr("个提供程序", "providers")
            )
        } else {
            self.tr("后台未连接", "Backend disconnected").into()
        };
        let details = entries
            .child(hairline(p).my(px(8.)))
            .child(toggle(
                "pref-hidden",
                Pref::Hidden,
                self.tr("显示隐藏文件", "Show hidden files"),
                current.hidden,
            ))
            .child(toggle(
                "pref-dense",
                Pref::Dense,
                self.tr("紧凑布局", "Compact rows"),
                current.dense,
            ))
            .child(toggle(
                "pref-side",
                Pref::Side,
                self.tr("显示侧栏", "Sidebar"),
                current.sidebar,
            ))
            .child(toggle(
                "pref-details",
                Pref::Details,
                self.tr("空间足够时显示详情", "Show details when space allows"),
                current.inspector,
            ))
            .child(toggle(
                "pref-restore",
                Pref::Restore,
                self.tr("启动时恢复上次会话", "Restore tabs at startup"),
                current.restore,
            ))
            .child(hairline(p).my(px(10.)))
            .child(
                row()
                    .gap(px(8.))
                    .child(icon(Icon::SquareTerminal, 17., p.blue))
                    .child(text(status, 12.5, p.muted).truncate())
                    .child(gap())
                    .child(self.button("prefs-help", Help, false, p, cx)),
            )
            .when(self.save_file.is_none(), |d| {
                d.child(text(
                    self.tr(
                        "临时窗口不会保存本次更改",
                        "This temporary window does not save changes",
                    ),
                    12.,
                    p.muted,
                ))
            });
        self.scroll_card(details)
    }

    fn apply_preference(&mut self, key: Pref, value: &str, w: &mut Window, cx: &mut Context<Self>) {
        match key {
            Pref::Theme => {
                self.prefs.theme = value.into();
                appearance::set_mode(crate::appearance(&self.prefs).mode, w, cx);
            }
            Pref::Material => {
                self.prefs.material = value.into();
                appearance::set_material(crate::appearance(&self.prefs).surface, w, cx);
            }
            Pref::Motion => {
                self.prefs.motion = value.into();
                appearance::set_motion(crate::appearance(&self.prefs).motion, w, cx);
            }
            Pref::English => {
                self.prefs.english = value == "en";
                self.labels(w, cx);
            }
            Pref::Hidden => {
                self.prefs.hidden = !self.prefs.hidden;
                self.refresh_all(w, cx);
            }
            Pref::Dense => self.prefs.dense = !self.prefs.dense,
            Pref::Side => self.prefs.sidebar = !self.prefs.sidebar,
            Pref::Details => {
                self.prefs.inspector = !self.prefs.inspector;
                self.preview(cx);
            }
            Pref::Restore => self.prefs.restore = !self.prefs.restore,
        }
        self.persist(cx);
        cx.notify();
    }
}
