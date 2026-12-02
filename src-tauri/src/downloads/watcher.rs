use crate::edge_state::temporary_download;
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    mem::size_of_val,
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Component, Path, PathBuf},
};
use windows::core::{Error, Result, HRESULT, PCWSTR};
use windows::Win32::{
    Foundation::{CloseHandle, ERROR_NOTIFY_ENUM_DIR, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    Storage::FileSystem::{
        ReadDirectoryChangesW, FILE_ACTION_RENAMED_NEW_NAME, FILE_ACTION_RENAMED_OLD_NAME,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
        FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
    },
    System::{
        Threading::{CreateEventW, ResetEvent, WaitForSingleObject},
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
    },
};

pub struct DirectoryWatch {
    directory: File,
    event: HANDLE,
    // Both allocations stay pinned at the same address until the overlapped I/O completes.
    request: Box<OVERLAPPED>,
    buffer: Box<[u32; 8192]>,
    pending: bool,
    partial_rename: bool,
}

impl DirectoryWatch {
    pub fn open(root: &Path) -> Result<Self> {
        let directory = OpenOptions::new()
            .access_mode(FILE_LIST_DIRECTORY.0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OVERLAPPED.0)
            .open(root)?;
        let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }?;
        let mut watch = Self {
            directory,
            event,
            request: Box::default(),
            buffer: Box::new([0; 8192]),
            pending: false,
            partial_rename: false,
        };
        watch.arm()?;
        Ok(watch)
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.directory.as_raw_handle())
    }

    fn arm(&mut self) -> Result<()> {
        unsafe { ResetEvent(self.event)? };
        *self.request = OVERLAPPED {
            hEvent: self.event,
            ..Default::default()
        };
        unsafe {
            ReadDirectoryChangesW(
                self.handle(),
                self.buffer.as_mut_ptr().cast(),
                size_of_val(self.buffer.as_ref()) as u32,
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_LAST_WRITE
                    | FILE_NOTIFY_CHANGE_SIZE,
                None,
                Some(&mut *self.request),
                None,
            )?;
        }
        self.pending = true;
        Ok(())
    }

    /// None is a timeout. Some is a batch of changes, which may contain no rename.
    pub fn wait(&mut self, timeout_ms: u32) -> Result<Option<Vec<PathBuf>>> {
        match unsafe { WaitForSingleObject(self.event, timeout_ms) } {
            WAIT_TIMEOUT => return Ok(None),
            WAIT_OBJECT_0 => {}
            _ => return Err(Error::from_thread()),
        }
        let mut bytes = 0u32;
        let read = unsafe { GetOverlappedResult(self.handle(), &*self.request, &mut bytes, false) };
        self.pending = false;
        let mut finished = Vec::new();
        match read {
            Ok(()) if bytes > 0 && bytes as usize <= size_of_val(self.buffer.as_ref()) => {
                // GetOverlappedResult has completed the write before exposing this aligned buffer.
                let data = unsafe {
                    std::slice::from_raw_parts(self.buffer.as_ptr().cast(), bytes as usize)
                };
                self.partial_rename = read_renames(data, self.partial_rename, &mut finished);
            }
            Ok(()) => self.partial_rename = false,
            Err(error) if error.code() == HRESULT::from_win32(ERROR_NOTIFY_ENUM_DIR.0) => {
                self.partial_rename = false
            }
            Err(error) => return Err(error),
        }
        self.arm()?;
        Ok(Some(finished))
    }
}

impl Drop for DirectoryWatch {
    fn drop(&mut self) {
        unsafe {
            if self.pending {
                let _ = CancelIoEx(self.handle(), Some(&*self.request));
                let _ = GetOverlappedResult(self.handle(), &*self.request, &mut 0, true);
            }
            let _ = CloseHandle(self.event);
        }
    }
}

fn read_renames(mut data: &[u8], mut partial: bool, finished: &mut Vec<PathBuf>) -> bool {
    while let Some(record) = data.get(..12) {
        let field = |offset| u32::from_le_bytes(record[offset..offset + 4].try_into().unwrap());
        let next = field(0) as usize;
        let action = field(4);
        let length = field(8) as usize;
        let old_name = action == FILE_ACTION_RENAMED_OLD_NAME.0;
        let new_name = action == FILE_ACTION_RENAMED_NEW_NAME.0;
        if old_name || (new_name && partial) {
            let Some(name) = data.get(12..).and_then(|data| data.get(..length)) else {
                return false;
            };
            let (units, remainder) = name.as_chunks::<2>();
            if !remainder.is_empty() {
                return false;
            }
            let wide: Vec<_> = units.iter().map(|&unit| u16::from_le_bytes(unit)).collect();
            let path = PathBuf::from(OsString::from_wide(&wide));
            let mut components = path.components();
            let root_file = matches!(components.next(), Some(Component::Normal(_)))
                && components.next().is_none();
            let temporary = root_file && temporary_download(&path);
            partial = old_name && temporary;
            if new_name && root_file && !temporary {
                finished.push(path);
            }
        } else {
            partial = false;
        }
        if next == 0 {
            break;
        }
        let Some(rest) = data.get(next..) else {
            return false;
        };
        if next < 12 {
            return false;
        }
        data = rest;
    }
    partial
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{Duration, Instant},
    };

    #[test]
    fn native_watcher_delivers_a_completed_rename_between_scans() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut watch = DirectoryWatch::open(dir.path())?;
        let temp = dir.path().join("Unconfirmed 007.crdownload");
        fs::write(&temp, b"complete")?;
        fs::rename(temp, dir.path().join("report.pdf"))?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            if let Some(paths) = watch.wait(250)? {
                if paths.contains(&PathBuf::from("report.pdf")) {
                    return Ok(());
                }
            }
        }
        panic!("Windows did not deliver the completed download's rename");
    }
}
