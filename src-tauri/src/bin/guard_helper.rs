// [Diubah oleh Gemini - 2026-11-29] Helper elevated glass-island-guard (dependensi minimal) untuk apply/remove/install/uninstall hosts & Scheduled Task.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[path = "../guard_hosts.rs"]
mod guard_hosts;

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Apply,
    // [Astra 2026-11-29] Scheduled task selalu memakai tujuan sistem yang tetap.
    InstalledApply,
    Remove,
    Install,
    Uninstall,
}

impl Action {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Apply | Self::InstalledApply => "apply",
            Self::Remove => "remove",
            Self::Install => "install",
            Self::Uninstall => "uninstall",
        }
    }
}

#[derive(Debug, Clone)]
pub struct HelperArgs {
    pub action: Action,
    pub config: Option<PathBuf>,
    pub hosts: Option<PathBuf>,
    pub status: Option<PathBuf>,
    pub install_dir: Option<PathBuf>,
    pub task_name: Option<String>,
    pub user: Option<String>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelperStatus {
    pub ok: bool,
    pub action: String,
    pub applied_count: usize,
    pub updated_at: u64,
    pub dry_run: bool,
    pub commands: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BlockerSection {
    // [Astra 2026-11-29] Status aktif wajib eksplisit.
    enabled: bool,
    #[serde(default = "default_true")]
    default_list: bool,
    #[serde(default)]
    domains: Vec<String>,
    #[serde(default)]
    uninstall_requested: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum GuardConfigInput {
    Wrapped { blocker: BlockerSection },
    Flat(BlockerSection),
}

fn default_true() -> bool {
    true
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn current_windows_user(override_user: Option<&str>) -> String {
    if let Some(u) = override_user.map(str::trim).filter(|s| !s.is_empty()) {
        return u.to_string();
    }
    let domain = std::env::var("USERDOMAIN").unwrap_or_default();
    let user = std::env::var("USERNAME").unwrap_or_default();
    if !domain.is_empty() && !user.is_empty() {
        format!("{domain}\\{user}")
    } else if !user.is_empty() {
        user
    } else {
        "BUILTIN\\Users".to_string()
    }
}

pub fn build_task_xml(
    user_id: &str,
    exe_path: &Path,
    config_path: &Path,
    _status_path: &Path,
) -> String {
    let user_xml = xml_escape(user_id);
    let exe_xml = xml_escape(&exe_path.to_string_lossy());
    let args_raw = format!(
        "apply --installed --config \"{}\"",
        config_path.to_string_lossy()
    );
    let args_xml = xml_escape(&args_raw);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>Glass Island Guard</Author>
    <Description>Menerapkan daftar blokir hosts Glass Island Guard tanpa prompt UAC berulang.</Description>
  </RegistrationInfo>
  <Triggers />
  <Principals>
    <Principal id="Author">
      <UserId>{user_xml}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>Queue</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>true</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT2M</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe_xml}</Command>
      <Arguments>{args_xml}</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

fn write_status_atomic(path: &Path, status: &HelperStatus) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let Ok(bytes) = serde_json::to_vec_pretty(status) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    let ok = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        Ok(())
    })()
    .is_ok();
    if ok {
        let _ = fs::rename(&tmp, path);
    } else {
        let _ = fs::remove_file(&tmp);
    }
}

fn read_blocker_config(path: &Path) -> Result<BlockerSection, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Gagal membaca file daftar blokir {}: {e}", path.display()))?;
    let parsed: GuardConfigInput = serde_json::from_str(&raw)
        .map_err(|e| format!("Format JSON daftar blokir tidak valid: {e}"))?;
    Ok(match parsed {
        GuardConfigInput::Wrapped { blocker } => blocker,
        GuardConfigInput::Flat(blocker) => blocker,
    })
}

