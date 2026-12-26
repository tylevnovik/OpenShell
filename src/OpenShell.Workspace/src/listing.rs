use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    collections::{BTreeSet, HashSet},
    sync::{Arc, OnceLock},
};

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub modified: Option<i64>,
    #[serde(default, rename = "modifiedNanos")]
    pub modified_nanos: u32,
    pub dir: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub on_demand: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Folder,
    Text,
    Code,
    Document,
    Data,
    Image,
    Video,
    Music,
    Archive,
    App,
    Other,
}

impl Entry {
    pub fn extension(&self) -> &str {
        self.name.rsplit_once('.').map_or("", |(_, ext)| ext)
    }
    pub fn kind(&self) -> Kind {
        if self.dir {
            return Kind::Folder;
        }
        match self.extension().to_ascii_lowercase().as_str() {
            "txt" | "md" | "mdx" | "rtf" | "log" => Kind::Text,
            "rs" | "cs" | "vb" | "py" | "c" | "cpp" | "kt" | "java" | "h" | "go" | "swift"
            | "js" | "ts" | "tsx" | "jsx" | "html" | "css" | "vue" | "php" | "osh" | "ps1"
            | "sh" | "bat" | "cmd" | "sql" => Kind::Code,
            "pdf" | "doc" | "docx" | "odt" | "ppt" | "pptx" | "epub" => Kind::Document,
            "json" | "yml" | "yaml" | "toml" | "xml" | "csv" | "tsv" | "xls" | "xlsx" | "db"
            | "sqlite" | "sqlite3" => Kind::Data,
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg" | "ico" | "heic" | "avif" => {
                Kind::Image
            }
            "mp4" | "avi" | "mov" | "mkv" | "webm" | "flv" | "m4v" | "wmv" => Kind::Video,
            "mp3" | "flac" | "wav" | "ogg" | "aac" | "m4a" => Kind::Music,
            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "xz" | "zst" => Kind::Archive,
            "exe" | "lnk" | "msi" | "app" | "apk" => Kind::App,
            _ => Kind::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Field {
    #[default]
    Name,
    Size,
    Changed,
    Type,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    pub field: Field,
    pub reverse: bool,
}

impl Order {
    pub fn toggle(&mut self, field: Field) {
        self.reverse = if self.field == field {
            !self.reverse
        } else {
            matches!(field, Field::Size | Field::Changed)
        };
        self.field = field;
    }
}

#[derive(Clone, Copy, Default)]
pub struct Pick {
    pub toggle: bool,
    pub extend: bool,
}

/// 排序和筛选只改变可见索引。选择绑定底层条目，重新枚举时按完整路径恢复。
#[derive(Default)]
pub struct Listing {
    pub items: Vec<Entry>,
    pub visible: Vec<usize>,
    pub selected: BTreeSet<usize>,
    pub cursor: Option<usize>,
    pub filter: String,
    pub order: Order,
    pub dir_count: usize,
    pub groups: std::collections::BTreeMap<Kind, usize>,
    pub bytes: u64,
    pub selected_bytes: u64,
    pub truncated: bool,
    pub skipped: usize,
    pub selected_dirs: usize,
    keys: Vec<String>,
    kinds: Vec<Kind>,
    sorted: Vec<usize>,
    positions: Vec<usize>,
    drag_paths: OnceLock<Arc<[String]>>,
    anchor: Option<usize>,
}

impl Listing {
    pub fn from_items(items: Vec<Entry>, order: Order) -> Self {
        let keys = items.iter().map(|item| item.name.to_lowercase()).collect();
        let kinds = items.iter().map(Entry::kind).collect();
        let sorted = (0..items.len()).collect();
        let positions = vec![usize::MAX; items.len()];
        let mut result = Self {
            items,
            keys,
            kinds,
            sorted,
            positions,
            order,
            ..Self::default()
        };
        result.rebuild();
        result
    }

    pub fn refilter(&mut self, filter: String) {
        if filter != self.filter {
            self.filter = filter;
            self.filter_sorted();
        }
    }

    pub fn sort(&mut self, field: Field) {
        self.order.toggle(field);
        self.rebuild();
    }

    pub fn rebuild(&mut self) {
        let field = self.order.field;
        self.sorted.sort_unstable_by(|&i, &j| {
            let a = &self.items[i];
            let b = &self.items[j];
            // 两种方向都优先显示文件夹，相同标题以完整路径确定顺序。
            b.dir.cmp(&a.dir).then_with(|| {
                let by_field = match field {
                    Field::Name => Ordering::Equal,
                    Field::Type => self.kinds[i].cmp(&self.kinds[j]),
                    Field::Size => a.size.cmp(&b.size),
                    Field::Changed => a.modified.cmp(&b.modified),
                };
                let cmp = by_field
                    .then_with(|| self.keys[i].cmp(&self.keys[j]))
                    .then_with(|| a.path.cmp(&b.path));
                if self.order.reverse {
                    cmp.reverse()
                } else {
                    cmp
                }
            })
        });
        self.filter_sorted();
    }

    fn filter_sorted(&mut self) {
        // 输入筛选条件只扫描排序后的索引，不为每个按键重新排序。
        let query = self.filter.trim().to_lowercase();
        self.visible.clear();
        self.dir_count = 0;
        self.groups.clear();
        self.bytes = 0;
        self.positions.fill(usize::MAX);
        for &id in &self.sorted {
            if !query.is_empty() && !self.keys[id].contains(&query) {
                continue;
            }
            let item = &self.items[id];
            self.positions[id] = self.visible.len();
            self.visible.push(id);
            self.dir_count += usize::from(item.dir);
            *self.groups.entry(self.kinds[id]).or_default() += 1;
            self.bytes = self.bytes.saturating_add(item.size);
        }
        self.selected.retain(|&id| self.positions[id] != usize::MAX);
        if !self.cursor.is_some_and(|i| self.selected.contains(&i)) {
            self.cursor = self.selected.first().copied();
        }
        if !self.anchor.is_some_and(|i| self.keys[i].contains(&query)) {
            self.anchor = self.cursor;
        }
        self.update_total();
    }

    pub fn restore_selection(&mut self, old: &Self) {
        if old.selected.is_empty() {
            return;
        }
        let paths: HashSet<_> = old.chosen().map(|item| item.path.as_str()).collect();
        let current = old.current().map(|entry| entry.path.as_str());
        for &index in &self.visible {
            let path = self.items[index].path.as_str();
            if paths.contains(path) {
                self.selected.insert(index);
                if Some(path) == current {
                    self.cursor = Some(index);
                }
            }
        }
        self.cursor = self.cursor.or_else(|| self.selected.first().copied());
        self.anchor = self.cursor;
        self.update_total();
    }

    pub fn select_path(&mut self, path: &str) -> bool {
        let index = self.visible.iter().find(|&&i| self.items[i].path == path);
        #[cfg(windows)]
        let index = index.or_else(|| {
            crate::local(path)?;
            self.visible
                .iter()
                .find(|&&i| self.items[i].path.eq_ignore_ascii_case(path))
        });
        if let Some(&index) = index {
            self.pick(index, Pick::default());
            true
        } else {
            false
        }
    }

    pub fn pick(&mut self, id: usize, mode: Pick) {
        if id >= self.items.len() {
            return;
        }
        let anchor = self.anchor;
        let mut range = None;
        if mode.extend
            && let Some(start) = anchor
            && let (Some(a), Some(b)) = (self.index_of(start), self.index_of(id))
        {
            range = Some(a.min(b)..=a.max(b));
        }
        if !mode.toggle {
            self.selected.clear();
        }
        if let Some(range) = range {
            self.selected.extend(self.visible[range].iter().copied());
        } else {
            if !self.selected.insert(id) {
                self.selected.remove(&id);
            }
            self.anchor = Some(id);
        }
        self.cursor = if self.selected.contains(&id) {
            Some(id)
        } else {
            self.selected.first().copied()
        };
        self.update_total();
    }

    pub fn choose_all(&mut self, invert: bool) {
        self.selected = if !invert && self.visible.len() == self.items.len() {
            (0..self.items.len()).collect()
        } else {
            self.visible
                .iter()
                .copied()
                .filter(|i| !invert || !self.selected.contains(i))
                .collect()
        };
        self.cursor = self
            .visible
            .iter()
            .copied()
            .find(|i| self.selected.contains(i));
        self.anchor = self.cursor;
        self.update_total();
    }

    pub fn clear(&mut self) {
        self.selected.clear();
        self.cursor = None;
        self.anchor = None;
        self.update_total();
    }

    pub fn current(&self) -> Option<&Entry> {
        self.cursor.and_then(|i| self.items.get(i))
    }
    pub fn index_of(&self, id: usize) -> Option<usize> {
        self.positions
            .get(id)
            .copied()
            .filter(|&pos| pos != usize::MAX)
    }
    pub fn position(&self) -> Option<usize> {
        self.index_of(self.cursor?)
    }
    pub fn chosen(&self) -> impl Iterator<Item = &Entry> {
        self.selected.iter().map(|&id| &self.items[id])
    }
    pub fn drag_paths(&self) -> Arc<[String]> {
        self.drag_paths
            .get_or_init(|| self.chosen().map(|e| e.path.clone()).collect())
            .clone()
    }
    fn update_total(&mut self) {
        self.drag_paths.take();
        (self.selected_bytes, self.selected_dirs) =
            self.chosen().fold((0u64, 0usize), |(n, dirs), e| {
                (n.saturating_add(e.size), dirs + usize::from(e.dir))
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rows() -> Vec<Entry> {
        ["one/b", "one/a", "two/a", "three/新文件", "one/z"]
            .into_iter()
            .enumerate()
            .map(|(i, path)| Entry {
                path: path.into(),
                name: crate::label(path),
                size: i as u64,
                dir: i == 4,
                modified: None,
                modified_nanos: 0,
                hidden: false,
                on_demand: false,
            })
            .collect()
    }
    #[test]
    fn same_name_different_folders_and_reload() {
        let mut files = Listing::from_items(rows(), Order::default());
        files.pick(2, Pick::default());
        files.sort(Field::Size);
        assert_eq!(files.visible[0], 4);
        assert_eq!(files.current().unwrap().path, "two/a");
        let mut new = Listing::from_items(rows().into_iter().rev().collect(), Order::default());
        new.restore_selection(&files);
        assert_eq!(new.current().unwrap().path, "two/a");
        assert_eq!(new.selected_bytes, 2);
    }
    #[test]
    fn sort_filter_and_drag_use_the_live_selection() {
        let mut files = Listing::from_items(rows(), Order::default());
        files.choose_all(false);
        let all = files.drag_paths();
        assert_eq!(all.len(), 5);
        assert!(Arc::ptr_eq(&all, &files.drag_paths()));
        assert_eq!(files.selected_dirs, 1);
        files.sort(Field::Size);
        let sorted = files.visible.clone();
        files.refilter("a".into());
        assert_eq!(files.drag_paths().len(), 2);
        assert_eq!(files.selected_dirs, 0);
        assert_eq!(files.index_of(4), None);
        files.refilter(String::new());
        assert_eq!(sorted, files.visible);
        assert_eq!(files.index_of(4), Some(0));
        files.clear();
        assert!(files.drag_paths().is_empty());
        assert_eq!(all.len(), 5);
    }

    #[test]
    fn ranges_follow_visible_order_and_never_include_filtered_items() {
        let mut files = Listing::from_items(rows(), Order::default());
        files.pick(1, Pick::default());
        files.pick(
            0,
            Pick {
                extend: true,
                toggle: false,
            },
        );
        assert_eq!(files.selected.len(), 3);
        files.pick(
            2,
            Pick {
                extend: false,
                toggle: true,
            },
        );
        assert_eq!(files.selected.len(), 2);
        files.refilter("a".to_string());
        assert_eq!(files.current().unwrap().path, "one/a");
        files.choose_all(true);
        assert_eq!(files.current().unwrap().path, "two/a");
        files.refilter("文".to_string());
        assert!(files.current().is_none());
        assert_eq!(files.visible, [3]);
        assert_eq!(files.chosen().count(), 0);
    }
}
