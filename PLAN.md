# Plan Proyek: Dynamic Island untuk Windows (Rust)

> Status: **v1.1** · Dibuat: 19 Desember 2026 · Nama kerja: `dynamicrust`
> · **Fase 0–8 selesai — versi 0.9.2 (kandidat rilis)** (lihat hasil di [Roadmap](#8-roadmap-per-fase) dan `docs/adr/`)
>
> Tujuan: membuat "island" bergaya Dynamic Island iPhone untuk Windows 11, ditulis 100% dengan Rust,
> dengan fitur selengkap mungkin dan animasi yang sama halusnya dengan iPhone.

---

## Daftar Isi

1. [Ringkasan](#1-ringkasan)
2. [Rahasia "smooth seperti iPhone"](#2-rahasia-smooth-seperti-iphone)
3. [Pemetaan fitur iPhone → Windows](#3-pemetaan-fitur-iphone--windows)
4. [Arsitektur teknis](#4-arsitektur-teknis)
5. [Spesifikasi visual & gerak](#5-spesifikasi-visual--gerak)
6. [Interaksi pengguna](#6-interaksi-pengguna)
7. [Struktur proyek & dependensi](#7-struktur-proyek--dependensi)
8. [Roadmap per fase](#8-roadmap-per-fase)
9. [Target performa & cara mengukur](#9-target-performa--cara-mengukur)
10. [Strategi testing](#10-strategi-testing)
11. [Risiko & keterbatasan](#11-risiko--keterbatasan)
12. [Prasyarat lingkungan development](#12-prasyarat-lingkungan-development)
13. [Keputusan yang perlu dikonfirmasi](#13-keputusan-yang-perlu-dikonfirmasi)

---

## 1. Ringkasan

Sebuah aplikasi latar belakang (tray app) yang menampilkan **pil hitam** di tengah atas layar. Pil ini
berubah bentuk (morph) secara mulus untuk menampilkan *aktivitas langsung*: musik yang sedang diputar,
timer, notifikasi, perubahan volume, status baterai, perangkat Bluetooth tersambung, indikator
kamera/mikrofon, dan lain-lain — sama seperti Dynamic Island di iPhone.

**Keputusan teknis inti:**

| Aspek | Pilihan |
|---|---|
| Bahasa | Rust (stable, toolchain MSVC) |
| Binding OS | [`windows`](https://github.com/microsoft/windows-rs) crate 0.101 (Win32 + WinRT resmi dari Microsoft) |
| Jendela | Win32 murni: borderless, topmost, transparan per-piksel, tidak mencuri fokus |
| Komposisi | DirectComposition (DComp) + swapchain "for composition" (alpha premultiplied) |
| Bentuk island | Shader HLSL berbasis **SDF** (signed distance field) di Direct3D 11 |
| Konten (teks, ikon, gambar) | Direct2D + DirectWrite + WIC di device D3D11 yang sama |
| Animasi | Mesin **spring analitik** sendiri (gaya SwiftUI: `response` + `dampingFraction`) |
| Data sistem | API resmi Windows: GSMTC (media), WASAPI (audio), Power, WTS, NetworkInformation, dll. |
| Settings UI | Proses & exe terpisah (`island-settings.exe`) dengan `egui` |
| Ekstensi | API named pipe (JSON) agar app/skrip lain bisa membuat "Live Activity" sendiri |
| Target OS | Windows 11 (build 22000+), fallback Windows 10 opsional |

**Kenapa bukan alternatif lain?**

| Opsi | Kelebihan | Kekurangan | Keputusan |
|---|---|---|---|
| Win32 + DComp + D3D11 + D2D | Alpha per-piksel native, vsync presisi, teks DirectWrite asli Windows, RAM kecil, kontrol penuh | Kode lebih banyak | ✅ **Dipilih** |
| wgpu + winit | Modern, lintas platform | Transparansi di Windows butuh swapchain berbasis DComp; render teks terpisah; kontrol flag `WS_EX_*` terbatas | ❌ |
| Tauri / WebView2 | UI cepat dibuat dengan CSS | RAM 100–200 MB, timing animasi tidak bisa dikontrol presisi, bukan "native Rust" | ❌ |
| Slint / egui / iced | UI native Rust | Efek morph, blur, gooey harus custom; jendela transparan topmost merepotkan | ❌ untuk island, ✅ egui untuk Settings |
| Skia (`skia-safe`) | Grafik 2D sangat lengkap | Build berat, binary besar, tetap perlu interop DComp | Cadangan jika D2D kurang |

---

## 2. Rahasia "smooth seperti iPhone"

Kehalusan Dynamic Island bukan dari satu trik, tapi gabungan prinsip berikut. Semuanya wajib di plan ini:

1. **Spring berbasis fisika, bukan easing berdurasi tetap.** Gerakan punya massa dan sedikit
   *overshoot* (memantul) yang alami.
2. **Bisa diinterupsi.** Jika user mengklik saat animasi masih berjalan, target berubah tetapi
   **posisi dan kecepatan saat ini dipertahankan** — tidak ada lompatan.
3. **Solver analitik** (rumus tertutup), bukan integrasi Euler → hasil identik di 60 Hz, 144 Hz, atau 240 Hz.
4. **Sinkron dengan vblank.** Waktu animasi diambil dari *prediksi waktu tampil frame berikutnya*
   (`DwmGetCompositionTimingInfo`), bukan dari timer → tidak ada *judder*.
5. **HWND tidak pernah di-resize saat animasi.** Jendela berukuran tetap (sebesar ukuran maksimum
   island + margin bayangan); yang dianimasikan adalah bentuk di dalamnya. Resize jendela tiap frame
   adalah penyebab utama patah-patah di aplikasi sejenis.
6. **Bentuk dari SDF.** Anti-aliasing analitik → tepi selalu tajam-halus di semua DPI; efek *gooey*
   (pil terbelah menjadi pil + lingkaran seperti iPhone saat 2 aktivitas) didapat gratis via *smooth-min*.
7. **Transisi konten ala Apple:** konten lama memudar + blur + mengecil, konten baru masuk sedikit
   terlambat (±60–80 ms) dengan blur → tajam. Elemen yang sama di dua tampilan (mis. album art kecil →
   besar) **berpindah dan membesar** (*matched geometry*), tidak sekadar cross-fade.
8. **Satu sumber kebenaran geometri:** lebar, tinggi, radius sudut, posisi semuanya diturunkan dari
   state spring yang sama → bentuk tidak pernah "patah".
9. **Micro-interaction:** hover sedikit membesar, ditekan sedikit mengempis (*squish*), alert memantul.
10. **Render hanya saat perlu, tanpa alokasi di frame loop** → CPU 0% saat diam, tanpa jitter.

---

## 3. Pemetaan fitur iPhone → Windows

Legenda status: ✅ bisa penuh · ⚠️ terbatas / butuh syarat · 🔬 perlu riset · ➖ tidak ada API, lewat plugin

| # | Fitur di iPhone | Versi di Windows | Sumber data / API | Fase | Status |
|---|---|---|---|---|---|
| 1 | Island idle (pil hitam) | Pil di tengah atas layar; sembunyi otomatis saat app fullscreen/game | Win32, `SHQueryUserNotificationState` | 1 | ✅ |
| 2 | **Now Playing** — compact: album art + waveform; expanded: judul, artis, progress, kontrol | Sama persis, untuk semua app yang mendukung SMTC (Spotify, Chrome/Edge/YouTube, Apple Music for Windows, Media Player, dll.) | `Windows.Media.Control` (GSMTC), WASAPI loopback + FFT, WIC | 2 | ✅ |
| 3 | Timer & Stopwatch (cincin oranye) | Timer/stopwatch bawaan island, bisa dikendalikan dari island, hotkey, atau CLI | Internal | 5 | ✅ |
| 4 | Panggilan masuk / sedang menelepon | Deteksi dari notifikasi panggilan (Teams, WhatsApp, Discord); tombol membuka app | `UserNotificationListener` | 5 | ⚠️ tidak bisa angkat telepon langsung |
| 5 | Live Activities pihak ketiga & notifikasi | Mirror notifikasi Windows ke island + API IPC untuk app/skrip | `UserNotificationListener`, named pipe | 5, 7 | ✅ tanpa identity; dipicu event jendela toast, bukan polling ([ADR 0004](docs/adr/0004-notifikasi-identity.md), [ADR 0010](docs/adr/0010-fitur-lanjutan.md)) |
| 6 | Face ID | Animasi gembok saat sesi di-lock/unlock (Windows Hello sendiri tidak bisa diakses) | `WTSRegisterSessionNotification` | 3 | ⚠️ analog |
| 7 | Charging, baterai lemah, Low Power Mode | Colok/cabut charger, baterai 20%/10%, Energy Saver | `RegisterPowerSettingNotification`, `GetSystemPowerStatus` | 3 | ✅ |
| 8 | AirPods tersambung (+ baterai) | Headset / perangkat audio Bluetooth tersambung; baterai *best-effort* | `IMMNotificationClient`, `DeviceWatcher`, properti baterai BT | 3 | ⚠️ baterai tidak selalu tersedia |
| 9 | Silent mode switch | HUD mute speaker & mute mikrofon | `IAudioEndpointVolume` | 3 | ✅ |
| 10 | HUD volume & brightness | HUD volume bergaya island; brightness untuk layar laptop | `IAudioEndpointVolumeCallback`, WMI `WmiMonitorBrightnessEvent` | 3 | ✅ volume, ⚠️ brightness hanya panel internal |
| 11 | Indikator kamera (hijau) / mikrofon (oranye) | Sama, titik indikator di sisi kanan island | Registry `CapabilityAccessManager\ConsentStore` + `RegNotifyChangeKeyValue` | 5 | ✅ (API tidak resmi) |
| 12 | Focus mode | Sesi Focus Windows 11 | `Windows.UI.Shell.FocusSessionManager` | 5 | ✅ tanpa identity; banner dibisukan selama Focus |
| 13 | AirDrop | **File shelf**: drag file ke island, simpan sementara, drag keluar; tombol Nearby Share | OLE `IDropTarget`/`DoDragDrop`, `IDataTransferManagerInterop` | 5 | ✅ analog |
| 14 | Screen recording (titik merah) | Deteksi perekaman layar | ConsentStore `graphicsCapture*` | 5 | ⚠️ hanya Windows.Graphics.Capture, bukan DXGI duplication |
| 15 | Personal Hotspot / koneksi | Wi-Fi tersambung/terputus (+SSID), Ethernet, hotspot seluler + jumlah perangkat | `NetworkInformation`, `WlanConnectionProfileDetails`, `NetworkOperatorTetheringManager` | 3 | ✅ (SSID butuh izin lokasi di Win11 24H2+) |
| 16 | Multi-aktivitas: pil + lingkaran terpisah (gooey) | Sama persis | Internal (SDF smooth-min) | 4 | ✅ |
| 17 | Tap / long-press / swipe | Hover, klik, klik kanan, scroll, touch & pen | `WM_POINTER*` | 1 | ✅ sentuh & pena menyusul setelah 0.9.1 ([ADR 0019](docs/adr/0019-monitor-sentuh-seek.md)) |
| 18 | Maps, Apple Pay, skor olahraga, ojek online | Tidak ada API di Windows → lewat plugin IPC | Named pipe | 7 | ➖ |
| 19 | *(bonus desktop)* Caps Lock / Num Lock | Indikator saat ditekan | Raw Input (pasif, tanpa hook, tanpa merekam ketikan) | 3 | ✅ |
| 20 | *(bonus desktop)* Jadwal meeting berikutnya | Lewat plugin IPC (Outlook/Google Calendar) | Named pipe | 7 | ➖ |

---

## 4. Arsitektur teknis

### 4.1 Gambaran besar

```mermaid
flowchart LR
    subgraph Providers["Providers (thread latar)"]
        M[Media GSMTC]
        A[Audio WASAPI + FFT]
        V[Volume / Device]
        P[Power / Baterai]
        N[Network]
        S[Session lock]
        NT[Notifikasi]
        PR[Privasi cam/mic]
        T[Timer]
        IPC[Named pipe IPC]
    end

    Providers -- ActivityEvent via channel + PostMessage --> UI

    subgraph UI["UI thread (satu thread, tanpa lock)"]
        SM[State machine + scheduler]
        L[Layout engine]
        AN[Animation engine - spring]
        R[Renderer]
    end

    SM --> L --> AN --> R
    R --> D3D[D3D11 SDF shape]
    R --> D2D[D2D / DirectWrite konten]
    D3D --> SC[Swapchain for composition]
    D2D --> SC
    SC --> DC[DirectComposition] --> DWM[DWM / layar]
    Input[Win32 input] --> SM
```

### 4.2 Lapisan jendela (`island-platform`)

- `CreateWindowExW` dengan:
  - `WS_POPUP` (tanpa border)
  - `WS_EX_TOPMOST` — selalu di atas
  - `WS_EX_TOOLWINDOW` — tidak muncul di taskbar & Alt+Tab
  - `WS_EX_NOACTIVATE` — klik island **tidak mencuri fokus** dari app yang sedang dipakai
  - `WS_EX_NOREDIRECTIONBITMAP` — konten 100% dari DirectComposition
- DPI: `PER_MONITOR_AWARE_V2` via manifest; tangani `WM_DPICHANGED`.
- Multi-monitor: tampil di monitor utama (default), ikut monitor app aktif, atau satu monitor pilihan
  ([ADR 0019](docs/adr/0019-monitor-sentuh-seek.md)). "Ikut kursor" tidak dibuat: butuh memantau
  gerakan mouse terus-menerus, padahal island harus tidur total saat diam.
- Deteksi fullscreen: `SHQueryUserNotificationState` + bandingkan rect jendela foreground dengan rect
  monitor; event-driven via `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)`. Bila app aktif ada di monitor
  lain, yang diperiksa adalah jendela teratas di monitor island.
- Tegaskan ulang `HWND_TOPMOST` saat foreground berubah (agar tidak tertutup window topmost lain).
- **Click-through (diputuskan di Fase 0, [ADR 0002](docs/adr/0002-click-through.md)):** jendela visual
  `WS_EX_LAYERED | WS_EX_TRANSPARENT` (tembus klik total) + jendela "hit" tak terlihat yang
  mengikuti bentuk pil dengan `SetWindowRgn`. `SetWindowRgn` langsung pada jendela visual ditolak
  karena ikut memotong konten DirectComposition (bayangan hilang).
- Pemulihan: `WM_DISPLAYCHANGE`, sleep/resume, restart explorer (`TaskbarCreated`), device GPU hilang
  (`DXGI_ERROR_DEVICE_REMOVED` → buat ulang device).

### 4.3 Pipeline rendering (`island-render`)

Setup sekali:

1. `D3D11CreateDevice` dengan `D3D11_CREATE_DEVICE_BGRA_SUPPORT` (wajib untuk interop D2D).
2. `IDXGIFactory2::CreateSwapChainForComposition` — `FLIP_SEQUENTIAL`, `B8G8R8A8_UNORM`,
   `DXGI_ALPHA_MODE_PREMULTIPLIED`, flag `FRAME_LATENCY_WAITABLE_OBJECT`, `SetMaximumFrameLatency(1)`.
3. DComp: `CreateTargetForHwnd` → visual → `SetContent(swapchain)` → `Commit`.
4. D2D: `ID2D1Device` dari `IDXGIDevice` → `ID2D1DeviceContext` → target bitmap dari back buffer.

Per frame (hanya saat ada animasi atau konten berubah):

1. **Step animasi** → geometri saat ini (rect pil, radius, lingkaran kedua, faktor gooey, transform konten).
2. **D3D11:** clear transparan → gambar *fullscreen quad* dengan shader SDF (bentuk + bayangan halus).
3. **D2D:** clip ke geometri pil → gambar lapisan konten. Tiap "view" konten di-cache sebagai bitmap
   (dirender ulang hanya jika isinya berubah), lalu digambar dengan transform + opacity +
   efek `GaussianBlur` saat transisi.
4. `Present(1, 0)`.

Teks: DirectWrite dengan font **Inter** variabel yang di-embed (cadangan: Segoe UI Variable),
anti-aliasing **grayscale** (ClearType tidak cocok untuk permukaan transparan). Ikon digambar dengan
kode, termasuk animasinya (play↔pause morph, petir charging, gembok lock/unlock).

Sketsa shader bentuk (HLSL):

```hlsl
cbuffer Island : register(b0) {
    float4 pill;    // center.xy, halfSize.xy (px)
    float4 bubble;  // center.xy, radius, enabled
    float  radius;  // radius sudut pil
    float  gooey;   // k smooth-min (px) untuk efek lengket saat membelah/menyatu
    float  shadowAlpha;
    float  shadowSpread;
};

float sdRoundBox(float2 p, float2 b, float r) {
    float2 q = abs(p) - b + r;
    return length(max(q, 0)) + min(max(q.x, q.y), 0) - r;
}

float smin(float a, float b, float k) {
    float h = saturate(0.5 + 0.5 * (b - a) / k);
    return lerp(b, a, h) - k * h * (1 - h);
}

float4 main(float4 pos : SV_Position) : SV_Target {
    float2 p = pos.xy;
    float d = sdRoundBox(p - pill.xy, pill.zw, radius);
    if (bubble.w > 0) {
        float dc = length(p - bubble.xy) - bubble.z;
        d = gooey > 0.001 ? smin(d, dc, gooey) : min(d, dc);
    }
    float fill   = saturate(0.5 - d / fwidth(d));                 // AA analitik
    float shadow = shadowAlpha * saturate(1 - d / shadowSpread);  // bayangan lembut
    float a = fill + shadow * (1 - fill);
    return float4(0, 0, 0, a);  // hitam, premultiplied
}
```

### 4.4 Mesin animasi (`island-anim`)

Spring analitik dengan parameter seperti SwiftUI: `response` (detik, "kecepatan") dan
`damping_fraction` (<1 memantul, =1 kritis). Nilai disimpan sebagai *displacement* terhadap target,
sehingga **retarget** cukup: `x0 = nilai_sekarang - target_baru`, `v0 = kecepatan_sekarang`, `t = 0`.

```rust
pub struct Spring { pub response: f32, pub damping: f32 }

impl Spring {
    /// (displacement, velocity) pada waktu t dari kondisi awal (x0, v0).
    pub fn eval(&self, x0: f32, v0: f32, t: f32) -> (f32, f32) {
        let w0 = std::f32::consts::TAU / self.response;
        let z = self.damping.min(1.0);
        if z < 1.0 {
            let wd = w0 * (1.0 - z * z).sqrt();
            let (a, b) = (x0, (v0 + z * w0 * x0) / wd);
            let e = (-z * w0 * t).exp();
            let (s, c) = (wd * t).sin_cos();
            let x = e * (a * c + b * s);
            let v = e * ((b * wd - z * w0 * a) * c - (a * wd + z * w0 * b) * s);
            (x, v)
        } else {
            let (a, b) = (x0, v0 + w0 * x0);
            let e = (-w0 * t).exp();
            ((a + b * t) * e, (b - w0 * (a + b * t)) * e)
        }
    }
}
```

Di atasnya:

- `Animated<T>` untuk `f32`, `Point`, `Size`, `Rect`, `Color` (warna diinterpolasi di ruang linear/OKLab).
- **Settle detection:** berhenti jika |x| < 0,01 px dan |v| < 0,1 px/s → loop render tidur.
- Delay & stagger per elemen (konten masuk setelah bentuk mulai melebar).
- **Matched geometry:** elemen dengan `key` sama di tampilan lama dan baru → frame-nya di-spring,
  bukan di-fade.
- **Reduced motion:** jika "Animation effects" Windows dimatikan, gunakan cross-fade singkat.

### 4.5 Model aktivitas & state machine (`island-core`)

Model meniru konsep ActivityKit (compact leading/trailing, minimal, expanded) agar perilakunya sama:

```rust
pub struct Activity {
    pub id: ActivityId,
    pub source: Source,                 // Media, Timer, Notification, System, Plugin(..)
    pub priority: Priority,             // Critical > High > Normal > Low
    pub compact: Compact { leading: Element, trailing: Element },
    pub minimal: Element,               // tampilan lingkaran kecil saat split
    pub expanded: Expanded { leading: Element, trailing: Element, center: Element, bottom: Element },
    pub tint: Color,
    pub lifetime: Lifetime,             // Persistent | Transient(Duration)
}

pub enum Element {
    Row(Vec<Element>), Column(Vec<Element>), Spacer,
    Text { key: Key, text: String, style: TextStyle, marquee: bool },
    Image { key: Key, image: ImageRef, size: Size, corner: f32 },
    Icon { key: Key, glyph: Glyph, color: Color, anim: Option<IconAnim> },
    Progress { key: Key, value: f32, tint: Color, style: ProgressStyle }, // Bar | Ring
    Waveform { key: Key, bands: BandsRef, tint: Color },
    Button { key: Key, action: Action, child: Box<Element> },
}
```

State machine:

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Compact: aktivitas mulai
    Compact --> Idle: aktivitas selesai
    Compact --> Expanded: klik / long-press
    Expanded --> Compact: klik luar / timeout / mouse keluar
    Compact --> Split: aktivitas ke-2 mulai
    Split --> Compact: salah satu selesai
    Split --> Expanded: klik pil atau lingkaran
    Idle --> Alert: HUD (volume, charging, ...)
    Compact --> Alert
    Split --> Alert
    Alert --> Idle: selesai (kembali ke state sebelumnya)
    Alert --> Compact
    Alert --> Split
    Idle --> Hidden: fullscreen / pengguna menyembunyikan
    Hidden --> Idle
```

Scheduler: maksimal 2 aktivitas tampil (primer + minimal, seperti iPhone); sisanya antre berdasarkan
prioritas lalu waktu terbaru. Alert bersifat sementara dan selalu kembali ke state sebelumnya.

### 4.6 Model threading

- **UI thread (STA):** message loop Win32 + state machine + render. Semua data scene dimiliki satu thread
  → tanpa mutex di jalur render.
- **Provider:** runtime `tokio` (multi-thread). Callback WinRT/COM mengirim `ProviderEvent` lewat
  `crossbeam_channel`, lalu `PostMessageW(hwnd, WM_APP_PROVIDER)` untuk membangunkan UI thread.
- **Audio capture thread:** prioritas MMCSS "Audio", FFT, hasil band dikirim lewat triple-buffer/atomic.
- **Loop utama:**

```text
loop:
    jika sedang animasi:
        MsgWaitForMultipleObjectsEx([frame_latency_waitable], INFINITE, QS_ALLINPUT)
    jika tidak:
        GetMessage (tidur total, CPU 0%)
    proses semua pesan Win32 + event provider
    step state machine
    jika dirty atau animasi berjalan: step spring (waktu = prediksi vblank berikutnya) → render → present
```

Hasil spike S3 ([ADR 0003](docs/adr/0003-frame-pacing.md)): waitable swapchain menjadi default
(0 frame terlewat dari 956 @144 Hz); `DCompositionWaitForCompositorClock` tersedia sebagai opsi.

### 4.7 Provider data (`island-providers`)

| Provider | Detail implementasi |
|---|---|
| **Media** | `GlobalSystemMediaTransportControlsSessionManager::RequestAsync`; event `CurrentSessionChanged`, `MediaPropertiesChanged`, `PlaybackInfoChanged`, `TimelinePropertiesChanged`. Posisi lagu diekstrapolasi lokal dari `LastUpdatedTime` (update timeline dari GSMTC jarang). Kontrol: `TryTogglePlayPauseAsync`, `TrySkipNext/PreviousAsync`, `TryChangePlaybackPositionAsync`. Thumbnail → WIC → bitmap D2D; **warna dominan** (k-means pada 32×32) untuk tint waveform & progress. Buka app sumber via `shell:AppsFolder\<AUMID>`. |
| **Visualizer** | WASAPI loopback pada endpoint render default → mono → FFT 1024 (`rustfft`) → 4–6 band logaritmik → smoothing attack/release. Opsi: *process loopback* (Windows 11) agar hanya audio app pemutar yang dianalisis. Hanya aktif saat musik diputar & island terlihat. |
| **Volume & device** | `IAudioEndpointVolume::RegisterControlChangeNotify` (volume, mute); endpoint capture untuk mute mikrofon; `IMMNotificationClient` untuk perangkat audio baru/berganti (headset BT). |
| **Power** | `RegisterPowerSettingNotification`: `GUID_ACDC_POWER_SOURCE`, `GUID_BATTERY_PERCENTAGE_REMAINING`, status energy saver → `WM_POWERBROADCAST`. |
| **Session** | `WTSRegisterSessionNotification` → `WTS_SESSION_LOCK/UNLOCK` → animasi gembok. |
| **Network** | `NetworkInformation::NetworkStatusChanged` + SSID dari `WlanConnectionProfileDetails`. |
| **Brightness** | Power setting `GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS` (layar laptop); WMI ditolak, lihat [ADR 0007](docs/adr/0007-hud-sistem.md). |
| **Keyboard lock** | Raw Input (`RIDEV_INPUTSINK`) hanya untuk mendeteksi toggle Caps/Num Lock. Tidak ada hook, tidak merekam ketikan. |
| **Privasi** | Pantau `HKCU\...\CapabilityAccessManager\ConsentStore\{webcam,microphone,graphicsCapture*}` (termasuk subkey `NonPackaged`); `LastUsedTimeStop == 0` berarti sedang dipakai. |
| **Notifikasi** | `UserNotificationListener` → banner di island; filter per-app; deteksi notifikasi panggilan masuk. Tanpa identity: daftar dibaca saat jendela toast ShellExperienceHost muncul (WinEvent hook), bukan polling; dengan identity: event `NotificationChanged`. |
| **Timer** | Internal; persist ke disk agar selamat dari restart. |
| **File shelf** | `RegisterDragDrop` (`IDropTarget`), drag keluar via `DoDragDrop`, Share via `IDataTransferManagerInterop::ShowShareUIForWindow`. |

Semua provider mengimplementasikan trait yang sama dan bisa dimatikan dari Settings:

```rust
pub trait Provider: Send + 'static {
    fn name(&self) -> &'static str;
    fn run(self: Box<Self>, ctx: ProviderCtx) -> anyhow::Result<()>; // kirim ActivityEvent lewat ctx
    fn on_action(&self, _action: &Action) {}                        // tombol di island ditekan
}
```

### 4.8 API eksternal / plugin (`island-ipc`, `island-sdk`)

- Named pipe `\\.\pipe\dynamic-island-<user>` dengan ACL hanya untuk user saat ini.
- Protokol JSON per baris, berversi (`"v": 1`). Operasi: `activity.start`, `activity.update`,
  `activity.end`, `alert.show`, `subscribe` (menerima event tombol).
- Batas ukuran pesan & gambar, rate limit, validasi skema.
- Crate `island-sdk` + CLI `island` + contoh PowerShell, Python, Node.

```json
{"v":1,"op":"activity.start","id":"build-42","priority":"normal","tint":"#34C759",
 "compact":{"leading":{"icon":"build"},"trailing":{"text":"62%"}},
 "expanded":{"center":{"text":"Build proyek"},"bottom":{"progress":0.62}}}
```

### 4.9 Konfigurasi, tray, startup

- Konfigurasi TOML di `%APPDATA%\DynamicIsland\config.toml`, hot-reload (crate `notify`).
- Tray icon (`Shell_NotifyIconW`): Settings, Jeda, Mulai ulang, Keluar.
- Single instance via named mutex; autostart via MSIX StartupTask (atau `HKCU\...\Run` untuk versi portable).
- Hotkey global (`RegisterHotKey`), mis. `Win+Alt+I` untuk expand/collapse.
- Log `tracing` ke `%LOCALAPPDATA%\DynamicIsland\logs` (rolling), panic hook menulis crash log.
- Bahasa UI: Indonesia & Inggris.

---

## 5. Spesifikasi visual & gerak

Ukuran dalam DIP (otomatis dikali skala DPI monitor). Ini **nilai awal**; akan di-tune dengan
membandingkan rekaman slow-motion 240 fps iPhone asli dengan rekaman layar island kita.

> **Diperbarui (ADR 0014):** ukuran dan spring di bawah sudah diganti dengan nilai hasil ukur
> rekaman Dynamic Island iPhone 14 Pro (diam 126×37, terbuka 372, `RESIZE` 0,75/0,79, dst.).
> Lihat [`docs/analisis-dynamic-island.md`](docs/analisis-dynamic-island.md). Tabel di bawah
> disimpan sebagai catatan rencana awal.

| Presentasi | Ukuran (L × T) | Radius sudut |
|---|---|---|
| Idle | 120 × 34 | kapsul (T/2) |
| Compact | 220–320 × 34 (tergantung konten) | kapsul |
| Minimal (lingkaran saat split) | 34 × 34, jarak 8 dari pil | lingkaran |
| Alert / HUD | 300 × 40 | kapsul |
| Expanded | 400 × 96–200 | 32–44, sudut kontinu |
| Posisi | tengah atas, offset 10 DIP | opsi `style = "notch"`: menempel ke tepi atas ([ADR 0020](docs/adr/0020-notch-menyerap-test-render.md)) |

Parameter spring awal (`response` detik, `damping_fraction`):

| Gerakan | response | damping | Catatan |
|---|---|---|---|
| Expand | 0,50 | 0,78 | sedikit memantul |
| Collapse | 0,42 | 0,90 | lebih cepat, hampir tanpa pantulan |
| Ubah ukuran compact / ganti konten | 0,38 | 0,82 | |
| Split / merge (gooey) | 0,55 | 0,72 | `gooey` k: 12 px → 0 saat terpisah |
| Hover membesar | 0,25 | 0,85 | skala 1,00 → 1,04 |
| Tekan (squish) | 0,20 | 1,00 | skala → 0,96 |
| Alert bounce | 0,35 | 0,65 | pantulan lebih terasa |

Transisi konten: keluar = opacity 1→0, blur 0→8 px, skala 1→0,85 (±150 ms); masuk = delay 50–80 ms,
opacity 0→1, blur 8→0 px, skala 0,9→1 dengan spring. Elemen ber-`key` sama memakai matched geometry.

Mockup tata letak:

```text
Compact (media)
 ╭──────────────────────────────╮
 │ [art]                 ▂▅▇▃▆ │
 ╰──────────────────────────────╯

Split (media + timer)
 ╭───────────────────────╮  ╭───╮
 │ [art]          ▂▅▇▃  │  │ ◔ │
 ╰───────────────────────╯  ╰───╯

Expanded (media)
 ╭────────────────────────────────────────╮
 │  [ ART ]   Judul Lagu            ▂▅▇▃  │
 │            Nama Artis                  │
 │  1:24 ━━━━━━━━━━━━●──────────── -2:10  │
 │            ⏮        ⏸        ⏭         │
 ╰────────────────────────────────────────╯

Alert (volume)
 ╭──────────────────────────────────╮
 │ 🔊   ━━━━━━━━━━━━━━──────────    │
 ╰──────────────────────────────────╯
```

Warna: hitam pekat `#000000` (ikonik Dynamic Island), bayangan halus opsional agar terlihat di
wallpaper terang. Aksen mengikuti konteks: hijau (charging/telepon), oranye (timer/mikrofon),
warna dominan album art (media).

---

## 6. Interaksi pengguna

| Aksi | Hasil (default, bisa diubah di Settings) |
|---|---|
| Hover | Island sedikit membesar (lift) |
| Klik kiri | Expand / collapse |
| Klik album art (saat terbuka) | Buka app sumber (mis. Spotify) |
| Klik kanan | Menu konteks aktivitas (sembunyikan, settings) |
| Klik tengah | Play/pause |
| Scroll | Ubah volume; `Shift`+scroll = seek |
| Drag file ke island | Masuk file shelf |
| Touch & pena: tap / long-press / swipe | Buka app / expand / sembunyikan aktivitas sementara (seperti iPhone); swipe ke atas = tutup |
| Mouse keluar ±1,5 detik | Auto-collapse |

Mode "persis iPhone" tersedia: klik = buka app, tahan = expand.

---

## 7. Struktur proyek & dependensi

```text
dynamicrust/
├─ Cargo.toml                 # workspace
├─ crates/
│  ├─ island-share/           # kirim file ke HP: QR, server HTTP lokal, ZIP
│  ├─ island-app/             # binary: main, wiring, message loop, tray, single instance
│  ├─ island-core/            # Activity, Element, state machine, scheduler, layout (Rust murni, tanpa Windows)
│  ├─ island-anim/            # spring, Animated<T>, transisi, matched geometry (Rust murni)
│  ├─ island-render/          # D3D11, DXGI, DComp, D2D, DirectWrite, WIC, shader SDF
│  ├─ island-platform/        # jendela, hit-test, DPI, monitor, fullscreen, hotkey, input
│  ├─ island-providers/       # media, audio, volume, power, network, session, notifikasi, privasi, timer, shelf
│  ├─ island-ipc/             # protokol API (tipe, validasi, batas); server ada di island-app
│  ├─ island-config/          # skema config, load/save, hot reload
│  ├─ island-settings/        # UI Settings (egui), exe terpisah island-settings.exe
│  └─ island-sdk/             # library klien + CLI `islandctl`
├─ shaders/island.hlsl
├─ tools/anim-lab/            # alat dev: slider parameter spring + slow motion 0,1x
├─ assets/                    # ikon app, ikon animasi
├─ packaging/                 # AppxManifest.xml, skrip MSIX & signing
└─ docs/adr/                  # catatan keputusan arsitektur (hasil spike Fase 0)
```

`island-core` dan `island-anim` sengaja **tanpa dependensi Windows** agar bisa di-unit-test cepat.

> **Kondisi saat ini (setelah Fase 6):** crate yang ada: `island-anim`, `island-core`,
> `island-config`, `island-ipc`, `island-providers`, `island-app`, `island-settings`, `island-sdk`,
> plus `spikes/` dan `examples/api/`. Renderer
> dan lapisan platform masih modul di `island-app` (pemecahan ditunda; Settings tidak
> membutuhkannya karena memakai egui).
>
> Renderer: `crates/island-app/src/render/` (shader `island.hlsl`); platform: `src/window.rs`.

Dependensi utama:

| Crate | Fungsi |
|---|---|
| `windows`, `windows-core` | Semua API Win32 & WinRT (fitur: Direct3D11, Dxgi, Direct2D, DirectWrite, DirectComposition, Imaging, Media_Audio, Media_Control, Devices, Networking_Connectivity, UI_Notifications_Management, UI_Shell, System_Power, dll.) |
| `tokio` | Runtime untuk provider |
| `crossbeam-channel` | Kanal provider → UI |
| `rustfft` | FFT visualizer |
| `serde`, `serde_json`, `toml` | Config & IPC |
| `notify` | Hot reload config |
| `wmi` | Event brightness |
| `tracing`, `tracing-subscriber`, `tracing-appender` | Logging |
| `anyhow`, `thiserror` | Error handling |
| `eframe` / `egui` | Hanya untuk aplikasi Settings |

Shader HLSL dikompilasi saat build (`build.rs` memanggil `fxc` dari Windows SDK) dan di-embed dengan
`include_bytes!`, dengan fallback `D3DCompile` saat runtime.

---

## 8. Roadmap per fase

Ukuran: S = kecil, M = sedang, L = besar. **MVP = Fase 0–2** (+ HUD volume dari Fase 3).

### Fase 0 — Fondasi & spike teknis (M)

Tujuan: menghilangkan risiko teknis terbesar sebelum membangun di atasnya.

- Workspace Cargo, CI GitHub Actions (`windows-latest`: fmt, clippy, test).
- **S1:** jendela transparan topmost + DComp + pil SDF; cek AA di wallpaper terang & gelap.
- **S2:** click-through — bandingkan opsi A vs B (bagian 4.2), pilih satu.
- **S3:** frame pacing — waitable swapchain vs `DCompositionWaitForCompositorClock`; ukur dengan PresentMon di 60 Hz & refresh tinggi.
- **S4:** package identity (sparse package) → apakah `UserNotificationListener` bisa diakses.
- **S5:** GSMTC + thumbnail dari Spotify dan Chrome di exe biasa.

**Selesai jika:** pil hitam tampil, klik → expand dengan spring tanpa frame drop (PresentMon), dan
keputusan S2–S4 tercatat di `docs/adr/`.

**✅ Hasil Fase 0 (19 Des 2026):**

| Spike | Hasil | ADR |
|---|---|---|
| S1 jendela + SDF + D2D | ✅ Transparan per-piksel, teks tajam, gooey split; CPU diam 0 ms; RAM ±57 MB; exe 242 KB | [0001](docs/adr/0001-stack-render.md) |
| S2 click-through | ✅ Mode overlay dipilih (24/24 titik uji lulus, bayangan tetap tampil) | [0002](docs/adr/0002-click-through.md) |
| S3 frame pacing | ✅ Waitable swapchain: 956 frame @144 Hz, 0 terlewat (release) | [0003](docs/adr/0003-frame-pacing.md) |
| S4 notifikasi | ✅ Baca tanpa identity; ❌ event real-time tanpa identity → polling | [0004](docs/adr/0004-notifikasi-identity.md) |
| S5 media GSMTC | ✅ Metadata, album art (WIC, 8–14 ms), warna dominan, play/pause (1 ms), event status & timeline — tanpa identity | [0005](docs/adr/0005-media-gsmtc.md) |

Belum dikerjakan: uji PresentMon, uji di monitor 60 Hz, uji notifikasi dengan package identity
(butuh Developer Mode atau sertifikat), event ganti lagu (`MediaPropertiesChanged`).

Masukan untuk Fase 2 dari S5: posisi lagu harus diekstrapolasi lokal (Chrome jarang
melaporkannya), event GSMTC datang ganda (perlu dedupe), dan album art bisa 16:9 (perlu crop tengah).

### Fase 1 — Engine inti (L)

- Platform: DPI per-monitor, multi-monitor, fullscreen hide, topmost, display change, device-lost recovery.
- Renderer: shape SDF, teks, ikon, gambar, clip, blur transition, cache bitmap konten.
- Animasi: spring, `Animated<T>`, retarget, delay/stagger, matched geometry, reduced motion.
- Layout engine untuk `Element`.
- State machine + scheduler; input hover/klik/long-press/klik kanan/scroll/touch.
- `tools/anim-lab` + debug overlay (FPS, frame time) via hotkey.

**Selesai jika:** aktivitas dummy berpindah Idle ↔ Compact ↔ Expanded ↔ Split dengan morph halus;
0 frame drop di 60 & 144 Hz; CPU idle 0%; unit test spring & state machine lulus.

### Fase 2 — Now Playing (L) · fitur andalan

- Provider GSMTC lengkap (pergantian sesi, banyak sesi → pilih yang terakhir aktif).
- Album art + warna dominan, visualizer WASAPI + FFT, judul marquee.
- Tampilan compact / minimal / expanded; kontrol play/pause/next/prev, seek bar yang bisa di-drag.
- Transisi ganti lagu (album art cross-fade + pantulan kecil); buka app sumber.

**Selesai jika:** berfungsi dengan Spotify, Chrome/Edge (YouTube), Media Player; akurasi seek ±1 detik;
visualizer < 1% CPU.

**✅ Hasil Fase 1 + 2 (19 Des 2026, dikerjakan bersamaan):**

| Bagian | Status | Catatan |
|---|---|---|
| Model, scheduler, bentuk, layout, scene (`island-core`) | ✅ | Rust murni, 25 unit test |
| Matched geometry, blur + fade + skala saat muncul/keluar, retarget | ✅ | Album art & bar berpindah compact ↔ expanded |
| Input: hover, klik, tahan (long-press), klik kanan (menu), klik tengah, geser progress | ✅ | Auto-collapse 1,6 dtk setelah kursor keluar |
| Split + efek gooey dengan aktivitas kedua (stopwatch, `Ctrl+Alt+S`) | ✅ | Stopwatch = cicilan awal Fase 5 |
| Sembunyi otomatis saat app fullscreen, topmost, DPI/layar berubah, GPU hilang | ✅ | Jalur GPU-hilang belum diuji nyata |
| Reduced motion (ikuti "Animation effects" Windows) | ✅ | Spring tanpa pantulan, tanpa blur |
| Provider GSMTC (pilih sesi, dedupe, ekstrapolasi posisi) | ✅ | |
| Album art (crop tengah, WIC) + warna dominan untuk tint | ✅ | |
| Visualizer WASAPI loopback + FFT | ✅ | Hanya aktif saat musik diputar & bar terlihat |
| Marquee judul, kontrol prev/play/next, seek, buka app sumber | ✅ | |
| Performa | ✅ | 0–2 frame terlewat dari ±2680 @144 Hz; CPU diam 0%; musik + visualizer **±0,8%** satu core setelah optimasi bar DirectComposition ([ADR 0008](docs/adr/0008-bar-dcomp.md)); angka 0,31% di versi awal salah ukur ([ADR 0006](docs/adr/0006-pipeline-konten.md)) |
| `tools/anim-lab` (GUI) | ➖ diganti | Opsi `--slowmo <faktor>` + overlay FPS (`Ctrl+Alt+F`) |
| Gesture sentuh, `Shift`+scroll, pilihan monitor | ✅ | Dikerjakan setelah 0.9.1 ([ADR 0019](docs/adr/0019-monitor-sentuh-seek.md)) |
| Uji dengan Spotify/YouTube sungguhan di island | ⏳ | Butuh musik diputar oleh pengguna |
| RAM | ⚠️ | ±70–77 MB (target 60 MB) — dioptimalkan di Fase 8 |

### Fase 3 — HUD sistem (M)

Volume & mute, mute mikrofon, perangkat audio/headset tersambung (+ baterai best-effort),
charging/baterai lemah/energy saver, Wi-Fi/Ethernet, animasi lock/unlock, Caps/Num Lock,
brightness laptop. *(Eksperimental, default mati: menyembunyikan flyout volume bawaan Windows.)*

**Selesai jika:** tiap HUD tampil sebagai Alert lalu kembali mulus ke state sebelumnya, tidak
bentrok dengan aktivitas media.

**✅ Hasil Fase 3 (19 Des 2026)** — detail di [ADR 0007](docs/adr/0007-hud-sistem.md):

| HUD | Status | Diuji dengan event nyata |
|---|---|---|
| Volume & mute (+ scroll di pil = volume) | ✅ | ✅ callback volume |
| Mute mikrofon | ✅ | ⏳ jalur kode sama dengan volume |
| Perangkat output / headset tersambung | ✅ | ⏳ butuh headset |
| Charger, baterai lemah (20/10/5%), penghemat energi | ✅ | ⏳ butuh cabut/colok charger |
| Wi-Fi / Ethernet | ✅ | ⏳ butuh ganti jaringan |
| Brightness layar laptop | ✅ | ✅ 100 → 90 → 100 |
| Unlock (gembok ala Face ID) | ✅ | ⏳ butuh lock + unlock Windows |
| Caps / Num Lock | ✅ | ⏳ butuh menekan tombol |
| Baterai headset Bluetooth | ➖ | Tidak ada API seragam |
| Sembunyikan flyout volume Windows | ➖ | Tidak ada cara resmi/andal |

Alert tidak menyela expanded maupun fullscreen, dan kembali mulus ke compact/split. Semua
tata letak HUD dicek unit test; `--demo` menampilkan semua jenis (2685 frame, 2 terlewat).

### Fase 4 — Multi-aktivitas (M)

Split pil + lingkaran dengan efek gooey, scheduler prioritas, antrean > 2 aktivitas,
swipe/sembunyikan sementara, interaksi Alert saat sedang split.

**Selesai jika:** media + timer tampil berdampingan seperti iPhone, transisi membelah/menyatu halus.

**✅ Hasil Fase 4 (19 Des 2026)** — detail di [ADR 0009](docs/adr/0009-multi-aktivitas.md):

| Bagian | Status |
|---|---|
| Split pil + lingkaran (gooey) | ✅ sejak Fase 1 |
| Antrean > 2 aktivitas, yang mengantre naik saat satu selesai | ✅ |
| Prioritas: timer berdering (Critical) menyerobot antrean & membuka island | ✅ |
| Timer hitung mundur (cincin oranye, jeda/batal, alarm + ulangi) | ✅ (dimajukan dari Fase 5) |
| Swipe pil untuk menyembunyikan sementara (efek karet) + tampilkan lagi | ✅ |
| Alert di atas split kembali ke split | ✅ |

Release `--demo`: ±3556 frame @144 Hz, 1–4 terlewat; 71 unit test lulus. Durasi timer bebas dan
penyimpanan timer saat restart diselesaikan di Fase 5.

### Fase 5 — Timer & fitur lanjutan (L)

Timer & stopwatch (cincin progress, suara selesai), mirror notifikasi (butuh identity), deteksi
panggilan, indikator kamera/mikrofon, file shelf + Nearby Share, riset Focus session & screen recording.

**✅ Hasil Fase 5 (19 Des 2026)** — detail di [ADR 0010](docs/adr/0010-fitur-lanjutan.md):

| Bagian | Status |
|---|---|
| Timer: durasi bebas (roda mouse ±1 menit), disimpan saat island/PC restart; stopwatch juga | ✅ |
| Mirror notifikasi → banner (ikon app, judul, isi; antrean; klik = buka app; kursor menahan) | ✅ tanpa identity |
| Notifikasi dipicu event toast (bukan polling) | ✅ CPU tetap 0,42% |
| Deteksi panggilan masuk (heuristik teks toast) → banner panggilan hijau 15 dtk | ✅ |
| Indikator kamera (hijau) / mikrofon (oranye) / rekam layar (merah) di dalam pil + alert | ✅ registry ConsentStore |
| Focus session Windows → alert + banner dibisukan (kecuali panggilan) | ✅ (riset: API bisa dipakai) |
| Deteksi perekaman layar | ⚠️ hanya app Windows.Graphics.Capture; DXGI duplication tidak terdeteksi |
| File shelf: seret file ke island, thumbnail Explorer, klik buka, seret keluar | ✅ |
| Kirim ke HP: QR di island → unduh lewat Wi-Fi yang sama ([ADR 0021](docs/adr/0021-kirim-ke-hp-qr.md)) | ✅ diuji di PC ini; scan dengan iPhone belum |
| Nearby Share / panel Bagikan Windows dari shelf | ✅ panel diuji nyata 22 Des 2026; pengiriman Nearby Share belum |

Release `--demo` 86 dtk: ±5800 frame, 7–8 terlewat (terburuk 14–21 ms); 86 unit test lulus.
Toast nyata → banner ±0,3 dtk. Belum diuji dengan aksi nyata: kamera/mic dipakai, Focus dimulai,
pengiriman Nearby Share, panggilan sungguhan. Daftar lengkap yang sudah dan belum diuji ada di
[checklist](docs/uji-rilis-1.0.md).

### Fase 6 — Settings & integrasi OS (M)

Config TOML + hot reload, aplikasi Settings (egui), tray icon, autostart, single instance, hotkey,
bahasa ID/EN, aksesibilitas (reduced motion, high contrast, text scaling).

**✅ Hasil Fase 6 (19 Des 2026)** — detail di [ADR 0011](docs/adr/0011-settings-integrasi-os.md):

| Bagian | Status |
|---|---|
| `config.toml` (crate `island-config`): default, template berkomentar, simpan tanpa merusak komentar | ✅ |
| Hot reload (pemantau folder, tanpa polling); file rusak → alert, config lama tetap dipakai | ✅ |
| Aplikasi Settings egui (`island-settings.exe`, 9 halaman, simpan otomatis) | ✅ exe terpisah, bukan `--settings` |
| Tray icon (ikon digambar sendiri, ikut tema taskbar) + menu: Pengaturan, Jeda, Buka config, Autostart, Keluar | ✅ |
| Autostart `HKCU\…\Run` mengikuti config | ✅ (MSIX StartupTask di Fase 8) |
| Single instance; menjalankan island lagi membuka Settings | ✅ |
| Hotkey dari config (didaftarkan ulang saat berubah, bentrok/tidak valid → alert) | ✅ |
| Bahasa ID/EN untuk semua teks island & Settings; otomatis dari bahasa/region Windows | ✅ |
| Kurangi gerakan, kontras tinggi (garis tepi + teks terang), ukuran teks (×0,85–1,3) | ✅ |
| Mode klik "persis iPhone" (klik = buka app, tahan = expand) | ✅ keputusan #2 di §13 kini pilihan |
| Rilis tanpa konsol; log ke `%LOCALAPPDATA%\DynamicIsland\island.log` | ✅ |

107 unit test lulus. Belum diuji dengan aksi nyata: tray icon di taskbar pengguna, autostart
setelah login, tema kontras tinggi & "Text size" Windows, instance kedua membuka Settings.

### Fase 7 — API eksternal (S–M)

Server named pipe, protokol berversi, `island-sdk` + CLI, contoh PowerShell/Python/Node, keamanan
(ACL per-user, batas ukuran, rate limit).

**✅ Hasil Fase 7 (19 Des 2026)** — detail di [ADR 0012](docs/adr/0012-api-eksternal.md), referensi di [docs/api.md](docs/api.md):

| Bagian | Status |
|---|---|
| Protokol v1 JSON per baris (`island-ipc`): start/update/end/list, alert, subscribe + event | ✅ |
| Wilayah ala Live Activity (compact, minimal, expanded + progress + 3 tombol), gambar PNG/JPEG | ✅ |
| Server named pipe overlapped I/O, DACL per user, tolak klien jaringan, first-instance | ✅ |
| Batas: 8 koneksi, 8 aktivitas, 512 KB/pesan, 256 KB/gambar, 30 pesan/dtk, TTL | ✅ |
| SDK Rust (`island-sdk`) + CLI | ✅ CLI bernama `islandctl` (bukan `island`) |
| Contoh PowerShell, Node, Python | ✅ (Python belum dijalankan) |
| Sakelar di Settings (`[api] enabled`) | ✅ |

125 unit test + 1 doctest lulus. Uji nyata: islandctl, tombol → event, contoh PowerShell & Node berjalan penuh.

### Fase 8 — Polish & rilis (M)

Tuning fidelitas animasi vs rekaman iPhone, perf pass (PresentMon/WPA), soak test 24 jam (kebocoran
memori), penanganan crash, paket MSIX + signing, dokumentasi pengguna, rilis v1.0.

**✅ Hasil Fase 8 (19 Des 2026)** — detail di [ADR 0013](docs/adr/0013-polish-rilis.md):

| Bagian | Status |
|---|---|
| Crash log (panic + backtrace, exception native + minidump), pemberitahuan sekali saat startup | ✅ teruji |
| Perf pass: RAM 41–49 MB (Task Manager), startup 103–138 ms, CPU 0,47%, frame drop ≤ 0,1% (jeda dari luar proses) | ✅ |
| Soak test (`tools/soak.ps1`) | ✅ 12 menit: GDI/USER/handle stabil, private 76–81 MB naik-turun (belum bisa disimpulkan); 24 jam dijalankan pengguna |
| Paket MSIX: manifest, build & sign script, StartupTask, alias `islandctl` | ✅ paket dibuat; install oleh pengguna |
| Panduan pengguna (`docs/panduan.md`) | ✅ |
| Fidelitas animasi vs rekaman iPhone | ✅ kurva & ukuran dicocokkan dengan rekaman ([ADR 0014](docs/adr/0014-meniru-dynamic-island.md), [analisis](docs/analisis-dynamic-island.md)) |
| Rilis v1.0 | ⏸ versi 0.9.2 sudah dirilis; 1.0 setelah uji nyata pengguna ([checklist](docs/uji-rilis-1.0.md)) |

**Setelah Fase 8:** gerak lebih halus + HUD pengaturan cepat ([ADR 0015](docs/adr/0015-gerak-halus-pengaturan-cepat.md)),
installer & ZIP portable ([0016](docs/adr/0016-installer-portable.md)), pemberitahuan versi baru
([0017](docs/adr/0017-pemberitahuan-versi-baru.md)), persiapan Microsoft Store
([0018](docs/adr/0018-microsoft-store.md)), pilihan monitor, gestur sentuh & pena, dan
`Shift`+scroll ([0019](docs/adr/0019-monitor-sentuh-seek.md)), serta mode notch, animasi
"menyerap", mulai ulang dari tray, test render, dan fuzzing
([0020](docs/adr/0020-notch-menyerap-test-render.md)), dan kirim file ke HP lewat QR
([0021](docs/adr/0021-kirim-ke-hp-qr.md)).

**Semua pekerjaan kode Fase 0–8 sudah dibuat.** Menunggu pengguna: checklist uji nyata, nilai
identitas dari Partner Center, lisensi repo.

### Fase 9 — Mudah disembunyikan, mudah ditampilkan

Island menutupi tab browser atau kotak pencarian di belakangnya, dan belum ada cara cepat untuk
menyingkirkannya. Rencana lengkap: [docs/rencana-sembunyi-tampil.md](docs/rencana-sembunyi-tampil.md).

- **Tahap A (M) — kode selesai** ([ADR 0022](docs/adr/0022-sembunyi-tampil.md)): geser pil ke atas atau
  `Ctrl+Alt+H` → menjadi garis tipis yang tembus klik; dorong kursor ke tepi atas → muncul lagi. Panggilan
  dan alarm tetap tampil. Belum diuji: jari, pena, dan dua monitor (checklist K10–K19).
- **Tahap B (M):** otomatis: hanya saat ada aktivitas, menghindari jendela, atau per app.
- **Tahap C (S), bila masih perlu:** tembus sesaat, dan posisi kiri/kanan.

**Selesai jika:** area di belakang bisa diklik ≤ 0,3 dtk setelah digeser; island kembali ≤ 0,5 dtk; tidak
ada klik di baris tab yang hilang; CPU diam tidak naik.

---

## 9. Target performa & cara mengukur

| Metrik | Target |
|---|---|
| Frame drop saat animasi | 0 di 60–240 Hz, termasuk iGPU (Intel Iris Xe / AMD Radeon iGPU) |
| Waktu CPU per frame | < 2 ms |
| Waktu GPU per frame | < 1 ms |
| CPU saat idle | 0,0% (tidak ada timer berjalan) |
| CPU saat musik + visualizer | < 1% |
| RAM (working set) | < 60 MB |
| Startup hingga tampil | < 300 ms |
| Latensi klik → frame animasi pertama | ≤ 1 frame |

Alat ukur: PresentMon (frame time), Windows Performance Recorder/Analyzer, debug overlay internal,
opsional Tracy (`tracing-tracy`).

---

## 10. Strategi testing

- **Unit test (Rust murni):**
  - Spring: konvergen; retarget kontinu (posisi & kecepatan tidak lompat); hasil sama di 60 vs 144 Hz.
  - State machine: tabel transisi lengkap; scheduler prioritas & antrean.
  - Layout engine; parsing protokol IPC.
- **Fuzzing:** kejadian acak ke `App`, config rusak, dan pesan API rusak, di `cargo test` dengan benih
  tetap (bukan `cargo-fuzz`, lihat [ADR 0020](docs/adr/0020-notch-menyerap-test-render.md)).
- **Snapshot render:** render scene ke tekstur offscreen dengan device **WARP** → PNG → bandingkan
  dengan golden image (toleransi kecil). Jalan di CI. ✅ `render_tests`, acuan di
  `crates/island-app/tests/golden`.
- **Provider:** trait di-mock untuk test logika; API asli diuji manual.
- **Checklist QA manual:** multi-monitor, DPI 100/125/150/200%, refresh campuran, game fullscreen,
  sleep/resume, restart explorer, GPU reset, sesi RDP, wallpaper terang/gelap.
- **Fidelitas:** rekam iPhone asli 240 fps dan island kita, bandingkan kurva gerak frame demi frame.

---

## 11. Risiko & keterbatasan

| Risiko | Dampak | Mitigasi |
|---|---|---|
| Sebagian fitur iPhone tidak punya padanan/API di Windows (Face ID, Apple Pay, telepon, Maps) | Tidak 100% identik | Padanan analog (tabel bagian 3) + API plugin untuk sisanya |
| Event `NotificationChanged` butuh package identity (terbukti di S4) | Versi portable harus polling | Polling ±1 dtk hanya jika fitur aktif; event real-time di versi MSIX |
| Flyout volume/brightness bawaan Windows tidak bisa dimatikan secara resmi | HUD ganda | Opsi eksperimental (default mati); user bisa pilih tidak menampilkan HUD volume |
| Kombinasi click-through + transparansi DComp | Klik tidak tembus / tidak terdeteksi | Spike S2 dengan dua opsi |
| Window topmost lain / game fullscreen eksklusif | Island tertutup | Re-assert topmost, auto-hide saat fullscreen |
| Baterai Bluetooth tidak seragam | Info baterai kadang tidak ada | Best-effort, sembunyikan jika tidak tersedia |
| API privasi (ConsentStore) tidak resmi | Bisa berubah di update Windows | Isolasi di satu modul, fallback diam |
| Merek dagang Apple | Masalah hukum jika didistribusikan | Jangan pakai nama "Dynamic Island", logo, SF Pro, atau SF Symbols di produk rilis; pakai Inter dan ikon buatan sendiri |
| Anti-cheat / antivirus | Dianggap mencurigakan | Tanpa DLL injection, tanpa hook ke proses lain; hanya API publik; binary ditandatangani |

---

## 12. Prasyarat lingkungan development

Status di mesin ini: ✅ sudah terpasang di Fase 0 (Rust 1.100.1 MSVC, VS 2022 Build Tools 17.14,
Windows SDK 10.0.26100). Langkah di bawah untuk mesin lain.

1. Visual Studio 2022 Build Tools dengan workload C++ (MSVC + Windows 11 SDK):

   ```powershell
   winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   ```

2. Toolchain Rust:

   ```powershell
   rustup default stable-x86_64-pc-windows-msvc
   ```

3. Opsional (debug layer D3D, perlu admin):

   ```powershell
   Add-WindowsCapability -Online -Name Tools.Graphics.DirectX~~~~0.0.1.0
   ```

4. Opsional: PresentMon dan Windows Performance Toolkit untuk pengukuran performa.

---

## 13. Keputusan yang perlu dikonfirmasi

Plan ini memakai default yang direkomendasikan; ubah jika berbeda:

| # | Keputusan | Rekomendasi (default) | Alternatif |
|---|---|---|---|
| 1 | Target OS | Windows 11 saja | + Windows 10 (fallback font & clock, kerja tambahan) |
| 2 | Pemetaan klik | Klik = expand (lebih natural di desktop) | Persis iPhone: klik = buka app, tahan = expand |
| 3 | Distribusi | MSIX (notifikasi real-time, autostart, uninstall bersih) | Portable `.exe` (notifikasi via polling) |
| 4 | Gaya posisi | Pil mengambang di atas (bawaan) | Notch menempel tepi atas (pilihan di Settings) |
| 5 | Sembunyikan flyout volume Windows | Tidak (eksperimental, default mati) | Ya |
| 6 | Nama produk | **Island untuk Windows** ([ADR 0018](docs/adr/0018-microsoft-store.md)) | — |
