//! Installer Island untuk Windows.
//!
//! - Dipasang per pengguna di `%LOCALAPPDATA%\Programs\Dynamic Island` (tanpa hak admin; nama
//!   folder lama dipertahankan agar versi baru memperbarui instalasi yang ada).
//! - Shortcut Start Menu (island & Pengaturan), entri di Pengaturan → Aplikasi terpasang
//!   (HKCU), dan `uninstall.exe`.
//! - "Mulai bersama Windows" disimpan di config island (island menyelaraskannya sendiri) dan
//!   langsung didaftarkan di kunci Run dengan format yang sama dengan island.
//! - Memasang ulang/memperbarui: island yang sedang berjalan dari folder itu ditutup dulu.
//!
//! Argumen (otomasi & uji): `--quiet` (tanpa dialog), `--dir <folder>`, `--no-system` (tanpa
//! shortcut, registry, dan config), `--autostart`, `--launch`, `--uninstall`, `--purge` (hapus
//! juga pengaturan & data saat uninstall).
//! Kode keluar: 0 berhasil, 1 gagal, 2 dibatalkan.

#![windows_subsystem = "windows"]

use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteTreeW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
    WaitForSingleObject,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellExecuteW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{
    IDOK, IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_OKCANCEL, MB_SETFOREGROUND,
    MB_YESNO, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, MessageBoxW, SW_SHOWNORMAL,
};
use windows::core::{HSTRING, Interface, PCWSTR, PWSTR, w};

const APP: &str = "Island untuk Windows";
/// Nama folder instalasi. Tetap nama lama agar versi baru memperbarui instalasi yang ada.
const DIR_NAME: &str = "Dynamic Island";
/// Shortcut versi lama (0.9.0, sebelum ganti nama) yang dibersihkan saat memperbarui / menghapus.
const LEGACY_SHORTCUTS: [&str; 2] = ["Dynamic Island.lnk", "Dynamic Island Settings.lnk"];
const VERSION: &str = env!("CARGO_PKG_VERSION");
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DynamicIsland";
/// Sama dengan `system::RUN_KEY` / `RUN_VALUE` di island.
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "DynamicIsland";
/// Program yang ditutup sebelum file ditimpa / dihapus.
const EXES: [&str; 3] = ["island.exe", "island-settings.exe", "islandctl.exe"];
const UNINSTALLER: &str = "uninstall.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// File yang dipasang, dikompres DEFLATE oleh `packaging\build-dist.ps1`.
static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));

#[derive(Default)]
struct Opts {
    quiet: bool,
    dir: Option<PathBuf>,
    no_system: bool,
    autostart: bool,
    launch: bool,
    uninstall: bool,
    purge: bool,
    /// Uninstaller yang sudah disalin ke %TEMP%: folder yang dihapus.
    from: Option<PathBuf>,
}

enum Outcome {
    Done,
    Cancelled,
}

fn main() {
    let opts = parse_args();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let result = if opts.uninstall {
        uninstall(&opts)
    } else {
        install(&opts)
    };
    let code = match result {
        Ok(Outcome::Done) => 0,
        Ok(Outcome::Cancelled) => 2,
        Err(e) => {
            if !opts.quiet {
                message(
                    &format!("{}\n\n{e:#}", t("Terjadi kesalahan.", "Something went wrong.")),
                    MB_OK | MB_ICONERROR,
                );
            }
            eprintln!("{e:#}");
            1
        }
    };
    std::process::exit(code);
}

fn parse_args() -> Opts {
    let mut o = Opts::default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--quiet" => o.quiet = true,
            "--dir" => o.dir = args.next().map(PathBuf::from),
            "--no-system" => o.no_system = true,
            "--autostart" => o.autostart = true,
            "--launch" => o.launch = true,
            "--uninstall" => o.uninstall = true,
            "--purge" => o.purge = true,
            "--from" => o.from = args.next().map(PathBuf::from),
            _ => {}
        }
    }
    // uninstall.exe yang dijalankan tanpa argumen (mis. dari Explorer) berarti uninstall.
    if exe_name().eq_ignore_ascii_case(UNINSTALLER) {
        o.uninstall = true;
    }
    o
}

