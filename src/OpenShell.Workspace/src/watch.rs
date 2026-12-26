//! 每个可见本地目录一个系统监听器，队列容量为一，避免批量写入时积累事件。
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::Path;

pub struct Changes {
    _watcher: RecommendedWatcher,
    events: async_channel::Receiver<()>,
}
impl Changes {
    pub fn subscribe(path: &Path) -> anyhow::Result<Self> {
        let (tx, events) = async_channel::bounded(1);
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if !matches!(
                    event,
                    Ok(notify::Event {
                        kind: EventKind::Access(_),
                        ..
                    })
                ) {
                    let _ = tx.try_send(());
                }
            })?;
        watcher.watch(path, RecursiveMode::NonRecursive)?;
        Ok(Self {
            _watcher: watcher,
            events,
        })
    }
    pub async fn next(&self) -> bool {
        self.events.recv().await.is_ok()
    }
    pub fn drain(&self) {
        let _ = self.events.try_recv();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn events_are_bounded_and_observe_external_writes() {
        let temp = tempfile::tempdir().unwrap();
        let changes = Changes::subscribe(temp.path()).unwrap();
        for i in 0..12 {
            std::fs::write(temp.path().join(format!("file-{i}")), b"data").unwrap();
        }
        let start = std::time::Instant::now();
        while changes.events.is_empty() && start.elapsed().as_secs() < 4 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(changes.events.len(), 1);
    }
}
