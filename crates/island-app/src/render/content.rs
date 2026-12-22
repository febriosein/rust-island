//! Menggambar konten node dengan Direct2D/DirectWrite: teks (dengan marquee), album art,
//! ikon vektor, visualizer bar, dan progress bar.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::mem::ManuallyDrop;

use anyhow::Result;
use island_core::view::{Align, Content, Glyph, TextStyle};
use island_core::{Artwork, Color, Placed, Rect, ShapeGeometry};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_FILL_MODE_WINDING,
    D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{Interface, PCWSTR, w};
use windows_numerics::{Matrix3x2, Vector2};

use super::FrameInput;

struct GlyphGeom {
    fill: Option<ID2D1Geometry>,
    stroke: Option<(ID2D1Geometry, f32)>,
}

type LayoutKey = (String, TextStyle, u32, u8, bool);

pub struct ContentCache {
    factory: ID2D1Factory1,
    dwrite: IDWriteFactory,
    formats: HashMap<TextStyle, TextFormat>,
    /// Koleksi font Inter (None = Segoe UI).
    inter: Option<IDWriteFontCollection>,
    tnum: IDWriteTypography,
    layouts: RefCell<HashMap<LayoutKey, (IDWriteTextLayout, f32, f32)>>,
    images: HashMap<u64, (ID2D1BitmapBrush1, f32)>,
    brush: ID2D1SolidColorBrush,
    glyphs: HashMap<Glyph, GlyphGeom>,
    round: ID2D1StrokeStyle,
    /// Kontras tinggi: teks & ikon redup dibuat hampir penuh.
    high_contrast: bool,
    text_scale: f32,
}

fn d2c(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn d2r(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: d2r(r),
        radiusX: radius,
        radiusY: radius,
    }
}

fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

/// Teks tidak di-snap ke piksel (NO_SNAP): isi yang bergerak/bergulir meluncur mulus subpiksel,
/// tidak bergetar per piksel.
const TEXT_OPTIONS: D2D1_DRAW_TEXT_OPTIONS =
    D2D1_DRAW_TEXT_OPTIONS(D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT.0 | D2D1_DRAW_TEXT_OPTIONS_NO_SNAP.0);

/// Inter (SIL OFL 1.1, lihat `assets/fonts/LICENSE-Inter.txt`): padanan legal SF Pro yang
/// dipakai iPhone. Di-embed ke exe agar tidak bergantung pada font yang terpasang.
static INTER: &[u8] = include_bytes!("../../assets/fonts/InterVariable.ttf");
const INTER_FAMILY: PCWSTR = w!("Inter Variable");

/// Muat Inter ke koleksi font khusus dengan rentang sumbu variabel penuh (bobot 100–900, ukuran
/// optik 14–32), agar bobot & ukuran optik bisa diatur persis seperti SF Pro Text/Display.
/// `None` bila gagal (mis. Windows lama tanpa DirectWrite 1803): renderer kembali ke Segoe UI.
fn load_inter(dwrite: &IDWriteFactory) -> Option<IDWriteFontCollection> {
    let load = || -> windows::core::Result<IDWriteFontCollection> {
        unsafe {
            let f5: IDWriteFactory5 = dwrite.cast()?;
            let f6: IDWriteFactory6 = dwrite.cast()?;
            let loader = f5.CreateInMemoryFontFileLoader()?;
            dwrite.RegisterFontFileLoader(&loader)?;
            let file = loader.CreateInMemoryFontFileReference(
                dwrite,
                INTER.as_ptr().cast(),
                INTER.len() as u32,
                None::<&windows::core::IUnknown>,
            )?;
            let builder = f6.CreateFontSetBuilder()?;
            let ranges = [
                DWRITE_FONT_AXIS_RANGE {
                    axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
                    minValue: 100.0,
                    maxValue: 900.0,
                },
                DWRITE_FONT_AXIS_RANGE {
                    axisTag: DWRITE_FONT_AXIS_TAG_OPTICAL_SIZE,
                    minValue: 14.0,
                    maxValue: 32.0,
                },
            ];
            // Tanpa properti eksplisit, AddFont mendaftarkan font tanpa nama keluarga.
            let props = [
                DWRITE_FONT_PROPERTY {
                    propertyId: DWRITE_FONT_PROPERTY_ID_TYPOGRAPHIC_FAMILY_NAME,
                    propertyValue: INTER_FAMILY,
                    localeName: w!("en-us"),
                },
                DWRITE_FONT_PROPERTY {
                    propertyId: DWRITE_FONT_PROPERTY_ID_WEIGHT_STRETCH_STYLE_FAMILY_NAME,
                    propertyValue: INTER_FAMILY,
                    localeName: w!("en-us"),
                },
            ];
            let defaults = [
                DWRITE_FONT_AXIS_VALUE {
                    axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
                    value: 400.0,
                },
                DWRITE_FONT_AXIS_VALUE {
                    axisTag: DWRITE_FONT_AXIS_TAG_OPTICAL_SIZE,
                    value: 14.0,
                },
            ];
            builder.AddFont(&file, 0, DWRITE_FONT_SIMULATIONS_NONE, &defaults, &ranges, &props)?;
            let set = builder.CreateFontSet()?;
            let collection =
                f6.CreateFontCollectionFromFontSet(&set, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC)?;
            let (mut index, mut exists) = (0u32, windows::core::BOOL(0));
            collection.FindFamilyName(INTER_FAMILY, &mut index, &mut exists)?;
            if !exists.as_bool() {
                let mut names = Vec::new();
                for i in 0..collection.GetFontFamilyCount() {
                    let mut buf = [0u16; 64];
                    let named = collection
                        .GetFontFamily(i)
                        .and_then(|f| f.GetFamilyNames())
                        .and_then(|l| l.GetString(0, &mut buf));
                    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                    names.push(if named.is_ok() {
                        String::from_utf16_lossy(&buf[..end])
                    } else {
                        "(tanpa nama)".into()
                    });
                }
                return Err(windows::core::Error::new(
                    windows::Win32::Foundation::E_FAIL,
                    format!("keluarga Inter Variable tidak ditemukan; yang ada: {names:?}"),
                ));
            }
            collection.cast()
        }
    };
    match load() {
        Ok(c) => Some(c),
        Err(e) => {
            eprintln!("font Inter gagal dimuat, memakai Segoe UI: {e}");
            None
        }
    }
}

/// Tipografi island mengikuti iOS (SF Pro): ukuran pt, bobot (sumbu `wght`), angka tabular,
/// potong dengan elipsis.
struct StyleSpec {
    size: f32,
    weight: f32,
    tnum: bool,
    trim: bool,
}

fn style_spec(style: TextStyle) -> StyleSpec {
    let (size, weight, tnum, trim) = match style {
        // iOS Headline 17 semibold: judul lagu, nama penelepon, judul notifikasi.
        TextStyle::Title => (17.0, 600.0, false, true),
        // iOS Subheadline 15: label kedua (nama app, subjudul, isi notifikasi).
        TextStyle::Subtitle => (15.0, 400.0, false, true),
        // iOS Body 17 regular: artis lagu di kartu musik (sebesar judul, abu-abu).
        TextStyle::BodyLarge => (17.0, 400.0, false, true),
        // Waktu progress musik: Caption 12, angka tabular.
        TextStyle::Time => (12.0, 500.0, true, true),
        // Angka besar timer/stopwatch (SF Pro Display tipis).
        TextStyle::BigTime => (36.0, 300.0, true, false),
        // Teks status compact ("Silent", "Charging"): 15 semibold.
        TextStyle::Label => (15.0, 600.0, false, true),
        TextStyle::Counter => (16.0, 600.0, true, false),
        TextStyle::Mini => (11.0, 600.0, true, false),
        // iOS Footnote 13: teks kecil di bawah (aktivitas eksternal, isi alert).
        TextStyle::Body => (13.0, 400.0, false, true),
    };
    StyleSpec {
        size,
        weight,
        tnum,
        trim,
    }
}

/// Angka yang tidak muat diperkecil paling jauh sampai segini.
const MIN_NUMBER_FIT: f32 = 0.7;

