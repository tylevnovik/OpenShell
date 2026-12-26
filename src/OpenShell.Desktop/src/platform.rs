//! 平台边界。剪贴板中的文件使用 Windows 原生格式，绝不把普通文本当作待移动文件。
use crate::ws;
use anyhow::{Result, bail, ensure};
use std::{
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL},
        Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives},
        System::{Com::*, DataExchange::*, Memory::*, Ole::CF_HDROP},
        UI::{Input::KeyboardAndMouse::GetActiveWindow, Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, Interface, PCWSTR, w},
};

pub fn message(text: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("OpenShell"), MB_OK);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Known {
    Home,
    Desktop,
    Downloads,
    Documents,
    Pictures,
    Music,
    Videos,
}
pub struct Place {
    pub kind: Known,
    pub path: String,
}
pub struct Drive {
    pub name: String,
    pub path: String,
    pub space: Option<(u64, u64)>,
}

pub fn locations() -> (Vec<Place>, Vec<Drive>) {
    use Known::*;
    let mut places = vec![Place {
        kind: Home,
        path: ws::qualified(&ws::home_dir()),
    }];
    for (kind, id) in [
        (Desktop, FOLDERID_Desktop),
        (Downloads, FOLDERID_Downloads),
        (Documents, FOLDERID_Documents),
        (Pictures, FOLDERID_Pictures),
        (Music, FOLDERID_Music),
        (Videos, FOLDERID_Videos),
    ] {
        unsafe {
            if let Ok(p) = SHGetKnownFolderPath(&id, KF_FLAG_DONT_VERIFY, None) {
                let s = p.to_string();
                CoTaskMemFree(Some(p.0.cast()));
                if let Ok(path) = s {
                    places.push(Place {
                        kind,
                        path: ws::qualified(Path::new(&path)),
                    });
                }
            }
        }
    }
    let mask = unsafe { GetLogicalDrives() };
    let drives = (0..26)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| {
            let name = format!("{}:", (b'A' + i) as char);
            let path = format!("fs::{name}/");
            let root = HSTRING::from(format!("{name}\\"));
            let (mut total, mut free) = (0, 0);
            // 不在启动时唤醒可移动磁盘和离线的网络共享。
            let space = unsafe {
                if GetDriveTypeW(&root) == 3
                    && GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None).is_ok()
                    && total > 0
                {
                    Some((free, total))
                } else {
                    None
                }
            };
            Drive { name, path, space }
        })
        .collect();
    (places, drives)
}

pub fn open(path: &str, pick_app: bool) -> Result<()> {
    let name = HSTRING::from(ws::display(path));
    unsafe {
        let owner = Some(GetActiveWindow());
        if pick_app {
            SHOpenWithDialog(
                owner,
                &OPENASINFO {
                    pcszFile: PCWSTR(name.as_ptr()),
                    pcszClass: PCWSTR::null(),
                    oaifInFlags: OAIF_EXEC | OAIF_ALLOW_REGISTRATION,
                },
            )?;
        } else {
            let code = ShellExecuteW(owner, None, &name, None, None, SW_SHOWNORMAL).0 as isize;
            ensure!(code > 32, "无法打开文件 / Cannot open file ({code})");
        }
    }
    Ok(())
}

// 先将链接序列化到独立临时文件，再原子地移到目标，保留同名文件。
pub fn shortcut(path: &str, destination: &Path) -> Result<()> {
    let dir = destination
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Invalid link destination"))?;
    let temp = tempfile::Builder::new()
        .suffix(".lnk")
        .tempfile_in(dir)?
        .into_temp_path();
    let name = HSTRING::from(ws::display(path));
    let output = HSTRING::from(temp.as_os_str());
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&name)?;
        if let Some(parent) = ws::parent(path) {
            link.SetWorkingDirectory(&HSTRING::from(ws::display(&parent)))?;
        }
        link.cast::<IPersistFile>()?.Save(&output, true)?;
    }
    temp.persist_noclobber(destination)?;
    Ok(())
}

pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

