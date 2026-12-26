use crate::{Order, home_dir, qualified, valid_name};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub enum Travel {
    #[default]
    Reload,
    Visit(String),
    Back,
    Forward,
    Search(String),
    EndSearch,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Route {
    pub path: String,
    pub back: Vec<String>,
    pub forward: Vec<String>,
    pub order: Order,
    pub grid: bool,
    #[serde(skip)]
    pub search: Option<String>,
}

impl Route {
    pub fn new(path: String) -> Self {
        Self {
            path,
            ..Default::default()
        }
    }

    pub fn target(&self, travel: &Travel) -> Option<(String, Option<String>)> {
        let (path, query) = match travel {
            Travel::Reload => (&self.path, self.search.clone()),
            Travel::Visit(p) => (p, None),
            Travel::Back if self.search.is_some() => (&self.path, None),
            Travel::Back => (self.back.last()?, None),
            Travel::Forward => (self.forward.last()?, None),
            Travel::Search(query) => (&self.path, Some(query.clone())),
            Travel::EndSearch => (&self.path, None),
        };
        Some((path.clone(), query))
    }

    // 只有后台读取成功才提交导航，从而使失败或过期结果不改变历史。
    pub fn commit(&mut self, travel: &Travel) {
        let Some((path, search)) = self.target(travel) else {
            return;
        };
        if path != self.path {
            if *travel == Travel::Back {
                self.forward.push(self.path.clone());
                self.back.pop();
            } else {
                if *travel == Travel::Forward {
                    self.forward.pop();
                } else {
                    self.forward.clear();
                }
                self.back.push(self.path.clone());
                if self.back.len() > 100 {
                    self.back.remove(0);
                }
            }
            self.path = path;
        }
        self.search = search;
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TabState {
    pub left: Route,
    pub right: Option<Route>,
    pub right_active: bool,
}

impl TabState {
    pub fn new(path: String) -> Self {
        Self {
            left: Route::new(path),
            ..Self::default()
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub english: bool,
    pub hidden: bool,
    pub inspector: bool,
    pub sidebar: bool,
    pub theme: String,
    pub material: String,
    pub motion: String,
    pub dense: bool,
    pub restore: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            english: false,
            hidden: false,
            inspector: true,
            sidebar: true,
            theme: "system".into(),
            material: "glass".into(),
            motion: "system".into(),
            dense: false,
            restore: true,
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub tabs: Vec<TabState>,
    pub active: usize,
    pub recent: Vec<String>,
    pub preferences: Preferences,
}

fn layout_path(root: &Path, session: &str) -> Result<PathBuf> {
    ensure!(valid_name(session), "无效的会话名称 / Invalid session name");
    Ok(root.join("desktop").join(format!("{session}.json")))
}

/// 锁文件独立于原子替换的 JSON。窗口释放句柄时由系统解锁，异常退出不会遗留锁状态。
pub struct SessionFile {
    path: PathBuf,
    _lock: fs::File,
}

impl SessionFile {
    pub fn claim(root: &Path, session: &str) -> Result<Self> {
        let path = layout_path(root, session)?;
        fs::create_dir_all(root.join("desktop"))?;
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.try_lock()?;
        Ok(Self { path, _lock: lock })
    }

    pub fn save(&self, state: &Snapshot) -> Result<()> {
        state.save(&self.path)
    }
}

impl Snapshot {
    pub fn load(root: &Path, session: &str, explicit: Option<String>) -> Result<(Self, PathBuf)> {
        let file = layout_path(root, session)?;
        let mut saved = if file.try_exists()? {
            serde_json::from_slice::<Self>(&fs::read(&file)?)?
        } else {
            let legacy = root.join("sessions").join(format!("{session}.json"));
            fs::read(legacy)
                .ok()
                .and_then(|data| Self::legacy(&data))
                .unwrap_or_default()
        };
        if !saved.preferences.restore {
            saved.tabs.clear();
            saved.active = 0;
        }
        saved.tabs.retain(|t| !t.left.path.is_empty());
        if let Some(path) = explicit {
            let found = saved.tabs.iter_mut().enumerate().find(|(_, tab)| {
                tab.left.path == path || tab.right.as_ref().is_some_and(|r| r.path == path)
            });
            if let Some((index, tab)) = found {
                tab.right_active = tab.left.path != path;
                saved.active = index;
            } else {
                saved.active = saved.tabs.len();
                saved.tabs.push(TabState::new(path));
            }
        }
        if saved.tabs.is_empty() {
            saved.tabs.push(TabState::new(qualified(&home_dir())));
        }
        saved.active = saved.active.min(saved.tabs.len() - 1);
        Ok((saved, file))
    }

    fn legacy(data: &[u8]) -> Option<Self> {
        use serde_json::Value;
        let root: Value = serde_json::from_slice(data).ok()?;
        let state = root.get("state")?;
        let route = |pane: &Value| {
            let path = &pane["currentLocation"];
            let inner = path["internalPath"].as_str()?;
            Some(Route::new(format!(
                "{}::{inner}",
                path["provider"].as_str().unwrap_or("fs")
            )))
        };
        let tabs = state["tabs"]
            .as_array()?
            .iter()
            .filter_map(|tab| {
                Some(TabState {
                    left: route(&tab["leftPane"])?,
                    right: tab["isSplitView"]
                        .as_bool()
                        .unwrap_or(false)
                        .then(|| route(&tab["rightPane"]))
                        .flatten(),
                    right_active: false,
                })
            })
            .collect();
        Some(Self {
            tabs,
            active: state["activeTabIndex"].as_u64().unwrap_or(0) as usize,
            ..Default::default()
        })
    }

    pub fn save(&self, file: &Path) -> Result<()> {
        let dir = file
            .parent()
            .ok_or_else(|| anyhow::anyhow!("Missing parent directory"))?;
        fs::create_dir_all(dir)?;
        let mut tmp = NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut tmp, self)?;
        tmp.flush()?;
        tmp.persist(file)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_commits_only_after_read_and_search_does_not_steal_back() {
        let mut r = Route::new("A".into());
        let _ = r.target(&Travel::Visit("missing".into()));
        assert_eq!(r.path, "A");
        r.commit(&Travel::Visit("B".into()));
        r.commit(&Travel::Search("x".into()));
        r.commit(&Travel::Back);
        assert_eq!(r.path, "B");
        assert!(r.search.is_none());
        r.commit(&Travel::Back);
        assert_eq!(r.path, "A");
        r.commit(&Travel::Forward);
        assert_eq!(r.path, "B");
        r.commit(&Travel::Back);
        r.commit(&Travel::Visit("C".into()));
        assert!(r.forward.is_empty());
    }
    #[test]
    fn one_layout_writer_per_session_even_after_atomic_replace() {
        let root = tempfile::tempdir().unwrap();
        assert!(SessionFile::claim(root.path(), "../outside").is_err());
        let first = SessionFile::claim(root.path(), "design").unwrap();
        assert!(SessionFile::claim(root.path(), "design").is_err());
        first.save(&Snapshot::default()).unwrap();
        assert!(SessionFile::claim(root.path(), "design").is_err());
        let other = SessionFile::claim(root.path(), "test").unwrap();
        drop(first);
        let next = SessionFile::claim(root.path(), "design").unwrap();
        assert_ne!(next.path, other.path);
    }

    #[test]
    fn explicit_paths_keep_other_tabs_and_reuse_a_split_pane() {
        let root = tempfile::tempdir().unwrap();
        let mut saved = Snapshot::default();
        let mut tab = TabState::new("fs::C:/A".into());
        tab.right = Some(Route::new("fs::C:/B".into()));
        saved.tabs.push(tab);
        saved.tabs.push(TabState::new("fs::C:/C".into()));
        saved.active = 1;
        saved.save(&root.path().join("desktop/test.json")).unwrap();

        let load = |path: &str| {
            Snapshot::load(root.path(), "test", Some(path.into()))
                .unwrap()
                .0
        };
        let existing = load("fs::C:/B");
        assert_eq!(existing.tabs.len(), 2);
        assert_eq!(existing.active, 0);
        assert!(existing.tabs[0].right_active);
        let extra = load("fs::C:/D");
        assert_eq!(extra.tabs.len(), 3);
        assert_eq!(extra.active, 2);
        assert_eq!(extra.tabs[2].left.path, "fs::C:/D");
    }

    #[test]
    fn migrate_without_modifying_original_and_restore_active_split() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("sessions");
        fs::create_dir_all(&dir).unwrap();
        let original = r#"{"state":{"activeTabIndex":0,"tabs":[{"leftPane":{"currentLocation":{"provider":"fs","internalPath":"C:/work"}},"isSplitView":true,"rightPane":{"currentLocation":{"provider":"reg","internalPath":"HKCU"}}}]}}"#;
        fs::write(dir.join("default.json"), original).unwrap();
        let (mut snapshot, path) = Snapshot::load(root.path(), "default", None).unwrap();
        assert_eq!(snapshot.tabs[0].right.as_ref().unwrap().path, "reg::HKCU");
        snapshot.tabs[0].right_active = true;
        snapshot.preferences.english = true;
        snapshot.save(&path).unwrap();
        let (snapshot, _) = Snapshot::load(root.path(), "default", None).unwrap();
        assert!(snapshot.tabs[0].right_active && snapshot.preferences.english);
        assert_eq!(
            fs::read_to_string(dir.join("default.json")).unwrap(),
            original
        );
        assert!(Snapshot::load(root.path(), "../../not-here", None).is_err());
    }
}
