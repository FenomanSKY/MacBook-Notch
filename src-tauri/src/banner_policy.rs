//! Pengaturan banner per AUMID untuk pengguna Windows yang sedang masuk.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};
use windows::{
    core::{w, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{
            ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_PATH_NOT_FOUND,
            WIN32_ERROR,
        },
        System::Registry::*,
    },
};

const ROOT: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const JOURNAL: &str = "windows-notification-banners.json";
const BANNER: PCWSTR = w!("ShowBanner");
const MAX_DEPTH: usize = 8;

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Value {
    kind: u32,
    bytes: Vec<u8>,
}

type Journal = BTreeMap<String, Option<Value>>;

#[derive(Default)]
struct State {
    active: bool,
    closed: bool,
    originals: Journal,
}

pub(crate) trait Registry {
    fn senders(&self) -> io::Result<Vec<String>>;
    fn original(&self, name: &str) -> io::Result<Option<Value>>;
    fn set(&self, name: &str, value: &Value) -> io::Result<()>;
    fn remove(&self, name: &str) -> io::Result<()>;
}

pub(crate) struct BannerPolicy<R = WindowsRegistry> {
    path: PathBuf,
    registry: R,
    state: Mutex<State>,
}

impl BannerPolicy {
    pub fn new(data_dir: &Path) -> Self {
        Self::with_registry(data_dir, WindowsRegistry::new(ROOT))
    }
}

impl<R: Registry> BannerPolicy<R> {
    fn with_registry(data_dir: &Path, registry: R) -> Self {
        Self {
            path: data_dir.join(JOURNAL),
            registry,
            state: Mutex::default(),
        }
    }

    /// Pulihkan cadangan dari sesi sebelumnya, termasuk ketika pengaturan saat ini mati.
    pub fn recover(&self) -> io::Result<()> {
        self.update(false, false, std::iter::empty())
    }

    pub fn shutdown(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.closed = true;
        if let Err(err) = self.restore(&mut state) {
            eprintln!("[notifikasi] gagal memulihkan banner Windows: {err}");
        }
    }

    pub fn update<'a>(
        &self,
        enabled: bool,
        scan: bool,
        senders: impl Iterator<Item = &'a str>,
    ) -> io::Result<()> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.closed {
            return Ok(());
        }
        if !enabled {
            return if state.active || self.path.try_exists()? {
                self.restore(&mut state)
            } else {
                Ok(())
            };
        }
        let starting = !state.active;
        if starting {
            self.restore(&mut state)?;
            state.active = true;
        }

        let mut names = if starting || scan {
            self.registry.senders()?
        } else {
            Vec::new()
        };
        names.extend(senders.map(str::to_owned));
        if names.is_empty() {
            return Ok(());
        }
        let mut pending = BTreeMap::new();
        let mut journal = state.originals.clone();
        let mut failure = Ok(());
        for name in &names {
            if !valid_name(name) {
                continue;
            }
            let id = name.to_lowercase();
            if pending.contains_key(&id) {
                continue;
            }
            let original = match self.registry.original(name) {
                Ok(original) => original,
                Err(err) => {
                    failure = Err(err);
                    continue;
                }
            };
            if original
                .as_ref()
                .is_some_and(|v| v.kind == REG_DWORD.0 && v.bytes == [0; 4])
            {
                continue;
            }
            journal.entry(id.clone()).or_insert(original);
            pending.insert(id, name);
        }
        if pending.is_empty() {
            return failure;
        }
        if journal.len() != state.originals.len() {
            self.save(&journal)?;
            state.originals = journal;
        }
        let hidden = Value {
            kind: REG_DWORD.0,
            bytes: vec![0; 4],
        };
        for name in pending.values() {
            if let Err(err) = self.registry.set(name, &hidden) {
                failure = Err(err);
            }
        }
        failure
    }

    fn save(&self, journal: &Journal) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("tmp");
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&serde_json::to_vec(journal)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(tmp, &self.path)
    }

    fn restore(&self, state: &mut State) -> io::Result<()> {
        state.active = false;
        let file = match fs::File::open(&self.path) {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                state.originals.clear();
                return Ok(());
            }
            Err(err) => return Err(err),
        };
        let journal: Journal = serde_json::from_reader(file)?;
        if journal.keys().any(|name| !valid_name(name)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "AUMID pada cadangan banner tidak valid",
            ));
        }
        let mut failure = Ok(());
        for (name, original) in journal {
            let result = match original {
                Some(value) => self.registry.set(&name, &value),
                None => self.registry.remove(&name),
            };
            if let Err(err) = result {
                failure = Err(err);
            }
        }
        failure?;
        fs::remove_file(&self.path)?;
        state.originals.clear();
        Ok(())
    }
}

