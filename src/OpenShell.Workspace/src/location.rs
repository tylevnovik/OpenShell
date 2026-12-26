use anyhow::{Result, bail};
use std::path::{Path, PathBuf};

pub fn qualified(path: &Path) -> String {
    format!("fs::{}", path.to_string_lossy().replace('\\', "/"))
}

pub fn local(path: &str) -> Option<&Path> {
    path.strip_prefix("fs::").map(Path::new)
}

pub fn display(path: &str) -> String {
    match local(path) {
        Some(p) if cfg!(windows) => p.to_string_lossy().replace('/', "\\"),
        Some(p) => p.to_string_lossy().into_owned(),
        None => path.to_owned(),
    }
}

pub fn provider(path: &str) -> &str {
    path.split_once("::").map_or("fs", |(provider, _)| provider)
}

pub fn label(path: &str) -> String {
    let (scheme, part) = path.split_once("::").unwrap_or(("fs", path));
    let last = part
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default();
    if !last.is_empty() {
        last.to_string()
    } else if scheme == "fs" {
        "/".into()
    } else {
        format!("{scheme}::")
    }
}

pub fn home_dir() -> PathBuf {
    std::env::home_dir()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| ".".into())
}

pub fn storage_dir() -> PathBuf {
    std::env::var_os("OPENSHELL_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".openshell"))
}

pub fn resolve(input: &str, base: &str) -> Result<String> {
    let value = input.trim().trim_matches('"').replace('\\', "/");
    if value.is_empty() {
        bail!("请输入路径 / Enter a path");
    }
    if value == "~" {
        return Ok(qualified(&home_dir()));
    }
    if let Some(tail) = value.strip_prefix("~/") {
        return Ok(qualified(&home_dir().join(tail)));
    }
    if let Some((scheme, rest)) = value.split_once("::") {
        let scheme = scheme.to_lowercase();
        if scheme != "fs" {
            return Ok(format!(
                "{scheme}::{}",
                if rest.is_empty() { "/" } else { rest }
            ));
        }
    }
    let raw = if value
        .get(..4)
        .is_some_and(|p| p.eq_ignore_ascii_case("fs::"))
    {
        &value[4..]
    } else {
        &value
    };
    if raw.is_empty() {
        bail!("请输入完整路径 / Incomplete path");
    }
    let mut path = PathBuf::from(raw);
    if cfg!(windows) && raw.len() == 2 && raw.ends_with(':') {
        path.push("/");
    }
    if !path.is_absolute() {
        if let Some(folder) = local(base) {
            path = folder.join(path);
        } else {
            let mut at = base.to_owned();
            for part in raw.split('/') {
                match part {
                    "." | "" => (),
                    ".." => at = parent(&at).unwrap_or(at),
                    name => at = join(&at, name),
                }
            }
            return Ok(at);
        }
    }
    // 只清理词法路径，网络驱动器的存在性由后台读取确认。
    let mut clean = PathBuf::new();
    for component in path.components() {
        if component == std::path::Component::ParentDir {
            clean.pop();
        } else {
            clean.push(component);
        }
    }
    if !clean.is_absolute() {
        bail!("需要绝对路径 / Expected an absolute path");
    }
    Ok(qualified(&clean))
}

/// 磁盘检查放到后台线程。文件地址只在所在目录中定位，不调用系统文件关联。
pub fn destination(path: String) -> (String, Option<String>) {
    if let Some(file) = local(&path)
        && file.is_file()
    {
        if file
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
        {
            return (path.replacen("fs::", "zip::", 1), None);
        }
        if let Some(folder) = file.parent() {
            return (qualified(folder), Some(path));
        }
    }
    (path, None)
}

pub fn parent(path: &str) -> Option<String> {
    if let Some(p) = local(path) {
        return p.parent().map(qualified);
    }
    let (scheme, part) = path.split_once("::")?;
    let part = part.trim_end_matches('/');
    if scheme == "zip" && part.to_ascii_lowercase().ends_with(".zip") {
        return Path::new(part).parent().map(qualified);
    }
    if part.is_empty() {
        return None;
    }
    if let Some((prefix, _)) = part.rsplit_once('/') {
        return Some(format!(
            "{scheme}::{}",
            if prefix.is_empty() { "/" } else { prefix }
        ));
    }
    if matches!(scheme, "reg" | "sftp") {
        return None;
    }
    Some(format!("{scheme}::/"))
}

pub fn join(path: &str, name: &str) -> String {
    format!("{}/{name}", path.trim_end_matches('/'))
}

pub fn breadcrumbs(path: &str) -> Vec<(String, String)> {
    let mut at = Some(path.to_owned());
    let mut result = vec![];
    while let Some(path) = at {
        let title = if path.starts_with("zip::") && path.to_ascii_lowercase().ends_with(".zip") {
            format!("{} · ZIP", label(&path))
        } else {
            label(&path)
        };
        at = parent(&path);
        result.push((title, path));
        if result.len() >= 128 {
            break;
        }
    }
    result.reverse();
    result
}

pub fn valid_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !name.trim().is_empty()
        && !name.ends_with([' ', '.'])
        && !name
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
        && !matches!(
            stem.as_str(),
            "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
        )
        && !(stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|ch: char| ch.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_ancestors_leave_at_the_archive() {
        let root = std::env::temp_dir();
        let zip = format!(
            "zip::{}/a.zip",
            root.to_string_lossy()
                .replace('\\', "/")
                .trim_end_matches('/')
        );
        let inside = format!("{zip}/a/b");
        let path = breadcrumbs(&inside);
        assert_eq!(path.last().unwrap().1, inside);
        assert_eq!(path[path.len() - 3].1, zip);
        assert_eq!(
            parent(&zip),
            Some(qualified(root.as_path()).trim_end_matches('/').to_owned())
        );
    }
    #[test]
    fn file_addresses_only_reveal_while_zip_addresses_enter() {
        let root = tempfile::tempdir().unwrap();
        let base = qualified(root.path());
        let file = root.path().join("sample & $[1].osh");
        let zip = root.path().join("记录.ZIP");
        let dir = root.path().join("data.zip");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(&file, "example").unwrap();
        std::fs::write(&zip, "example").unwrap();
        let target = resolve(&format!("\"{}\"", file.display()), &base).unwrap();
        assert_eq!(destination(target), (base.clone(), Some(qualified(&file))));
        assert_eq!(destination(qualified(&dir)), (qualified(&dir), None));
        let zip = resolve("./记录.ZIP", &base).unwrap();
        assert_eq!(
            destination(zip.clone()),
            (zip.replacen("fs::", "zip::", 1), None)
        );
        let virtual_path = "sftp::example.invalid/my.zip".to_owned();
        assert_eq!(destination(virtual_path.clone()), (virtual_path, None));
    }

    #[test]
    fn one_component_only() {
        for name in ["../a", "a\\b", "NUL", "COM1.txt", "readme. ", "a:b", "."] {
            assert!(!valid_name(name));
        }
        for name in [".env", "中文", "a ' & $[1].txt", "report 2"] {
            assert!(valid_name(name));
        }
        assert_eq!(parent("env::/"), None);
        assert_eq!(parent("reg::HKCU/Software").as_deref(), Some("reg::HKCU"));
        assert_eq!(resolve("..", "sftp::host/work").unwrap(), "sftp::host");
    }
}