fn collect_validated_domains(cfg: &BlockerSection) -> Result<Vec<String>, String> {
    let mut set = BTreeSet::new();
    // Validasi ketat setiap domain dari input JSON user (dianggap tidak tepercaya).
    for raw in &cfg.domains {
        let valid = guard_hosts::validate_domain(raw)?;
        set.insert(valid);
        if set.len() > guard_hosts::MAX_BLOCKED_DOMAINS {
            return Err(format!(
                "Jumlah domain melebihi batas maksimal {} entri",
                guard_hosts::MAX_BLOCKED_DOMAINS
            ));
        }
    }
    if cfg.default_list {
        for d in guard_hosts::default_domains() {
            set.insert(d);
            if set.len() > guard_hosts::MAX_BLOCKED_DOMAINS {
                return Err(format!(
                    "Jumlah domain melebihi batas maksimal {} entri",
                    guard_hosts::MAX_BLOCKED_DOMAINS
                ));
            }
        }
    }
    Ok(set.into_iter().collect())
}

fn run_hidden_command(program: &str, args: &[&str]) -> Result<(), String> {
    // [Astra 2026-11-29] Utilitas OS diambil dari direktori sistem.
    let mut cmd = Command::new(Path::new(r"C:\Windows\System32").join(format!("{program}.exe")));
    cmd.args(args);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let output = cmd
        .output()
        .map_err(|e| format!("Gagal menjalankan {program}: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = if !stderr.trim().is_empty() {
            stderr.trim()
        } else {
            stdout.trim()
        };
        return Err(format!(
            "{program} keluar dengan kode {:?}: {detail}",
            output.status.code()
        ));
    }
    Ok(())
}

fn flush_dns_if_real(is_test_hosts: bool, dry_run: bool, commands: &mut Vec<String>) {
    commands.push("ipconfig /flushdns".to_string());
    if dry_run || is_test_hosts {
        return;
    }
    let _ = run_hidden_command("ipconfig", &["/flushdns"]);
}

fn delete_scheduled_task(
    task_name: &str,
    is_test_hosts: bool,
    dry_run: bool,
    commands: &mut Vec<String>,
) -> Result<(), String> {
    commands.push(format!("schtasks /delete /tn {task_name} /f"));
    if dry_run || is_test_hosts {
        return Ok(());
    }
    // Abaikan error bila task memang sudah tidak ada.
    let _ = run_hidden_command("schtasks", &["/delete", "/tn", task_name, "/f"]);
    Ok(())
}

