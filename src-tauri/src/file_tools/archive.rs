use super::{ext, wide, Format, Job, Result, BAD_INPUT, IO};
use libloading::os::windows::{Library, LOAD_LIBRARY_SEARCH_SYSTEM32};
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

const UNSAFE_ARCHIVE: &str = "unsafeArchive";
const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 40_000;
type Handle = *mut c_void;
type Status = unsafe extern "C" fn(Handle) -> i32;
type Open = unsafe extern "C" fn(Handle, *const u16, usize) -> i32;
type Next = unsafe extern "C" fn(Handle, *mut Handle) -> i32;
type ReadData = unsafe extern "C" fn(Handle, *mut u8, usize) -> isize;
type Name = unsafe extern "C" fn(Handle) -> *const u16;

struct Reader {
    handle: Handle,
    free: Status,
    lib: Library,
}

impl Drop for Reader {
    fn drop(&mut self) {
        unsafe { (self.free)(self.handle) };
    }
}

impl Reader {
    fn open(path: &Path) -> Result<Self> {
        // The inbox bsdtar engine. Load only from System32 and fail cleanly on older Windows builds.
        let lib =
            unsafe { Library::load_with_flags("archiveint.dll", LOAD_LIBRARY_SEARCH_SYSTEM32) }
                .map_err(|_| IO)?;
        let new = *unsafe { lib.get::<unsafe extern "C" fn() -> Handle>(b"archive_read_new\0") }
            .map_err(|_| IO)?;
        let free = *unsafe { lib.get::<Status>(b"archive_read_free\0") }.map_err(|_| IO)?;
        let handle = unsafe { new() };
        if handle.is_null() {
            return Err(IO);
        }
        let reader = Self { handle, free, lib };
        for name in [
            b"archive_read_support_filter_all\0".as_slice(),
            b"archive_read_support_format_all\0",
        ] {
            let register = reader.symbol::<Status>(name)?;
            if unsafe { register(handle) } < -20 {
                return Err(IO);
            }
        }
        let open = reader.symbol::<Open>(b"archive_read_open_filename_w\0")?;
        if unsafe { open(handle, wide(path).as_ptr(), 64 * 1024) } != 0 {
            return Err(BAD_INPUT);
        }
        Ok(reader)
    }

    fn symbol<T: Copy>(&self, name: &[u8]) -> Result<T> {
        unsafe { self.lib.get::<T>(name).map(|function| *function) }.map_err(|_| IO)
    }

    fn extract(&self, destination: &Path, job: &Job<'_>) -> Result<()> {
        let next = self.symbol::<Next>(b"archive_read_next_header\0")?;
        let name = self.symbol::<Name>(b"archive_entry_pathname_w\0")?;
        let hardlink = self.symbol::<Name>(b"archive_entry_hardlink_w\0")?;
        let symlink = self.symbol::<Name>(b"archive_entry_symlink_w\0")?;
        let kind =
            self.symbol::<unsafe extern "C" fn(Handle) -> u32>(b"archive_entry_filetype\0")?;
        let size = self.symbol::<unsafe extern "C" fn(Handle) -> i64>(b"archive_entry_size\0")?;
        let data = self.symbol::<ReadData>(b"archive_read_data\0")?;
        let encrypted = self.symbol::<Status>(b"archive_entry_is_encrypted\0")?;
        let mut bytes = 0u64;
        let mut buf = vec![0u8; 64 * 1024];
        for _ in 0..MAX_ENTRIES {
            job.check()?;
            let mut entry = std::ptr::null_mut();
            match unsafe { next(self.handle, &mut entry) } {
                1 => return Ok(()),
                0 if !entry.is_null() => {}
                _ => return Err(BAD_INPUT),
            }
            let (kind, declared) = unsafe {
                if encrypted(entry) != 0 {
                    return Err(BAD_INPUT);
                }
                if !hardlink(entry).is_null() || !symlink(entry).is_null() {
                    return Err(UNSAFE_ARCHIVE);
                }
                (kind(entry), size(entry))
            };
            if declared < 0 || declared as u64 > MAX_BYTES.saturating_sub(bytes) {
                return Err(UNSAFE_ARCHIVE);
            }
            let raw = unsafe { name(entry) };
            if raw.is_null() {
                return Err(UNSAFE_ARCHIVE);
            }
            let name =
                unsafe { windows::core::PCWSTR(raw).to_string() }.map_err(|_| UNSAFE_ARCHIVE)?;
            let relative = safe_path(&name)?;
            let output = destination.join(relative);
            match kind {
                0o040000 => fs::create_dir_all(output).map_err(|_| UNSAFE_ARCHIVE)?,
                0o100000 if output != destination => {
                    fs::create_dir_all(output.parent().ok_or(UNSAFE_ARCHIVE)?)
                        .map_err(|_| UNSAFE_ARCHIVE)?;
                    let mut out = File::options()
                        .create_new(true)
                        .write(true)
                        .open(output)
                        .map_err(|_| UNSAFE_ARCHIVE)?;
                    let mut written = 0u64;
                    loop {
                        job.check()?;
                        let n = unsafe { data(self.handle, buf.as_mut_ptr(), buf.len()) };
                        if n < 0 {
                            return Err(BAD_INPUT);
                        }
                        if n == 0 {
                            break;
                        }
                        bytes += n as u64;
                        written += n as u64;
                        if bytes > MAX_BYTES || written > declared as u64 {
                            return Err(UNSAFE_ARCHIVE);
                        }
                        out.write_all(&buf[..n as usize]).map_err(|_| IO)?;
                    }
                    if written != declared as u64 {
                        return Err(BAD_INPUT);
                    }
                }
                _ => return Err(UNSAFE_ARCHIVE),
            }
        }
        Err(UNSAFE_ARCHIVE)
    }
}

