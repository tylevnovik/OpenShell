//! 由虚拟列表的可见行驱动。没有等候队列，快速滚动时不会继续解码整页旧路径。
use crate::{app::Workspace, glass::gpui::*, ws};
use std::{collections::HashMap, ops::Range, sync::Arc};
use ws::local::Cancel;

const MAX_RUNNING: usize = 2;
const CAPACITY: usize = 160;
const PER_PANE: usize = 72;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Version(Option<i64>, u32, u64);

impl From<&ws::Entry> for Version {
    fn from(entry: &ws::Entry) -> Self {
        Self(entry.modified, entry.modified_nanos, entry.size)
    }
}

struct Tile {
    version: Version,
    used: u64,
    image: Option<Arc<RenderImage>>,
}

#[derive(Default)]
pub struct Thumbnails {
    clock: u64,
    tiles: HashMap<String, Tile>,
    active: HashMap<String, Cancel>,
}

impl Thumbnails {
    pub fn image(&self, item: &ws::Entry) -> Option<Arc<RenderImage>> {
        self.tiles
            .get(&item.path)
            .filter(|tile| tile.version == Version::from(item))
            .and_then(|tile| tile.image.clone())
    }

    #[cfg(feature = "capture")]
    pub fn idle(&self) -> bool {
        self.active.is_empty()
    }

    pub fn stop(&self) {
        for task in self.active.values() {
            task.cancel();
        }
    }

    pub fn release(&mut self, cx: &mut App) {
        self.stop();
        for (_, tile) in self.tiles.drain() {
            if let Some(image) = tile.image {
                cx.drop_image(image, None);
            }
        }
    }

    // 不支持或损坏的图片也要记住，免得每帧都重新尝试读取。
    fn store(
        &mut self,
        path: String,
        version: Version,
        image: Option<Arc<RenderImage>>,
    ) -> Option<Arc<RenderImage>> {
        self.clock += 1;
        let old = self.tiles.insert(
            path,
            Tile {
                version,
                image,
                used: self.clock,
            },
        );
        if self.tiles.len() <= CAPACITY {
            return old.and_then(|tile| tile.image);
        }
        let oldest = self
            .tiles
            .iter()
            .min_by_key(|(_, tile)| tile.used)?
            .0
            .clone();
        self.tiles.remove(&oldest)?.image
    }

    fn start(&mut self, item: &ws::Entry, cx: &mut Context<Workspace>) {
        let version = Version::from(item);
        if let Some(tile) = self.tiles.get_mut(&item.path)
            && tile.version == version
        {
            self.clock += 1;
            tile.used = self.clock;
            return;
        }
        if self.active.len() >= MAX_RUNNING || self.active.contains_key(&item.path) {
            return;
        }
        let Some(file) = ws::local(&item.path).map(ToOwned::to_owned) else {
            return;
        };
        let path = item.path.clone();
        let token = Cancel::default();
        self.active.insert(path.clone(), token.clone());
        cx.spawn(async move |view, cx| {
            let image = cx
                .background_executor()
                .spawn(async move {
                    ws::preview::thumbnail(&file, &token)
                        .ok()
                        .map(|frame| Arc::new(RenderImage::new([frame])))
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                let cache = &mut this.thumbnails;
                if cache
                    .active
                    .remove(&path)
                    .is_some_and(|cancel| cancel.check().is_ok())
                    && let Some(old) = cache.store(path, version, image)
                {
                    cx.drop_image(old, None);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Workspace {
    pub fn prepare_tiles(&mut self, id: u64, rows: Range<usize>, cx: &mut Context<Self>) {
        let tab = &self.tabs[self.active];
        let Some(pane) = std::iter::once(&tab.left)
            .chain(&tab.right)
            .find(|p| p.id == id)
        else {
            return;
        };
        if pane.loading.is_some() || !pane.route.grid {
            return;
        }
        // 仅在系统报告为本地固定磁盘时预读。网络盘、ZIP 和用户按需下载的内容需手动预览。
        if !self.drives.iter().any(|drive| {
            drive.space.is_some()
                && pane
                    .route
                    .path
                    .get(..drive.path.len())
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(&drive.path))
        }) {
            return;
        }
        let view = &pane.listing;
        let start = rows.start * pane.columns;
        let end = (rows.end * pane.columns).min(view.visible.len());
        let Some(visible) = view.visible.get(start..end) else {
            return;
        };
        for item in visible
            .iter()
            .map(|i| &view.items[*i])
            .filter(|e| {
                !e.on_demand
                    && e.size <= ws::preview::THUMBNAIL_LIMIT
                    && e.kind() == ws::Kind::Image
                    && ws::preview::supported(e)
            })
            .take(PER_PANE)
        {
            self.thumbnails.start(item, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CAPACITY, Thumbnails, Version};

    #[test]
    fn failed_tiles_are_bounded_and_file_replacement_invalidates_the_version() {
        let mut cache = Thumbnails::default();
        let a = Version(Some(3), 4, 8);
        let b = Version(Some(3), 5, 8);
        for i in 0..CAPACITY {
            cache.store(i.to_string(), a, None);
        }
        cache.store("0".into(), b, None);
        cache.store("new".into(), a, None);
        assert_eq!(cache.tiles.len(), CAPACITY);
        assert!(!cache.tiles.contains_key("1"));
        assert_eq!(cache.tiles["0"].version, b);
        assert_ne!(cache.tiles["0"].version, a);
    }
}