pub(crate) struct WindowsRegistry {
    root: String,
}

impl WindowsRegistry {
    fn new(root: &str) -> Self {
        Self {
            root: root.to_owned(),
        }
    }

    fn sender_path(&self, name: &str) -> String {
        format!(r"{}\{}", self.root, name)
    }
}

impl Registry for WindowsRegistry {
    /// AUMID yang memuat `\` (mis. PowerShell) tersimpan sebagai subkey bersarang. Pengirim = kunci yang punya
    /// nilai atau tidak punya subkey; kunci perantara tanpa nilai dilewati.
    fn senders(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        let mut stack = vec![String::new()];
        while let Some(relative) = stack.pop() {
            let path = if relative.is_empty() {
                self.root.clone()
            } else {
                self.sender_path(&relative)
            };
            let Some(key) = Key::open(&path, KEY_ENUMERATE_SUB_KEYS | KEY_QUERY_VALUE)? else {
                continue;
            };
            let (children, values) = key.counts()?;
            if !relative.is_empty() && (children == 0 || values > 0) {
                names.push(relative.clone());
            }
            if relative.matches('\\').count() >= MAX_DEPTH {
                continue;
            }
            for child in key.subkeys(children)? {
                stack.push(if relative.is_empty() {
                    child
                } else {
                    format!(r"{relative}\{child}")
                });
            }
        }
        Ok(names)
    }

    fn original(&self, name: &str) -> io::Result<Option<Value>> {
        Key::open(&self.sender_path(name), KEY_QUERY_VALUE)?
            .map_or(Ok(None), |key| key.value(BANNER))
    }

    fn set(&self, name: &str, value: &Value) -> io::Result<()> {
        Key::create(&self.sender_path(name), KEY_SET_VALUE)?.set(
            BANNER,
            REG_VALUE_TYPE(value.kind),
            &value.bytes,
        )
    }

    fn remove(&self, name: &str) -> io::Result<()> {
        if let Some(key) = Key::open(&self.sender_path(name), KEY_SET_VALUE)? {
            // Hapus hanya ShowBanner. Aplikasi pengirim dapat menulis nilai lain kapan saja.
            let status = unsafe { RegDeleteValueW(key.0, BANNER) };
            if !missing(status) {
                check(status)?;
            }
        }
        Ok(())
    }
}

fn valid_name(name: &str) -> bool {
    !name.contains('\0')
        && name.split('\\').count() <= MAX_DEPTH + 1
        && name.split('\\').all(|part| {
            !part.is_empty() && part != "." && part != ".." && part.encode_utf16().count() <= 255
        })
}

fn missing(status: WIN32_ERROR) -> bool {
    matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND)
}

fn check(status: WIN32_ERROR) -> io::Result<()> {
    if status.0 == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status.0 as i32))
    }
}

struct Key(HKEY);

