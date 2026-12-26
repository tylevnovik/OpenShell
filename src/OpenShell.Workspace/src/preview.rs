//! 本地预览使用有上限的流。只解码第一帧，直接交付 BGRA 像素，不再往返编码 PNG。
use crate::{Entry, Kind, local::Cancel};
use anyhow::{Result, bail, ensure};
use image::{DynamicImage, Frame, GenericImageView, ImageDecoder, ImageReader, Limits};
use std::{
    fs::File,
    io::{BufReader, Cursor, Read},
    path::Path,
};

const TEXT_LIMIT: usize = 128 * 1024;
const LINE_LIMIT: usize = 1000;
const IMAGE_LIMIT: u64 = 64 * 1024 * 1024;
const PIXEL_LIMIT: u64 = 32 * 1024 * 1024;

#[derive(Default)]
pub struct Preview {
    pub text: String,
    pub frame: Option<Frame>,
    pub truncated: bool,
}

pub fn supported(item: &Entry) -> bool {
    match item.kind() {
        Kind::Code | Kind::Text => !item.extension().eq_ignore_ascii_case("rtf"),
        Kind::Data => matches!(
            item.extension().to_ascii_lowercase().as_str(),
            "json" | "yml" | "yaml" | "toml" | "xml" | "csv" | "tsv"
        ),
        Kind::Image => matches!(
            item.extension().to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico"
        ),
        Kind::Other => {
            matches!(
                item.extension().to_ascii_lowercase().as_str(),
                "ini"
                    | "cfg"
                    | "conf"
                    | "properties"
                    | "markdown"
                    | "tsx"
                    | "hpp"
                    | "cc"
                    | "scss"
                    | "less"
                    | "dockerfile"
                    | "gitignore"
                    | "lock"
            ) || matches!(
                item.name.to_ascii_lowercase().as_str(),
                "license" | "readme" | "dockerfile" | "makefile"
            )
        }
        _ => false,
    }
}

pub fn read(path: &Path, kind: Kind, max: (u32, u32), cancel: &Cancel) -> Result<Preview> {
    cancel.check()?;
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file(), "不支持预览该类型 / Not a regular file");
    if kind == Kind::Image {
        return read_image(&mut file, meta.len(), max, IMAGE_LIMIT, PIXEL_LIMIT, cancel);
    }
    text(BufReader::new(file), cancel)
}

pub const THUMBNAIL_LIMIT: u64 = 16 * 1024 * 1024;

// 缩略图属于自动读取，先检查目标的实时属性，不主动下载离线文件或跟随链接。
pub fn thumbnail(path: &Path, cancel: &Cancel) -> Result<Frame> {
    cancel.check()?;
    let meta = std::fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file() && !crate::local::offline_or_link(&meta),
        "不可自动读取 / Not local"
    );
    let mut source = File::open(path)?;
    let preview = read_image(
        &mut source,
        meta.len(),
        (192, 128),
        THUMBNAIL_LIMIT,
        16 * 1024 * 1024,
        cancel,
    )?;
    preview
        .frame
        .ok_or_else(|| anyhow::anyhow!("无图像 / No frame"))
}

fn read_image(
    file: &mut File,
    size: u64,
    max: (u32, u32),
    limit: u64,
    pixels: u64,
    cancel: &Cancel,
) -> Result<Preview> {
    ensure!(size <= limit, "图片过大 / Image too large");
    let mut bytes = Vec::with_capacity(size.min(4 * 1024 * 1024) as usize);
    let mut buffer = [0; 65536];
    loop {
        cancel.check()?;
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        ensure!(
            bytes.len() + n <= limit as usize,
            "图片过大 / Image too large"
        );
        bytes.extend_from_slice(&buffer[..n]);
    }
    decode_bounded(&bytes, max, pixels, cancel)
}

fn text(mut source: impl Read, cancel: &Cancel) -> Result<Preview> {
    let mut bytes = Vec::with_capacity(8192);
    let mut chunk = [0u8; 8192];
    let mut lines = 0;
    while bytes.len() <= TEXT_LIMIT && lines <= LINE_LIMIT {
        cancel.check()?;
        let limit = chunk.len().min(TEXT_LIMIT + 1 - bytes.len());
        let n = source.read(&mut chunk[..limit])?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..n]);
        // UTF-16 字符里的 0x0A 可能只是高位或低位，必须在解码后按整行统计。
        if !bytes.starts_with(&[0xff, 0xfe]) && !bytes.starts_with(&[0xfe, 0xff]) {
            lines += chunk[..n].iter().filter(|&&b| b == b'\n').count();
        }
    }
    let mut truncated = bytes.len() > TEXT_LIMIT;
    bytes.truncate(TEXT_LIMIT);
    let content = if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let le = bytes[0] == 0xff;
        let mut words = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&word| {
                if le {
                    u16::from_le_bytes(word)
                } else {
                    u16::from_be_bytes(word)
                }
            })
            .collect::<Vec<_>>();
        if truncated && words.last().is_some_and(|u| (0xd800..=0xdbff).contains(u)) {
            words.pop();
        }
        String::from_utf16_lossy(&words)
    } else {
        let data = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
        if data.contains(&0) {
            bail!("二进制文件 / Binary file");
        }
        match std::str::from_utf8(data) {
            Ok(body) => body.to_owned(),
            Err(error) if truncated && error.error_len().is_none() => {
                std::str::from_utf8(&data[..error.valid_up_to()])?.to_owned()
            }
            Err(_) => String::from_utf8_lossy(data).into_owned(),
        }
    };
    let mut value = String::with_capacity(content.len());
    for (index, line) in content.lines().enumerate() {
        if index >= LINE_LIMIT {
            truncated = true;
            break;
        }
        if index > 0 {
            value.push('\n');
        }
        value.push_str(line);
    }
    Ok(Preview {
        text: value,
        truncated,
        frame: None,
    })
}