fn exe_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default()
}

// ------------------------------------------------------------------ teks & dialog

fn indonesian() -> bool {
    // LANG_INDONESIAN = 0x21.
    unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x21 }
}

fn t(id: &'static str, en: &'static str) -> &'static str {
    if indonesian() { id } else { en }
}

fn message(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let title = HSTRING::from(format!("{APP} {VERSION}"));
    unsafe { MessageBoxW(None, &HSTRING::from(text), &title, style | MB_SETFOREGROUND) }
}

fn confirm(text: &str) -> bool {
    message(text, MB_OKCANCEL | MB_ICONINFORMATION) == IDOK
}

fn yes(text: &str) -> bool {
    message(text, MB_YESNO | MB_ICONQUESTION) == IDYES
}

// ------------------------------------------------------------------ paket

fn unpack() -> Result<Vec<(String, Vec<u8>)>> {
    if PAYLOAD.is_empty() {
        return Ok(Vec::new());
    }
    let mut raw = Vec::new();
    flate2::read::DeflateDecoder::new(PAYLOAD)
        .read_to_end(&mut raw)
        .context(t("paket installer rusak", "the installer package is corrupted"))?;
    let mut p = 0usize;
    let mut take = |n: usize| -> Result<&[u8]> {
        let s = raw
            .get(p..p + n)
            .context(t("paket installer rusak", "the installer package is corrupted"))?;
        p += n;
        Ok(s)
    };
    let count = u32::from_le_bytes(take(4)?.try_into()?) as usize;
    let mut files = Vec::with_capacity(count);
    for _ in 0..count {
        let len = u16::from_le_bytes(take(2)?.try_into()?) as usize;
        let name = String::from_utf8(take(len)?.to_vec())?;
        if name.contains(['/', '\\', ':']) || name.starts_with('.') {
            bail!("nama file tidak sah di paket: {name}");
        }
        let size = u64::from_le_bytes(take(8)?.try_into()?) as usize;
        files.push((name, take(size)?.to_vec()));
    }
    Ok(files)
}

// ------------------------------------------------------------------ lokasi

fn env_dir(var: &str) -> Result<PathBuf> {
    std::env::var_os(var)
        .map(PathBuf::from)
        .with_context(|| format!("%{var}% tidak ada"))
}

fn default_dir() -> Result<PathBuf> {
    Ok(env_dir("LOCALAPPDATA")?.join("Programs").join(DIR_NAME))
}

fn start_menu() -> Result<PathBuf> {
    Ok(env_dir("APPDATA")?.join(r"Microsoft\Windows\Start Menu\Programs"))
}

fn shortcuts() -> Result<[(PathBuf, &'static str, &'static str); 2]> {
    let menu = start_menu()?;
    Ok([
        (menu.join(format!("{APP}.lnk")), "island.exe", APP),
        (
            menu.join(t(
                "Island untuk Windows — Pengaturan.lnk",
                "Island untuk Windows — Settings.lnk",
            )),
            "island-settings.exe",
            t("Pengaturan Island untuk Windows", "Island untuk Windows settings"),
        ),
    ])
}

/// Semua nama shortcut yang pernah dibuat installer (semua bahasa + nama lama sebelum 0.9.1).
fn all_shortcut_paths() -> Result<Vec<PathBuf>> {
    let menu = start_menu()?;
    let current = [
        format!("{APP}.lnk"),
        "Island untuk Windows — Pengaturan.lnk".to_string(),
        "Island untuk Windows — Settings.lnk".to_string(),
    ];
    Ok(current
        .iter()
        .map(String::as_str)
        .chain(LEGACY_SHORTCUTS)
        .map(|n| menu.join(n))
        .collect())
}

// ------------------------------------------------------------------ pasang

