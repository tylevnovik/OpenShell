//! 本地文件的只读数据通路。目录条目及名称缓存不经过 JSON 中转。
//! 写入保留在有日志、撤销和冲突策略的操作引擎中。
use crate::{Entry, Listing, Order};
use anyhow::{Result, bail, ensure};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

pub const LIST_LIMIT: usize = 100_000;
pub const SEARCH_LIMIT: usize = 2_000;
const MAX_TEXT_BYTES: usize = 96 * 1024 * 1024;
const MAX_DEPTH: usize = 512;

#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn check(&self) -> Result<()> {
        if self.0.load(Ordering::Acquire) {
            bail!("操作已取消 / Cancelled");
        }
        Ok(())
    }
    pub fn guard(&self) -> Guard {
        Guard(self.clone())
    }
}
pub struct Guard(Cancel);
impl Drop for Guard {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

pub struct Scan {
    pub entries: Vec<Entry>,
    pub skipped: usize,
    pub truncated: bool,
}
impl Scan {
    pub fn sorted(self, order: Order) -> Listing {
        let mut data = Listing::from_items(self.entries, order);
        data.truncated = self.truncated;
        data.skipped = self.skipped;
        data
    }
}

// 用向下取整的 Unix 秒和非负小数部分表示修改时间，包括 1970 年前的资料。
fn timestamp(time: SystemTime) -> (i64, u32) {
    match time.duration_since(UNIX_EPOCH) {
        Ok(d) => (d.as_secs() as i64, d.subsec_nanos()),
        Err(e) => {
            let secs = -(e.duration().as_secs() as i64);
            match e.duration().subsec_nanos() {
                0 => (secs, 0),
                ns => (secs - 1, 1_000_000_000 - ns),
            }
        }
    }
}

#[cfg(windows)]
fn attributes(_: &str, meta: &fs::Metadata) -> (bool, bool, bool, bool) {
    use std::os::windows::fs::MetadataExt;
    let flags = meta.file_attributes();
    // 隐藏/系统、目录、重解析点以及离线/访问时调取内容的文件。
    (
        flags & 0x06 != 0,
        flags & 0x10 != 0,
        flags & 0x400 != 0,
        flags & (0x1000 | 0x40000 | 0x400000) != 0,
    )
}
#[cfg(not(windows))]
fn attributes(name: &str, meta: &fs::Metadata) -> (bool, bool, bool, bool) {
    (
        name.starts_with('.'),
        meta.is_dir(),
        meta.is_symlink(),
        false,
    )
}

pub(crate) fn offline_or_link(meta: &fs::Metadata) -> bool {
    let (_, _, link, offline) = attributes("", meta);
    link || offline
}

pub fn scan(root: &Path, query: Option<&str>, hidden: bool, cancel: &Cancel) -> Result<Scan> {
    scan_revealing(root, query, hidden, None, cancel)
}

pub fn scan_revealing(
    root: &Path,
    query: Option<&str>,
    hidden: bool,
    reveal: Option<&str>,
    cancel: &Cancel,
) -> Result<Scan> {
    let limit = if query.is_some() {
        SEARCH_LIMIT
    } else {
        LIST_LIMIT
    };
    scan_limit(root, query, hidden, limit, reveal, cancel)
}

fn scan_limit(
    root: &Path,
    query: Option<&str>,
    hidden: bool,
    limit: usize,
    reveal: Option<&str>,
    cancel: &Cancel,
) -> Result<Scan> {
    cancel.check()?;
    ensure!(root.is_absolute(), "需要绝对路径 / Expected absolute path");
    let query = query.map(|q| q.trim().to_lowercase());
    let mut work = vec![fs::read_dir(root)?];
    let mut scan = Scan {
        entries: Vec::with_capacity(128),
        skipped: 0,
        truncated: false,
    };
    let mut text_bytes: usize = 0;
    // 迭代深度优先，内存只随目录深度增长。重解析点可以作为结果显示，不递归跨出搜索根。
    while let Some(dir) = work.last_mut() {
        cancel.check()?;
        let Some(next) = dir.next() else {
            work.pop();
            continue;
        };
        let Ok(entry) = next else {
            scan.skipped += 1;
            continue;
        };
        let Ok(name) = entry.file_name().into_string() else {
            scan.skipped += 1;
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            scan.skipped += 1;
            continue;
        };
        let (concealed, is_dir, link, on_demand) = attributes(&name, &meta);
        // 明确粘贴单个隐藏文件时仅展示这个项目，不切换全局隐藏偏好。
        if concealed
            && !hidden
            && !reveal.is_some_and(|target| {
                target == name || cfg!(windows) && target.eq_ignore_ascii_case(&name)
            })
        {
            continue;
        }
        if let Some(query) = query.as_deref() {
            if is_dir && !link && !on_demand {
                if work.len() < MAX_DEPTH {
                    match fs::read_dir(entry.path()) {
                        Ok(children) => work.push(children),
                        Err(_) => scan.skipped += 1,
                    }
                } else {
                    scan.skipped += 1;
                }
            }
            if !name.to_lowercase().contains(query) {
                continue;
            }
        }
        let path = crate::qualified(&entry.path());
        text_bytes = text_bytes.saturating_add(path.len() + name.len());
        if scan.entries.len() == limit || text_bytes > MAX_TEXT_BYTES {
            scan.truncated = true;
            break;
        }
        let modified = meta.modified().ok().map(timestamp);
        scan.entries.push(Entry {
            path,
            name,
            dir: is_dir,
            size: if is_dir { 0 } else { meta.len() },
            modified: modified.map(|(seconds, _)| seconds),
            modified_nanos: modified.map_or(0, |(_, nanos)| nanos),
            hidden: concealed,
            on_demand: on_demand || link,
        });
    }
    cancel.check()?;
    Ok(scan)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timestamp_splits_the_whole_and_fractional_seconds() {
        use std::time::Duration;
        assert_eq!(
            timestamp(UNIX_EPOCH - Duration::from_millis(1250)),
            (-2, 750_000_000)
        );
        assert_eq!(timestamp(UNIX_EPOCH + Duration::from_nanos(100)), (0, 100));
        assert_eq!(timestamp(UNIX_EPOCH - Duration::from_secs(5)), (-5, 0));
    }

    #[test]
    fn local_search_depth_limits_and_equal_names() {
        let root = tempfile::tempdir().unwrap();
        for child in ["a", "b"] {
            fs::create_dir(root.path().join(child)).unwrap();
            fs::write(root.path().join(child).join("计划.XLSX"), "123").unwrap();
        }
        let cancel = Cancel::default();
        let top = scan(root.path(), None, false, &cancel)
            .unwrap()
            .sorted(Order::default());
        assert_eq!(top.dir_count, 2);
        let set = scan(root.path(), Some("划.xls"), false, &cancel).unwrap();
        assert_eq!(set.entries.len(), 2);
        assert_ne!(set.entries[0].path, set.entries[1].path);
        assert_eq!(set.entries[0].size, 3);
        let limited = scan_limit(root.path(), Some("计划"), false, 1, None, &cancel).unwrap();
        assert_eq!(limited.entries.len(), 1);
        assert!(limited.truncated);
        assert!(
            !scan_limit(root.path(), None, false, 2, None, &cancel)
                .unwrap()
                .truncated
        );
        drop(cancel.guard());
        assert!(scan(root.path(), None, false, &cancel).is_err());
    }
    #[test]
    fn negative_epoch_rounds_down() {
        assert_eq!(
            timestamp(UNIX_EPOCH - std::time::Duration::from_millis(250)).0,
            -1
        );
    }
}
