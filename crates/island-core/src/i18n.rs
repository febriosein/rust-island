//! Teks antarmuka island dalam bahasa Indonesia & Inggris.
//!
//! Bahasa aktif disimpan per thread (UI thread mengaturnya dari config); test yang berjalan di
//! thread lain tetap memakai bahasa Indonesia.

use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    #[default]
    Id,
    En,
}

thread_local! {
    static LANG: Cell<Lang> = const { Cell::new(Lang::Id) };
}

pub fn set_lang(lang: Lang) {
    LANG.set(lang);
}

pub fn lang() -> Lang {
    LANG.get()
}

/// Teks tetap (tanpa angka/nama).
pub struct Strings {
    pub stopwatch: &'static str,
    pub timer: &'static str,
    pub timer_done: &'static str,
    pub mic_muted: &'static str,
    pub mic_on: &'static str,
    pub device_connected: &'static str,
    pub device_active: &'static str,
    pub charging: &'static str,
    pub not_charging: &'static str,
    pub low_battery: &'static str,
    pub energy_saver_on: &'static str,
    pub energy_saver_off: &'static str,
    pub network: &'static str,
    pub internet: &'static str,
    pub connected: &'static str,
    pub disconnected: &'static str,
    pub unlocked: &'static str,
    pub on: &'static str,
    pub off: &'static str,
    pub camera_in_use: &'static str,
    pub mic_in_use: &'static str,
    pub screen_recording: &'static str,
    pub focus_on: &'static str,
    pub focus_off: &'static str,
    pub drop_files_here: &'static str,
    pub new_notification: &'static str,
    // Menu
    pub pause: &'static str,
    pub play: &'static str,
    pub start_stopwatch: &'static str,
    pub stop_stopwatch: &'static str,
    pub pause_timer: &'static str,
    pub resume_timer: &'static str,
    pub cancel_timer: &'static str,
    pub hide_activity: &'static str,
    pub show_hidden: &'static str,
    pub banners_off: &'static str,
    pub banners_on: &'static str,
    pub settings: &'static str,
    pub hide_island: &'static str,
    pub show_island: &'static str,
    pub restart_island: &'static str,
    /// Tooltip ikon tray selama island tersembunyi.
    pub tray_hidden: &'static str,
    pub tuck_hint: &'static str,
    pub open_config: &'static str,
    pub start_with_windows: &'static str,
    pub quit: &'static str,
    pub config_error: &'static str,
    pub crashed: &'static str,
    // Pengaturan cepat & daya
    pub airplane: &'static str,
    pub bluetooth: &'static str,
    pub wifi: &'static str,
    pub night_light: &'static str,
    pub power_mode: &'static str,
    pub power_efficiency: &'static str,
    pub power_balanced: &'static str,
    pub power_performance: &'static str,
    pub battery_full: &'static str,
    pub hotspot: &'static str,
    pub hotspot_idle: &'static str,
    // Kirim ke HP: pasangan = dua baris (keterangan, lalu yang ditekankan).
    pub send_scan: &'static str,
    pub send_scan_short: &'static str,
    pub send_connected: &'static str,
    pub send_sending: &'static str,
    pub send_sent: &'static str,
    pub send_failed: &'static str,
    pub send_failed_short: &'static str,
    pub send_connect_to: &'static str,
    pub send_connect_wifi: &'static str,
    pub send_same_wifi: &'static str,
    pub send_same_network: &'static str,
    pub send_this_hotspot: &'static str,
    pub send_blocked: (&'static str, &'static str),
    pub send_tap_download: (&'static str, &'static str),
    pub send_look_in_files: (&'static str, &'static str),
    pub send_no_network: (&'static str, &'static str),
    pub send_unreadable: (&'static str, &'static str),
    pub send_too_big: (&'static str, &'static str),
    pub send_other_problem: (&'static str, &'static str),
    pub send_other_way: &'static str,
    pub send_open_firewall: &'static str,
    pub send_stop: &'static str,
}

