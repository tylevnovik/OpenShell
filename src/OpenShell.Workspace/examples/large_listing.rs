//! 仅测十万行目录模型的筛选、全选及视图反复请求拖拽路径，不需要创建十万个文件。
use openshell_workspace::{Entry, Listing, Order};
use std::{hint::black_box, time::Instant};

fn measure(name: &str, mut work: impl FnMut()) {
    work();
    let mut values = Vec::new();
    for _ in 0..11 {
        let start = Instant::now();
        work();
        values.push(start.elapsed());
    }
    values.sort();
    println!(
        "{name} median_ms={:.4} p90_ms={:.4}",
        values[5].as_secs_f64() * 1000.,
        values[9].as_secs_f64() * 1000.
    );
}

fn main() {
    let items = (0..100000)
        .map(|i| {
            let n = i * 7919 % 100000;
            let name = format!("观测记录-{n:05}.csv");
            Entry {
                path: format!("fs::C:/工作目录/{name}"),
                name,
                dir: false,
                size: 4096,
                modified: None,
                modified_nanos: 0,
                hidden: false,
                on_demand: false,
            }
        })
        .collect();
    let mut listing = Listing::from_items(items, Order::default());
    assert_eq!(listing.visible.len(), 100000);
    measure("filter+clear", || {
        listing.refilter("录-000".into());
        assert_eq!(listing.visible.len(), 100);
        listing.refilter(String::new());
        assert_eq!(listing.visible.len(), 100000);
    });
    measure("select-all", || {
        listing.clear();
        listing.choose_all(false);
        assert_eq!(listing.selected_bytes, 409_600_000);
    });
    measure("redraw-selection", || {
        let items = listing.drag_paths();
        assert_eq!(black_box(items).len(), 100000);
    });
}
