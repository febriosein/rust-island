//! Spike S5: apakah exe biasa (tanpa package identity) bisa membaca dan mengendalikan
//! media yang sedang diputar lewat GSMTC, termasuk album art?
//!
//! Pemakaian: `media-probe [--watch <detik>]`

use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};

const SAMPLE: u32 = 32;

fn secs(ticks_100ns: i64) -> f64 {
    ticks_100ns as f64 / 10_000_000.0
}

fn fmt_time(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Decode gambar dengan WIC, kecilkan ke 32×32, lalu cari warna dominan yang "hidup".
fn analyze_image(bytes: &[u8]) -> Result<((u32, u32), [u8; 3])> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder =
            wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, SAMPLE, SAMPLE, WICBitmapInterpolationModeFant)?;
        let converter = wic.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut pixels = vec![0u8; (SAMPLE * SAMPLE * 4) as usize];
        converter.CopyPixels(std::ptr::null(), SAMPLE * 4, &mut pixels)?;
        Ok(((w, h), dominant_color(&pixels)))
    }
}

/// Histogram warna terkuantisasi (8 level per kanal), diberi bobot saturasi × kecerahan
/// agar warna "hidup" menang atas abu-abu/hitam — mirip tint waveform di iPhone.
fn dominant_color(bgra: &[u8]) -> [u8; 3] {
    let mut weight = [0f32; 512];
    let mut sum = [[0f32; 3]; 512];
    for px in bgra.as_chunks::<4>().0 {
        let (b, g, r) = (px[0] as f32, px[1] as f32, px[2] as f32);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let sat = if max > 0.0 { (max - min) / max } else { 0.0 };
        let w = sat * (max / 255.0) + 0.02;
        let bin = ((px[2] as usize >> 5) << 6) | ((px[1] as usize >> 5) << 3) | (px[0] as usize >> 5);
        weight[bin] += w;
        sum[bin][0] += r * w;
        sum[bin][1] += g * w;
        sum[bin][2] += b * w;
    }
    let best = (0..512)
        .max_by(|&a, &b| weight[a].total_cmp(&weight[b]))
        .unwrap_or(0);
    let w = weight[best].max(1e-6);
    [
        (sum[best][0] / w) as u8,
        (sum[best][1] / w) as u8,
        (sum[best][2] / w) as u8,
    ]
}