const ID: Strings = Strings {
    stopwatch: "Stopwatch",
    timer: "Timer",
    timer_done: "Timer selesai",
    mic_muted: "Mikrofon dimatikan",
    mic_on: "Mikrofon aktif",
    device_connected: "Terhubung",
    device_active: "Aktif",
    charging: "Mengisi daya",
    not_charging: "Tidak mengisi daya",
    low_battery: "Baterai lemah",
    energy_saver_on: "Penghemat energi aktif",
    energy_saver_off: "Penghemat energi mati",
    network: "Jaringan",
    internet: "Internet",
    connected: "Tersambung",
    disconnected: "Terputus",
    unlocked: "Terbuka",
    on: "aktif",
    off: "mati",
    camera_in_use: "Kamera dipakai",
    mic_in_use: "Mikrofon dipakai",
    screen_recording: "Layar direkam",
    focus_on: "Fokus dimulai",
    focus_off: "Fokus selesai",
    drop_files_here: "Lepas file di sini",
    new_notification: "Notifikasi baru",
    pause: "Jeda",
    play: "Putar",
    start_stopwatch: "Mulai stopwatch",
    stop_stopwatch: "Hentikan stopwatch",
    pause_timer: "Jeda timer",
    resume_timer: "Lanjutkan timer",
    cancel_timer: "Batalkan timer",
    hide_activity: "Sembunyikan aktivitas ini (atau geser pil)",
    show_hidden: "Tampilkan aktivitas tersembunyi",
    banners_off: "Matikan banner notifikasi",
    banners_on: "Nyalakan banner notifikasi",
    settings: "Pengaturan…",
    hide_island: "Sembunyikan island",
    show_island: "Tampilkan island",
    restart_island: "Mulai ulang island",
    tray_hidden: "Island tersembunyi: klik untuk menampilkan",
    tuck_hint: "Muncul lagi: kursor ke tepi atas",
    open_config: "Buka file config",
    start_with_windows: "Mulai bersama Windows",
    quit: "Keluar",
    config_error: "Config tidak valid",
    crashed: "Island sempat berhenti tak terduga",
    airplane: "Mode pesawat",
    bluetooth: "Bluetooth",
    wifi: "Wi-Fi",
    night_light: "Lampu malam",
    power_mode: "Mode daya",
    power_efficiency: "Hemat daya",
    power_balanced: "Seimbang",
    power_performance: "Performa",
    battery_full: "Terisi penuh",
    hotspot: "Hotspot seluler",
    hotspot_idle: "Belum ada perangkat",
    // Kirim ke HP
    send_scan: "Scan dengan HP",
    send_scan_short: "Scan QR",
    send_connected: "HP tersambung",
    send_sending: "Mengirim…",
    send_sent: "Terkirim",
    send_failed: "Gagal dibagikan",
    send_failed_short: "Gagal",
    send_connect_to: "Sambungkan HP ke",
    send_connect_wifi: "Sambungkan HP ke Wi-Fi",
    send_same_wifi: "Wi-Fi yang sama",
    send_same_network: "jaringan yang sama",
    send_this_hotspot: "hotspot laptop ini",
    send_blocked: ("Izinkan island di", "Windows Firewall"),
    send_tap_download: ("Bila HP bertanya,", "ketuk Unduh"),
    send_look_in_files: ("Ketuk Unduh di HP,", "lalu buka app File"),
    send_no_network: ("Laptop belum", "tersambung ke Wi-Fi"),
    send_unreadable: ("Ada file yang", "tidak bisa dibaca"),
    send_too_big: ("Folder ini lebih", "dari 4 GB"),
    send_other_problem: ("Tutup, lalu klik", "bagikan lagi"),
    send_other_way: "Cara lain",
    send_open_firewall: "Buka Firewall",
    send_stop: "Berhenti berbagi ke HP",
};

const EN: Strings = Strings {
    stopwatch: "Stopwatch",
    timer: "Timer",
    timer_done: "Timer done",
    mic_muted: "Microphone muted",
    mic_on: "Microphone on",
    device_connected: "Connected",
    device_active: "Active",
    charging: "Charging",
    not_charging: "Not charging",
    low_battery: "Low battery",
    energy_saver_on: "Energy saver on",
    energy_saver_off: "Energy saver off",
    network: "Network",
    internet: "Internet",
    connected: "Connected",
    disconnected: "Disconnected",
    unlocked: "Unlocked",
    on: "on",
    off: "off",
    camera_in_use: "Camera in use",
    mic_in_use: "Microphone in use",
    screen_recording: "Screen recording",
    focus_on: "Focus started",
    focus_off: "Focus ended",
    drop_files_here: "Drop files here",
    new_notification: "New notification",
    pause: "Pause",
    play: "Play",
    start_stopwatch: "Start stopwatch",
    stop_stopwatch: "Stop stopwatch",
    pause_timer: "Pause timer",
    resume_timer: "Resume timer",
    cancel_timer: "Cancel timer",
    hide_activity: "Hide this activity (or swipe the pill)",
    show_hidden: "Show hidden activities",
    banners_off: "Turn off notification banners",
    banners_on: "Turn on notification banners",
    settings: "Settings…",
    hide_island: "Hide island",
    show_island: "Show island",
    restart_island: "Restart island",
    tray_hidden: "Island hidden: click to show it",
    tuck_hint: "Back again: point at the top edge",
    open_config: "Open config file",
    start_with_windows: "Start with Windows",
    quit: "Quit",
    config_error: "Invalid config",
    crashed: "The island quit unexpectedly",
    airplane: "Airplane mode",
    bluetooth: "Bluetooth",
    wifi: "Wi-Fi",
    night_light: "Night light",
    power_mode: "Power mode",
    power_efficiency: "Efficiency",
    power_balanced: "Balanced",
    power_performance: "Performance",
    battery_full: "Fully charged",
    hotspot: "Mobile hotspot",
    hotspot_idle: "No devices yet",
    // Kirim ke HP
    send_scan: "Scan with phone",
    send_scan_short: "Scan QR",
    send_connected: "Phone connected",
    send_sending: "Sending…",
    send_sent: "Sent",
    send_failed: "Can't share",
    send_failed_short: "Failed",
    send_connect_to: "Connect your phone to",
    send_connect_wifi: "Connect phone to Wi-Fi",
    send_same_wifi: "the same Wi-Fi",
    send_same_network: "the same network",
    send_this_hotspot: "this laptop's hotspot",
    send_blocked: ("Allow the island in", "Windows Firewall"),
    send_tap_download: ("If your phone asks,", "tap Download"),
    send_look_in_files: ("Tap Download,", "then open Files"),
    send_no_network: ("This laptop isn't", "connected to Wi-Fi"),
    send_unreadable: ("Some files", "can't be read"),
    send_too_big: ("This folder is", "larger than 4 GB"),
    send_other_problem: ("Close this, then", "share again"),
    send_other_way: "Other ways",
    send_open_firewall: "Open Firewall",
    send_stop: "Stop sharing to phone",
};

