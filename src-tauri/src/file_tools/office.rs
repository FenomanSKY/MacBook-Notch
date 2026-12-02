use super::{Job, Result, BAD_INPUT, IO};
use base64::Engine;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(120);

pub fn system_exe(name: &str) -> Result<PathBuf> {
    let mut buffer = [0u16; 260];
    let len = unsafe {
        windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut buffer))
    } as usize;
    if len == 0 || len >= buffer.len() {
        return Err(IO);
    }
    Ok(PathBuf::from(String::from_utf16_lossy(&buffer[..len])).join(name))
}

pub fn command(path: &Path) -> Command {
    let mut command = Command::new(path);
    command
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

pub fn wait(child: &mut Child, job: &Job<'_>, timeout: Duration) -> Result<ExitStatus> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|_| IO)? {
            return Ok(status);
        }
        if let Err(error) = job.check().and_then(|()| {
            if start.elapsed() >= timeout {
                Err("timeout")
            } else {
                Ok(())
            }
        }) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}

fn powershell(script: &str) -> Result<Command> {
    let executable = system_exe("WindowsPowerShell/v1.0/powershell.exe")?;
    let command_line = base64::engine::general_purpose::STANDARD.encode(
        script
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let mut command = command(&executable);
    command.args([
        "-NoProfile",
        "-NonInteractive",
        "-Sta",
        "-EncodedCommand",
        &command_line,
    ]);
    Ok(command)
}

// Take ownership only after COM activation yields a new Office server and an empty document collection.
// Never attach to a running automation server. Pass paths as process data, not PowerShell code.
const AUTOMATION: &str = r#"
$ErrorActionPreference = 'Stop'
$word = $env:GI_OFFICE_APP -eq 'WINWORD'
$progId = if ($word) { 'Word.Application' } else { 'PowerPoint.Application' }
$known = @(Get-Process -Name $env:GI_OFFICE_APP -ErrorAction SilentlyContinue)
if (!$word -and $known.Count -ne 0) { exit 13 }
$app = $null
$doc = $null
$owner = $null
$previousSecurity = $null
$previousLinks = $null
$code = 14
try {
    if ($null -eq [Type]::GetTypeFromProgID($progId)) { exit 12 }
    try { $app = New-Object -ComObject $progId } catch { exit 15 }
    # Word activation is single-use, while PowerPoint can reuse an existing server.
    $knownIds = @($known | ForEach-Object { $_.Id })
    $processes = @(Get-Process -Name $env:GI_OFFICE_APP -ErrorAction SilentlyContinue |
        Where-Object { $_.Id -notin $knownIds })
    if ($processes.Count -ne 1 -or !$processes[0].Path -or
        $processes[0].Path -notmatch '\\Microsoft Office\\' -or
        $processes[0].StartTime -lt (Get-Process -Id $PID).StartTime) { exit 13 }
    if ($word) { $collection = $app.Documents } else { $collection = $app.Presentations }
    if ($collection.Count -ne 0 -or ($word -and $app.UserControl)) { exit 13 }
    $owner = $processes[0]
    [IO.File]::WriteAllText($env:GI_OFFICE_OWNER, "$($owner.Id) $($owner.StartTime.Ticks)")
    $previousSecurity = $app.AutomationSecurity
    $app.AutomationSecurity = 3
    if ($word) {
        $app.Visible = $false
        $app.DisplayAlerts = 0
        $previousLinks = $app.Options.UpdateLinksAtOpen
        $app.Options.UpdateLinksAtOpen = $false
        $missing = [Type]::Missing
        $doc = $app.Documents.OpenNoRepairDialog($env:GI_OFFICE_SOURCE, $false, $true, $false,
            'DropPanels-no-password', 'DropPanels-no-password', $false, $missing, $missing,
            $missing, $missing, $false, $false, $missing, $true)
        if ($env:GI_OFFICE_FORMAT -eq 'pdf') {
            $doc.ExportAsFixedFormat($env:GI_OFFICE_OUTPUT, 17)
        } else {
            $doc.SaveAs2($env:GI_OFFICE_OUTPUT, 16)
        }
    } else {
        $app.DisplayAlerts = 1
        $doc = $app.Presentations.Open($env:GI_OFFICE_SOURCE, -1, 0, 0)
        $doc.SaveAs($env:GI_OFFICE_OUTPUT, 32, 0)
    }
    $code = 0
} catch {
    $code = 14
} finally {
    if ($doc) {
        try { if ($word) { $doc.Close(0) } else { $doc.Close() } } catch {}
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($doc)
    }
    if ($app) {
        if ($owner) {
            try { if ($null -ne $previousLinks) { $app.Options.UpdateLinksAtOpen = $previousLinks } } catch {}
            try { if ($null -ne $previousSecurity) { $app.AutomationSecurity = $previousSecurity } } catch {}
            try { if ($collection.Count -eq 0) { if ($word) { $app.Quit(0) } else { $app.Quit() } } } catch {}
        }
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($app)
    }
}
exit $code
"#;

const CLEANUP: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$pair = ([IO.File]::ReadAllText($env:GI_OFFICE_OWNER)).Split(' ')
$p = Get-Process -Id ([int]$pair[0])
if ($p -and $p.StartTime.Ticks -eq [long]$pair[1] -and
    $p.ProcessName -eq $env:GI_OFFICE_APP -and $p.MainWindowHandle -eq 0) {
    Stop-Process -Id $p.Id
}
"#;

fn libreoffice() -> Option<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .map(|p| p.join("LibreOffice/program/soffice.exe"))
        .find(|p| p.is_file())
}

