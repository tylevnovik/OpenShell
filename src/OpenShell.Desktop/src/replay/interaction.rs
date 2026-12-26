use super::*;
use capture::Pointer;

impl Host {
    pub(super) async fn interaction(&self, cx: &mut AsyncApp) -> Result<()> {
        self.expect("仍显示任务记录", cx, |v| {
            matches!(v.page, Page::Jobs)
        })?;
        self.key("escape", cx)?;
        self.expect("任务完成后 Esc 关闭", cx, |v| {
            matches!(v.page, Page::None)
        })?;
        self.key("home", cx)?;
        self.expect("恢复列表焦点", cx, |v| {
            v.pane().listing.position() == Some(0)
        })?;
        self.key("ctrl-a", cx)?;
        self.expect("键盘全选", cx, |v| {
            v.pane().listing.selected.len() == v.pane().listing.visible.len()
        })?;
        self.click("sort", 0, cx)?;
        capture::settle(self.h, cx)?;
        self.frame("23-sort", cx).await?;
        self.key("down", cx)?;
        self.expect("菜单方向键不移动列表", cx, |v| {
            v.pane().listing.selected.len() == v.pane().listing.visible.len()
        })?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.expect("选择器键盘事件不能触发文件打开", cx, |v| {
            v.pane().route.order.field == ws::Field::Changed
        })?;
        self.click("headings-1", 0, cx)?;
        self.key("home", cx)?;
        self.click("line-1-0", 0, cx)?;
        self.key("f6", cx)?;
        self.key("ctrl-f6", cx)?;
        self.ready(cx).await?;
        self.key("home", cx)?;
        self.key("down", cx)?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.expect("右侧为目标目录", cx, |v| {
            v.path().ends_with("02 数据分析")
        })?;
        let destination = self.root.join("02 数据分析");
        let drop = self.point("panes", 1, cx)?;
        let drop = point(drop.x, drop.y + px(44.));
        let outside = self.root.parent().unwrap().join("新数据.txt");
        fs::write(&outside, "external")?;
        let paths = ExternalPaths(vec![outside.clone()].into());
        capture::file_drop(
            self.h,
            FileDropEvent::Entered {
                position: drop,
                paths,
            },
            cx,
        )?;
        capture::file_drop(self.h, FileDropEvent::Pending { position: drop }, cx)?;
        capture::file_drop(self.h, FileDropEvent::Submit { position: drop }, cx)?;
        self.ready(cx).await?;
        self.expect("文件放入空白处", cx, |_| {
            destination.join("新数据.txt").exists() && outside.exists()
        })?;
        let source = self.point("line-1-5", 0, cx)?;
        for (event, pos) in [
            (Pointer::Move, source),
            (Pointer::Down, source),
            (Pointer::Drag, point(source.x + px(20.), source.y)),
            (Pointer::Drag, drop),
            (Pointer::Drag, drop),
            (Pointer::Up, drop),
        ] {
            cx.update(|cx| {
                self.h.update(cx, |_, w, cx| {
                    event.dispatch(pos, w, cx);
                    w.draw(cx).clear(cx);
                })
            })?;
        }
        self.ready(cx).await?;
        self.expect("跨栏实际拖动", cx, |_| {
            destination.join("README.md").exists() && self.root.join("README.md").exists()
        })?;
        self.frame("24-drop", cx).await?;
        self.click("header-tools", 2, cx)?;
        self.click("pref-language", 1, cx)?;
        self.expect("英文设置不遮挡", cx, |v| {
            v.prefs.english && !v.notice.dismissible()
        })?;
        self.click("pref-theme", 2, cx)?;
        self.expect("Dark", cx, |v| v.prefs.theme == "dark")?;
        self.frame("25-english", cx).await?;
        self.key("escape", cx)?;
        self.frame("30-dark-split", cx).await?;
        capture::resize(self.h, (720., 470.), cx).await?;
        self.frame("26-minimum", cx).await?;
        self.click("header-tools", 2, cx)?;
        self.frame("27-compact-settings", cx).await?;
        self.key("escape", cx)?;
        self.key("ctrl-l", cx)?;
        self.write(|v| &v.address, "missing/unknown", cx)?;
        let initial = cx.update(|cx| self.view.read(cx).path().to_owned());
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.expect("无效导航保留真实位置", cx, |v| {
            v.path() == initial && v.notice.failure().is_some()
        })?;
        self.key("escape", cx)?;
        self.key("ctrl-k", cx)?;
        self.frame("28-actions", cx).await?;
        self.key("escape", cx)?;
        self.key("ctrl-t", cx)?;
        self.ready(cx).await?;
        self.key("ctrl-w", cx)?;
        self.ready(cx).await?;
        cx.background_executor()
            .timer(Duration::from_millis(470))
            .await;
        let restored = ws::Snapshot::load(&self.state_dir, "demo", None)?.0;
        ensure!(
            restored.tabs.len() == 2
                && restored.preferences.english
                && restored.preferences.theme == "dark"
                && restored.tabs[0].right.is_some(),
            "会话未恢复"
        );
        self.change(cx, |v, _, _| v.client.interrupt_for_test())?;
        for _ in 0..80 {
            cx.background_executor()
                .timer(Duration::from_millis(40))
                .await;
            if cx.update(|cx| !self.view.read(cx).connected) {
                break;
            }
        }
        self.expect("子进程退出保留本地视图", cx, |v| {
            !v.connected && v.pane().loaded && !v.pane().listing.items.is_empty()
        })?;
        self.key("f5", cx)?;
        self.ready(cx).await?;
        self.expect("重连恢复命令目录", cx, |v| {
            v.connected && !v.commands.is_empty()
        })?;
        Ok(())
    }
}