/// Jarak huruf dinamis Inter (dari rsms.me/inter/dynmetrics, setara tracking SF Pro): sedikit
/// renggang di ukuran kecil, rapat di ukuran besar. Hasil dalam em.
fn inter_tracking(size: f32) -> f32 {
    -0.0223 + 0.185 * (-0.1745 * size).exp()
}

const ALL_STYLES: [TextStyle; 9] = [
    TextStyle::Title,
    TextStyle::Subtitle,
    TextStyle::BodyLarge,
    TextStyle::Time,
    TextStyle::BigTime,
    TextStyle::Label,
    TextStyle::Counter,
    TextStyle::Mini,
    TextStyle::Body,
];

struct TextFormat {
    format: IDWriteTextFormat,
    tnum: bool,
    /// Jarak tambahan setelah tiap karakter (DIP).
    tracking: f32,
}

fn text_formats(
    dwrite: &IDWriteFactory,
    inter: Option<&IDWriteFontCollection>,
    scale: f32,
    locale: PCWSTR,
) -> Result<HashMap<TextStyle, TextFormat>> {
    let mut formats = HashMap::new();
    unsafe {
        for style in ALL_STYLES {
            let s = style_spec(style);
            let size = s.size * scale;
            let format: IDWriteTextFormat = match inter {
                Some(collection) => {
                    let f6: IDWriteFactory6 = dwrite.cast()?;
                    let axes = [
                        DWRITE_FONT_AXIS_VALUE {
                            axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
                            value: s.weight,
                        },
                        // Ukuran optik mengikuti ukuran huruf, seperti SF Pro Text → Display.
                        DWRITE_FONT_AXIS_VALUE {
                            axisTag: DWRITE_FONT_AXIS_TAG_OPTICAL_SIZE,
                            value: size.clamp(14.0, 32.0),
                        },
                    ];
                    f6.CreateTextFormat(INTER_FAMILY, collection, &axes, size, locale)?
                        .cast()?
                }
                None => dwrite.CreateTextFormat(
                    if s.size >= 20.0 {
                        w!("Segoe UI Variable Display")
                    } else {
                        w!("Segoe UI Variable Text")
                    },
                    None,
                    DWRITE_FONT_WEIGHT(s.weight as i32),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    locale,
                )?,
            };
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            if s.trim {
                let sign = dwrite.CreateEllipsisTrimmingSign(&format)?;
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                format.SetTrimming(&trimming, &sign)?;
            }
            let tracking = if inter.is_some() {
                inter_tracking(size) * size
            } else {
                0.0
            };
            formats.insert(
                style,
                TextFormat {
                    format,
                    tnum: s.tnum,
                    tracking,
                },
            );
        }
    }
    Ok(formats)
}

