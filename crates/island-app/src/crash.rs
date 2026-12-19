//! Penanganan crash: setiap panic Rust atau exception native (mis. access violation di driver)
//! ditulis ke `%LOCALAPPDATA%\DynamicIsland\crashes\` (log + minidump untuk exception native),
//! lalu saat island dijalankan lagi pengguna diberi tahu sekali. Maksimal 5 crash disimpan.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Storage::FileSystem::{
    CREATE_ALWAYS, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_MODE,
};
use windows::Win32::System::Diagnostics::Debug::{
    EXCEPTION_POINTERS, MINIDUMP_EXCEPTION_INFORMATION, MiniDumpNormal, MiniDumpWithThreadInfo,
    MiniDumpWriteDump, SetUnhandledExceptionFilter,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId};
use windows::core::HSTRING;

const KEEP: usize = 5;
/// EXCEPTION_EXECUTE_HANDLER: hentikan proses tanpa dialog "berhenti bekerja".
const EXECUTE_HANDLER: i32 = 1;

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn crash_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("DynamicIsland").join("crashes"))
}

fn stamp() -> String {
    format!("{:.0}", island_providers::unix_now())
}

fn header(kind: &str) -> String {
    format!(
        "Dynamic Island {} — {kind}\nwaktu unix: {}\nargumen: {:?}\n\n",
        env!("CARGO_PKG_VERSION"),
        stamp(),
        std::env::args().skip(1).collect::<Vec<_>>()
    )
}

/// Pasang hook panic & filter exception. Dipanggil paling awal di `main`.
pub fn install() {
    let Some(dir) = crash_dir() else { return };
    let _ = DIR.set(dir);
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(dir) = DIR.get() {
            let _ = std::fs::create_dir_all(dir);
            let path = dir.join(format!("crash-{}.log", stamp()));
            if let Ok(mut f) = std::fs::File::create(&path) {
                let thread = std::thread::current();
                let _ = write!(
                    f,
                    "{}panic di thread {:?}: {info}\n\nbacktrace:\n{}\n",
                    header("panic"),
                    thread.name().unwrap_or("?"),
                    std::backtrace::Backtrace::force_capture()
                );
            }
        }
        default(info);
    }));
    unsafe {
        SetUnhandledExceptionFilter(Some(on_exception));
    }
}

unsafe extern "system" fn on_exception(info: *const EXCEPTION_POINTERS) -> i32 {
    let Some(dir) = DIR.get() else {
        return EXECUTE_HANDLER;
    };
    let _ = std::fs::create_dir_all(dir);
    let id = stamp();
    let (code, address) = unsafe {
        info.as_ref()
            .and_then(|p| p.ExceptionRecord.as_ref())
            .map_or((0, 0), |r| {
                (r.ExceptionCode.0 as u32, r.ExceptionAddress as usize)
            })
    };
    if let Ok(mut f) = std::fs::File::create(dir.join(format!("crash-{id}.log"))) {
        let _ = write!(
            f,
            "{}exception native 0x{code:08X} di alamat 0x{address:X}\nminidump: crash-{id}.dmp\n",
            header("exception")
        );
    }
    unsafe { write_minidump(&dir.join(format!("crash-{id}.dmp")), info) };
    EXECUTE_HANDLER
}

unsafe fn write_minidump(path: &Path, info: *const EXCEPTION_POINTERS) {
    unsafe {
        let Ok(file) = CreateFileW(
            &HSTRING::from(path.as_os_str()),
            GENERIC_WRITE.0,
            FILE_SHARE_MODE(0),
            None,
            CREATE_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            None,
        ) else {
            return;
        };
        let exception = MINIDUMP_EXCEPTION_INFORMATION {
            ThreadId: GetCurrentThreadId(),
            ExceptionPointers: info as *mut _,
            ClientPointers: false.into(),
        };
        let _ = MiniDumpWriteDump(
            GetCurrentProcess(),
            GetCurrentProcessId(),
            file,
            MiniDumpNormal | MiniDumpWithThreadInfo,
            Some(&exception),
            None,
            None,
        );
        let _ = windows::Win32::Foundation::CloseHandle(file);
    }
}

/// Crash yang belum dilaporkan ke pengguna (sejak dilihat terakhir). Menandai semuanya sudah
/// dilihat dan menghapus yang lama (sisakan 5).
pub fn take_unseen() -> Option<PathBuf> {
    take_unseen_in(DIR.get()?)
}

fn take_unseen_in(dir: &Path) -> Option<PathBuf> {
    let mut logs: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "log"))
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .collect();
    logs.sort();
    while logs.len() > KEEP {
        let (_, old) = logs.remove(0);
        let _ = std::fs::remove_file(old.with_extension("dmp"));
        let _ = std::fs::remove_file(old);
    }
    let marker = dir.join("seen");
    let seen = std::fs::metadata(&marker).and_then(|m| m.modified()).ok();
    let newest = logs.last()?;
    if seen.is_some_and(|s| s >= newest.0) {
        return None;
    }
    let _ = std::fs::write(&marker, b"");
    Some(newest.1.clone())
}

/// `--crash-test panic|seh` (pengembangan): memicu crash untuk menguji penanganannya.
pub fn test(kind: &str) {
    match kind {
        "seh" => unsafe {
            windows::Win32::System::Diagnostics::Debug::RaiseException(0xC000_0005, 0, None);
        },
        _ => panic!("uji crash (--crash-test)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unseen_crash_reported_once_and_old_ones_pruned() {
        let dir = std::env::temp_dir().join(format!("island-crash-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(take_unseen_in(&dir), None, "tanpa crash");
        for i in 0..7 {
            std::fs::write(dir.join(format!("crash-{i}.log")), "x").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::fs::write(dir.join("crash-6.dmp"), "dump").unwrap();
        let newest = take_unseen_in(&dir).expect("crash baru");
        assert_eq!(newest.file_name().unwrap(), "crash-6.log");
        let logs = std::fs::read_dir(&dir)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "log"))
            .count();
        assert_eq!(logs, KEEP, "yang lama dihapus");
        assert_eq!(take_unseen_in(&dir), None, "hanya dilaporkan sekali");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
