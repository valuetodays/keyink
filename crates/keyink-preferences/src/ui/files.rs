//! Native file dialogs are restricted to the standalone editor.
use super::{Editor, Result, Settings};
use std::ffi::{OsString, c_void};
use std::fs::File;
use std::io::Write;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

#[repr(C)]
struct OpenFileName {
    size: u32,
    owner: *mut c_void,
    instance: *mut c_void,
    filter: *const u16,
    custom_filter: *mut u16,
    max_custom_filter: u32,
    filter_index: u32,
    file: *mut u16,
    max_file: u32,
    file_title: *mut u16,
    max_file_title: u32,
    initial_dir: *const u16,
    title: *const u16,
    flags: u32,
    file_offset: u16,
    file_extension: u16,
    default_extension: *const u16,
    custom_data: isize,
    hook: *mut c_void,
    template: *const u16,
    reserved: *mut c_void,
    reserved_size: u32,
    flags_ex: u32,
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(data: &mut OpenFileName) -> i32;
    fn GetSaveFileNameW(data: &mut OpenFileName) -> i32;
    fn CommDlgExtendedError() -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
}

impl super::Dialog {
    pub(super) fn pick(
        &self,
        export: bool,
        pattern: &str,
        suffix: &str,
    ) -> Result<Option<PathBuf>> {
        let mut path = vec![0u16; 32768];
        let filter: Vec<_> = pattern.encode_utf16().chain([0, 0]).collect();
        // SAFETY: this C structure contains only integers and nullable raw pointers.
        let mut data: OpenFileName = unsafe { std::mem::zeroed() };
        data.size = size_of::<OpenFileName>() as u32;
        data.owner = self.handle();
        data.filter = filter.as_ptr();
        data.filter_index = 1;
        data.file = path.as_mut_ptr();
        data.max_file = path.len() as u32;
        let extension: Vec<_> = suffix.encode_utf16().chain([0]).collect();
        data.default_extension = extension.as_ptr();
        data.flags = 0x80000 | 0x800 | 0x8 | 0x4; // Explorer, existing path, no chdir, hide read-only
        // SAFETY: owner and UTF-16 buffers live until the synchronous dialog returns.
        let accepted = unsafe {
            if export {
                GetSaveFileNameW(&mut data)
            } else {
                data.flags |= 0x1000; // OFN_FILEMUSTEXIST
                GetOpenFileNameW(&mut data)
            }
        };
        if accepted == 0 {
            // SAFETY: same UI thread, immediately following the common dialog.
            if unsafe { CommDlgExtendedError() } == 0 {
                return Ok(None);
            }
            return Err("无法打开文件选择窗口。");
        }
        let end = path.iter().position(|x| *x == 0).ok_or("路径过长。")?;
        Ok(Some(OsString::from_wide(&path[..end]).into()))
    }
}

impl Editor<'_> {
    pub(super) fn choose(&self, export: bool) -> Result<Option<PathBuf>> {
        self.dialog.pick(export, "JSON (*.json)\0*.json", "json")
    }

    pub(super) fn open_json(&self) -> Result<()> {
        if !self.path.is_file() {
            return Err("尚无 settings.json，请先保存设置。");
        }
        let mut buffer = vec![0u16; 32768];
        // SAFETY: capacity is measured in UTF-16 code units and checked before slicing.
        let n = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
        if n == 0 || n >= buffer.len() {
            return Err("无法定位系统目录。");
        }
        let system = PathBuf::from(OsString::from_wide(&buffer[..n]));
        let _child = std::process::Command::new(system.join("notepad.exe"))
            .arg(self.path)
            .spawn()
            .map_err(|_| "无法打开记事本。")?;
        Ok(())
    }

    pub(super) fn import(&mut self, path: &Path) -> Result<()> {
        let draft = Settings::read(path).map_err(|_| "导入失败，请检查文件和配置格式。")?;
        self.populate(draft);
        self.refresh()?;
        self.dialog
            .text(super::STATUS, "已导入草稿。保存后生效，取消可放弃。");
        Ok(())
    }

    pub(super) fn export(&self, path: &Path) -> Result<()> {
        if path
            .to_string_lossy()
            .eq_ignore_ascii_case(&self.path.to_string_lossy())
        {
            return Err("请另选备份文件，当前配置只能通过保存更新。");
        }
        let json = self.read()?.json()?;
        let mut out = File::create_new(path).map_err(|_| "请指定可写的新文件，不覆盖已有备份。")?;
        out.write_all(json.as_bytes())
            .and_then(|_| out.sync_all())
            .map_err(|_| "导出失败，目标文件可能不完整。")?;
        self.dialog
            .text(super::STATUS, "已导出当前草稿，未更改用户设置。");
        Ok(())
    }
}