impl ContentCache {
    pub fn new(factory: &ID2D1Factory1, dwrite: IDWriteFactory, d2d: &ID2D1DeviceContext) -> Result<Self> {
        unsafe {
            let inter = load_inter(&dwrite);
            let formats = text_formats(&dwrite, inter.as_ref(), 1.0, w!("id-ID"))?;
            let tnum = dwrite.CreateTypography()?;
            tnum.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;

            let brush = d2d.CreateSolidColorBrush(&d2c(Color::WHITE), None)?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES1 {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                    transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
                },
                None,
            )?;
            let glyphs = build_glyphs(factory)?;
            Ok(Self {
                factory: factory.clone(),
                dwrite,
                formats,
                inter,
                tnum,
                layouts: RefCell::new(HashMap::new()),
                images: HashMap::new(),
                brush,
                glyphs,
                round: round.cast()?,
                high_contrast: false,
                text_scale: 1.0,
            })
        }
    }

    pub fn warm_up(&self, d2d: &ID2D1DeviceContext) {
        unsafe {
            self.brush.SetColor(&d2c(Color::WHITE.with_alpha(0.0)));
            for style in ALL_STYLES {
                if let Ok((layout, _, _)) =
                    self.layout("Aa 0123456789 · Lagu", style, 400.0, Align::Leading, false)
                {
                    d2d.DrawTextLayout(v(0.0, 0.0), &layout, &self.brush, TEXT_OPTIONS);
                }
            }
        }
        self.layouts.borrow_mut().clear();
    }

    /// Aksesibilitas: skala teks (ikut Windows × config) dan kontras tinggi.
    /// `true` jika ada yang berubah (konten perlu digambar ulang).
    pub fn set_style(&mut self, text_scale: f32, high_contrast: bool, english: bool) -> Result<bool> {
        let locale = if english { w!("en-US") } else { w!("id-ID") };
        let changed = (text_scale - self.text_scale).abs() > 0.001 || high_contrast != self.high_contrast;
        if (text_scale - self.text_scale).abs() > 0.001 {
            self.formats = text_formats(&self.dwrite, self.inter.as_ref(), text_scale, locale)?;
            self.layouts.borrow_mut().clear();
            self.text_scale = text_scale;
        }
        self.high_contrast = high_contrast;
        Ok(changed)
    }

    fn tone(&self, c: Color) -> Color {
        if self.high_contrast && c.a > 0.3 {
            c.with_alpha(c.a.max(0.95))
        } else {
            c
        }
    }

    pub fn ensure_image(&mut self, d2d: &ID2D1DeviceContext, art: &Artwork) -> Result<()> {
        if self.images.contains_key(&art.id) {
            return Ok(());
        }
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: ManuallyDrop::new(None),
            };
            let bitmap = d2d.CreateBitmap(
                D2D_SIZE_U {
                    width: art.size,
                    height: art.size,
                },
                Some(art.pixels.as_ptr() as *const _),
                art.size * 4,
                &props,
            )?;
            let brush = d2d.CreateBitmapBrush(
                &bitmap,
                Some(&D2D1_BITMAP_BRUSH_PROPERTIES1 {
                    extendModeX: D2D1_EXTEND_MODE_CLAMP,
                    extendModeY: D2D1_EXTEND_MODE_CLAMP,
                    interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                }),
                None,
            )?;
            self.images.insert(art.id, (brush, art.size as f32));
        }
        Ok(())
    }

    pub fn retain_images(&mut self, keep: &[u64]) {
        self.images.retain(|id, _| keep.contains(id));
    }

    /// Geometri pemotong konten: pil + lingkaran split.
    pub fn shape_mask(&self, g: &ShapeGeometry) -> Result<ID2D1Geometry> {
        // Mode notch: sisi atas lurus sampai ke tepi layar.
        let extend = |r: Rect, by: f32| {
            let by = if g.notch { by } else { 0.0 };
            Rect::new(r.x, r.y - by, r.w, r.h + by)
        };
        unsafe {
            let pill: ID2D1Geometry = self
                .factory
                .CreateRoundedRectangleGeometry(&rounded(extend(g.pill(), super::notch_extend(g)), g.radius))?
                .cast()?;
            match g.bubble_rect() {
                None => Ok(pill),
                Some(b) => {
                    let circle: ID2D1Geometry = self
                        .factory
                        .CreateRoundedRectangleGeometry(&rounded(extend(b, b.h), b.w / 2.0))?
                        .cast()?;
                    Ok(self
                        .factory
                        .CreateGeometryGroup(D2D1_FILL_MODE_WINDING, &[Some(pill), Some(circle)])?
                        .cast()?)
                }
            }
        }
    }

    fn layout(
        &self,
        text: &str,
        style: TextStyle,
        max_w: f32,
        align: Align,
        marquee: bool,
    ) -> Result<(IDWriteTextLayout, f32, f32)> {
        let key = (
            text.to_string(),
            style,
            if marquee { 0 } else { (max_w * 4.0) as u32 },
            align as u8,
            marquee,
        );
        if let Some(hit) = self.layouts.borrow().get(&key) {
            return Ok(hit.clone());
        }
        let TextFormat {
            format,
            tnum,
            tracking,
        } = &self.formats[&style];
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let width = if marquee { 10_000.0 } else { max_w.max(1.0) };
            let layout = self.dwrite.CreateTextLayout(&wide, format, width, 1_000.0)?;
            if *tracking != 0.0 {
                layout.cast::<IDWriteTextLayout1>()?.SetCharacterSpacing(
                    0.0,
                    *tracking,
                    0.0,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: wide.len() as u32,
                    },
                )?;
            }
            if *tnum {
                layout.SetTypography(
                    &self.tnum,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: wide.len() as u32,
                    },
                )?;
            }
            if !marquee {
                layout.SetTextAlignment(match align {
                    Align::Leading => DWRITE_TEXT_ALIGNMENT_LEADING,
                    Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                    Align::Trailing => DWRITE_TEXT_ALIGNMENT_TRAILING,
                })?;
            }
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            let entry = (layout, m.widthIncludingTrailingWhitespace, m.height);
            let mut cache = self.layouts.borrow_mut();
            if cache.len() > 160 {
                cache.clear();
            }
            cache.insert(key, entry.clone());
            Ok(entry)
        }
    }

    /// Faktor pengecilan agar angka muat selebar `w` (1 = sudah muat), seperti `minimumScaleFactor` di
    /// iOS: waktu yang terpotong jadi "-10:…" tidak ada artinya. Teks biasa tetap memakai elipsis.
    fn number_fit(&self, text: &str, style: TextStyle, w: f32) -> Result<f32> {
        let f = &self.formats[&style];
        let number = !text.is_empty() && text.chars().all(|c| c.is_ascii_digit() || "-+:,.% ".contains(c));
        // Batas atas kasar: hampir semua angka jelas muat, jadi tidak perlu diukur.
        let widest = text.len() as f32 * unsafe { f.format.GetFontSize() } * 0.7;
        if !f.tnum || !number || w <= 0.0 || widest <= w {
            return Ok(1.0);
        }
        let (_, natural, _) = self.layout(text, style, w, Align::Leading, true)?;
        Ok(if natural > w {
            (w / (natural + 0.5)).max(MIN_NUMBER_FIT)
        } else {
            1.0
        })
    }

    /// Angka di adegan ini: (teks, lebar alami, lebar yang tersedia).
    #[cfg(test)]
    pub fn numbers(&self, nodes: &[Placed]) -> Vec<(String, f32, f32)> {
        let mut list = Vec::new();
        for p in nodes {
            if let Content::Text { text, style, .. } = &p.node.content
                && text.chars().any(|c| c.is_ascii_digit())
                && text.chars().all(|c| c.is_ascii_digit() || "-+:,.% ".contains(c))
            {
                let (_, natural, _) = self.layout(text, *style, 0.0, Align::Leading, true).unwrap();
                list.push((text.clone(), natural, p.node.frame.w));
            }
        }
        list
    }

    /// Gambar yang sudah diunggah ([`Self::ensure_image`]) dengan sudut membulat; belum ada → abu-abu.
    pub fn draw_artwork(&self, d2d: &ID2D1DeviceContext, id: u64, frame: Rect, corner: f32) {
        let rr = rounded(frame, corner * frame.w);
        unsafe {
            match self.images.get(&id) {
                Some((brush, size)) => {
                    brush.SetTransform(
                        &(Matrix3x2::scale(frame.w / size, frame.h / size)
                            * Matrix3x2::translation(frame.x, frame.y)),
                    );
                    d2d.FillRoundedRectangle(&rr, brush);
                }
                None => {
                    self.brush.SetColor(&d2c(Color::WHITE.with_alpha(0.15)));
                    d2d.FillRoundedRectangle(&rr, &self.brush);
                }
            }
        }
    }

    pub fn draw_node(&self, d2d: &ID2D1DeviceContext, p: &Placed, f: &FrameInput) -> Result<()> {
        let frame = p.frame;
        unsafe {
            match &p.node.content {
                Content::Text {
                    text,
                    style,
                    color,
                    align,
                    marquee,
                } => {
                    // Dihitung dari bingkai tujuan, jadi ukurannya tetap selama island berubah bentuk.
                    let fit = if *marquee {
                        1.0
                    } else {
                        self.number_fit(text, *style, p.node.frame.w)?
                    };
                    let mut before = Matrix3x2::identity();
                    let frame = if fit < 1.0 {
                        let w = frame.w / fit;
                        let (x, anchor) = match align {
                            Align::Leading => (frame.x, frame.x),
                            Align::Center => (frame.center_x() - w / 2.0, frame.center_x()),
                            Align::Trailing => (frame.right() - w, frame.right()),
                        };
                        d2d.GetTransform(&mut before);
                        let shrink = Matrix3x2::scale_around(fit, fit, v(anchor, frame.center_y()));
                        d2d.SetTransform(&(shrink * before));
                        Rect::new(x, frame.y, w, frame.h)
                    } else {
                        frame
                    };
                    let (layout, tw, th) = self.layout(text, *style, frame.w, *align, *marquee)?;
                    self.brush.SetColor(&d2c(self.tone(*color)));
                    let y = frame.y + (frame.h - th) / 2.0;
                    if *marquee && tw > frame.w + 0.5 {
                        // Gulir pelan setelah jeda, dengan salinan kedua agar mulus.
                        let (gap, speed, pause) = (40.0, 28.0, 2.2);
                        let travel = tw + gap;
                        let cycle = pause + (travel / speed) as f64;
                        let t = f.now.rem_euclid(cycle);
                        let offset = if t < pause {
                            0.0
                        } else {
                            ((t - pause) * speed as f64) as f32
                        };
                        d2d.PushAxisAlignedClip(&d2r(frame.inflate(1.0)), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                        d2d.DrawTextLayout(v(frame.x - offset, y), &layout, &self.brush, TEXT_OPTIONS);
                        d2d.DrawTextLayout(
                            v(frame.x - offset + travel, y),
                            &layout,
                            &self.brush,
                            TEXT_OPTIONS,
                        );
                        d2d.PopAxisAlignedClip();
                    } else if let Some(roll) = p
                        .roll
                        .as_ref()
                        .filter(|r| !r.chars.is_empty() && r.chars.len() == text.encode_utf16().count())
                    {
                        // Angka bergulir: tiap kolom karakter dipotong terpisah. Kolom yang bergulir
                        // menampilkan karakter lama (keluar) dan baru (masuk) yang bergeser vertikal
                        // sambil memudar, seperti odometer; kolom lain digambar biasa.
                        let (old, _, _) = self.layout(&roll.old, *style, frame.w, *align, false)?;
                        let base = self.tone(*color);
                        let n = roll.chars.len();
                        let mut cols = Vec::with_capacity(n);
                        for i in 0..n {
                            let (mut px, mut py) = (0.0f32, 0.0f32);
                            let mut m = DWRITE_HIT_TEST_METRICS::default();
                            layout.HitTestTextPosition(i as u32, false, &mut px, &mut py, &mut m)?;
                            cols.push(frame.x + px);
                        }
                        let lift = th * 0.72;
                        let (top, bottom) = (y - th * 0.1, y + th * 1.1);
                        let mut i = 0;
                        while i < n {
                            let (progress, dir) = roll.chars[i];
                            let mut j = i + 1;
                            if dir == 0 {
                                while j < n && roll.chars[j].1 == 0 {
                                    j += 1;
                                }
                            }
                            let left = if i == 0 { frame.x - 8.0 } else { cols[i] };
                            let right = if j == n { frame.right() + 8.0 } else { cols[j] };
                            let clip = D2D_RECT_F {
                                left,
                                top,
                                right,
                                bottom,
                            };
                            d2d.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
                            if dir == 0 {
                                self.brush.SetColor(&d2c(base));
                                d2d.DrawTextLayout(v(frame.x, y), &layout, &self.brush, TEXT_OPTIONS);
                            } else {
                                let d = dir as f32;
                                self.brush
                                    .SetColor(&d2c(base.with_alpha(base.a * (1.0 - progress))));
                                d2d.DrawTextLayout(
                                    v(frame.x, y - d * progress * lift),
                                    &old,
                                    &self.brush,
                                    TEXT_OPTIONS,
                                );
                                self.brush.SetColor(&d2c(base.with_alpha(base.a * progress)));
                                d2d.DrawTextLayout(
                                    v(frame.x, y + d * (1.0 - progress) * lift),
                                    &layout,
                                    &self.brush,
                                    TEXT_OPTIONS,
                                );
                            }
                            d2d.PopAxisAlignedClip();
                            i = j;
                        }
                    } else {
                        d2d.DrawTextLayout(v(frame.x, y), &layout, &self.brush, TEXT_OPTIONS);
                    }
                    if fit < 1.0 {
                        d2d.SetTransform(&before);
                    }
                }
                Content::Artwork { id, corner } => self.draw_artwork(d2d, *id, frame, *corner),
                Content::Glyph {
                    glyph,
                    color,
                    background,
                } => {
                    let interactive = p.node.action.is_some();
                    let pressed = interactive && f.pressed == Some(p.node.key);
                    let hovered = interactive && f.hovered == Some(p.node.key);
                    let mut base = Matrix3x2::identity();
                    d2d.GetTransform(&mut base);
                    if pressed {
                        let c = v(frame.center_x(), frame.center_y());
                        d2d.SetTransform(&(Matrix3x2::scale_around(0.88, 0.88, c) * base));
                    }
                    let circle = D2D1_ELLIPSE {
                        point: v(frame.center_x(), frame.center_y()),
                        radiusX: frame.w.min(frame.h) / 2.0,
                        radiusY: frame.w.min(frame.h) / 2.0,
                    };
                    match background {
                        Some(bg) if *glyph == Glyph::Music => {
                            self.brush.SetColor(&d2c(*bg));
                            d2d.FillRoundedRectangle(&rounded(frame, frame.w * 0.27), &self.brush);
                        }
                        Some(bg) => {
                            let bg = if hovered || pressed {
                                bg.with_alpha((bg.a * 1.45).min(1.0))
                            } else {
                                *bg
                            };
                            self.brush.SetColor(&d2c(bg));
                            d2d.FillEllipse(&circle, &self.brush);
                        }
                        None if pressed || hovered => {
                            self.brush.SetColor(&d2c(Color::WHITE.with_alpha(if pressed {
                                0.16
                            } else {
                                0.09
                            })));
                            d2d.FillEllipse(&circle, &self.brush);
                        }
                        None => {}
                    }
                    let inset = match (background.is_some(), glyph) {
                        (_, Glyph::Music) => 0.24,
                        (_, Glyph::Document) => 0.08,
                        (true, Glyph::Phone | Glyph::PhoneDown) => 0.26,
                        (true, _) => 0.31,
                        // Kontrol media iPhone besar: ikon jeda ±30 pt di bingkai 60 pt (aktif maupun
                        // nonaktif, agar ukurannya tidak melompat).
                        (false, Glyph::Play | Glyph::Pause | Glyph::Next | Glyph::Previous)
                            if frame.w >= 40.0 =>
                        {
                            0.2
                        }
                        // Ikon status (stopwatch, HUD) mengisi bingkainya; tombol lain diberi ruang
                        // agar area sentuhnya lebih besar dari ikonnya.
                        (false, _) if p.node.action.is_none() => 0.06,
                        (false, _) => 0.27,
                    };
                    self.draw_glyph(d2d, *glyph, frame.inflate(-frame.w.min(frame.h) * inset), *color);
                    d2d.SetTransform(&base);
                }
                Content::Bars { tint, active } => {
                    let (bars, color) = bar_layout(frame, *tint, *active, f.levels, f.now);
                    self.brush.SetColor(&d2c(color));
                    for bar in bars {
                        d2d.FillRoundedRectangle(&rounded(bar, bar.w / 2.0), &self.brush);
                    }
                }
                Content::Ring { value, color } => {
                    // Lintasan redup + busur sisa waktu, mulai dari atas searah jarum jam.
                    let width = (frame.w * 0.16).clamp(2.0, 8.0);
                    let r = frame.w.min(frame.h) / 2.0 - width / 2.0;
                    let (cx, cy) = (frame.center_x(), frame.center_y());
                    self.brush.SetColor(&d2c(color.with_alpha(0.28)));
                    d2d.DrawEllipse(
                        &D2D1_ELLIPSE {
                            point: v(cx, cy),
                            radiusX: r,
                            radiusY: r,
                        },
                        &self.brush,
                        width,
                        None,
                    );
                    let value = value.clamp(0.0, 1.0);
                    if value > 0.002 {
                        let pts = arc(cx, cy, r, -90.0, -90.0 + 360.0 * value.min(0.9999));
                        let geom = path(&self.factory, &[(pts.as_slice(), false)])?;
                        self.brush.SetColor(&d2c(*color));
                        d2d.DrawGeometry(&geom, &self.brush, width, &self.round);
                    }
                }
                Content::Monogram { initials } => {
                    // Gradasi monogram kontak iOS (#A5ABB8 → #858994), inisial putih semibold.
                    let r = frame.w.min(frame.h) / 2.0;
                    let (cx, cy) = (frame.center_x(), frame.center_y());
                    let steps = 12;
                    for i in 0..steps {
                        // Pita horizontal di dalam lingkaran: gradasi vertikal tanpa sumber daya brush baru.
                        let t0 = i as f32 / steps as f32;
                        let t1 = (i + 1) as f32 / steps as f32;
                        let mix = |a: f32, b: f32| a + (b - a) * (t0 + t1) / 2.0;
                        let c = Color::new(mix(0.647, 0.522), mix(0.671, 0.537), mix(0.722, 0.580), 1.0);
                        self.brush.SetColor(&d2c(self.tone(c)));
                        let band = D2D_RECT_F {
                            left: cx - r,
                            top: cy - r + 2.0 * r * t0,
                            right: cx + r,
                            bottom: cy - r + 2.0 * r * t1 + 0.5,
                        };
                        d2d.PushAxisAlignedClip(&band, D2D1_ANTIALIAS_MODE_ALIASED);
                        d2d.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: v(cx, cy),
                                radiusX: r,
                                radiusY: r,
                            },
                            &self.brush,
                        );
                        d2d.PopAxisAlignedClip();
                    }
                    let (layout, _, th) =
                        self.layout(initials, TextStyle::Title, frame.w, Align::Center, false)?;
                    self.brush.SetColor(&d2c(self.tone(Color::WHITE)));
                    d2d.DrawTextLayout(v(frame.x, cy - th / 2.0), &layout, &self.brush, TEXT_OPTIONS);
                }
                Content::Pill { color } => {
                    let pressed = f.pressed == Some(p.node.key);
                    let hovered = f.hovered == Some(p.node.key);
                    let boost = if pressed {
                        0.2
                    } else if hovered {
                        0.1
                    } else {
                        0.0
                    };
                    self.brush
                        .SetColor(&d2c(self.tone(color.with_alpha((color.a + boost).min(1.0)))));
                    d2d.FillRoundedRectangle(&rounded(frame, frame.h / 2.0), &self.brush);
                }
                Content::Battery { level, color } => {
                    // Badan baterai (outline), kutub, lalu isi sesuai level.
                    let body = Rect::new(frame.x, frame.y, frame.w - 3.0, frame.h);
                    self.brush.SetColor(&d2c(Color::WHITE.with_alpha(0.45)));
                    d2d.DrawRoundedRectangle(&rounded(body.inflate(-0.6), 3.4), &self.brush, 1.2, None);
                    let nub = Rect::new(frame.right() - 2.0, frame.center_y() - 2.5, 2.0, 5.0);
                    d2d.FillRoundedRectangle(&rounded(nub, 1.0), &self.brush);
                    let inner = body.inflate(-2.4);
                    let fill = Rect::new(
                        inner.x,
                        inner.y,
                        (inner.w * level.clamp(0.0, 1.0)).max(1.5),
                        inner.h,
                    );
                    self.brush.SetColor(&d2c(*color));
                    d2d.FillRoundedRectangle(&rounded(fill, 1.8), &self.brush);
                }
                Content::Progress { value, tint } => {
                    let hovered = f.hovered == Some(p.node.key);
                    let thick = if f.scrubbing {
                        10.0
                    } else if hovered {
                        8.0
                    } else {
                        6.5
                    };
                    let y = frame.center_y() - thick / 2.0;
                    let track = Rect::new(frame.x, y, frame.w, thick);
                    // iPhone: jalur putih ±12%, isi abu-abu (putih 60%) yang menjadi terang saat
                    // disentuh/digeser.
                    self.brush.SetColor(&d2c(Color::WHITE.with_alpha(0.12)));
                    d2d.FillRoundedRectangle(&rounded(track, thick / 2.0), &self.brush);
                    let filled = Rect::new(frame.x, y, (frame.w * value.clamp(0.0, 1.0)).max(thick), thick);
                    let active = f.scrubbing || hovered;
                    self.brush
                        .SetColor(&d2c(if active { tint.with_alpha(1.0) } else { *tint }));
                    d2d.FillRoundedRectangle(&rounded(filled, thick / 2.0), &self.brush);
                }
            }
        }
        Ok(())
    }

    fn draw_glyph(&self, d2d: &ID2D1DeviceContext, glyph: Glyph, b: Rect, color: Color) {
        let Some(geom) = self.glyphs.get(&glyph) else {
            return;
        };
        unsafe {
            let mut base = Matrix3x2::identity();
            d2d.GetTransform(&mut base);
            d2d.SetTransform(&(Matrix3x2::scale(b.w, b.h) * Matrix3x2::translation(b.x, b.y) * base));
            self.brush.SetColor(&d2c(self.tone(color)));
            if let Some(fill) = &geom.fill {
                d2d.FillGeometry(fill, &self.brush, None);
            }
            if let Some((stroke, width)) = &geom.stroke {
                d2d.DrawGeometry(stroke, &self.brush, *width, &self.round);
            }
            d2d.SetTransform(&base);
        }
    }

    pub fn draw_overlay(&self, d2d: &ID2D1DeviceContext, text: &str) -> Result<()> {
        let (layout, tw, th) = self.layout(text, TextStyle::Time, 400.0, Align::Leading, true)?;
        unsafe {
            d2d.SetTransform(&Matrix3x2::identity());
            self.brush.SetColor(&d2c(Color::BLACK.with_alpha(0.7)));
            d2d.FillRoundedRectangle(
                &rounded(Rect::new(4.0, 4.0, tw + 12.0, th + 6.0), 6.0),
                &self.brush,
            );
            self.brush.SetColor(&d2c(Color::new(0.4, 1.0, 0.5, 1.0)));
            d2d.DrawTextLayout(v(10.0, 7.0), &layout, &self.brush, TEXT_OPTIONS);
        }
        Ok(())
    }
}