pub fn decode(bytes: &[u8], max: (u32, u32), cancel: &Cancel) -> Result<Preview> {
    decode_bounded(bytes, max, PIXEL_LIMIT, cancel)
}

fn decode_bounded(bytes: &[u8], max: (u32, u32), pixels: u64, cancel: &Cancel) -> Result<Preview> {
    cancel.check()?;
    ensure!(
        bytes.len() <= IMAGE_LIMIT as usize,
        "图片过大 / Image too large"
    );
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    ensure!(
        matches!(
            reader.format(),
            Some(
                image::ImageFormat::Png
                    | image::ImageFormat::Jpeg
                    | image::ImageFormat::Gif
                    | image::ImageFormat::WebP
                    | image::ImageFormat::Bmp
                    | image::ImageFormat::Ico
            )
        ),
        "不支持的图片格式 / Unsupported image"
    );
    let mut limits = Limits::default();
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    limits.max_alloc = Some(pixels * 4);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    ensure!(
        width > 0
            && height > 0
            && u64::from(width) * u64::from(height) <= pixels
            && decoder.total_bytes() <= pixels * 4,
        "图片的像素数超出预览上限 / Pixel limit exceeded"
    );
    let angle = decoder.orientation()?;
    let mut decoded = DynamicImage::from_decoder(decoder)?;
    cancel.check()?;
    decoded.apply_orientation(angle);
    let (width, height) = decoded.dimensions();
    let sized = if width > max.0 || height > max.1 {
        decoded.thumbnail(max.0.max(1), max.1.max(1))
    } else {
        decoded
    };
    cancel.check()?;
    let mut pixels = sized.into_rgba8();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(Preview {
        text: format!("{width} × {height}"),
        frame: Some(Frame::new(pixels)),
        truncated: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_even_for_a_single_long_line_and_bom() {
        let cancel = Cancel::default();
        let mut source = std::io::repeat(b'x');
        let preview = text(&mut source, &cancel).unwrap();
        assert_eq!(preview.text.len(), TEXT_LIMIT);
        assert!(preview.truncated);
        let mut data = vec![0xff, 0xfe];
        data.extend("珊瑚\r\n日记".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(text(&data[..], &cancel).unwrap().text, "珊瑚\n日记");
        assert!(text(&b"binary\0text"[..], &cancel).is_err());
        let preview = text("a\n".repeat(1010).as_bytes(), &cancel).unwrap();
        assert!(preview.truncated);
        assert_eq!(preview.text.lines().count(), 1000);
        cancel.cancel();
        assert!(text(&b"a"[..], &cancel).is_err());
    }
    #[test]
    fn newline_bytes_in_a_utf16_code_unit_are_not_line_breaks() {
        let cancel = Cancel::default();
        let mut input = vec![0xfe, 0xff];
        let body = "上".repeat(4600);
        input.extend(body.encode_utf16().flat_map(u16::to_be_bytes));
        let decoded = text(input.as_slice(), &cancel).unwrap();
        assert_eq!(decoded.text.len(), body.len());
        assert!(!decoded.truncated);
        let body = "海".repeat(TEXT_LIMIT);
        let decoded = text(body.as_bytes(), &cancel).unwrap();
        assert!(!decoded.text.contains('\u{fffd}'));
        assert!(decoded.truncated);
    }
    #[test]
    fn grid_thumbnails_are_bounded_and_skip_links() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("coast.png");
        let bitmap = image::RgbaImage::from_pixel(640, 360, image::Rgba([10, 20, 90, 255]));
        bitmap.save(&path).unwrap();
        let cancel = Cancel::default();
        let pixels = thumbnail(&path, &cancel).unwrap().into_buffer();
        assert_eq!(pixels.dimensions(), (192, 108));
        assert_eq!(pixels.get_pixel(8, 8).0, [90, 20, 10, 255]);
        let shortcut = root.path().join("link.png");
        #[cfg(windows)]
        let result = std::os::windows::fs::symlink_file(&path, &shortcut);
        #[cfg(unix)]
        let result = std::os::unix::fs::symlink(&path, &shortcut);
        if result.is_ok() {
            assert!(thumbnail(&shortcut, &cancel).is_err());
        }
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(16 * 1024 * 1024 + 1)
            .unwrap();
        assert!(thumbnail(&path, &cancel).is_err());
        cancel.cancel();
        assert!(thumbnail(&path, &cancel).is_err());
    }

    #[test]
    fn image_is_scaled_and_swizzled_for_gpu() {
        let bitmap = image::RgbaImage::from_pixel(30, 20, image::Rgba([90, 20, 10, 255]));
        let mut png = Cursor::new(vec![]);
        bitmap.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let result = decode(&png.into_inner(), (15, 15), &Cancel::default()).unwrap();
        let pixels = result.frame.unwrap().into_buffer();
        assert_eq!(pixels.dimensions(), (15, 10));
        assert_eq!(pixels.get_pixel(3, 3).0, [10, 20, 90, 255]);
        assert!(decode(b"bad", (10, 10), &Cancel::default()).is_err());
    }
}