fn install(o: &Opts) -> Result<Outcome> {
    let files = unpack()?;
    if files.is_empty() {
        bail!(t(
            "Paket installer ini kosong. Buat installer lewat packaging\\build-dist.ps1.",
            "This installer package is empty. Build it with packaging\\build-dist.ps1."
        ));
    }
    let dir = match &o.dir {
        Some(d) => d.clone(),
        None => default_dir()?,
    };
    if !o.quiet
        && !confirm(&format!(
            "{}\n\n{}\n{}\n\n{}",
            t(
                "Pasang Island untuk Windows untuk pengguna ini?",
                "Install Island untuk Windows for this user?"
            ),
            t("Lokasi:", "Location:"),
            dir.display(),
            t(
                "Tidak perlu hak administrator.",
                "No administrator rights are needed."
            )
        ))
    {
        return Ok(Outcome::Cancelled);
    }
    if !close_running(&dir, o.quiet)? {
        return Ok(Outcome::Cancelled);
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("membuat {}", dir.display()))?;
    let mut total = 0u64;
    for (name, data) in &files {
        let path = dir.join(name);
        std::fs::write(&path, data).with_context(|| format!("menulis {}", path.display()))?;
        total += data.len() as u64;
    }
    let me = std::env::current_exe()?;
    let uninstaller = dir.join(UNINSTALLER);
    if !same_file(&me, &uninstaller) {
        std::fs::copy(&me, &uninstaller).context("menyalin uninstaller")?;
    }
    total += std::fs::metadata(&uninstaller).map_or(0, |m| m.len());

    let island = dir.join("island.exe");
    if !o.no_system {
        let icon = dir.join("island.ico");
        // Shortcut lama (nama sebelumnya) tidak dibiarkan dobel setelah memperbarui.
        for old in LEGACY_SHORTCUTS {
            let _ = std::fs::remove_file(start_menu()?.join(old));
        }
        for (lnk, exe, desc) in shortcuts()? {
            create_shortcut(&lnk, &dir.join(exe), &icon, desc)?;
        }
        register_uninstall(&dir, total)?;
        let autostart = if o.quiet {
            o.autostart
        } else {
            yes(t(
                "Jalankan Island otomatis saat Windows dimulai?\n\n(Bisa diubah kapan saja di Settings → Umum.)",
                "Start Island automatically with Windows?\n\n(You can change this anytime in Settings → General.)",
            ))
        };
        if autostart {
            enable_autostart(&island)?;
        }
    }
    let launch = if o.quiet {
        o.launch
    } else {
        yes(t(
            "Island untuk Windows sudah terpasang. Jalankan sekarang?",
            "Island untuk Windows is installed. Run it now?",
        ))
    };
    if launch {
        unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &HSTRING::from(island.as_os_str()),
                PCWSTR::null(),
                &HSTRING::from(dir.as_os_str()),
                SW_SHOWNORMAL,
            );
        }
    }
    Ok(Outcome::Done)
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn create_shortcut(lnk: &Path, target: &Path, icon: &Path, desc: &str) -> Result<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(parent) = target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(parent.as_os_str()))?;
        }
        link.SetIconLocation(&HSTRING::from(icon.as_os_str()), 0)?;
        link.SetDescription(&HSTRING::from(desc))?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(lnk.as_os_str()), true)?;
    }
    Ok(())
}

/// Kunci HKCU yang dibuka untuk ditulis; ditutup saat keluar scope.
struct Key(HKEY);

