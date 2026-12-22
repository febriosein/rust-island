//! Hot reload `config.toml`: thread latar menunggu perubahan folder config
//! (`FindFirstChangeNotificationW`, tanpa polling), membaca ulang file, dan mengirim hasilnya.

use std::path::{Path, PathBuf};
use std::time::Duration;

use island_config::Config;
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows::core::HSTRING;

/// Editor sering menulis file dalam beberapa langkah; tunggu sampai tenang.
const SETTLE: Duration = Duration::from_millis(150);
/// File yang sedang dikunci app lain (editor, antivirus, sinkronisasi) dicoba lagi selama ±10 dtk.
const RETRY: Duration = Duration::from_millis(250);
const TRIES: u32 = 40;

/// Baca file config; `None` = file tidak ada.
fn read(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    let mut tries = 1;
    loop {
        match island_config::read_bytes(path) {
            Err(_) if tries < TRIES => {
                tries += 1;
                std::thread::sleep(RETRY);
            }
            result => return result,
        }
    }
}

/// Pantau `path`. `last` adalah isi yang sudah diterapkan. Bila file tidak bisa dibaca, yang dikirim
/// adalah error (pengaturan terakhir tetap dipakai), bukan pengaturan bawaan.
pub fn spawn(
    path: PathBuf,
    mut last: Option<Vec<u8>>,
    send: impl Fn(Result<Config, String>) + Send + 'static,
) {
    let Some(dir) = path.parent().map(PathBuf::from) else {
        return;
    };
    std::thread::Builder::new()
        .name("island-config".into())
        .spawn(move || unsafe {
            let filter =
                FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE;
            let Ok(handle) = FindFirstChangeNotificationW(&HSTRING::from(dir.as_os_str()), false, filter)
            else {
                eprintln!("[config] tidak bisa memantau {}", dir.display());
                return;
            };
            loop {
                if WaitForSingleObject(handle, INFINITE) != WAIT_OBJECT_0 {
                    break;
                }
                std::thread::sleep(SETTLE);
                // Buang notifikasi yang menumpuk selama jeda.
                while FindNextChangeNotification(handle).is_ok()
                    && WaitForSingleObject(handle, 0) == WAIT_OBJECT_0
                {}
                let bytes = match read(&path) {
                    Ok(bytes) if bytes == last => continue,
                    Ok(bytes) => bytes,
                    Err(e) => {
                        send(Err(e.to_string()));
                        continue;
                    }
                };
                // File dihapus → kembali ke default (file baru dibuat saat island berikutnya mulai).
                send(match &bytes {
                    Some(b) => island_config::parse_bytes(b),
                    None => Ok(Config::default()),
                });
                last = bytes;
            }
            let _ = FindCloseChangeNotification(handle);
        })
        .expect("thread config");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use std::sync::mpsc;

    /// File yang terkunci atau bukan UTF-8 tidak boleh mengembalikan pengaturan ke bawaan.
    #[test]
    fn unreadable_file_never_resets_settings() {
        let dir = std::env::temp_dir().join(format!("island-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let text = |s: f64| format!("[notifications]\nduration = {s:.1}\n");
        std::fs::write(&path, text(6.0)).unwrap();
        let (tx, rx) = mpsc::channel();
        let applied = island_config::read_bytes(&path).unwrap();
        spawn(path.clone(), applied, move |c| {
            let _ = tx.send(c.map(|c| c.notifications.duration));
        });
        std::thread::sleep(Duration::from_millis(200));
        let next = |wait| rx.recv_timeout(Duration::from_millis(wait));

        // Dikunci saat ditulis: tidak ada kiriman sampai kuncinya lepas, lalu isi yang benar.
        let mut locked = std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        std::io::Write::write_all(&mut locked, text(9.0).as_bytes()).unwrap();
        locked.sync_all().unwrap();
        assert!(next(700).is_err(), "belum ada kiriman selama terkunci");
        drop(locked);
        assert_eq!(next(3000).unwrap(), Ok(9.0));

        // UTF-16: error, bukan bawaan.
        let utf16: Vec<u8> = text(7.0).encode_utf16().flat_map(u16::to_le_bytes).collect();
        std::fs::write(&path, utf16).unwrap();
        assert!(next(3000).unwrap().is_err());

        // Dihapus: memang kembali ke bawaan.
        std::fs::remove_file(&path).unwrap();
        assert_eq!(next(3000).unwrap(), Ok(Config::default().notifications.duration));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