pub fn execute(args: &HelperArgs) -> Result<HelperStatus, String> {
    // [Astra 2026-11-29]
    let installed = args.action == Action::InstalledApply;
    let hosts_path = if installed {
        PathBuf::from(guard_hosts::DEFAULT_HOSTS_PATH)
    } else {
        args.hosts
            .clone()
            .unwrap_or_else(guard_hosts::resolve_hosts_path)
    };
    let is_test_hosts = !installed && (args.hosts.is_some() || guard_hosts::is_custom_hosts_path());
    let dry_run = !installed && (args.dry_run || guard_hosts::is_dry_run());
    let task_name = args
        .task_name
        .clone()
        .unwrap_or_else(|| guard_hosts::SCHEDULED_TASK_NAME.to_string());
    let install_dir = args
        .install_dir
        .clone()
        .unwrap_or_else(|| PathBuf::from(guard_hosts::HELPER_INSTALL_DIR));
    let status_path = if installed || (args.action == Action::Install && !dry_run && !is_test_hosts)
    {
        Some(install_dir.join("helper-status.json"))
    } else {
        args.status.clone().or_else(|| {
            args.config
                .as_ref()
                .and_then(|p| p.parent())
                .map(|dir| dir.join("helper-status.json"))
        })
    };

    let mut commands = Vec::new();
    let result: Result<usize, String> = (|| match args.action {
        Action::Apply | Action::InstalledApply => {
            let cfg_path = args
                .config
                .as_ref()
                .ok_or_else(|| "Argumen --config wajib untuk aksi apply".to_string())?;
            let cfg = read_blocker_config(cfg_path)?;
            if cfg.uninstall_requested {
                commands.push(format!("remove-hosts {}", hosts_path.display()));
                if !dry_run {
                    guard_hosts::apply_hosts_file_atomic(&hosts_path, None)?;
                }
                flush_dns_if_real(is_test_hosts, dry_run, &mut commands);
                delete_scheduled_task(&task_name, is_test_hosts, dry_run, &mut commands)?;
                return Ok(0);
            }
            if !cfg.enabled {
                commands.push(format!("remove-hosts {}", hosts_path.display()));
                let count = if dry_run {
                    0
                } else {
                    guard_hosts::apply_hosts_file_atomic(&hosts_path, None)?
                };
                flush_dns_if_real(is_test_hosts, dry_run, &mut commands);
                return Ok(count);
            }
            let domains = collect_validated_domains(&cfg)?;
            commands.push(format!(
                "apply-hosts {} ({} domain)",
                hosts_path.display(),
                domains.len()
            ));
            let count = if dry_run {
                domains.len()
            } else {
                guard_hosts::apply_hosts_file_atomic(&hosts_path, Some(&domains))?
            };
            flush_dns_if_real(is_test_hosts, dry_run, &mut commands);
            Ok(count)
        }
        Action::Remove => {
            commands.push(format!("remove-hosts {}", hosts_path.display()));
            if !dry_run {
                guard_hosts::apply_hosts_file_atomic(&hosts_path, None)?;
            }
            flush_dns_if_real(is_test_hosts, dry_run, &mut commands);
            Ok(0)
        }
        Action::Install => {
            let cfg_path = args
                .config
                .as_ref()
                .ok_or_else(|| "Argumen --config wajib untuk aksi install".to_string())?;
            let target_exe = install_dir.join(guard_hosts::HELPER_EXE_NAME);
            let st_path = status_path
                .clone()
                .unwrap_or_else(|| cfg_path.with_file_name("helper-status.json"));
            let user_id = current_windows_user(args.user.as_deref());
            let xml = build_task_xml(&user_id, &target_exe, cfg_path, &st_path);

            let self_exe = std::env::current_exe()
                .map_err(|e| format!("Gagal menentukan path binary helper: {e}"))?;
            commands.push(format!(
                "copy \"{}\" -> \"{}\"",
                self_exe.display(),
                target_exe.display()
            ));
            commands.push(format!(
                "schtasks /create /tn {task_name} /xml <task.xml> /f (user={user_id}, RunLevel=HighestAvailable)"
            ));

            let cfg = if cfg_path.is_file() {
                Some(read_blocker_config(cfg_path)?)
            } else {
                None
            };
            let domains = match &cfg {
                Some(c) if c.enabled => Some(collect_validated_domains(c)?),
                _ => None,
            };
            if let Some(list) = &domains {
                commands.push(format!(
                    "apply-hosts {} ({} domain)",
                    hosts_path.display(),
                    list.len()
                ));
            }

            if dry_run {
                return Ok(domains.as_ref().map_or(0, Vec::len));
            }

            fs::create_dir_all(&install_dir).map_err(|e| {
                format!(
                    "Gagal membuat direktori instalasi {}: {e}",
                    install_dir.display()
                )
            })?;
            if self_exe != target_exe {
                fs::copy(&self_exe, &target_exe).map_err(|e| {
                    format!("Gagal menyalin helper ke {}: {e}", target_exe.display())
                })?;
            }

            let xml_path = install_dir.join(format!(
                "glass-island-guard-task-{}.xml",
                std::process::id()
            ));
            // Task Scheduler XML mengharapkan UTF-16LE dengan BOM.
            let mut utf16_bytes = Vec::with_capacity(2 + xml.len() * 2);
            utf16_bytes.extend_from_slice(&[0xFF, 0xFE]);
            for u in xml.encode_utf16() {
                utf16_bytes.extend_from_slice(&u.to_le_bytes());
            }
            fs::write(&xml_path, &utf16_bytes)
                .map_err(|e| format!("Gagal menulis XML Scheduled Task sementara: {e}"))?;

            let xml_str = xml_path.to_string_lossy().into_owned();
            let create_res = run_hidden_command(
                "schtasks",
                &["/create", "/tn", &task_name, "/xml", &xml_str, "/f"],
            );
            let _ = fs::remove_file(&xml_path);
            create_res?;

            let count = if let Some(list) = &domains {
                let n = guard_hosts::apply_hosts_file_atomic(&hosts_path, Some(list))?;
                flush_dns_if_real(is_test_hosts, dry_run, &mut commands);
                n
            } else {
                0
            };
            Ok(count)
        }
        Action::Uninstall => {
            commands.push(format!("remove-hosts {}", hosts_path.display()));
            if !dry_run {
                guard_hosts::apply_hosts_file_atomic(&hosts_path, None)?;
            }
            flush_dns_if_real(is_test_hosts, dry_run, &mut commands);
            delete_scheduled_task(&task_name, is_test_hosts, dry_run, &mut commands)?;

            let target_exe = install_dir.join(guard_hosts::HELPER_EXE_NAME);
            commands.push(format!("remove-file \"{}\"", target_exe.display()));
            if !dry_run && !is_test_hosts {
                if let Ok(self_exe) = std::env::current_exe() {
                    if self_exe != target_exe && target_exe.is_file() {
                        let _ = fs::remove_file(&target_exe);
                        let _ = fs::remove_dir(&install_dir);
                    }
                }
            }
            Ok(0)
        }
    })();

    match result {
        Ok(applied_count) => {
            let status = HelperStatus {
                ok: true,
                action: args.action.as_str().to_string(),
                applied_count,
                updated_at: now_ms(),
                dry_run,
                commands,
                error: None,
            };
            if let Some(sp) = &status_path {
                write_status_atomic(sp, &status);
            }
            Ok(status)
        }
        Err(err) => {
            let status = HelperStatus {
                ok: false,
                action: args.action.as_str().to_string(),
                applied_count: 0,
                updated_at: now_ms(),
                dry_run,
                commands,
                error: Some(err.clone()),
            };
            if let Some(sp) = &status_path {
                write_status_atomic(sp, &status);
            }
            Err(err)
        }
    }
}

