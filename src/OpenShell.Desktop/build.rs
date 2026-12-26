use resvg::{tiny_skia, usvg};
use std::{fs, path::PathBuf};

fn render(svg: &str, width: u32, height: u32) -> Vec<u8> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).unwrap();
    let mut pixels = tiny_skia::Pixmap::new(width, height).unwrap();
    let scale = tiny_skia::Transform::from_scale(
        width as f32 / tree.size().width(),
        height as f32 / tree.size().height(),
    );
    resvg::render(&tree, scale, &mut pixels.as_mut());
    pixels.encode_png().unwrap()
}

fn main() {
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=assets/openshell.svg");
    println!("cargo:rerun-if-changed=assets/openshell.rc");
    println!("cargo:rerun-if-changed=assets/tide.svg");
    let light = include_str!("assets/tide.svg");
    let dark = [
        ("d4efee", "14353c"),
        ("edf5f7", "102730"),
        ("dae5f4", "151f32"),
        ("ffe9c9", "163843"),
        ("ffefd4", "1d3843"),
        ("fefaf5", "263648"),
        ("6fcacb", "17515d"),
        ("cbefdf", "173643"),
        ("b3dbea", "203850"),
        ("179aaf", "176b70"),
        ("9cdddb", "114255"),
        ("95badc", "23395b"),
        ("ffffff", "4d999c"),
    ]
    .into_iter()
    .fold(light.to_string(), |s, (a, b)| s.replace(a, b));
    for (name, svg) in [("light", light), ("dark", &dark)] {
        fs::write(out.join(format!("{name}.png")), render(svg, 1440, 900)).unwrap();
    }
    // 在编译期从同一矢量标识生成任务栏、资源管理器和窗口图标。
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = vec![];
    for side in sizes {
        let png = render(include_str!("assets/openshell.svg"), side, side);
        let offset = (6 + 16 * sizes.len() + images.len()) as u32;
        ico.extend_from_slice(&[side as u8, side as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        images.extend(png);
    }
    ico.extend(images);
    fs::write(out.join("openshell.ico"), ico).unwrap();
    // embed-resource 会把 OUT_DIR 传给 RC 的 /I。脚本只写相对文件名，避免受系统代码页影响。
    embed_resource::compile("assets/openshell.rc", embed_resource::NONE)
        .manifest_required()
        .expect("Failed to embed the OpenShell icon");
}
