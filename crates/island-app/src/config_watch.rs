//! Hot reload `config.toml`: thread latar menunggu perubahan folder config
//! (`FindFirstChangeNotificationW`, tanpa polling), membaca ulang file, dan mengirim hasilnya.

use std::path::PathBuf;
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

pub fn spawn(path: PathBuf, mut last_text: String, send: impl Fn(Result<Config, String>) + Send + 'static) {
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
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                if text == last_text {
                    continue;
                }
                last_text = text;
                if last_text.is_empty() && !path.exists() {
                    // File dihapus → kembali ke default (file baru dibuat saat island berikutnya mulai).
                    send(Ok(Config::default()));
                } else {
                    send(Config::parse(&last_text));
                }
            }
            let _ = FindCloseChangeNotification(handle);
        })
        .expect("thread config");
}