struct Board;
impl Board {
    fn acquire() -> Result<Self> {
        unsafe {
            OpenClipboard(Some(GetActiveWindow()))?;
        }
        Ok(Self)
    }
}
impl Drop for Board {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

// DROPFILES 的布局在 x64 仍为五个 DWORD。以双 NUL 结尾的 UTF-16 清单紧跟其后。
fn file_payload(paths: &[String]) -> Result<Vec<u8>> {
    let mut data = vec![0u8; 20];
    data[0] = 20;
    data[16] = 1;
    ensure!(!paths.is_empty(), "Empty selection");
    for path in paths {
        let file = PathBuf::from(ws::display(path));
        ensure!(
            ws::local(path).is_some() && file.is_absolute() && !path.contains('\0'),
            "Expected a local path"
        );
        for value in file.as_os_str().encode_wide().chain([0]) {
            data.extend(value.to_le_bytes());
        }
    }
    data.extend([0, 0]);
    Ok(data)
}

struct Block(HGLOBAL);
impl Block {
    fn alloc(data: &[u8]) -> Result<Self> {
        unsafe {
            let memory = Self(GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, data.len())?);
            let ptr = GlobalLock(memory.0).cast::<u8>();
            ensure!(!ptr.is_null(), "Could not lock clipboard memory");
            std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
            let _ = GlobalUnlock(memory.0);
            Ok(memory)
        }
    }
    fn transfer(self, format: u32) -> Result<()> {
        unsafe {
            SetClipboardData(format, Some(HANDLE(self.0.0)))?;
        }
        // SetClipboardData 成功后内存由系统负责释放。
        std::mem::forget(self);
        Ok(())
    }
}
impl Drop for Block {
    fn drop(&mut self) {
        unsafe {
            let _ = GlobalFree(Some(self.0));
        }
    }
}
fn effect_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
}
pub fn put_files(paths: &[String], cut: bool) -> Result<u32> {
    let files = Block::alloc(&file_payload(paths)?)?;
    let effect = Block::alloc(&(if cut { 2u32 } else { 1u32 }).to_le_bytes())?;
    let fmt = effect_format();
    ensure!(fmt != 0, "Clipboard format unavailable");
    {
        let _board = Board::acquire()?;
        unsafe {
            EmptyClipboard()?;
        }
        files.transfer(CF_HDROP.0 as u32)?;
        effect.transfer(fmt)?;
        Ok(sequence())
    }
}

// 句柄由调用者持有，直到所有 UTF-16 路径都复制到自有缓冲区。
unsafe fn read_drop(data: HDROP) -> Result<Vec<String>> {
    unsafe {
        let count = DragQueryFileW(data, u32::MAX, None);
        ensure!((1..=100000).contains(&count), "Invalid file list");
        let mut paths = Vec::new();
        for i in 0..count {
            let len = DragQueryFileW(data, i, None);
            ensure!((1..=32767).contains(&len), "Invalid filename");
            let mut buffer = vec![0u16; len as usize + 1];
            ensure!(
                DragQueryFileW(data, i, Some(&mut buffer)) == len,
                "Unreadable filename"
            );
            let name = String::from_utf16(&buffer[..len as usize])?;
            let file = Path::new(&name);
            ensure!(file.is_absolute(), "Expected an absolute filename");
            paths.push(ws::qualified(file));
        }
        Ok(paths)
    }
}

pub fn files() -> Result<(Vec<String>, bool, u32)> {
    let _board = Board::acquire()?;
    unsafe {
        let Ok(handle) = GetClipboardData(CF_HDROP.0 as u32) else {
            bail!("剪贴板中没有文件 / No files on clipboard");
        };
        let data = HDROP(handle.0);
        let paths = read_drop(data)?;
        let mut cut = false;
        if let Ok(effect) = GetClipboardData(effect_format()) {
            let mem = HGLOBAL(effect.0);
            if GlobalSize(mem) >= 4 {
                let ptr = GlobalLock(mem).cast::<u32>();
                if !ptr.is_null() {
                    cut = ptr.read_unaligned() == 2;
                    let _ = GlobalUnlock(mem);
                }
            }
        }
        Ok((paths, cut, sequence()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Clip;

    #[test]
    fn shell_reads_the_exact_drop_list_without_touching_the_clipboard() {
        let files = vec![
            "fs::D:/乙/另一个 📐.csv".to_owned(),
            "fs::C:/甲/原始数据.txt".to_owned(),
        ];
        let memory = Block::alloc(&file_payload(&files).unwrap()).unwrap();
        let read = unsafe { read_drop(HDROP(memory.0.0)) }.unwrap();
        assert_eq!(files, read);
    }

    #[test]
    fn clipboard_change_expires_cut_marks_and_preserves_unsorted_order() {
        let paths = (0..20_000)
            .rev()
            .map(|i| format!("fs::C:/{i}.txt"))
            .collect();
        let cut = Clip::new(paths, true, 41);
        assert!(cut.marks("fs::C:/8765.txt"));
        assert!(!cut.marks("fs::C:/8765.TXT"));
        assert_eq!(cut.paths[0], "fs::C:/19999.txt");
        assert!(!cut.stale(41));
        assert!(cut.stale(42) && cut.stale(0));
        let copy = Clip::new(cut.paths, false, 43);
        assert!(!copy.marks("fs::C:/8765.txt"));
    }

    #[test]
    fn real_windows_multiselect_encoding() {
        let data = file_payload(&["fs::C:/目录/a €.txt".into(), "fs::D:/项目 B".into()]).unwrap();
        assert_eq!(data[0], 20);
        assert_eq!(data[16], 1);
        let units = data[20..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect::<Vec<_>>();
        assert_eq!(
            String::from_utf16(&units).unwrap(),
            "C:\\目录\\a €.txt\0D:\\项目 B\0\0"
        );
        assert!(file_payload(&["env::/TEMP".into()]).is_err());
    }
}
