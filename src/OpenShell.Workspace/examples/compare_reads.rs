//! 可复现的本地读通路对照。命令行必须显式给出同一构建的 openshell-cli。
use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures_lite::future::block_on;
use openshell_workspace::{
    Client, Entry, Kind, Listing, Order,
    local::{self, Cancel},
    preview, qualified,
};
use serde_json::json;
use std::{
    fs,
    hint::black_box,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const N: usize = 11;

fn compare<T: PartialEq + std::fmt::Debug>(
    name: &str,
    mut bridge: impl FnMut() -> Result<T>,
    mut rust: impl FnMut() -> Result<T>,
) -> Result<()> {
    // 先验证相同结果，再交替调用，降低缓存和频率变化导致的单向偏差。
    let a = bridge()?;
    let b = rust()?;
    let verify = |b: &T, phase: &str| -> Result<()> {
        if a == *b {
            return Ok(());
        }
        // 只打印第一个差异的有限上下文，避免输出整张位图或整个目录。
        let left = format!("{a:?}");
        let right = format!("{b:?}");
        let offset = left
            .chars()
            .zip(right.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let excerpt = |line: &str| {
            line.chars()
                .skip(offset.saturating_sub(180))
                .take(300)
                .collect::<String>()
        };
        anyhow::bail!(
            "Result mismatch in {name} at {offset}\nreference {}\n{phase} {}",
            excerpt(&left),
            excerpt(&right)
        );
    };
    verify(&b, "rust")?;
    let sample = |f: &mut dyn FnMut() -> Result<T>, phase: &str| -> Result<f64> {
        let start = Instant::now();
        let result = black_box(f()?);
        let elapsed = start.elapsed().as_secs_f64() * 1000.;
        verify(&result, phase)?;
        Ok(elapsed)
    };
    let (mut old, mut new) = (vec![], vec![]);
    for i in 0..N {
        if i % 2 == 0 {
            old.push(sample(&mut bridge, "bridge")?);
            new.push(sample(&mut rust, "rust")?);
        } else {
            new.push(sample(&mut rust, "rust")?);
            old.push(sample(&mut bridge, "bridge")?);
        }
    }
    old.sort_by(f64::total_cmp);
    new.sort_by(f64::total_cmp);
    println!(
        "{} bridge_ms={:.3} rust_ms={:.3} speedup={:.2} p90_ms={:.3}/{:.3} equal=true",
        name,
        old[N / 2],
        new[N / 2],
        old[N / 2] / new[N / 2],
        old[9],
        new[9]
    );
    Ok(())
}

// 新目录的时间可能在枚举期间才反映最后一次写入。将时间也作为输入固定，
// 保留纳秒和完整元数据比较。设置时间、生成数据均在计时段外。
fn stamp(n: u64) -> SystemTime {
    UNIX_EPOCH + Duration::new(1_735_689_600 + n, 123_456_700)
}

fn sample_file(path: &Path, content: &[u8], n: u64) -> Result<()> {
    let mut file = fs::File::create_new(path)?;
    file.write_all(content)?;
    file.set_modified(stamp(n))?;
    Ok(())
}

fn stamp_folder(path: &Path, n: u64) -> Result<()> {
    let mut options = fs::File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        options
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    }
    options.open(path)?.set_modified(stamp(n))?;
    Ok(())
}

fn run() -> Result<()> {
    let binary = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .context("Pass the absolute path to openshell-cli")?,
    );
    ensure!(
        binary.is_absolute() && binary.is_file(),
        "Expected absolute path to openshell-cli"
    );
    let temp = tempfile::tempdir()?;
    let dir = temp.path().join("海岸采样");
    fs::create_dir(&dir)?;
    for i in 0..3000 {
        sample_file(
            &dir.join(format!("测点-{i:04}.csv")),
            b"latitude,depth\n31.3,8.2",
            i,
        )?;
    }
    for i in 0..10 {
        let sub = dir.join(format!("站点-{i}"));
        fs::create_dir(&sub)?;
        for j in 0..100 {
            sample_file(
                &sub.join(format!("明细-{j:03}.txt")),
                b"data",
                3000 + i * 100 + j,
            )?;
        }
        stamp_folder(&sub, 4000 + i)?;
    }
    let note = dir.join("journal.md");
    let image = dir.join("coast.png");
    sample_file(&note, "观测录 / OpenShell\n".repeat(850).as_bytes(), 4010)?;
    let pattern = image::RgbaImage::from_fn(1024, 768, |x, y| {
        image::Rgba([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8, 255])
    });
    pattern.save(&image)?;
    fs::File::options()
        .write(true)
        .open(&image)?
        .set_modified(stamp(4011))?;
    let start = Instant::now();
    let client = Client::new(binary, Some(temp.path().join("state")));
    let send = |request| block_on(client.request(request).wait()).map(|reply| reply.data);
    let hello = send(json!({"op":"hello"}))?;
    println!(
        "rows=3012 tree=4012 matches=1000 iterations={N} bridge_hello_ms={:.2} commands={}",
        start.elapsed().as_secs_f64() * 1000.,
        hello.commands.len()
    );
    let cancel = Cancel::default();
    let sorted = |data: Listing| -> Vec<Entry> {
        data.visible
            .iter()
            .map(|&i| data.items[i].clone())
            .collect()
    };
    for (op, query, size) in [("list", None, 3012), ("search", Some("明细"), 1000)] {
        compare(
            op,
            || {
                let data =
                    send(json!({"op":op,"path":qualified(&dir),"hidden":false,"text":query}))?;
                ensure!(
                    data.items.len() == size && !data.truncated,
                    "Incomplete bridge results for {op}"
                );
                Ok(sorted(Listing::from_items(data.items, Order::default())))
            },
            || {
                let scan = local::scan(&dir, query, false, &cancel)?;
                ensure!(
                    !scan.truncated && scan.skipped == 0,
                    "Incomplete Rust results"
                );
                Ok(sorted(scan.sorted(Order::default())))
            },
        )?;
    }
    compare(
        "text",
        || Ok(send(json!({"op":"preview","path":qualified(&note)}))?.text),
        || Ok(preview::read(&note, Kind::Text, (1024, 768), &cancel)?.text),
    )?;
    compare(
        "image",
        || {
            let data = send(json!({"op":"preview","path":qualified(&image)}))?;
            let png = STANDARD.decode(data.png.context("Expected image")?)?;
            Ok(preview::decode(&png, (1024, 768), &cancel)?
                .frame
                .unwrap()
                .into_buffer()
                .into_raw())
        },
        || {
            Ok(preview::read(&image, Kind::Image, (1024, 768), &cancel)?
                .frame
                .unwrap()
                .into_buffer()
                .into_raw())
        },
    )?;
    Ok(())
}
fn main() -> Result<()> {
    run()
}