fn safe_path(name: &str) -> Result<PathBuf> {
    if name.starts_with(['/', '\\']) {
        return Err(UNSAFE_ARCHIVE);
    }
    let mut path = PathBuf::new();
    for part in name
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
    {
        let base = part
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_uppercase();
        let device = matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || ["COM", "LPT"].iter().any(|p| {
            base.strip_prefix(p).is_some_and(|n| {
                matches!(
                    n,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        });
        if device
            || part.ends_with(['.', ' '])
            || part
                .chars()
                .any(|c| c.is_control() || ":<>\"|?*".contains(c))
        {
            return Err(UNSAFE_ARCHIVE);
        }
        path.push(part);
    }
    Ok(path)
}

pub fn pack(
    dir: &Path,
    output: &Path,
    format: Format,
    paths: &[&str],
    job: &Job<'_>,
) -> Result<()> {
    let (format, flags) = match format {
        Format::Zip => ("zip", "zip:compression=deflate,zip:compression-level=9"),
        Format::SevenZip => ("7zip", "7zip:compression=lzma2,7zip:compression-level=9"),
    };
    let tar = super::office::system_exe("tar.exe")?;
    let mut tar = super::office::command(&tar);
    tar.args(["-cf"])
        .arg(output)
        .arg(format!("--format={format}"))
        .arg(format!("--options={flags}"))
        .arg("-C")
        .arg(dir)
        .arg("--")
        .args(paths);
    let mut child = tar.spawn().map_err(|_| IO)?;
    if super::office::wait(&mut child, job, std::time::Duration::from_secs(120))?.success() {
        Ok(())
    } else {
        Err(IO)
    }
}

fn stage(source: &Path, target: &Path, scratch: &Path, job: &Job<'_>) -> Result<()> {
    job.check()?;
    let meta = fs::symlink_metadata(source).map_err(|_| BAD_INPUT)?;
    if meta.file_attributes() & 0x400 != 0 {
        return Err(BAD_INPUT);
    }
    if meta.is_dir() {
        if fs::canonicalize(source).map_err(|_| BAD_INPUT)? == scratch {
            return Ok(());
        }
        fs::create_dir(target).map_err(|_| IO)?;
        for entry in fs::read_dir(source).map_err(|_| BAD_INPUT)? {
            let entry = entry.map_err(|_| IO)?;
            stage(&entry.path(), &target.join(entry.file_name()), scratch, job)?;
        }
    } else if meta.is_file() {
        let mut input = File::open(source).map_err(|_| BAD_INPUT)?;
        let mut output = File::options()
            .create_new(true)
            .write(true)
            .open(target)
            .map_err(|_| IO)?;
        let mut buf = vec![0u8; 128 * 1024];
        loop {
            job.check()?;
            let count = input.read(&mut buf).map_err(|_| BAD_INPUT)?;
            if count == 0 {
                break;
            }
            output.write_all(&buf[..count]).map_err(|_| IO)?;
        }
    } else {
        return Err(BAD_INPUT);
    }
    Ok(())
}

pub fn compress(
    paths: &[PathBuf],
    scratch: &Path,
    output: &Path,
    format: Format,
    job: &Job<'_>,
) -> Result<()> {
    let canonical_scratch = fs::canonicalize(scratch).map_err(|_| IO)?;
    let payload = scratch.join("payload");
    fs::create_dir(&payload).map_err(|_| IO)?;
    for (index, path) in paths.iter().enumerate() {
        job.report(index, 2 * paths.len())?;
        if paths.len() == 1 && path.is_file() && matches!(ext(path).as_str(), "zip" | "rar" | "7z")
        {
            Reader::open(path)?.extract(&payload, job)?;
        } else {
            let name = path.file_name().ok_or(BAD_INPUT)?;
            let proposed = payload.join(name);
            let target = if proposed.exists() {
                payload.join(format!("{} - {}", index + 1, name.to_string_lossy()))
            } else {
                proposed
            };
            stage(path, &target, &canonical_scratch, job)?;
        }
    }
    job.report(1, 2)?;
    pack(&payload, output, format, &["."], job)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn validates_archive_paths_on_windows() {
        for invalid in [
            "../x",
            "x/../y",
            "a\\..\\b",
            "C:\\x",
            "/x",
            "\\\\host\\x",
            "file:ads",
            "CON.txt",
            "a/NUL ",
            "COM¹.txt",
        ] {
            assert!(safe_path(invalid).is_err(), "{invalid}");
        }
        assert_eq!(
            safe_path("./nested/berkas 日本.txt").unwrap(),
            PathBuf::from("nested/berkas 日本.txt")
        );
    }

    #[test]
    fn repacks_zip_and_7z() {
        let scratch = super::super::fixture();
        let dir = scratch.path();
        let source = dir.join("original");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("test.txt"), b"repeat ".repeat(4096)).unwrap();
        let cancelled = AtomicBool::new(false);
        let job = Job {
            cancelled: &cancelled,
            progress: &|_| {},
        };
        let zip = dir.join("original.zip");
        pack(&source, &zip, Format::Zip, &["."], &job).unwrap();
        let repack = dir.join("repack");
        fs::create_dir(&repack).unwrap();
        let seven = dir.join("result.7z");
        compress(&[zip], &repack, &seven, Format::SevenZip, &job).unwrap();
        let extracted = dir.join("verify");
        fs::create_dir(&extracted).unwrap();
        Reader::open(&seven)
            .unwrap()
            .extract(&extracted, &job)
            .unwrap();
        assert_eq!(
            fs::read(extracted.join("test.txt")).unwrap(),
            fs::read(source.join("test.txt")).unwrap()
        );
    }
}