/// Teks tetap dalam bahasa aktif.
pub fn s() -> &'static Strings {
    match lang() {
        Lang::Id => &ID,
        Lang::En => &EN,
    }
}

pub fn files(n: usize) -> String {
    match lang() {
        Lang::Id => format!("{n} file"),
        Lang::En if n == 1 => "1 file".into(),
        Lang::En => format!("{n} files"),
    }
}

pub fn shelf_title(n: usize) -> String {
    format!("Shelf · {}", files(n))
}

pub fn more(n: usize) -> String {
    match lang() {
        Lang::Id => format!("+{n} lagi"),
        Lang::En => format!("+{n} more"),
    }
}

/// "2 perangkat terhubung" (hotspot seluler).
pub fn devices_connected(n: u32) -> String {
    match lang() {
        Lang::Id => format!("{n} perangkat terhubung"),
        Lang::En if n == 1 => "1 device connected".into(),
        Lang::En => format!("{n} devices connected"),
    }
}

pub fn call_from(app: &str) -> String {
    match lang() {
        Lang::Id => format!("Panggilan · {app}"),
        Lang::En => format!("Call · {app}"),
    }
}

pub fn open_app(app: &str) -> String {
    match lang() {
        Lang::Id => format!("Buka {app}"),
        Lang::En => format!("Open {app}"),
    }
}

pub fn timer_minutes(m: u32) -> String {
    match lang() {
        Lang::Id => format!("Timer {m} menit"),
        Lang::En if m == 1 => "Timer 1 minute".into(),
        Lang::En => format!("Timer {m} minutes"),
    }
}

pub fn hotkey_taken(key: &str) -> String {
    match lang() {
        Lang::Id => format!("Hotkey {key} dipakai app lain"),
        Lang::En => format!("Hotkey {key} is used by another app"),
    }
}

pub fn hotkey_invalid(key: &str) -> String {
    match lang() {
        Lang::Id => format!("Hotkey tidak valid: {key}"),
        Lang::En => format!("Invalid hotkey: {key}"),
    }
}

/// Pemberitahuan versi baru, mis. "Versi baru 1.0.0 tersedia".
pub fn update_available(version: &str) -> String {
    match lang() {
        Lang::Id => format!("Versi baru {version} tersedia"),
        Lang::En => format!("Version {version} available"),
    }
}

/// "1 dari 3 terkirim" (kirim ke HP).
pub fn sent_of(done: usize, all: usize) -> String {
    match lang() {
        Lang::Id => format!("{done} dari {all} terkirim"),
        Lang::En => format!("{done} of {all} sent"),
    }
}

pub fn clear_shelf(n: usize) -> String {
    match lang() {
        Lang::Id => format!("Kosongkan shelf ({})", files(n)),
        Lang::En => format!("Clear shelf ({})", files(n)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_thread_language() {
        assert_eq!(s().timer_done, "Timer selesai");
        std::thread::spawn(|| {
            set_lang(Lang::En);
            assert_eq!(s().timer_done, "Timer done");
            assert_eq!(files(1), "1 file");
            assert_eq!(files(3), "3 files");
            assert_eq!(more(2), "+2 more");
            assert_eq!(update_available("1.0.0"), "Version 1.0.0 available");
        })
        .join()
        .unwrap();
        assert_eq!(lang(), Lang::Id, "thread lain tidak terpengaruh");
        assert_eq!(files(3), "3 file");
        assert_eq!(update_available("1.0.0"), "Versi baru 1.0.0 tersedia");
    }
}