impl Key {
    fn open(path: &str, flags: REG_SAM_FLAGS) -> io::Result<Option<Self>> {
        let mut key = HKEY::default();
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(path),
                None,
                flags,
                &mut key,
            )
        };
        if missing(status) {
            return Ok(None);
        }
        check(status)?;
        Ok(Some(Self(key)))
    }

    fn create(path: &str, flags: REG_SAM_FLAGS) -> io::Result<Self> {
        let mut key = HKEY::default();
        check(unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(path),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                flags,
                None,
                &mut key,
                None,
            )
        })?;
        Ok(Self(key))
    }

    fn value(&self, name: PCWSTR) -> io::Result<Option<Value>> {
        let mut kind = REG_VALUE_TYPE::default();
        let mut size = 0;
        let status =
            unsafe { RegQueryValueExW(self.0, name, None, Some(&mut kind), None, Some(&mut size)) };
        if missing(status) {
            return Ok(None);
        }
        check(status)?;
        let mut bytes = vec![0; size as usize];
        loop {
            let status = unsafe {
                RegQueryValueExW(
                    self.0,
                    name,
                    None,
                    Some(&mut kind),
                    Some(bytes.as_mut_ptr()),
                    Some(&mut size),
                )
            };
            if missing(status) {
                return Ok(None);
            }
            if status == ERROR_MORE_DATA {
                bytes.resize(size as usize, 0);
                continue;
            }
            check(status)?;
            bytes.truncate(size as usize);
            return Ok(Some(Value {
                kind: kind.0,
                bytes,
            }));
        }
    }

    fn set(&self, name: PCWSTR, kind: REG_VALUE_TYPE, bytes: &[u8]) -> io::Result<()> {
        check(unsafe { RegSetValueExW(self.0, name, None, kind, Some(bytes)) })
    }

    /// (jumlah subkey, jumlah nilai)
    fn counts(&self) -> io::Result<(u32, u32)> {
        let (mut children, mut values) = (0, 0);
        check(unsafe {
            RegQueryInfoKeyW(
                self.0,
                None,
                None,
                None,
                Some(&mut children),
                None,
                None,
                Some(&mut values),
                None,
                None,
                None,
                None,
            )
        })?;
        Ok((children, values))
    }

    fn subkeys(&self, expected: u32) -> io::Result<Vec<String>> {
        let mut names = Vec::with_capacity(expected as usize);
        let mut name = [0u16; 256];
        loop {
            let mut size = name.len() as u32;
            let status = unsafe {
                RegEnumKeyExW(
                    self.0,
                    names.len() as u32,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut size,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status == ERROR_NO_MORE_ITEMS {
                return Ok(names);
            }
            check(status)?;
            names.push(String::from_utf16_lossy(&name[..size as usize]));
        }
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[derive(Clone, Default)]
    struct FakeRegistry(Arc<Mutex<BTreeMap<String, BTreeMap<String, Value>>>>);

    impl FakeRegistry {
        fn put(&self, name: &str, key: &str, kind: REG_VALUE_TYPE, bytes: &[u8]) {
            self.0
                .lock()
                .unwrap()
                .entry(name.to_lowercase())
                .or_default()
                .insert(
                    key.to_string(),
                    Value {
                        kind: kind.0,
                        bytes: bytes.to_vec(),
                    },
                );
        }

        fn get(&self, name: &str, key: &str) -> Option<Vec<u8>> {
            self.0
                .lock()
                .unwrap()
                .get(&name.to_lowercase())?
                .get(key)
                .map(|v| v.bytes.clone())
        }
    }

    impl Registry for FakeRegistry {
        fn senders(&self) -> io::Result<Vec<String>> {
            Ok(self.0.lock().unwrap().keys().cloned().collect())
        }

        fn original(&self, name: &str) -> io::Result<Option<Value>> {
            let keys = self.0.lock().unwrap();
            Ok(keys
                .get(&name.to_lowercase())
                .and_then(|values| values.get("ShowBanner").cloned()))
        }

        fn set(&self, name: &str, value: &Value) -> io::Result<()> {
            self.put(name, "ShowBanner", REG_VALUE_TYPE(value.kind), &value.bytes);
            Ok(())
        }

        fn remove(&self, name: &str) -> io::Result<()> {
            if let Some(values) = self.0.lock().unwrap().get_mut(name) {
                values.remove("ShowBanner");
            }
            Ok(())
        }
    }

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            Self(std::env::temp_dir().join(uuid::Uuid::new_v4().to_string()))
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn recover_restores_existing_absent_and_new_values_without_touching_enabled() {
        let fixture = Fixture::new();
        let registry = FakeRegistry::default();
        let policy = BannerPolicy::with_registry(&fixture.0, registry.clone());
        registry.put("Existing", "ShowBanner", REG_DWORD, &7u32.to_le_bytes());
        registry.put("Existing", "Enabled", REG_DWORD, &1u32.to_le_bytes());
        registry.put("NoValue", "Enabled", REG_DWORD, &1u32.to_le_bytes());
        policy
            .update(true, false, std::iter::once("NewSender"))
            .unwrap();
        assert!(policy.path.is_file());
        // Extend the journal for a sender discovered during the session.
        policy
            .update(true, true, ["EXISTING", "LaterSender"].into_iter())
            .unwrap();
        assert_eq!(registry.get("Existing", "Enabled"), Some(vec![1, 0, 0, 0]));
        for name in ["Existing", "NoValue", "NewSender", "LaterSender"] {
            assert_eq!(registry.get(name, "ShowBanner"), Some(vec![0; 4]));
        }
        registry.put("NewSender", "Enabled", REG_DWORD, &1u32.to_le_bytes());
        let restarted = BannerPolicy::with_registry(&fixture.0, registry.clone());
        restarted.recover().unwrap();
        assert_eq!(
            registry.get("Existing", "ShowBanner"),
            Some(vec![7, 0, 0, 0])
        );
        assert_eq!(registry.get("NoValue", "ShowBanner"), None);
        assert_eq!(registry.get("NoValue", "Enabled"), Some(vec![1, 0, 0, 0]));
        assert!(registry.original("NewSender").unwrap().is_none());
        assert!(registry.original("LaterSender").unwrap().is_none());
        assert_eq!(registry.get("NewSender", "Enabled"), Some(vec![1, 0, 0, 0]));
        assert!(!policy.path.exists());
    }

    #[test]
    fn disable_and_shutdown_restore_even_a_non_dword_original() {
        let fixture = Fixture::new();
        let registry = FakeRegistry::default();
        let policy = BannerPolicy::with_registry(&fixture.0, registry.clone());
        registry.put("Example", "ShowBanner", REG_BINARY, &[9, 2]);
        policy.update(true, true, std::iter::empty()).unwrap();
        policy.recover().unwrap();
        assert_eq!(
            registry.original("Example").unwrap().unwrap().kind,
            REG_BINARY.0
        );
        policy.update(true, true, std::iter::empty()).unwrap();
        policy.shutdown();
        policy.update(true, true, std::iter::empty()).unwrap();
        let value = registry.original("Example").unwrap().unwrap();
        assert_eq!((value.kind, value.bytes), (REG_BINARY.0, vec![9, 2]));
    }

    #[test]
    fn cannot_hide_a_banner_when_its_backup_cannot_be_saved() {
        let fixture = Fixture::new();
        fs::create_dir_all(&fixture.0).unwrap();
        let file = fixture.0.join("file");
        fs::write(&file, []).unwrap();
        let registry = FakeRegistry::default();
        registry.put("Example", "ShowBanner", REG_DWORD, &1u32.to_le_bytes());
        let policy = BannerPolicy::with_registry(&file.join("missing"), registry.clone());
        assert!(policy.update(true, true, std::iter::empty()).is_err());
        assert_eq!(
            registry.get("Example", "ShowBanner"),
            Some(vec![1, 0, 0, 0])
        );
    }

    #[test]
    fn hides_a_nested_aumid_reported_by_a_notification() {
        let fixture = Fixture::new();
        let registry = FakeRegistry::default();
        let policy = BannerPolicy::with_registry(&fixture.0, registry.clone());
        let aumid = r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";
        policy.update(true, false, std::iter::once(aumid)).unwrap();
        assert_eq!(registry.get(aumid, "ShowBanner"), Some(vec![0; 4]));
        policy.shutdown();
        assert_eq!(registry.get(aumid, "ShowBanner"), None);
        for bad in [r"\lead", r"trail\", r"a\\b", r"a\..\b"] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    /// Memakai registry asli, tetapi hanya di bawah `HKCU\Software\DropPanelsTest\<uuid>`.
    #[test]
    fn windows_registry_lists_leaf_senders_of_nested_aumids() {
        let root = format!(r"Software\DropPanelsTest\{}", uuid::Uuid::new_v4());
        struct Cleanup(String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ =
                    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(self.0.as_str())) };
                // Induk hanya terhapus bila sudah kosong (test lain mungkin masih memakainya).
                let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, w!(r"Software\DropPanelsTest")) };
            }
        }
        let _cleanup = Cleanup(root.clone());
        let marker = Value {
            kind: REG_DWORD.0,
            bytes: vec![1, 0, 0, 0],
        };
        let registry = WindowsRegistry::new(&root);
        for name in ["Flat", r"{GUID}\WindowsPowerShell\v1.0\powershell.exe"] {
            Key::create(&registry.sender_path(name), KEY_SET_VALUE)
                .unwrap()
                .set(
                    w!("LastNotificationAddedTime"),
                    REG_VALUE_TYPE(marker.kind),
                    &marker.bytes,
                )
                .unwrap();
        }
        Key::create(&registry.sender_path("Empty"), KEY_SET_VALUE).unwrap();
        let mut senders = registry.senders().unwrap();
        senders.sort();
        assert_eq!(
            senders,
            [
                "Empty",
                "Flat",
                r"{GUID}\WindowsPowerShell\v1.0\powershell.exe"
            ]
        );
    }
}
