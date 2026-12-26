use super::*;
use glass::gpui::component::input::InputState;

impl Host {
    pub(super) fn write(
        &self,
        field: fn(&Workspace) -> &Entity<InputState>,
        text: &str,
        cx: &mut AsyncApp,
    ) -> Result<()> {
        self.change(cx, |app, w, cx| {
            let input = field(app);
            assert!(input.focus_handle(cx).is_focused(w), "Expected input focus");
            input.update(cx, |input, cx| {
                input.select_all(w, cx);
                input.replace_text_in_range(None, text, w, cx);
            });
        })
    }
    pub(super) fn point(&self, id: &str, index: usize, cx: &mut AsyncApp) -> Result<Point<Pixels>> {
        cx.update(|cx| {
            self.h.update(cx, |_, w, cx| {
                cx.global_mut::<capture::Preview>().rects.clear();
                w.refresh();
                w.draw(cx).clear(cx);
                cx.global::<capture::Preview>()
                    .rects
                    .get(id)
                    .and_then(|items| items.get(index))
                    .map(|b| b.center())
                    .with_context(|| format!("No rectangle for {id}"))
            })
        })?
    }
    fn right_click(&self, id: &str, index: usize, cx: &mut AsyncApp) -> Result<()> {
        let position = self.point(id, index, cx)?;
        cx.update(|cx| {
            self.h.update(cx, |_, w, cx| {
                w.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        position,
                        button: MouseButton::Right,
                        click_count: 1,
                        ..Default::default()
                    }),
                    cx,
                );
                w.draw(cx).clear(cx);
                w.dispatch_event(
                    PlatformInput::MouseUp(MouseUpEvent {
                        position,
                        button: MouseButton::Right,
                        click_count: 1,
                        ..Default::default()
                    }),
                    cx,
                );
                w.draw(cx).clear(cx);
            })
        })
    }
    pub(super) async fn flows(&self, cx: &mut AsyncApp) -> Result<()> {
        self.change(cx, |_, w, cx| {
            appearance::set_material(glass::Surface::Glass, w, cx);
            appearance::set_mode(Mode::Light, w, cx);
        })?;
        self.key("ctrl-k", cx)?;
        self.write(|v| &v.form, "Get-Date", cx)?;
        self.frame("08-palette", cx).await?;
        self.expect("搜索真实命令", cx, |v| {
            matches!(v.page, Page::Palette) && v.commands.len() > 100
        })?;
        self.key("enter", cx)?;
        self.expect("只填命令不执行", cx, |v| {
            v.log.is_empty() && v.console_open
        })?;
        self.write(|v| &v.shell, "Get-Date -Format yyyy", cx)?;
        self.key("enter", cx)?;
        self.frame("09-terminal", cx).await?;
        self.expect("命令结果", cx, |v| {
            v.log.back().is_some_and(|record| {
                !record.error
                    && record
                        .detail
                        .trim_start()
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_numeric())
            })
        })?;
        self.key("up", cx)?;
        self.change(cx, |v, _, cx| {
            assert_eq!(v.shell.read(cx).value().as_str(), "Get-Date -Format yyyy")
        })?;
        self.key("down", cx)?;
        self.key("escape", cx)?;
        self.key("escape", cx)?;
        self.key("ctrl-f", cx)?;
        self.write(|v| &v.query, "海岸线", cx)?;
        self.frame("10-filter", cx).await?;
        self.expect("筛选", cx, |v| v.pane().listing.visible.len() == 1)?;
        self.key("enter", cx)?;
        self.frame("11-image", cx).await?;
        self.expect("图片解码", cx, |v| v.peek.image.is_some())?;
        self.key("space", cx)?;
        self.frame("12-quick", cx).await?;
        self.key("escape", cx)?;
        self.key("ctrl-f", cx)?;
        self.key("escape", cx)?;
        self.expect("清除筛选", cx, |v| v.pane().listing.visible.len() == 11)?;
        self.key("ctrl-shift-f", cx)?;
        self.write(|v| &v.form, "明细", cx)?;
        self.key("enter", cx)?;
        self.frame("13-search", cx).await?;
        self.expect("子目录搜索", cx, |v| {
            v.pane().route.search.is_some() && v.pane().listing.visible.len() == 1
        })?;
        self.key("alt-left", cx)?;
        self.ready(cx).await?;
        self.key("home", cx)?;
        self.key("shift-down", cx)?;
        self.expect("连续多选", cx, |v| v.pane().listing.selected.len() == 2)?;
        self.click("headings-1", 0, cx)?;
        self.expect("反向排序保留选择", cx, |v| {
            v.pane().route.order.reverse && v.pane().listing.selected.len() == 2
        })?;
        self.click("headings-1", 0, cx)?;
        self.right_click("line-1-4", 0, cx)?;
        self.frame("14-context", cx).await?;
        self.expect("右键选择", cx, |v| {
            matches!(v.page, Page::Menu { .. }) && v.pane().listing.selected.len() == 1
        })?;
        self.key("down", cx)?;
        self.key("enter", cx)?;
        self.expect("右键菜单键盘预览", cx, |v| {
            matches!(v.page, Page::QuickLook)
        })?;
        self.key("escape", cx)?;
        self.key("ctrl-g", cx)?;
        self.frame("15-places", cx).await?;
        self.expect("仅列出隔离目录中的 SFTP 地址", cx, |v| {
            v.endpoints == ["sftp::demo@station.invalid:2022/"]
        })?;
        self.key("escape", cx)?;
        self.key("ctrl-l", cx)?;
        let script = self.root.join("survey.osh");
        self.write(|v| &v.address, &format!("\"{}\"", script.display()), cx)?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.expect("粘贴脚本路径只定位不执行", cx, |v| {
            v.path() == ws::qualified(&self.root)
                && v.log.len() == 1
                && v.pane()
                    .listing
                    .current()
                    .is_some_and(|e| e.name == "survey.osh")
        })?;
        self.key("ctrl-l", cx)?;
        self.write(|v| &v.address, "02 数据分析/潮位明细.csv", cx)?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.expect("相对文件地址", cx, |v| {
            v.pane()
                .listing
                .current()
                .is_some_and(|e| e.name == "潮位明细.csv")
        })?;
        self.key("alt-left", cx)?;
        self.ready(cx).await?;
        self.expect("历史只包含父目录", cx, |v| {
            v.path() == ws::qualified(&self.root)
        })?;
        self.browse_zip(cx).await?;
        self.archive_actions(cx).await?;
        self.click("header-tools", 2, cx)?;
        self.frame("16-settings", cx).await?;
        self.expect("设置打开", cx, |v| matches!(v.page, Page::Settings))?;
        self.key("escape", cx)?;
        self.key("f1", cx)?;
        self.frame("17-help", cx).await?;
        self.key("escape", cx)?;
        self.operations(cx).await?;
        Ok(())
    }

    async fn browse_zip(&self, cx: &mut AsyncApp) -> Result<()> {
        // 合成测试通过同一个命令会话实际创建一个归档。只替换系统文件选择器返回的路径。
        let request = serde_json::json!({
            "op": "command",
            "text": "Compress-Archive -Path 'README.md' -DestinationPath '../记录.ZIP'",
            "path": ws::qualified(&self.root)
        });
        let reply = cx
            .update(|cx| self.view.read(cx).client.request(request))
            .wait()
            .await?;
        let archive = self.root.parent().unwrap().join("记录.ZIP");
        ensure!(
            reply.data.exit_code == 0 && archive.is_file(),
            "创建测试 ZIP 失败 {}",
            reply.data.error
        );
        self.change(cx, |v, w, cx| {
            v.accept_path(crate::app::PickPath::Archive, &archive, w, cx)
        })?;
        self.ready(cx).await?;
        self.expect("归档内容", cx, |v| {
            v.path().starts_with("zip::") && v.pane().listing.visible.len() == 1
        })?;
        self.key("home", cx)?;
        self.key("space", cx)?;
        self.frame("32-archive", cx).await?;
        self.expect("归档文本主动预览", cx, |v| {
            v.peek.text.contains("海岸观察")
        })?;
        self.key("escape", cx)?;
        self.key("alt-left", cx)?;
        self.ready(cx).await?;
        self.expect("从归档返回原目录", cx, |v| {
            v.path() == ws::qualified(&self.root)
        })?;
        self.key("ctrl-l", cx)?;
        self.write(|v| &v.address, "../记录.ZIP", cx)?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.expect("粘贴归档地址进入内容", cx, |v| {
            v.path().starts_with("zip::")
        })?;
        self.key("alt-left", cx)?;
        self.ready(cx).await
    }

    async fn archive_actions(&self, cx: &mut AsyncApp) -> Result<()> {
        let root = &self.root;
        let archive = root.join("README.zip");
        let folder = root.join("README");
        let client = cx.update(|cx| self.view.read(cx).client.clone());
        let call = |line: &str| {
            client
                .request(serde_json::json!({"op":"command","path":ws::qualified(root),"text":line}))
        };
        ensure!(
            call("Set-Variable replay 'before'")
                .wait()
                .await?
                .data
                .exit_code
                == 0
        );
        ensure!(call(&"a".repeat(256 * 1024)).wait().await.is_err());
        ensure!(
            call("$replay").wait().await?.data.output.trim() == "before",
            "超大请求改变会话"
        );
        self.right_click("line-1-4", 0, cx)?;
        let index = cx.update(|cx| {
            self.view
                .read(cx)
                .menu_items()
                .iter()
                .position(|item| *item == Cmd::Compress)
        });
        for _ in 0..index.context("缺少压缩操作")? {
            self.key("down", cx)?;
        }
        self.key("enter", cx)?;
        self.frame("33-compress", cx).await?;
        self.expect("右键压缩", cx, |v| {
            matches!(v.page, Page::Form(Cmd::Compress))
        })?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.expect("ZIP 已创建并选中", cx, |v| {
            archive.is_file() && v.allowed(Cmd::Extract)
        })?;
        self.key("ctrl-k", cx)?;
        self.write(|v| &v.form, "解压到新文件夹", cx)?;
        self.key("enter", cx)?;
        self.frame("34-extract", cx).await?;
        self.expect("命令面板解压", cx, |v| {
            matches!(v.page, Page::Form(Cmd::Extract))
        })?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        ensure!(fs::read(folder.join("README.md"))? == fs::read(root.join("README.md"))?);
        self.key("ctrl-z", cx)?;
        self.ready(cx).await?;
        self.expect("撤销解压", cx, |v| {
            !folder.exists() && archive.exists() && v.can_redo
        })?;
        self.key("ctrl-y", cx)?;
        self.ready(cx).await?;
        self.expect("重做解压", cx, |_| folder.join("README.md").exists())?;
        for _ in 0..2 {
            self.key("ctrl-z", cx)?;
            self.ready(cx).await?;
        }
        self.expect("撤销压缩保留原件", cx, |v| {
            !folder.exists()
                && !archive.exists()
                && root.join("README.md").is_file()
                && v.pane().listing.visible.len() == 11
        })
    }

    async fn operations(&self, cx: &mut AsyncApp) -> Result<()> {
        let new = self.root.join("独立测试 & $");
        let renamed = self.root.join("重命名 [2]");
        self.key("ctrl-shift-n", cx)?;
        self.write(|v| &v.form, "../禁止", cx)?;
        self.key("enter", cx)?;
        self.expect("拒绝越界名称", cx, |v| v.form_error.is_some())?;
        self.write(|v| &v.form, "独立测试 & $", cx)?;
        self.frame("18-create", cx).await?;
        self.click("form-actions", 1, cx)?;
        self.ready(cx).await?;
        self.expect("创建目录并选中", cx, |v| {
            new.is_dir()
                && v.pane()
                    .listing
                    .current()
                    .is_some_and(|entry| entry.path == ws::qualified(&new))
        })?;
        self.key("f2", cx)?;
        self.write(|v| &v.form, "重命名 [2]", cx)?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.expect("重命名", cx, |v| {
            !new.exists()
                && renamed.is_dir()
                && v.pane()
                    .listing
                    .current()
                    .is_some_and(|entry| entry.path == ws::qualified(&renamed))
        })?;
        self.key("shift-delete", cx)?;
        self.frame("19-confirm", cx).await?;
        self.expect("等待永久删除确认", cx, |v| {
            v.confirm.active() && renamed.is_dir()
        })?;
        self.key("escape", cx)?;
        self.expect("取消保留", cx, |v| {
            !v.confirm.active() && renamed.is_dir()
        })?;
        self.key("delete", cx)?;
        self.key("right", cx)?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.expect("回收", cx, |v| !renamed.exists() && v.can_undo)?;
        self.key("ctrl-z", cx)?;
        self.ready(cx).await?;
        self.expect("撤销", cx, |v| renamed.is_dir() && v.can_redo)?;
        self.key("ctrl-y", cx)?;
        self.ready(cx).await?;
        self.expect("重做", cx, |v| !renamed.exists() && v.can_undo)?;
        self.key("ctrl-z", cx)?;
        self.ready(cx).await?;
        self.expect("再撤销", cx, |_| renamed.is_dir())?;
        self.key("ctrl-y", cx)?;
        self.ready(cx).await?;
        self.expect("重做回收", cx, |_| !renamed.exists())?;
        self.click("side-actions", 0, cx)?;
        self.frame("35-recovery", cx).await?;
        self.expect("按原位置定位回收条目", cx, |v| {
            matches!(v.page, Page::Recovery)
                && v.recovery
                    .recoverable
                    .first()
                    .is_some_and(|e| e.path == ws::qualified(&renamed))
        })?;
        self.click("recovery-list", 0, cx)?;
        self.expect("还原确认", cx, |v| v.confirm.active())?;
        self.key("escape", cx)?;
        self.expect("取消仍保留记录", cx, |v| {
            !v.confirm.active() && !renamed.exists()
        })?;
        self.key("escape", cx)?;
        self.key("ctrl-shift-r", cx)?;
        self.ready(cx).await?;
        self.key("f5", cx)?;
        self.ready(cx).await?;
        self.key("enter", cx)?;
        self.key("right", cx)?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.expect("还原并选中", cx, |v| {
            renamed.is_dir()
                && matches!(v.page, Page::None)
                && v.pane()
                    .listing
                    .current()
                    .is_some_and(|e| e.path == ws::qualified(&renamed))
        })?;
        self.key("ctrl-j", cx)?;
        self.frame("20-tasks", cx).await?;
        self.key("escape", cx)?;
        self.key("ctrl-d", cx)?;
        for _ in 0..50 {
            if cx.update(|cx| self.view.read(cx).starred()) {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_millis(30))
                .await;
        }
        self.expect("收藏", cx, |v| v.starred())?;
        self.key("ctrl-t", cx)?;
        self.ready(cx).await?;
        self.expect("新标签", cx, |v| v.tabs.len() == 3 && v.active == 2)?;
        self.key("ctrl-w", cx)?;
        self.ready(cx).await?;
        self.expect("关闭标签", cx, |v| v.tabs.len() == 2 && v.active == 1)?;
        self.key("ctrl-tab", cx)?;
        self.ready(cx).await?;
        self.key("home", cx)?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.expect("进入目录", cx, |v| v.path().ends_with("/01 现场记录"))?;
        self.key("alt-left", cx)?;
        self.ready(cx).await?;
        self.expect("回退", cx, |v| v.path() == ws::qualified(&self.root))?;
        self.key("alt-right", cx)?;
        self.ready(cx).await?;
        self.expect("前进", cx, |v| v.path().ends_with("/01 现场记录"))?;
        self.key("alt-up", cx)?;
        self.ready(cx).await?;
        self.expect("上级选中原目录", cx, |v| {
            v.pane()
                .listing
                .current()
                .is_some_and(|e| e.name == "01 现场记录")
        })?;
        self.key("ctrl-l", cx)?;
        self.write(|v| &v.address, "env::/", cx)?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.expect("虚拟盘", cx, |v| {
            v.path() == "env::/" && !v.allowed(Cmd::NewFile) && !v.pane().listing.visible.is_empty()
        })?;
        self.key("alt-left", cx)?;
        self.ready(cx).await?;
        self.expect("虚拟盘后退", cx, |v| {
            v.path() == ws::qualified(&self.root)
        })?;
        self.transfers(cx).await
    }
    async fn transfers(&self, cx: &mut AsyncApp) -> Result<()> {
        self.key("ctrl-f", cx)?;
        self.write(|v| &v.query, "README", cx)?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.key("ctrl-c", cx)?;
        self.key("ctrl-f", cx)?;
        self.key("escape", cx)?;
        self.key("f6", cx)?;
        self.ready(cx).await?;
        self.key("ctrl-f6", cx)?;
        self.key("home", cx)?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.expect("两个独立位置", cx, |v| {
            v.path().ends_with("01 现场记录")
                && v.tab().left.route.path == ws::qualified(&self.root)
        })?;
        self.key("ctrl-v", cx)?;
        self.frame("21-copy", cx).await?;
        let copied = self.root.join("01 现场记录/README.md");
        self.expect("跨栏复制", cx, |_| copied.is_file())?;
        self.key("ctrl-v", cx)?;
        self.ready(cx).await?;
        self.expect("冲突不覆盖", cx, |v| {
            v.jobs.front().is_some_and(|job| job.error)
        })?;
        self.key("escape", cx)?;
        self.key("ctrl-x", cx)?;
        self.key("alt-up", cx)?;
        self.ready(cx).await?;
        self.key("home", cx)?;
        self.key("down", cx)?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        self.key("ctrl-v", cx)?;
        self.ready(cx).await?;
        self.expect("等待移动确认", cx, |v| {
            v.confirm.active() && copied.exists()
        })?;
        self.key("right", cx)?;
        self.key("enter", cx)?;
        self.ready(cx).await?;
        let moved = self.root.join("02 数据分析/README.md");
        self.expect("跨栏移动", cx, |_| moved.is_file() && !copied.exists())?;
        self.key("ctrl-z", cx)?;
        self.ready(cx).await?;
        self.expect("移动撤销", cx, |_| copied.is_file() && !moved.exists())?;
        self.key("ctrl-f6", cx)?;
        self.key("f6", cx)?;
        self.ready(cx).await?;
        let source = self.root.parent().unwrap().join("拖放模拟.txt");
        let target = self.root.join("01 现场记录/拖放模拟.txt");
        fs::write(&source, "drop")?;
        let position = self.point("line-1-0", 0, cx)?;
        let enter = |cx: &mut AsyncApp| {
            let paths = ExternalPaths([source.clone()].into_iter().collect());
            capture::file_drop(self.h, FileDropEvent::Entered { position, paths }, cx)?;
            capture::file_drop(self.h, FileDropEvent::Pending { position }, cx)
        };
        enter(cx)?;
        capture::file_drop(self.h, FileDropEvent::Exited, cx)?;
        self.ready(cx).await?;
        self.expect("取消拖放", cx, |_| !target.exists())?;
        enter(cx)?;
        capture::file_drop(self.h, FileDropEvent::Submit { position }, cx)?;
        self.ready(cx).await?;
        self.expect("外部文件拖入子目录", cx, |_| {
            source.is_file() && target.is_file()
        })?;
        self.key("ctrl-j", cx)?;
        self.frame("22-complete", cx).await?;
        self.control_transfer(cx).await?;
        Ok(())
    }

    async fn control_transfer(&self, cx: &mut AsyncApp) -> Result<()> {
        let base = self.root.parent().unwrap();
        let source = base.join("近海观测数据.csv");
        let destination = base.join("测试目标");
        let output = destination.join("近海观测数据.csv");
        fs::create_dir(&destination)?;
        fs::write(&source, vec![b'V'; 1024 * 256])?;
        for cancel in [true, false] {
            self.change(cx, |v, w, cx| {
                v.transfer(
                    vec![ws::qualified(&source)],
                    ws::qualified(&destination),
                    false,
                    None,
                    w,
                    cx,
                );
                v.dispatch(Cmd::Pause, w, cx);
                v.dispatch(Cmd::Tasks, w, cx);
            })?;
            let paused = |v: &Workspace| {
                v.running.as_ref().is_some_and(|job| {
                    job.paused && job.transfer.as_ref().is_some_and(|p| p.paused)
                })
            };
            for _ in 0..200 {
                cx.background_executor()
                    .timer(Duration::from_millis(15))
                    .await;
                if cx.update(|cx| paused(self.view.read(cx))) {
                    break;
                }
            }
            capture::settle(self.h, cx)?;
            self.expect("后台已确认暂停且目标未发布", cx, |v| {
                paused(v) && !output.exists()
            })?;
            if cancel {
                if std::env::var_os("OPENSHELL_VERIFY_FAST").is_none() {
                    capture::save_frame(self.h, self.output.join("31-paused.png"), cx)?;
                }
                println!("frame: 31-paused");
                self.change(cx, |v, w, cx| {
                    v.navigate(ws::Travel::Visit("env::/".into()), w, cx);
                    v.dispatch(Cmd::StopLoading, w, cx);
                    v.dispatch(Cmd::Tasks, w, cx);
                })?;
                self.expect("停止加载不能取消传输", cx, |v| {
                    paused(v) && v.allowed(Cmd::Cancel) && v.pane().loading.is_none()
                })?;
                capture::settle(self.h, cx)?;
                self.click("job-controls", 1, cx)?;
                self.ready(cx).await?;
                self.expect("暂停中停止", cx, |v| {
                    !output.exists() && v.jobs.front().is_some_and(|j| j.stopped)
                })?;
            } else {
                self.click("job-controls", 0, cx)?;
                self.ready(cx).await?;
                self.expect("恢复后完成，保留撤销", cx, |v| {
                    v.can_undo && output.is_file() && source.is_file()
                })?;
                ensure!(fs::read(&source)? == fs::read(&output)?);
            }
        }
        Ok(())
    }
}