fn describe(session: &Session) -> Result<()> {
    let app = session.SourceAppUserModelId()?.to_string_lossy();
    let props = session.TryGetMediaPropertiesAsync()?.join()?;
    let playback = session.GetPlaybackInfo()?;
    let controls = playback.Controls()?;
    let timeline = session.GetTimelineProperties()?;

    println!("  App          : {app}");
    println!("  Judul        : {}", props.Title()?.to_string_lossy());
    println!("  Artis        : {}", props.Artist()?.to_string_lossy());
    println!("  Album        : {}", props.AlbumTitle()?.to_string_lossy());
    println!("  Status       : {:?}", playback.PlaybackStatus()?);
    // GSMTC jarang memperbarui posisi; island harus mengekstrapolasi sendiri dari
    // LastUpdatedTime (FILETIME: 100 ns sejak 1601) + laju putar.
    let position = secs(timeline.Position()?.duration);
    let updated = timeline.LastUpdatedTime()?.universal_time;
    let age = filetime_now_100ns().map(|now| secs(now - updated)).unwrap_or(0.0);
    let playing = playback.PlaybackStatus()? == PlaybackStatus::Playing;
    let rate = playback.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0);
    let estimate = if playing { position + age * rate } else { position };
    println!(
        "  Posisi       : {} / {} (dilaporkan {:.1} dtk lalu → estimasi sekarang {})",
        fmt_time(position),
        fmt_time(secs(timeline.EndTime()?.duration)),
        age,
        fmt_time(estimate),
    );
    println!(
        "  Kontrol      : play/pause={} next={} prev={} seek={}",
        controls.IsPlayPauseToggleEnabled()?,
        controls.IsNextEnabled()?,
        controls.IsPreviousEnabled()?,
        controls.IsPlaybackPositionEnabled()?,
    );

    match props.Thumbnail() {
        Ok(thumb) => {
            let started = Instant::now();
            let stream = thumb.OpenReadAsync()?.join()?;
            let size = stream.Size()? as u32;
            let content_type = stream.ContentType()?.to_string_lossy();
            let reader = DataReader::CreateDataReader(&stream)?;
            reader.LoadAsync(size)?.join()?;
            let mut bytes = vec![0u8; size as usize];
            reader.ReadBytes(&mut bytes)?;
            let ((w, h), [r, g, b]) = analyze_image(&bytes).context("decode album art")?;
            println!(
                "  Album art    : {content_type}, {} KB, {w}x{h}, warna dominan #{r:02X}{g:02X}{b:02X} ({:.0} ms)",
                size / 1024,
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
        Err(_) => println!("  Album art    : (tidak ada)"),
    }
    Ok(())
}

fn filetime_now_100ns() -> Result<i64> {
    const UNIX_TO_1601: i64 = 116_444_736_000_000_000;
    let since_unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    Ok(since_unix.as_nanos() as i64 / 100 + UNIX_TO_1601)
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut watch = 0u64;
    let mut toggle = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--watch" => watch = args.next().context("--watch butuh detik")?.parse()?,
            "--toggle" => toggle = true,
            _ => {}
        }
    }

    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };

    let started = Instant::now();
    let manager = Manager::RequestAsync()?.join().context("GSMTC RequestAsync")?;

    if toggle {
        let session = manager.GetCurrentSession().context("tidak ada sesi aktif")?;
        let t = Instant::now();
        let ok = session.TryTogglePlayPauseAsync()?.join()?;
        println!(
            "TryTogglePlayPause → {ok} ({:.0} ms)",
            t.elapsed().as_secs_f64() * 1000.0
        );
        return Ok(());
    }
    println!(
        "GSMTC siap dalam {:.0} ms (tanpa package identity)",
        started.elapsed().as_secs_f64() * 1000.0
    );

    let sessions = manager.GetSessions()?;
    println!("Jumlah sesi media: {}", sessions.Size()?);
    for (i, session) in sessions.into_iter().enumerate() {
        println!("Sesi #{i}:");
        if let Err(e) = describe(&session) {
            println!("  (gagal membaca: {e})");
        }
    }
    match manager.GetCurrentSession() {
        Ok(s) => println!(
            "Sesi aktif menurut Windows: {}",
            s.SourceAppUserModelId()?.to_string_lossy()
        ),
        Err(_) => println!("Tidak ada sesi aktif. Putar lagu/video lalu jalankan lagi."),
    }

    if watch > 0 {
        println!("\nMemantau event selama {watch} detik (ganti lagu / pause untuk menguji)...");
        let t0 = Instant::now();
        manager.CurrentSessionChanged(&TypedEventHandler::new(
            move |m: windows::core::Ref<Manager>, _| {
                let app = m
                    .ok()?
                    .GetCurrentSession()
                    .and_then(|s| s.SourceAppUserModelId())
                    .map(|s| s.to_string_lossy());
                println!(
                    "[{:6.2}s] sesi aktif berubah → {:?}",
                    t0.elapsed().as_secs_f64(),
                    app.ok()
                );
                Ok(())
            },
        ))?;
        for session in manager.GetSessions()? {
            let app = session.SourceAppUserModelId()?.to_string_lossy();
            let a = app.clone();
            session.MediaPropertiesChanged(&TypedEventHandler::new(
                move |s: windows::core::Ref<Session>, _| {
                    let props = s.ok()?.TryGetMediaPropertiesAsync()?.join()?;
                    println!(
                        "[{:6.2}s] {a}: lagu → {} — {}",
                        t0.elapsed().as_secs_f64(),
                        props.Title()?.to_string_lossy(),
                        props.Artist()?.to_string_lossy()
                    );
                    Ok(())
                },
            ))?;
            let a = app.clone();
            session.PlaybackInfoChanged(&TypedEventHandler::new(
                move |s: windows::core::Ref<Session>, _| {
                    let status = s.ok()?.GetPlaybackInfo()?.PlaybackStatus()?;
                    println!("[{:6.2}s] {a}: status → {status:?}", t0.elapsed().as_secs_f64());
                    Ok(())
                },
            ))?;
            let a = app.clone();
            session.TimelinePropertiesChanged(&TypedEventHandler::new(
                move |s: windows::core::Ref<Session>, _| {
                    let pos = s.ok()?.GetTimelineProperties()?.Position()?.duration;
                    println!(
                        "[{:6.2}s] {a}: timeline → {}",
                        t0.elapsed().as_secs_f64(),
                        fmt_time(secs(pos))
                    );
                    Ok(())
                },
            ))?;
        }
        std::thread::sleep(Duration::from_secs(watch));
    }
    Ok(())
}