impl Key {
    fn create(path: &str) -> Result<Self> {
        let mut key = HKEY::default();
        let r = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(path),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut key,
                None,
            )
        };
        if r != ERROR_SUCCESS {
            bail!("registry {path}: {r:?}");
        }
        Ok(Self(key))
    }

    fn set(&self, name: &str, value: &str) -> Result<()> {
        let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
        let bytes: Vec<u8> = wide.iter().flat_map(|c| c.to_le_bytes()).collect();
        let r = unsafe { RegSetValueExW(self.0, &HSTRING::from(name), None, REG_SZ, Some(&bytes)) };
        if r != ERROR_SUCCESS {
            bail!("registry {name}: {r:?}");
        }
        Ok(())
    }

    fn set_dword(&self, name: &str, value: u32) -> Result<()> {
        let r = unsafe {
            RegSetValueExW(
                self.0,
                &HSTRING::from(name),
                None,
                REG_DWORD,
                Some(&value.to_le_bytes()),
            )
        };
        if r != ERROR_SUCCESS {
            bail!("registry {name}: {r:?}");
        }
        Ok(())
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn register_uninstall(dir: &Path, bytes: u64) -> Result<()> {
    let k = Key::create(UNINSTALL_KEY)?;
    let uninstaller = dir.join(UNINSTALLER);
    k.set("DisplayName", APP)?;
    k.set("DisplayVersion", VERSION)?;
    k.set("Publisher", "rust-island")?;
    k.set("DisplayIcon", &dir.join("island.ico").display().to_string())?;
    k.set("InstallLocation", &dir.display().to_string())?;
    k.set(
        "UninstallString",
        &format!("\"{}\" --uninstall", uninstaller.display()),
    )?;
    k.set(
        "QuietUninstallString",
        &format!("\"{}\" --uninstall --quiet", uninstaller.display()),
    )?;
    k.set_dword("NoModify", 1)?;
    k.set_dword("NoRepair", 1)?;
    k.set_dword("EstimatedSize", (bytes / 1024) as u32)?;
    Ok(())
}

/// Simpan "Mulai bersama Windows" di config island, lalu daftarkan langsung di kunci Run (island
/// akan menyelaraskannya lagi setiap kali dijalankan).
fn enable_autostart(island: &Path) -> Result<()> {
    if let Some(path) = island_config::default_path() {
        let loaded = island_config::load_or_create(&path);
        // Config yang rusak tidak ditimpa: biarkan pengguna memperbaikinya lewat island.
        if loaded.error.is_none() {
            let mut config = loaded.config;
            config.general.autostart = true;
            island_config::save(&path, &config).context("menyimpan config")?;
        }
    }
    Key::create(RUN_KEY)?.set(RUN_VALUE, &format!("\"{}\"", island.display()))
}

// ------------------------------------------------------------------ proses berjalan

fn image_path(pid: u32) -> Option<PathBuf> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

fn in_dir(path: &Path, dir: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
    path.parent().is_some_and(|p| norm(p) == norm(dir))
}

/// Proses island (island, Settings, islandctl) yang berjalan dari `dir`.
fn running_in(dir: &Path) -> Vec<u32> {
    let me = unsafe { GetCurrentProcessId() };
    let mut found = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return found;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let pid = e.th32ProcessID;
            if pid != me
                && let Some(path) = image_path(pid)
                && in_dir(&path, dir)
                && path
                    .file_name()
                    .is_some_and(|n| EXES.iter().any(|x| n.to_string_lossy().eq_ignore_ascii_case(x)))
            {
                found.push(pid);
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    found
}

/// Tutup island yang berjalan dari `dir` (setelah bertanya). `false` bila pengguna membatalkan.
fn close_running(dir: &Path, quiet: bool) -> Result<bool> {
    let pids = running_in(dir);
    if pids.is_empty() {
        return Ok(true);
    }
    if !quiet
        && !confirm(t(
            "Island sedang berjalan dan akan ditutup untuk melanjutkan.",
            "Island is running and will be closed to continue.",
        ))
    {
        return Ok(false);
    }
    for pid in pids {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) {
                let _ = TerminateProcess(h, 0);
                let _ = WaitForSingleObject(h, 5000);
                let _ = CloseHandle(h);
            }
        }
    }
    Ok(true)
}

// ------------------------------------------------------------------ hapus