fn convert_libreoffice(
    source: &Path,
    dir: &Path,
    extension: &str,
    job: &Job<'_>,
    error: &'static str,
) -> Result<PathBuf> {
    let exe = libreoffice().ok_or(error)?;
    let profile = tauri::Url::from_directory_path(dir.join("lo-profile")).map_err(|_| IO)?;
    let mut command = command(&exe);
    command
        .arg(format!("-env:UserInstallation={profile}"))
        .args(["--headless", "--norestore"]);
    let filter = if extension == "docx" {
        command.arg("--infilter=writer_pdf_import");
        "docx:Office Open XML Text"
    } else {
        extension
    };
    command
        .args(["--convert-to", filter, "--outdir"])
        .arg(dir)
        .arg(source)
        .env("TEMP", dir)
        .env("TMP", dir);
    let mut child = command.spawn().map_err(|_| IO)?;
    let result = dir
        .join(source.file_name().ok_or(BAD_INPUT)?)
        .with_extension(extension);
    if wait(&mut child, job, TIMEOUT)?.success() && result.is_file() {
        Ok(result)
    } else {
        Err(BAD_INPUT)
    }
}

pub fn convert(
    source: &Path,
    dir: &Path,
    extension: &str,
    powerpoint: bool,
    job: &Job<'_>,
) -> Result<PathBuf> {
    // Give Office a private working file. This also protects source files from Word's PDF reflow,
    // proprietary lock files, accidental SaveAs collisions, and link resolution in the source directory.
    let input_name = format!("input.{}", super::ext(source));
    let input = dir.join(&input_name);
    let mut from = fs::File::open(source).map_err(|_| BAD_INPUT)?;
    if matches!(super::ext(source).as_str(), "docx" | "pptx") {
        use std::io::{Read, Seek};
        let mut header = [0u8; 4];
        from.read_exact(&mut header).map_err(|_| BAD_INPUT)?;
        if header != *b"PK\x03\x04" {
            return Err(BAD_INPUT);
        }
        from.rewind().map_err(|_| BAD_INPUT)?;
    }
    let mut to = fs::File::create(&input).map_err(|_| IO)?;
    std::io::copy(&mut from, &mut to).map_err(|_| IO)?;
    drop(to);
    let output = dir.join(format!("result.{extension}"));
    let owner = dir.join("office-owner");
    let process = if powerpoint { "POWERPNT" } else { "WINWORD" };
    let mut automation = powershell(AUTOMATION)?;
    automation
        .env("GI_OFFICE_APP", process)
        .env("GI_OFFICE_SOURCE", &input)
        .env("GI_OFFICE_OUTPUT", &output)
        .env("GI_OFFICE_OWNER", &owner)
        .env("GI_OFFICE_FORMAT", extension)
        .env("TEMP", dir)
        .env("TMP", dir);
    job.report(1, 4)?;
    let mut child = automation.spawn().map_err(|_| IO)?;
    match wait(&mut child, job, TIMEOUT) {
        Ok(status) if status.success() && output.is_file() => Ok(output),
        Ok(status) if matches!(status.code(), Some(12..=13 | 15)) => convert_libreoffice(
            &input,
            dir,
            extension,
            job,
            match status.code() {
                Some(12) => "officeMissing",
                Some(13) => "officeBusy",
                _ => "officeUnavailable",
            },
        ),
        Ok(_) => Err(BAD_INPUT),
        Err(error) => {
            if owner.is_file() {
                let mut cleanup = powershell(CLEANUP)?;
                let mut helper = cleanup
                    .env("GI_OFFICE_OWNER", owner)
                    .env("GI_OFFICE_APP", process)
                    .env("TEMP", dir)
                    .env("TMP", dir)
                    .spawn()
                    .map_err(|_| IO)?;
                let uncancelled = std::sync::atomic::AtomicBool::new(false);
                let cleanup_job = Job {
                    cancelled: &uncancelled,
                    progress: &|_| {},
                };
                let _ = wait(&mut helper, &cleanup_job, Duration::from_secs(8));
            }
            Err(error)
        }
    }
}
