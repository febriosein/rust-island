//! Test render: adegan digambar ke tekstur dengan WARP lalu dibandingkan dengan gambar acuan di
//! `tests/golden/`. Tidak butuh jendela, layar, atau GPU, jadi jalan juga di CI.
//!
//! Tampilan memang sengaja diubah? Perbarui acuannya, lalu periksa gambarnya sebelum commit:
//! `ISLAND_UPDATE_GOLDEN=1 cargo test -p island-app render_tests`

use std::path::{Path, PathBuf};

use island_config::{Config, IslandStyle};
use island_core::shape::{CANVAS_H, CANVAS_W};
use island_core::{ActivityKind, AlertKind, Motion};

use crate::app::App;
use crate::demo;
use crate::render::{FrameInput, Renderer};

/// Latar terang di balik island agar bayangan dan tepi ikut teruji.
const BACKDROP: [u8; 3] = [196, 206, 218];
/// Selisih warna yang masih dianggap sama (versi DirectWrite dan WARP berbeda antar-Windows).
const CHANNEL_TOLERANCE: u8 = 40;
/// Bagian piksel yang boleh melewati toleransi di atas.
const MAX_DIFFERENT: f64 = 0.002;
/// Selisih rata-rata seluruh gambar (0–255).
const MAX_MEAN: f64 = 0.6;

const STEP: f64 = 1.0 / 60.0;

struct Stage {
    app: App,
    renderer: Renderer,
    size: (u32, u32),
    now: f64,
}

impl Stage {
    fn new(scale: f32, style: IslandStyle) -> Self {
        let size = (
            (CANVAS_W * scale).round() as u32,
            (CANVAS_H * scale).round() as u32,
        );
        let mut app = App::new(Motion::default());
        let mut config = Config::default();
        config.island.style = style;
        app.apply_config(config, 0.0);
        Self {
            app,
            renderer: Renderer::offscreen(size, scale).expect("renderer WARP"),
            size,
            now: 0.0,
        }
    }

    /// Jalankan animasi per frame selama `secs`, seperti main loop.
    fn play(&mut self, secs: f64) {
        for _ in 0..(secs / STEP).round() as usize {
            self.now += STEP;
            self.app.tick(self.now);
            self.app.update_scene(self.now, self.now);
            self.app.after_frame(self.now);
        }
    }

    /// Gambar keadaan sekarang; hasilnya RGB di atas [`BACKDROP`].
    fn shot(&mut self) -> Vec<u8> {
        let now = self.now;
        self.app.update_scene(now, now);
        for art in &self.app.images() {
            self.renderer.ensure_image(art).unwrap();
        }
        let placed = self.app.placed(now);
        self.renderer
            .render(&FrameInput {
                shape: self.app.geometry(now),
                nodes: &placed,
                levels: Some([0.35, 0.8, 0.55, 1.0, 0.2]),
                now,
                hovered: None,
                pressed: None,
                scrubbing: false,
                transitioning: self.app.is_animating(now),
                blur: true,
                overlay: None,
            })
            .unwrap();
        let pixels = self.renderer.read_pixels().unwrap();
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                let under = 255 - p[3] as u32;
                [2, 1, 0].map(|c| {
                    let back = BACKDROP[2 - c] as u32;
                    (p[c] as u32 + (back * under + 127) / 255).min(255) as u8
                })
            })
            .collect()
    }

    fn check(&mut self, name: &str, failures: &mut Vec<String>) {
        let actual = self.shot();
        if let Err(e) = compare(name, self.size, &actual) {
            failures.push(e);
        }
    }
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn write_png(path: &Path, (w, h): (u32, u32), rgb: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    encoder.write_header().unwrap().write_image_data(rgb).unwrap();
}

fn read_png(path: &Path) -> Option<((u32, u32), Vec<u8>)> {
    let file = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    Some(((info.width, info.height), data))
}

/// (bagian piksel yang jelas berbeda, selisih rata-rata 0–255).
fn difference(a: &[u8], b: &[u8]) -> (f64, f64) {
    let mut different = 0usize;
    let mut sum = 0u64;
    for (p, q) in a.as_chunks::<3>().0.iter().zip(b.as_chunks::<3>().0) {
        let d = [0, 1, 2].map(|i| p[i].abs_diff(q[i]));
        different += usize::from(d.iter().any(|&d| d > CHANNEL_TOLERANCE));
        sum += d.iter().map(|&d| d as u64).sum::<u64>();
    }
    let n = (a.len() / 3).max(1) as f64;
    (different as f64 / n, sum as f64 / (n * 3.0))
}