/// Bangun path dari daftar figur (titik dalam kotak satuan 0..1).
fn path(factory: &ID2D1Factory1, figures: &[(&[(f32, f32)], bool)]) -> Result<ID2D1Geometry> {
    unsafe {
        let g = factory.CreatePathGeometry()?;
        let sink = g.Open()?;
        for (points, closed) in figures {
            let (x0, y0) = points[0];
            sink.BeginFigure(
                v(x0, y0),
                if *closed {
                    D2D1_FIGURE_BEGIN_FILLED
                } else {
                    D2D1_FIGURE_BEGIN_HOLLOW
                },
            );
            let rest: Vec<Vector2> = points[1..].iter().map(|&(x, y)| v(x, y)).collect();
            sink.AddLines(&rest);
            sink.EndFigure(if *closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
        }
        sink.Close()?;
        Ok(g.cast()?)
    }
}

fn rrect(factory: &ID2D1Factory1, l: f32, t: f32, r: f32, b: f32, radius: f32) -> Result<ID2D1Geometry> {
    unsafe {
        Ok(factory
            .CreateRoundedRectangleGeometry(&rounded(Rect::new(l, t, r - l, b - t), radius))?
            .cast()?)
    }
}

fn group(factory: &ID2D1Factory1, parts: Vec<ID2D1Geometry>) -> Result<ID2D1Geometry> {
    let parts: Vec<Option<ID2D1Geometry>> = parts.into_iter().map(Some).collect();
    unsafe {
        Ok(factory
            .CreateGeometryGroup(D2D1_FILL_MODE_WINDING, &parts)?
            .cast()?)
    }
}

/// Ikon vektor gaya SF Symbols "fill" (digambar sendiri; tidak memakai aset Apple).
/// Sudut segitiga dibulatkan dengan stroke ber-join bulat.
fn build_glyphs(factory: &ID2D1Factory1) -> Result<HashMap<Glyph, GlyphGeom>> {
    let mut map = HashMap::new();
    let tri = |pts: &[(f32, f32)]| path(factory, &[(pts, true)]);

    let play = tri(&[(0.2, 0.1), (0.9, 0.5), (0.2, 0.9)])?;
    map.insert(
        Glyph::Play,
        GlyphGeom {
            fill: Some(play.clone()),
            stroke: Some((play, 0.12)),
        },
    );

    let pause = group(
        factory,
        vec![
            rrect(factory, 0.16, 0.08, 0.4, 0.92, 0.07)?,
            rrect(factory, 0.6, 0.08, 0.84, 0.92, 0.07)?,
        ],
    )?;
    map.insert(
        Glyph::Pause,
        GlyphGeom {
            fill: Some(pause),
            stroke: None,
        },
    );

    let next = path(
        factory,
        &[
            (&[(0.04, 0.16), (0.5, 0.5), (0.04, 0.84)], true),
            (&[(0.5, 0.16), (0.96, 0.5), (0.5, 0.84)], true),
        ],
    )?;
    map.insert(
        Glyph::Next,
        GlyphGeom {
            fill: Some(next.clone()),
            stroke: Some((next, 0.08)),
        },
    );

    let prev = path(
        factory,
        &[
            (&[(0.96, 0.16), (0.5, 0.5), (0.96, 0.84)], true),
            (&[(0.5, 0.16), (0.04, 0.5), (0.5, 0.84)], true),
        ],
    )?;
    map.insert(
        Glyph::Previous,
        GlyphGeom {
            fill: Some(prev.clone()),
            stroke: Some((prev, 0.08)),
        },
    );

    map.insert(
        Glyph::Stop,
        GlyphGeom {
            fill: Some(rrect(factory, 0.14, 0.14, 0.86, 0.86, 0.14)?),
            stroke: None,
        },
    );

    let ring: ID2D1Geometry = unsafe {
        factory
            .CreateEllipseGeometry(&D2D1_ELLIPSE {
                point: v(0.5, 0.57),
                radiusX: 0.37,
                radiusY: 0.37,
            })?
            .cast()?
    };
    let hands = path(
        factory,
        &[
            (&[(0.5, 0.57), (0.5, 0.37)], false),
            (&[(0.4, 0.06), (0.6, 0.06)], false),
            (&[(0.5, 0.06), (0.5, 0.2)], false),
        ],
    )?;
    map.insert(
        Glyph::Stopwatch,
        GlyphGeom {
            fill: None,
            stroke: Some((group(factory, vec![ring, hands])?, 0.11)),
        },
    );

    let head: ID2D1Geometry = unsafe {
        factory
            .CreateEllipseGeometry(&D2D1_ELLIPSE {
                point: v(0.33, 0.77),
                radiusX: 0.18,
                radiusY: 0.145,
            })?
            .cast()?
    };
    let stem = tri(&[
        (0.43, 0.77),
        (0.43, 0.12),
        (0.86, 0.03),
        (0.86, 0.23),
        (0.52, 0.3),
        (0.52, 0.77),
    ])?;
    map.insert(
        Glyph::Music,
        GlyphGeom {
            fill: Some(group(factory, vec![head, stem])?),
            stroke: None,
        },
    );

    build_hud_glyphs(factory, &mut map)?;
    build_phase5_glyphs(factory, &mut map)?;
    Ok(map)
}

/// Titik-titik busur lingkaran (derajat, searah jarum jam karena sumbu y ke bawah).
fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Vec<(f32, f32)> {
    const N: usize = 18;
    (0..=N)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f32 / N as f32).to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

fn circle(factory: &ID2D1Factory1, cx: f32, cy: f32, r: f32) -> Result<ID2D1Geometry> {
    unsafe {
        Ok(factory
            .CreateEllipseGeometry(&D2D1_ELLIPSE {
                point: v(cx, cy),
                radiusX: r,
                radiusY: r,
            })?
            .cast()?)
    }
}

/// Garis/busur terbuka untuk di-stroke.
fn lines(factory: &ID2D1Factory1, figures: &[Vec<(f32, f32)>]) -> Result<ID2D1Geometry> {
    let figs: Vec<(&[(f32, f32)], bool)> = figures.iter().map(|f| (f.as_slice(), false)).collect();
    path(factory, &figs)
}

fn fill_stroke(fill: Option<ID2D1Geometry>, stroke: Option<(ID2D1Geometry, f32)>) -> GlyphGeom {
    GlyphGeom { fill, stroke }
}

/// Ikon HUD sistem (Fase 3), gaya "fill" yang sama dengan ikon media.
fn build_hud_glyphs(factory: &ID2D1Factory1, map: &mut HashMap<Glyph, GlyphGeom>) -> Result<()> {
    let f = factory;
    let closed = |pts: &[(f32, f32)]| path(f, &[(pts, true)]);

    // Speaker: badan + 0–3 gelombang, atau tanda silang saat mute.
    let body = closed(&[
        (0.06, 0.36),
        (0.25, 0.36),
        (0.5, 0.12),
        (0.5, 0.88),
        (0.25, 0.64),
        (0.06, 0.64),
    ])?;
    let waves = [
        arc(0.5, 0.5, 0.15, -42.0, 42.0),
        arc(0.5, 0.5, 0.29, -45.0, 45.0),
        arc(0.5, 0.5, 0.43, -46.0, 46.0),
    ];
    for (glyph, n) in [
        (Glyph::Speaker0, 0),
        (Glyph::Speaker1, 1),
        (Glyph::Speaker2, 2),
        (Glyph::Speaker3, 3),
    ] {
        let mut figs = vec![vec![
            (0.06, 0.36),
            (0.25, 0.36),
            (0.5, 0.12),
            (0.5, 0.88),
            (0.25, 0.64),
            (0.06, 0.64),
            (0.06, 0.36),
        ]];
        figs.extend(waves[..n].iter().cloned());
        map.insert(
            glyph,
            fill_stroke(Some(body.clone()), Some((lines(f, &figs)?, 0.075))),
        );
    }
    let cross = lines(
        f,
        &[
            vec![
                (0.06, 0.36),
                (0.25, 0.36),
                (0.5, 0.12),
                (0.5, 0.88),
                (0.25, 0.64),
                (0.06, 0.64),
                (0.06, 0.36),
            ],
            vec![(0.66, 0.37), (0.92, 0.63)],
            vec![(0.92, 0.37), (0.66, 0.63)],
        ],
    )?;
    map.insert(Glyph::SpeakerMute, fill_stroke(Some(body), Some((cross, 0.075))));

    // Matahari (brightness).
    let rays: Vec<Vec<(f32, f32)>> = (0..8)
        .map(|i| {
            let a = (i as f32 * 45.0).to_radians();
            vec![
                (0.5 + 0.32 * a.cos(), 0.5 + 0.32 * a.sin()),
                (0.5 + 0.44 * a.cos(), 0.5 + 0.44 * a.sin()),
            ]
        })
        .collect();
    map.insert(
        Glyph::Sun,
        fill_stroke(Some(circle(f, 0.5, 0.5, 0.19)?), Some((lines(f, &rays)?, 0.08))),
    );

    // Mikrofon.
    let capsule = rrect(f, 0.35, 0.04, 0.65, 0.6, 0.15)?;
    let holder = vec![
        arc(0.5, 0.42, 0.27, 0.0, 180.0),
        vec![(0.5, 0.69), (0.5, 0.87)],
        vec![(0.35, 0.9), (0.65, 0.9)],
    ];
    map.insert(
        Glyph::Mic,
        fill_stroke(Some(capsule.clone()), Some((lines(f, &holder)?, 0.08))),
    );
    let mut holder_off = holder.clone();
    holder_off.push(vec![(0.12, 0.08), (0.88, 0.94)]);
    map.insert(
        Glyph::MicOff,
        fill_stroke(Some(capsule), Some((lines(f, &holder_off)?, 0.08))),
    );

    // Headphone.
    let cups = group(
        f,
        vec![
            rrect(f, 0.08, 0.52, 0.3, 0.93, 0.08)?,
            rrect(f, 0.7, 0.52, 0.92, 0.93, 0.08)?,
        ],
    )?;
    map.insert(
        Glyph::Headphones,
        fill_stroke(
            Some(cups),
            Some((lines(f, &[arc(0.5, 0.58, 0.39, 180.0, 360.0)])?, 0.09)),
        ),
    );

    // Petir (charging).
    let bolt = closed(&[
        (0.6, 0.03),
        (0.2, 0.56),
        (0.47, 0.56),
        (0.4, 0.97),
        (0.8, 0.42),
        (0.53, 0.42),
    ])?;
    map.insert(Glyph::Bolt, fill_stroke(Some(bolt.clone()), Some((bolt, 0.05))));

    // Daun (penghemat energi): lensa dari dua busur + tangkai.
    let (c1, c2, r) = ((0.747, 0.747), (0.253, 0.253), 0.594);
    let mut leaf = arc(c1.0, c1.1, r, 171.0, 279.0);
    leaf.extend(arc(c2.0, c2.1, r, 351.0, 459.0));
    let leaf_fill = closed(&leaf)?;
    map.insert(
        Glyph::Leaf,
        fill_stroke(
            Some(leaf_fill),
            Some((lines(f, &[vec![(0.05, 0.95), (0.3, 0.7)]])?, 0.08)),
        ),
    );

    // Wi-Fi.
    let wifi_arcs = vec![
        arc(0.5, 0.82, 0.26, 225.0, 315.0),
        arc(0.5, 0.82, 0.48, 225.0, 315.0),
        arc(0.5, 0.82, 0.69, 226.0, 314.0),
    ];
    map.insert(
        Glyph::Wifi,
        fill_stroke(
            Some(circle(f, 0.5, 0.82, 0.075)?),
            Some((lines(f, &wifi_arcs)?, 0.09)),
        ),
    );
    let mut wifi_off = wifi_arcs.clone();
    wifi_off.push(vec![(0.1, 0.1), (0.9, 0.95)]);
    map.insert(
        Glyph::WifiOff,
        fill_stroke(
            Some(circle(f, 0.5, 0.82, 0.075)?),
            Some((lines(f, &wifi_off)?, 0.09)),
        ),
    );

    // Ethernet.
    let blocks = group(
        f,
        vec![
            rrect(f, 0.34, 0.06, 0.66, 0.34, 0.05)?,
            rrect(f, 0.06, 0.66, 0.3, 0.92, 0.05)?,
            rrect(f, 0.38, 0.66, 0.62, 0.92, 0.05)?,
            rrect(f, 0.7, 0.66, 0.94, 0.92, 0.05)?,
        ],
    )?;
    let wires = lines(
        f,
        &[
            vec![(0.5, 0.34), (0.5, 0.66)],
            vec![(0.18, 0.66), (0.18, 0.52), (0.82, 0.52), (0.82, 0.66)],
        ],
    )?;
    map.insert(Glyph::Ethernet, fill_stroke(Some(blocks), Some((wires, 0.07))));

    // Gembok tertutup / terbuka.
    let lock_body = rrect(f, 0.16, 0.44, 0.84, 0.95, 0.1)?;
    let mut shackle = vec![(0.3, 0.46), (0.3, 0.3)];
    shackle.extend(arc(0.5, 0.3, 0.2, 180.0, 360.0));
    shackle.push((0.7, 0.46));
    map.insert(
        Glyph::LockClosed,
        fill_stroke(Some(lock_body.clone()), Some((lines(f, &[shackle])?, 0.1))),
    );
    let mut open = vec![(0.3, 0.3), (0.3, 0.17)];
    open.extend(arc(0.5, 0.17, 0.2, 180.0, 360.0));
    open.push((0.7, 0.46));
    map.insert(
        Glyph::LockOpen,
        fill_stroke(Some(lock_body), Some((lines(f, &[open])?, 0.1))),
    );

    // Caps Lock: panah ke atas + garis bawah.
    let arrow = closed(&[
        (0.5, 0.06),
        (0.9, 0.48),
        (0.68, 0.48),
        (0.68, 0.7),
        (0.32, 0.7),
        (0.32, 0.48),
        (0.1, 0.48),
    ])?;
    let caps = group(f, vec![arrow.clone(), rrect(f, 0.32, 0.8, 0.68, 0.92, 0.03)?])?;
    map.insert(Glyph::CapsLock, fill_stroke(Some(caps), Some((arrow, 0.05))));

    // Tutup (X) dan ulangi (↻) untuk timer.
    map.insert(
        Glyph::Close,
        fill_stroke(
            None,
            Some((
                lines(
                    f,
                    &[vec![(0.22, 0.22), (0.78, 0.78)], vec![(0.78, 0.22), (0.22, 0.78)]],
                )?,
                0.12,
            )),
        ),
    );
    let head = closed(&[(0.293, 0.239), (0.31, 0.41), (0.136, 0.31)])?;
    map.insert(
        Glyph::Repeat,
        fill_stroke(
            Some(head),
            Some((lines(f, &[arc(0.5, 0.52, 0.32, -60.0, 205.0)])?, 0.11)),
        ),
    );

    map.insert(
        Glyph::ArrowUp,
        fill_stroke(
            None,
            Some((
                lines(
                    f,
                    &[
                        vec![(0.5, 0.9), (0.5, 0.12)],
                        vec![(0.2, 0.42), (0.5, 0.12), (0.8, 0.42)],
                    ],
                )?,
                0.12,
            )),
        ),
    );

    // Num Lock: angka 1 dalam kotak.
    let frame = rrect(f, 0.08, 0.08, 0.92, 0.92, 0.18)?;
    let one = lines(
        f,
        &[
            vec![(0.38, 0.36), (0.52, 0.26), (0.52, 0.74)],
            vec![(0.4, 0.74), (0.64, 0.74)],
        ],
    )?;
    map.insert(
        Glyph::NumLock,
        fill_stroke(None, Some((group(f, vec![frame, one])?, 0.08))),
    );
    Ok(())
}

/// Ikon Fase 5: notifikasi, panggilan, shelf, privasi, fokus.
fn build_phase5_glyphs(factory: &ID2D1Factory1, map: &mut HashMap<Glyph, GlyphGeom>) -> Result<()> {
    let f = factory;
    let closed = |pts: &[(f32, f32)]| path(f, &[(pts, true)]);

    map.insert(Glyph::Dot, fill_stroke(Some(circle(f, 0.5, 0.5, 0.5)?), None));

    // Centang & peringatan (untuk aktivitas API).
    map.insert(
        Glyph::Check,
        fill_stroke(
            None,
            Some((lines(f, &[vec![(0.16, 0.54), (0.4, 0.77), (0.85, 0.24)]])?, 0.13)),
        ),
    );
    let tri = closed(&[(0.5, 0.06), (0.96, 0.9), (0.04, 0.9)])?;
    let mark = group(
        f,
        vec![
            rrect(f, 0.45, 0.32, 0.55, 0.62, 0.05)?,
            circle(f, 0.5, 0.75, 0.06)?,
        ],
    )?;
    map.insert(
        Glyph::Warning,
        fill_stroke(Some(exclude(f, &tri, &mark)?), Some((tri, 0.06))),
    );

    // Lonceng: kubah + bibir + bandul.
    let mut bell = vec![(0.14, 0.76)];
    bell.extend(arc(0.5, 0.42, 0.3, 180.0, 360.0));
    bell.push((0.86, 0.76));
    let bell_fill = group(
        f,
        vec![
            closed(&bell)?,
            rrect(f, 0.08, 0.72, 0.92, 0.8, 0.04)?,
            circle(f, 0.5, 0.88, 0.09)?,
        ],
    )?;
    map.insert(
        Glyph::Bell,
        fill_stroke(
            Some(bell_fill),
            Some((lines(f, &[vec![(0.5, 0.06), (0.5, 0.13)]])?, 0.08)),
        ),
    );

    // Gagang telepon miring (seperti phone.fill): busur tebal + ujung bulat.
    let handset = lines(f, &[arc(0.8, 0.8, 0.56, 182.0, 268.0)])?;
    let ends = group(
        f,
        vec![circle(f, 0.27, 0.76, 0.15)?, circle(f, 0.76, 0.27, 0.15)?],
    )?;
    map.insert(Glyph::Phone, fill_stroke(Some(ends), Some((handset, 0.2))));
    // Gagang mendatar (seperti phone.down.fill) untuk tombol tolak.
    let handset_down = lines(f, &[arc(0.5, 0.85, 0.42, 218.0, 322.0)])?;
    let ends_down = group(
        f,
        vec![circle(f, 0.19, 0.58, 0.14)?, circle(f, 0.81, 0.58, 0.14)?],
    )?;
    map.insert(
        Glyph::PhoneDown,
        fill_stroke(Some(ends_down), Some((handset_down, 0.2))),
    );

    // Rak (tray): baki dengan cekungan.
    let tray = lines(
        f,
        &[
            vec![(0.08, 0.5), (0.08, 0.88), (0.92, 0.88), (0.92, 0.5)],
            vec![
                (0.08, 0.5),
                (0.32, 0.5),
                (0.38, 0.64),
                (0.62, 0.64),
                (0.68, 0.5),
                (0.92, 0.5),
            ],
        ],
    )?;
    let arrow = lines(
        f,
        &[
            vec![(0.5, 0.06), (0.5, 0.42)],
            vec![(0.36, 0.3), (0.5, 0.43), (0.64, 0.3)],
        ],
    )?;
    map.insert(
        Glyph::Tray,
        fill_stroke(None, Some((group(f, vec![tray, arrow])?, 0.085))),
    );

    // Bagikan: kotak terbuka + panah ke atas.
    let share = lines(
        f,
        &[
            vec![
                (0.34, 0.38),
                (0.18, 0.38),
                (0.18, 0.94),
                (0.82, 0.94),
                (0.82, 0.38),
                (0.66, 0.38),
            ],
            vec![(0.5, 0.06), (0.5, 0.62)],
            vec![(0.33, 0.22), (0.5, 0.06), (0.67, 0.22)],
        ],
    )?;
    map.insert(Glyph::Share, fill_stroke(None, Some((share, 0.085))));

    // Kamera video: badan + lensa segitiga.
    let cam = group(
        f,
        vec![
            rrect(f, 0.04, 0.24, 0.68, 0.76, 0.1)?,
            closed(&[(0.72, 0.44), (0.96, 0.28), (0.96, 0.72), (0.72, 0.56)])?,
        ],
    )?;
    map.insert(Glyph::Camera, fill_stroke(Some(cam), None));

    // Dokumen dengan sudut terlipat.
    let doc = closed(&[
        (0.18, 0.04),
        (0.6, 0.04),
        (0.84, 0.28),
        (0.84, 0.96),
        (0.18, 0.96),
    ])?;
    let fold = lines(f, &[vec![(0.6, 0.04), (0.6, 0.28), (0.84, 0.28)]])?;
    map.insert(
        Glyph::Document,
        GlyphGeom {
            fill: Some(doc),
            stroke: Some((fold, 0.06)),
        },
    );

    // Layar dengan titik rekam.
    let screen = lines(
        f,
        &[
            vec![
                (0.06, 0.14),
                (0.94, 0.14),
                (0.94, 0.74),
                (0.06, 0.74),
                (0.06, 0.14),
            ],
            vec![(0.32, 0.9), (0.68, 0.9)],
        ],
    )?;
    map.insert(
        Glyph::Screen,
        fill_stroke(Some(circle(f, 0.5, 0.44, 0.13)?), Some((screen, 0.08))),
    );

    // Bulan sabit (fokus): lingkaran dikurangi lingkaran yang digeser.
    let moon = exclude(f, &circle(f, 0.5, 0.5, 0.42)?, &circle(f, 0.7, 0.32, 0.33)?)?;
    map.insert(Glyph::Moon, fill_stroke(Some(moon), None));

    // Pesawat dari atas, hidung ke kanan (seperti ikon mode pesawat).
    let plane = path(
        f,
        &[
            (
                &[
                    (0.08, 0.465),
                    (0.80, 0.45),
                    (0.93, 0.47),
                    (0.97, 0.5),
                    (0.93, 0.53),
                    (0.80, 0.55),
                    (0.08, 0.535),
                ],
                true,
            ),
            (&[(0.50, 0.46), (0.30, 0.06), (0.41, 0.06), (0.68, 0.46)], true),
            (&[(0.50, 0.54), (0.30, 0.94), (0.41, 0.94), (0.68, 0.54)], true),
            (&[(0.13, 0.47), (0.05, 0.26), (0.13, 0.26), (0.27, 0.47)], true),
            (&[(0.13, 0.53), (0.05, 0.74), (0.13, 0.74), (0.27, 0.53)], true),
        ],
    )?;
    map.insert(
        Glyph::Airplane,
        fill_stroke(Some(plane.clone()), Some((plane, 0.05))),
    );

    // Rune Bluetooth.
    let bt = lines(
        f,
        &[vec![
            (0.26, 0.30),
            (0.72, 0.68),
            (0.50, 0.88),
            (0.50, 0.12),
            (0.72, 0.32),
            (0.26, 0.70),
        ]],
    )?;
    map.insert(Glyph::Bluetooth, fill_stroke(None, Some((bt, 0.1))));

    // Lampu malam: matahari terbenam (setengah lingkaran di atas cakrawala + sinar).
    let mut half = arc(0.5, 0.7, 0.24, 180.0, 360.0);
    half.push((0.5, 0.7));
    let mut rays = vec![vec![(0.06, 0.7), (0.94, 0.7)], vec![(0.3, 0.86), (0.7, 0.86)]];
    for a in [200.0f32, 235.0, 270.0, 305.0, 340.0] {
        let r = a.to_radians();
        rays.push(vec![
            (0.5 + 0.33 * r.cos(), 0.7 + 0.33 * r.sin()),
            (0.5 + 0.44 * r.cos(), 0.7 + 0.44 * r.sin()),
        ]);
    }
    map.insert(
        Glyph::NightLight,
        fill_stroke(Some(closed(&half)?), Some((lines(f, &rays)?, 0.08))),
    );

    // Pengukur (mode daya): busur terbuka di bawah, jarum ke kanan atas, poros bulat.
    let needle = 315.0f32.to_radians();
    let gauge = lines(
        f,
        &[
            arc(0.5, 0.58, 0.4, 145.0, 395.0),
            vec![
                (0.5, 0.58),
                (0.5 + 0.27 * needle.cos(), 0.58 + 0.27 * needle.sin()),
            ],
        ],
    )?;
    map.insert(
        Glyph::Gauge,
        fill_stroke(Some(circle(f, 0.5, 0.58, 0.08)?), Some((gauge, 0.09))),
    );

    // Hotspot seluler: dua cincin bertaut (seperti Personal Hotspot iPhone).
    let rings = lines(
        f,
        &[
            arc(0.37, 0.39, 0.25, 0.0, 360.0),
            arc(0.63, 0.61, 0.25, 0.0, 360.0),
        ],
    )?;
    map.insert(Glyph::Hotspot, fill_stroke(None, Some((rings, 0.1))));
    Ok(())
}

/// `a` dikurangi `b`.
fn exclude(factory: &ID2D1Factory1, a: &ID2D1Geometry, b: &ID2D1Geometry) -> Result<ID2D1Geometry> {
    unsafe {
        let g = factory.CreatePathGeometry()?;
        let sink = g.Open()?;
        a.CombineWithGeometry(b, D2D1_COMBINE_MODE_EXCLUDE, None, 0.001, &sink)?;
        sink.Close()?;
        Ok(g.cast()?)
    }
}

pub const BAR_COUNT: usize = 5;

/// Posisi bar visualizer & warnanya. Dipakai jalur Direct2D (saat transisi) dan shader
/// (saat diam) agar keduanya identik.
pub fn bar_layout(
    frame: Rect,
    tint: Color,
    active: bool,
    levels: Option<[f32; BAR_COUNT]>,
    now: f64,
) -> ([Rect; BAR_COUNT], Color) {
    // Pita bass di tengah, seperti waveform iPhone.
    const ORDER: [usize; BAR_COUNT] = [3, 1, 0, 2, 4];
    const SPEED: [f64; BAR_COUNT] = [5.3, 7.1, 6.2, 8.4, 5.9];
    let bw = 3.0;
    let gap = (frame.w - BAR_COUNT as f32 * bw) / (BAR_COUNT - 1) as f32;
    let color = if active { tint } else { tint.with_alpha(0.55) };
    let bars = std::array::from_fn(|i| {
        let level = if !active {
            0.0
        } else if let Some(levels) = levels {
            levels[ORDER[i]]
        } else {
            let wobble = (now * SPEED[i] + i as f64 * 1.7).sin() * ((now * 1.3 + i as f64).sin() * 0.5 + 0.5);
            (0.45 + 0.4 * wobble) as f32
        };
        let h = bw + (frame.h - bw) * level.clamp(0.0, 1.0);
        Rect::new(frame.x + i as f32 * (bw + gap), frame.center_y() - h / 2.0, bw, h)
    });
    (bars, color)
}

fn hash_color(c: Color, h: &mut impl Hasher) {
    [
        (c.r * 255.0) as i32,
        (c.g * 255.0) as i32,
        (c.b * 255.0) as i32,
        (c.a * 255.0) as i32,
    ]
    .hash(h);
}

impl ContentCache {
    /// Sidik jari konten frame. Jika sama dengan frame sebelumnya, tekstur konten tidak
    /// perlu digambar ulang (Direct2D tidak disentuh sama sekali).
    pub fn fingerprint(&self, f: &FrameInput, shader_bars: bool) -> u64 {
        let q = |v: f32| (v * 8.0).round() as i32;
        let mut h = DefaultHasher::new();
        (
            f.hovered.map(|k| k.0),
            f.pressed.map(|k| k.0),
            f.scrubbing,
            f.transitioning,
            f.blur,
            f.overlay,
        )
            .hash(&mut h);
        (
            q(f.shape.content_scale * 100.0),
            q(f.shape.cx),
            q(f.shape.opacity * 32.0),
            shader_bars,
        )
            .hash(&mut h);
        for p in f.nodes {
            p.node.key.0.hash(&mut h);
            (
                q(p.frame.x),
                q(p.frame.y),
                q(p.frame.w),
                q(p.frame.h),
                (p.presence * 255.0) as i32,
            )
                .hash(&mut h);
            match &p.node.content {
                Content::Text {
                    text,
                    style,
                    color,
                    align,
                    marquee,
                } => {
                    (text, style, *align as u8).hash(&mut h);
                    hash_color(*color, &mut h);
                    if let Some(roll) = &p.roll {
                        roll.old.hash(&mut h);
                        for (progress, dir) in &roll.chars {
                            ((progress * 200.0) as i32, *dir).hash(&mut h);
                        }
                    }
                    if *marquee
                        && let Ok((_, tw, _)) = self.layout(text, *style, p.frame.w, *align, true)
                        && tw > p.frame.w + 0.5
                    {
                        ((f.now * 60.0) as i64).hash(&mut h);
                    }
                }
                Content::Artwork { id, corner } => (id, q(*corner * 100.0)).hash(&mut h),
                Content::Glyph {
                    glyph,
                    color,
                    background,
                } => {
                    glyph.hash(&mut h);
                    hash_color(*color, &mut h);
                    background.map(|b| hash_color(b, &mut h));
                }
                Content::Bars { .. } => {
                    if !shader_bars {
                        ((f.now * 240.0) as i64).hash(&mut h);
                    }
                }
                Content::Ring { value, color } => {
                    ((value * 600.0) as i32).hash(&mut h);
                    hash_color(*color, &mut h);
                }
                Content::Pill { color } => hash_color(*color, &mut h),
                Content::Monogram { initials } => initials.hash(&mut h),
                Content::Battery { level, color } => {
                    ((level * 1000.0) as i32).hash(&mut h);
                    hash_color(*color, &mut h);
                }
                Content::Progress { value, tint } => {
                    ((value * 2000.0) as i32).hash(&mut h);
                    hash_color(*tint, &mut h);
                }
            }
        }
        h.finish()
    }
}