fn parse_cli(raw_args: &[String]) -> Result<HelperArgs, String> {
    let mut iter = raw_args.iter();
    let Some(cmd) = iter.next() else {
        return Err("Penggunaan: glass-island-guard <apply|remove|install|uninstall> [--config PATH] [--hosts PATH] [--status PATH] [--dry-run]".to_string());
    };
    let mut action = match cmd.as_str() {
        "apply" => Action::Apply,
        "remove" => Action::Remove,
        "install" => Action::Install,
        "uninstall" => Action::Uninstall,
        other => return Err(format!("Aksi helper tidak dikenal: '{other}'")),
    };

    let mut config = None;
    let mut hosts = None;
    let mut status = None;
    let mut install_dir = None;
    let mut task_name = None;
    let mut user = None;
    let mut dry_run = guard_hosts::is_dry_run();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--installed" if action == Action::Apply => action = Action::InstalledApply,
            "--config" => {
                let v = iter.next().ok_or("Nilai --config tidak diberikan")?;
                config = Some(PathBuf::from(v));
            }
            "--hosts" => {
                let v = iter.next().ok_or("Nilai --hosts tidak diberikan")?;
                hosts = Some(PathBuf::from(v));
            }
            "--status" => {
                let v = iter.next().ok_or("Nilai --status tidak diberikan")?;
                status = Some(PathBuf::from(v));
            }
            "--install-dir" => {
                let v = iter.next().ok_or("Nilai --install-dir tidak diberikan")?;
                install_dir = Some(PathBuf::from(v));
            }
            "--task-name" => {
                let v = iter.next().ok_or("Nilai --task-name tidak diberikan")?;
                task_name = Some(v.clone());
            }
            "--user" => {
                let v = iter.next().ok_or("Nilai --user tidak diberikan")?;
                user = Some(v.clone());
            }
            "--dry-run" => {
                dry_run = true;
            }
            other => return Err(format!("Argumen tidak dikenal: '{other}'")),
        }
    }

    if action == Action::InstalledApply
        && (config.is_none()
            || hosts.is_some()
            || status.is_some()
            || install_dir.is_some()
            || task_name.is_some()
            || user.is_some())
    {
        return Err("Argumen task terpasang tidak valid".into());
    }

    Ok(HelperArgs {
        action,
        config,
        hosts,
        status,
        install_dir,
        task_name,
        user,
        dry_run,
    })
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let parsed = match parse_cli(&raw) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[glass-island-guard] {e}");
            return ExitCode::from(2);
        }
    };

    match execute(&parsed) {
        Ok(st) => {
            if st.dry_run {
                for line in &st.commands {
                    println!("[dry-run] {line}");
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("[glass-island-guard] error: {e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_apply_validates_untrusted_config_and_writes_fake_hosts() {
        let dir = std::env::temp_dir().join(format!("glass-helper-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let fake_hosts = dir.join("hosts");
        let cfg_path = dir.join("guard.json");
        let status_path = dir.join("helper-status.json");
        let orig = "127.0.0.1 localhost\r\n";
        fs::write(&fake_hosts, orig).unwrap();

        // Valid config (defaultList=false agar uji kecil & presisi).
        fs::write(
            &cfg_path,
            r#"{"blocker":{"enabled":true,"defaultList":false,"domains":["example.com","Sub.Test.org"]}}"#,
        )
        .unwrap();

        let status = execute(&HelperArgs {
            action: Action::Apply,
            config: Some(cfg_path.clone()),
            hosts: Some(fake_hosts.clone()),
            status: Some(status_path.clone()),
            install_dir: None,
            task_name: None,
            user: None,
            dry_run: false,
        })
        .unwrap();
        assert!(status.ok);
        assert_eq!(status.applied_count, 2);
        let written = fs::read_to_string(&fake_hosts).unwrap();
        assert!(guard_hosts::is_hosts_applied(
            &written,
            true,
            &["example.com".to_string(), "sub.test.org".to_string()]
        ));
        assert!(status_path.is_file());

        // Untrusted malicious injection config MUST FAIL without modifying hosts!
        fs::write(
            &cfg_path,
            r#"{"blocker":{"enabled":true,"defaultList":false,"domains":["127.0.0.1","bad.com # hijack"]}}"#,
        )
        .unwrap();
        let err = execute(&HelperArgs {
            action: Action::Apply,
            config: Some(cfg_path.clone()),
            hosts: Some(fake_hosts.clone()),
            status: Some(status_path.clone()),
            install_dir: None,
            task_name: None,
            user: None,
            dry_run: false,
        });
        assert!(err.is_err());
        assert_eq!(fs::read_to_string(&fake_hosts).unwrap(), written);

        // Remove action strips only Guard section.
        let removed = execute(&HelperArgs {
            action: Action::Remove,
            config: Some(cfg_path.clone()),
            hosts: Some(fake_hosts.clone()),
            status: Some(status_path.clone()),
            install_dir: None,
            task_name: None,
            user: None,
            dry_run: false,
        })
        .unwrap();
        assert!(removed.ok);
        assert_eq!(removed.applied_count, 0);
        assert_eq!(fs::read_to_string(&fake_hosts).unwrap(), orig);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn helper_install_and_uninstall_dry_run_never_touches_system() {
        let dir = std::env::temp_dir().join(format!("glass-helper-dry-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("guard.json");
        let status_path = dir.join("helper-status.json");
        let fake_hosts = dir.join("hosts");
        fs::write(
            &cfg_path,
            r#"{"blocker":{"enabled":true,"defaultList":false,"domains":["example.com"]}}"#,
        )
        .unwrap();

        let st = execute(&HelperArgs {
            action: Action::Install,
            config: Some(cfg_path.clone()),
            hosts: Some(fake_hosts.clone()),
            status: Some(status_path.clone()),
            install_dir: Some(PathBuf::from(guard_hosts::HELPER_INSTALL_DIR)),
            task_name: Some(guard_hosts::SCHEDULED_TASK_NAME.to_string()),
            user: Some("TESTPC\\user".to_string()),
            dry_run: true,
        })
        .unwrap();
        assert!(st.ok);
        assert!(st.dry_run);
        assert!(st.commands.iter().any(|c| c.contains("GlassIslandGuard")));
        assert!(st.commands.iter().any(|c| c.contains("Program Files")));
        assert!(!fake_hosts.exists());

        let xml = build_task_xml(
            "TESTPC\\user",
            Path::new(r"C:\Program Files\Glass Island Guard\glass-island-guard.exe"),
            &cfg_path,
            &status_path,
        );
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("glass-island-guard.exe"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));

        let un = execute(&HelperArgs {
            action: Action::Uninstall,
            config: Some(cfg_path),
            hosts: Some(fake_hosts),
            status: Some(status_path),
            install_dir: Some(PathBuf::from(guard_hosts::HELPER_INSTALL_DIR)),
            task_name: Some(guard_hosts::SCHEDULED_TASK_NAME.to_string()),
            user: None,
            dry_run: true,
        })
        .unwrap();
        assert!(un.ok);
        assert!(un.dry_run);
        assert!(un.commands.iter().any(|c| c.contains("/delete")));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn helper_apply_with_uninstall_requested_removes_section() {
        let dir = std::env::temp_dir().join(format!("glass-helper-unreq-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let fake_hosts = dir.join("hosts");
        let cfg_path = dir.join("guard.json");
        let orig = "127.0.0.1 localhost\r\n";
        fs::write(&fake_hosts, orig).unwrap();

        guard_hosts::apply_hosts_file_atomic(&fake_hosts, Some(&["example.com".to_string()]))
            .unwrap();
        assert!(fs::read_to_string(&fake_hosts)
            .unwrap()
            .contains("example.com"));

        fs::write(
            &cfg_path,
            r#"{"blocker":{"enabled":false,"defaultList":false,"domains":[],"uninstallRequested":true}}"#,
        )
        .unwrap();
        let st = execute(&HelperArgs {
            action: Action::Apply,
            config: Some(cfg_path),
            hosts: Some(fake_hosts.clone()),
            status: None,
            install_dir: None,
            task_name: Some("GlassIslandGuardTest".to_string()),
            user: None,
            dry_run: false,
        })
        .unwrap();
        assert!(st.ok);
        assert_eq!(fs::read_to_string(&fake_hosts).unwrap(), orig);

        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod config_regression {
    use super::*;
    // [Astra 2026-11-29]
    #[test]
    fn malformed_wrapped_config_is_never_interpreted_as_disabled() {
        for invalid in [r#"{"blocker":{"domains":"invalid"}}"#, r#"{}"#] {
            assert!(serde_json::from_str::<GuardConfigInput>(invalid).is_err());
        }
    }
}

#[cfg(test)]
mod task_plan_regression {
    use super::*;
    // [Astra 2026-11-29]
    #[test]
    fn scheduled_action_pins_its_output_and_ignores_user_environment() {
        let xml = build_task_xml(
            "TEST",
            Path::new(r"C:\Program Files\Glass Island Guard\glass-island-guard.exe"),
            Path::new(r"C:\UserData\guard.json"),
            Path::new(r"C:\UserData\helper-status.json"),
        );
        assert!(xml.contains("apply --installed --config"));
        assert!(!xml.contains("UserData\\helper-status.json"));
    }
}
