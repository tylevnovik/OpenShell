//! 只在 capture 特性下编译。回放只操作本次生成的文件，独立后台目录和剪贴板。
use super::*;
use crate::app::{Cmd, Page};
use crate::platform::{Drive, Known, Place};
use anyhow::ensure;
use glass::{
    appearance, capture,
    gpui::{prelude::*, *},
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
mod flows;
mod interaction;

pub fn run(output: PathBuf) -> Result<()> {
    let output = std::path::absolute(output)?;
    capture::fresh_output(&output)?;
    let temp = tempfile::tempdir()?;
    let base = temp.path().join("工作空间/自然科学/海洋地理/实地考察");
    let root = base.join("海岸观察");
    fs::create_dir_all(&root)?;
    for dir in ["01 现场记录", "02 数据分析", "03 影像资料", "归档"] {
        fs::create_dir(root.join(dir))?;
    }
    for (name, content) in [
        (
            "README.md",
            "# 海岸观察计划\n\n每月记录潮位、天气与海岸线变化。\n\n## 本周任务\n\n- 整理东岸与北岸的记录\n- 核对潮位数据\n- 导出月度图表\n",
        ),
        ("survey.osh", "let title = '观测站'\nwrite-output $title"),
        ("区域索引.json", "{\"area\":\"东岸\",\"stations\":12}"),
        ("采样方案.txt", "采样范围：北纬 24° 至 26° 的沿海区域。"),
        ("02 数据分析/潮位明细.csv", "time,depth\n07:20,49\n"),
        ("03 影像资料/读我.txt", "这里存放现场照片。"),
        ("01 现场记录/海岸观察.md", "退潮，东北风。"),
        ("归档/观测站索引.txt", "东岸\n西岸\n"),
    ] {
        fs::write(root.join(name), content)?;
    }
    fs::write(
        root.join("潮位统计.csv"),
        "date,site,level\n2026-12-22,east,2.45\n".repeat(681),
    )?;
    fs::write(
        root.join("海岸线.png"),
        include_bytes!(concat!(env!("OUT_DIR"), "/light.png")),
    )?;
    fs::write(
        root.join("观测站清单.csv"),
        "site,x,y\nA,15,27\n".repeat(94),
    )?;
    let state = ws::Snapshot {
        tabs: vec![
            ws::TabState::new(ws::qualified(&root)),
            ws::TabState::new(ws::qualified(&root.join("02 数据分析"))),
        ],
        preferences: ws::Preferences {
            theme: "light".into(),
            motion: "reduced".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let config = super::appearance(&state.preferences);
    let state_dir = temp.path().join("state");
    fs::create_dir_all(temp.path().join("state"))?;
    fs::write(
        temp.path().join("state/sftp-credentials.json"),
        r#"[{"host":"station.invalid","port":2022,"user":"demo","privateKeyPath":"not-for-display"}]"#,
    )?;
    let client = ws::Client::new(ws::Client::binary()?, Some(temp.path().join("state")));
    let launch = Launch {
        state,
        file: Some(ws::SessionFile::claim(&temp.path().join("state"), "demo")?),
        client,
        session: "demo".into(),
        message: None,
    };
    let demo = root.clone();
    capture::run_with_config(
        config,
        WINDOW,
        move |w, cx| {
            let mut app = Workspace::new(launch, w, cx);
            app.replay = true;
            app.places = [
                Known::Home,
                Known::Desktop,
                Known::Downloads,
                Known::Documents,
                Known::Pictures,
                Known::Music,
                Known::Videos,
            ]
            .into_iter()
            .map(|kind| Place {
                kind,
                path: ws::qualified(&demo.join(format!("示例{}", kind as usize))),
            })
            .collect();
            app.drives = vec![
                Drive {
                    name: "C:".into(),
                    path: "fs::C:/".into(),
                    space: Some((136 << 30, 512 << 30)),
                },
                Drive {
                    name: "D:".into(),
                    path: "fs::D:/".into(),
                    space: Some((621 << 30, 1024 << 30)),
                },
            ];
            app
        },
        async move |h, view, cx| {
            let _temp = temp;
            let host = Host {
                h,
                view,
                output,
                state_dir,
                root,
            };
            host.verify(cx).await
        },
    );
    Ok(())
}

struct Host {
    state_dir: PathBuf,
    h: AnyWindowHandle,
    view: Entity<Workspace>,
    output: PathBuf,
    root: PathBuf,
}

impl Host {
    async fn ready(&self, cx: &mut AsyncApp) -> Result<()> {
        for _ in 0..300 {
            cx.background_executor()
                .timer(Duration::from_millis(18))
                .await;
            let ready = cx.update(|cx| {
                self.h.update(cx, |_, w, cx| {
                    w.refresh();
                    w.draw(cx).clear(cx);
                    let v = self.view.read(cx);
                    v.connected
                        && v.overlay_task.is_none()
                        && v.thumbnails.idle()
                        && v.running.is_none()
                        && v.peek.pending.is_none()
                        && v.tab().left.loading.is_none()
                        && v.tab()
                            .right
                            .as_ref()
                            .is_none_or(|pane| pane.loading.is_none())
                })
            })?;
            if ready {
                return Ok(());
            }
        }
        self.inspect(cx);
        bail!("后台读取超时")
    }
    fn inspect(&self, cx: &mut AsyncApp) {
        cx.update(|cx| {
            let v = self.view.read(cx);
            eprintln!(
                "ready={} location={} selection={:?} fault={:?} feedback={:?}",
                v.connected,
                v.path(),
                v.pane().listing.current().map(|e| &e.name),
                v.pane().error,
                v.notice.failure()
            );
            eprintln!(
                "task={:?} log={:?} tabs={} form={:?}",
                v.jobs.front().map(|r| (&r.title, &r.detail)),
                v.log.back().map(|r| (&r.title, &r.detail)),
                v.tabs.len(),
                v.form.read(cx).value()
            );
        });
    }
    async fn frame(&self, name: &str, cx: &mut AsyncApp) -> Result<()> {
        self.ready(cx).await?;
        if std::env::var_os("OPENSHELL_VERIFY_FAST").is_none() {
            capture::save_frame(self.h, self.output.join(format!("{name}.png")), cx)?;
        }
        println!("frame: {name}");
        Ok(())
    }
    fn expect(
        &self,
        what: &str,
        cx: &mut AsyncApp,
        check: impl FnOnce(&Workspace) -> bool,
    ) -> Result<()> {
        if !cx.update(|cx| check(self.view.read(cx))) {
            self.inspect(cx);
            capture::save_frame(self.h, self.output.join("failed.png"), cx)?;
            bail!("未通过 / Failed: {what}");
        }
        Ok(())
    }
    fn key(&self, key: &'static str, cx: &mut AsyncApp) -> Result<()> {
        cx.update(|cx| self.h.update(cx, |_, w, cx| capture::key(key, w, cx)))?
    }
    fn click(&self, id: &str, index: usize, cx: &mut AsyncApp) -> Result<()> {
        capture::checked_click(self.h, id, index, (12., 12.), cx)
    }
    fn change(
        &self,
        cx: &mut AsyncApp,
        change: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>),
    ) -> Result<()> {
        cx.update(|cx| {
            self.h.update(cx, |_, w, cx| {
                self.view.update(cx, |app, cx| change(app, w, cx))
            })
        })
    }
    async fn verify(&self, cx: &mut AsyncApp) -> Result<()> {
        self.frame("01-workspace", cx).await?;
        self.expect("加载测试文件", cx, |v| {
            v.pane().listing.visible.len() == 11 && v.pane().listing.dir_count == 4
        })?;
        self.click("create-action", 0, cx)?;
        self.click("create-type", 1, cx)?;
        self.frame("29-create-file", cx).await?;
        self.expect("从主按钮新建文件", cx, |v| {
            matches!(v.page, Page::Form(Cmd::NewFile))
        })?;
        self.change(cx, |v, _, cx| {
            assert_eq!(v.form.read(cx).selected_range(), 0.."新建文件".len())
        })?;
        self.key("escape", cx)?;
        self.click("line-1-4", 0, cx)?;
        self.frame("02-details", cx).await?;
        self.expect("选中文本", cx, |v| v.peek.text.contains("观察计划"))?;
        self.key("f2", cx)?;
        self.change(cx, |v, w, cx| {
            assert_eq!(v.form.read(cx).selected_range(), 0.."README".len());
            v.form.update(cx, |input, cx| {
                input.replace_text_in_range(None, "改名保留扩展名", w, cx)
            });
            assert_eq!(v.form.read(cx).value().as_str(), "改名保留扩展名.md");
        })?;
        self.key("escape", cx)?;
        let outside = self.root.join("外部增量.txt");
        for exists in [true, false] {
            if exists {
                std::fs::write(&outside, "同步")?;
            } else {
                std::fs::remove_file(&outside)?;
            }
            for _ in 0..80 {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                if cx.update(|cx| {
                    self.view
                        .read(cx)
                        .pane()
                        .listing
                        .items
                        .iter()
                        .any(|e| e.name == "外部增量.txt")
                        == exists
                }) {
                    break;
                }
            }
            self.ready(cx).await?;
            self.expect(
                "外部写入和删除自动刷新，保留选择",
                cx,
                |v| {
                    v.pane()
                        .listing
                        .items
                        .iter()
                        .any(|e| e.name == "外部增量.txt")
                        == exists
                        && v.pane().listing.selected.len() == 1
                        && v.peek.text.contains("观察计划")
                },
            )?;
        }
        self.click("display-mode", 1, cx)?;
        self.frame("03-grid", cx).await?;
        self.expect("网格使用本地图片缩略图", cx, |v| {
            v.pane()
                .listing
                .items
                .iter()
                .any(|item| item.name == "海岸线.png" && v.thumbnails.image(item).is_some())
        })?;
        self.expect("网格保留选择", cx, |v| {
            v.pane().route.grid && v.pane().listing.selected.len() == 1
        })?;
        self.key("f6", cx)?;
        self.frame("04-split", cx).await?;
        self.expect("双栏", cx, |v| v.tab().right.is_some())?;
        self.change(cx, |_, w, cx| appearance::set_mode(Mode::Dark, w, cx))?;
        capture::resize(self.h, (800., 500.), cx).await?;
        self.frame("05-narrow", cx).await?;
        self.key("f6", cx)?;
        self.key("ctrl-1", cx)?;
        self.frame("06-small", cx).await?;
        self.change(cx, |_, w, cx| {
            appearance::set_material(glass::Surface::Solid, w, cx)
        })?;
        capture::resize(self.h, (1200., 800.), cx).await?;
        self.frame("07-solid", cx).await?;
        ensure!(Path::new(&self.root).is_dir());
        self.flows(cx).await?;
        self.interaction(cx).await?;
        Ok(())
    }
}