fn uninstall(o: &Opts) -> Result<Outcome> {
    let me = std::env::current_exe()?;
    let Some(dir) = o.from.clone().or_else(|| me.parent().map(Path::to_path_buf)) else {
        bail!("folder instalasi tidak diketahui");
    };
    // uninstall.exe tidak bisa menghapus dirinya sendiri selagi berjalan: jalankan salinan dari
    // %TEMP% yang menghapus folder instalasi, lalu salinan itu dihapus setelah keluar.
    if o.from.is_none() {
        let temp = std::env::temp_dir().join(format!("DynamicIsland-uninstall-{}.exe", std::process::id()));
        std::fs::copy(&me, &temp).context("menyalin uninstaller ke TEMP")?;
        let mut cmd = Command::new(&temp);
        cmd.arg("--uninstall").arg("--from").arg(&dir);
        for (flag, on) in [
            ("--quiet", o.quiet),
            ("--no-system", o.no_system),
            ("--purge", o.purge),
        ] {
            if on {
                cmd.arg(flag);
            }
        }
        cmd.spawn().context("menjalankan uninstaller")?;
        return Ok(Outcome::Done);
    }

    if !o.quiet
        && !confirm(t(
            "Hapus Island untuk Windows dari PC ini?",
            "Remove Island untuk Windows from this PC?",
        ))
    {
        schedule_self_delete(&me);
        return Ok(Outcome::Cancelled);
    }
    if !close_running(&dir, o.quiet)? {
        schedule_self_delete(&me);
        return Ok(Outcome::Cancelled);
    }
    for name in EXES
        .iter()
        .chain(&[UNINSTALLER, "island.ico", "LICENSE-Inter.txt"])
    {
        let path = dir.join(name);
        if path.exists() {
            // Bisa saja masih terkunci sesaat setelah prosesnya ditutup.
            let mut tries = 0;
            while std::fs::remove_file(&path).is_err() && tries < 20 {
                std::thread::sleep(std::time::Duration::from_millis(150));
                tries += 1;
            }
        }
    }
    let _ = std::fs::remove_dir(&dir); // hanya bila kosong
    if !o.no_system {
        for lnk in all_shortcut_paths()? {
            let _ = std::fs::remove_file(lnk);
        }
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(UNINSTALL_KEY));
        }
        if run_value().is_some_and(|v| v.to_lowercase().contains(&dir.to_string_lossy().to_lowercase())) {
            unsafe {
                let _ = RegDeleteKeyValueW(
                    HKEY_CURRENT_USER,
                    &HSTRING::from(RUN_KEY),
                    &HSTRING::from(RUN_VALUE),
                );
            }
        }
    }
    let purge = if o.quiet {
        o.purge
    } else {
        yes(t(
            "Hapus juga pengaturan dan data Island (config, log, status timer)?\n\nPilih \"No\" bila ingin memasangnya lagi nanti dengan pengaturan yang sama.",
            "Also delete Island settings and data (config, logs, timer state)?\n\nChoose \"No\" to keep them for a later reinstall.",
        ))
    };
    if purge {
        for var in ["APPDATA", "LOCALAPPDATA"] {
            if let Ok(base) = env_dir(var) {
                let _ = std::fs::remove_dir_all(base.join("DynamicIsland"));
            }
        }
    }
    if !o.quiet {
        message(
            t(
                "Island untuk Windows sudah dihapus.",
                "Island untuk Windows has been removed.",
            ),
            MB_OK | MB_ICONINFORMATION,
        );
    }
    schedule_self_delete(&me);
    Ok(Outcome::Done)
}

fn run_value() -> Option<String> {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(RUN_KEY),
            None,
            KEY_READ,
            &mut key,
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let r = RegQueryValueExW(
            key,
            &HSTRING::from(RUN_VALUE),
            None,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        );
        let _ = RegCloseKey(key);
        (r == ERROR_SUCCESS).then(|| {
            let n = (len as usize / 2).min(buf.len());
            String::from_utf16_lossy(&buf[..n])
                .trim_end_matches('\0')
                .to_string()
        })
    }
}

/// Salinan uninstaller di %TEMP% dihapus sesaat setelah keluar.
fn schedule_self_delete(me: &Path) {
    let in_temp = me.starts_with(std::env::temp_dir());
    if in_temp {
        let _ = Command::new("cmd")
            .arg("/c")
            .raw_arg(format!(
                "ping 127.0.0.1 -n 3 >nul & del /f /q \"{}\"",
                me.display()
            ))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dir_matching_ignores_case_and_trailing_slash() {
        let dir = Path::new(r"C:\Users\A\AppData\Local\Programs\Dynamic Island\");
        assert!(in_dir(
            Path::new(r"c:\users\a\appdata\local\programs\dynamic island\island.exe"),
            dir
        ));
        assert!(!in_dir(Path::new(r"C:\Other\island.exe"), dir));
    }

    #[test]
    fn empty_payload_unpacks_to_nothing() {
        // Build biasa (tanpa ISLAND_SETUP_PAYLOAD) menghasilkan paket kosong.
        if PAYLOAD.is_empty() {
            assert!(unpack().unwrap().is_empty());
        }
    }
}
