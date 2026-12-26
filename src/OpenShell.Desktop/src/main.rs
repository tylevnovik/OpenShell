#![cfg_attr(all(windows, not(feature = "capture")), windows_subsystem = "windows")]

mod app;
mod commands;
mod platform;
#[cfg(feature = "capture")]
mod replay;
mod thumbnails;
mod view;

use anyhow::{Context as _, Result, bail};
use app::Workspace;
use glass::{Mode, Motion, Settings, Surface, WindowConfig};
use gpui_liquid_glass as glass;
use openshell_workspace as ws;

const WINDOW: WindowConfig = WindowConfig {
    initial_size: (1240., 784.),
    min_size: (720., 470.),
    custom_titlebar: true,
};

struct Launch {
    state: ws::Snapshot,
    file: Option<ws::SessionFile>,
    client: ws::Client,
    message: Option<String>,
    session: String,
}

fn appearance(p: &ws::Preferences) -> Settings {
    Settings {
        mode: match p.theme.as_str() {
            "light" => Mode::Light,
            "dark" => Mode::Dark,
            _ => Mode::System,
        },
        motion: match p.motion.as_str() {
            "full" => Motion::Full,
            "reduced" => Motion::Reduced,
            _ => Motion::System,
        },
        surface: match p.material.as_str() {
            "solid" => Surface::Solid,
            "mica" => Surface::Mica,
            _ => Surface::Glass,
        },
    }
}

fn launch() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut session = "default".to_owned();
    let mut target = None;
    let mut theme = None;
    let mut english = None;
    let mut solid = false;
    let mut temporary = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            #[cfg(feature = "capture")]
            "--verify" => {
                return replay::run(args.next().context("Missing output directory")?.into());
            }
            "--session" => session = args.next().context("Missing session name")?,
            "--dark" => theme = Some("dark"),
            "--light" => theme = Some("light"),
            "--solid" => solid = true,
            "--english" => english = Some(true),
            "--chinese" => english = Some(false),
            "--temporary" => temporary = true,
            "--help" | "-h" => {
                platform::message(
                    "openshell-gui [PATH] [--session NAME] [--temporary]\n[--dark | --light] [--solid] [--english | --chinese]",
                );
                return Ok(());
            }
            _ if arg.starts_with('-') || target.is_some() => {
                bail!("未知参数 / Unknown argument: {arg}")
            }
            _ => {
                target = Some(ws::resolve(
                    &arg,
                    &ws::qualified(&std::env::current_dir()?),
                )?)
            }
        }
    }
    let root = ws::storage_dir();
    if !ws::valid_name(&session) {
        bail!("无效的会话名称 / Invalid session name");
    }
    let (mut file, mut message) = if temporary {
        (None, None)
    } else {
        match ws::SessionFile::claim(&root, &session) {
            Ok(file) => (Some(file), None),
            Err(e) => (
                None,
                Some(format!(
                    "会话被占用或不可写，本窗口不保存布局 / Temporary window, session locked or read-only: {e}"
                )),
            ),
        }
    };
    let mut state = match ws::Snapshot::load(&root, &session, target.clone()) {
        Ok((state, _)) => state,
        Err(err) => {
            file = None;
            message = Some(format!(
                "会话读取失败，已保留原文件 / Session file preserved: {err}"
            ));
            ws::Snapshot {
                tabs: vec![ws::TabState::new(
                    target
                        .clone()
                        .unwrap_or_else(|| ws::qualified(&ws::home_dir())),
                )],
                ..Default::default()
            }
        }
    };
    // Ctrl+N 创建独立临时窗口。继承外观，不复制全部标签。
    if temporary && let Some(path) = target {
        state.tabs = vec![ws::TabState::new(path)];
        state.active = 0;
    }
    if let Some(theme) = theme {
        state.preferences.theme = theme.into();
    }
    if let Some(english) = english {
        state.preferences.english = english;
    }
    if solid {
        state.preferences.material = "solid".into();
    }
    let settings = appearance(&state.preferences);
    let launch = Launch {
        state,
        file,
        client: ws::Client::installed()?,
        message,
        session,
    };
    glass::run_with_config("OpenShell", settings, WINDOW, move |w, cx| {
        Workspace::new(launch, w, cx)
    });
    Ok(())
}

fn main() {
    if let Err(error) = launch() {
        #[cfg(any(not(windows), feature = "capture"))]
        eprintln!("{error:#}");
        #[cfg(all(windows, not(feature = "capture")))]
        platform::message(&format!("{error:#}"));
        std::process::exit(1);
    }
}