fn compare(name: &str, size: (u32, u32), actual: &[u8]) -> Result<(), String> {
    let golden = golden_dir().join(format!("{name}.png"));
    if std::env::var_os("ISLAND_UPDATE_GOLDEN").is_some() {
        write_png(&golden, size, actual);
        return Ok(());
    }
    let save = || {
        // Hasil yang berbeda disimpan agar bisa dilihat (di CI: diunggah sebagai artefak).
        let out = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/render-diff")
            .join(format!("{name}.png"));
        write_png(&out, size, actual);
        out.display().to_string()
    };
    let Some((golden_size, expected)) = read_png(&golden) else {
        return Err(format!("{name}: gambar acuan belum ada, hasil di {}", save()));
    };
    if golden_size != size {
        return Err(format!("{name}: ukuran {size:?}, acuan {golden_size:?}"));
    }
    let (different, mean) = difference(actual, &expected);
    if different > MAX_DIFFERENT || mean > MAX_MEAN {
        return Err(format!(
            "{name}: {:.2}% piksel berbeda, rata-rata {mean:.2}; hasil di {}",
            different * 100.0,
            save()
        ));
    }
    Ok(())
}

/// Adegan yang sama untuk pil dan notch.
fn scenes(prefix: &str, scale: f32, style: IslandStyle) {
    let mut failures = Vec::new();
    let mut s = Stage::new(scale, style);
    let mut check = |s: &mut Stage, name: &str| s.check(&format!("{prefix}-{name}"), &mut failures);

    s.play(0.5);
    check(&mut s, "idle");
    s.app.on_media(Some(demo::media(2, true, s.now)), s.now);
    s.play(0.25);
    check(&mut s, "membuka");
    s.play(2.0);
    check(&mut s, "musik");
    s.app.start_stopwatch(s.now);
    s.play(0.2);
    check(&mut s, "membelah");
    s.play(2.0);
    check(&mut s, "split");
    s.app.set_expanded(Some(ActivityKind::Stopwatch), s.now);
    s.play(2.0);
    check(&mut s, "stopwatch");
    s.app.set_expanded(Some(ActivityKind::Media), s.now);
    s.play(2.0);
    check(&mut s, "kartu-musik");
    s.app.set_expanded(None, s.now);
    s.play(0.12);
    check(&mut s, "menutup");
    s.app.stop_stopwatch(s.now);
    s.play(2.0);
    s.app.show_alert(
        AlertKind::Volume {
            level: 0.6,
            muted: false,
        },
        s.now,
    );
    s.play(1.2);
    check(&mut s, "volume");
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Waktu yang terpotong ("-10:…") tidak ada artinya. Lagu, stopwatch, dan timer sepanjang apa pun
/// harus tampil utuh: di ukuran teks biasa tanpa diperkecil, di ukuran terbesar cukup diperkecil.
#[test]
fn numbers_are_never_cut_off() {
    use island_config::TEXT_SCALE_RANGE;
    const HOUR: f64 = 3600.0;
    let mut problems = Vec::new();
    let mut seen = Vec::new();
    for (text_scale, smallest) in [(1.0, 1.0), (TEXT_SCALE_RANGE.1, 0.7)] {
        let mut look = |s: &Stage, what: &str| {
            for (text, natural, room) in s.renderer.numbers(&s.app.placed(s.now)) {
                if natural * smallest > room {
                    problems.push(format!(
                        "{what} ×{text_scale}: \"{text}\" butuh {natural:.1}, ada {room:.1}"
                    ));
                }
                seen.push(text);
            }
        };
        for length in [225.0, 599.0, 634.0, 3599.0, 3725.0, 10.0 * HOUR] {
            let mut s = Stage::new(1.0, IslandStyle::Pill);
            s.renderer.set_accessibility(text_scale, false, false).unwrap();
            let mut song = demo::media(2, true, 0.0);
            song.duration = length;
            song.position = 0.0;
            s.app.on_media(Some(song), s.now);
            s.app.set_expanded(Some(ActivityKind::Media), s.now);
            s.play(2.0);
            look(&s, "kartu musik");
            s.app.set_expanded(None, s.now);
            s.app.show_alert(
                AlertKind::Seek {
                    position: length - 1.0,
                    duration: length,
                    forward: true,
                },
                s.now,
            );
            s.play(1.0);
            look(&s, "HUD posisi");
        }
        for elapsed in [59.0, 754.0, HOUR + 125.0, 10.0 * HOUR] {
            let mut s = Stage::new(1.0, IslandStyle::Pill);
            s.renderer.set_accessibility(text_scale, false, false).unwrap();
            let saved = crate::app::SavedState {
                stopwatch: Some((elapsed, true)),
                ..Default::default()
            };
            s.app.restore(saved, 0.0, s.now);
            s.play(1.0);
            look(&s, "stopwatch di pil");
            s.app.set_expanded(Some(ActivityKind::Stopwatch), s.now);
            s.play(1.5);
            look(&s, "stopwatch terbuka");
            s.app.set_expanded(None, s.now);
            s.app.on_media(Some(demo::media(2, true, s.now)), s.now);
            s.play(1.5);
            look(&s, "stopwatch di lingkaran");
            s.app.start_timer(24.0 * HOUR, s.now);
            s.app.set_expanded(Some(ActivityKind::Timer), s.now);
            s.play(1.5);
            look(&s, "timer terbuka");
        }
    }
    problems.dedup();
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
    // Pastikan yang panjang memang ikut terukur: kartu musik, HUD posisi, stopwatch, timer.
    for wanted in [
        "-10:33",
        "-1:02:04",
        "9:59:59",
        "1:02:07,50",
        "10:00:04",
        "1:02:09",
        "23:59:59",
    ] {
        assert!(
            seen.iter().any(|t| t == wanted),
            "\"{wanted}\" tidak teruji: {seen:?}"
        );
    }
}

#[test]
fn pill_scenes_match_golden_images() {
    scenes("pil", 1.0, IslandStyle::Pill);
}

/// Skala 125%: garis TOP jatuh di setengah piksel, kasus tersulit untuk menempel ke tepi layar.
#[test]
fn notch_scenes_match_golden_images() {
    scenes("notch", 1.25, IslandStyle::Notch);
}

#[test]
fn high_contrast_outline_matches_golden_images() {
    let mut failures = Vec::new();
    for (name, style) in [
        ("kontras-pil", IslandStyle::Pill),
        ("kontras-notch", IslandStyle::Notch),
    ] {
        let mut s = Stage::new(1.0, style);
        s.renderer.set_accessibility(1.0, true, false).unwrap();
        s.app.on_media(Some(demo::media(2, true, 0.0)), 0.0);
        s.play(2.5);
        s.check(name, &mut failures);
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Aturan geometri notch, langsung dari piksel: tidak ada yang digambar di atas tepi layar, dan
/// baris pertama di bawahnya sudah hitam pekat dari bahu ke bahu.
#[test]
fn notch_touches_the_screen_edge_and_nothing_is_drawn_above_it() {
    for scale in [1.0f32, 1.25, 1.5, 1.75] {
        let mut s = Stage::new(scale, IslandStyle::Notch);
        s.play(0.5);
        s.shot();
        let px = s.renderer.read_pixels().unwrap();
        let row = s.size.0 as usize * 4;
        let top = island_core::shape::notch_shift(scale) as usize;
        assert!(
            px[..top * row].iter().all(|&b| b == 0),
            "skala {scale}: ada piksel di atas layar"
        );
        let alpha = |x: f32, y: usize| px[y * row + (x * scale) as usize * 4 + 3];
        let (left, right) = (CANVAS_W / 2.0 - 63.0, CANVAS_W / 2.0 + 63.0);
        assert!(
            (left as i32..right as i32).all(|x| alpha(x as f32, top) == 255),
            "skala {scale}: celah"
        );
        // Bahu: lebih lebar di tepi layar daripada beberapa DIP di bawahnya.
        assert!(alpha(left - 2.0, top) > 200 && alpha(left - 2.0, top + (9.0 * scale) as usize) < 120);
    }
}

#[test]
fn comparison_notices_real_changes_but_not_rounding() {
    let a = vec![100u8; 300 * 3];
    let mut b = a.clone();
    b.iter_mut().for_each(|v| *v += 1);
    assert_eq!(difference(&a, &a), (0.0, 0.0));
    let (different, mean) = difference(&a, &b);
    assert!(different == 0.0 && (mean - 1.0).abs() < 1e-9);
    b[..30].fill(255); // 10 dari 300 piksel berubah total
    assert!(difference(&a, &b).0 > MAX_DIFFERENT);
}
