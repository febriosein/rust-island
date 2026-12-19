//! Skema aktivitas & alert: bentuk di kabel (`*Spec`, semua kolom opsional) dan bentuk yang
//! sudah divalidasi (`Activity`, `Alert`) yang dipakai island.
//!
//! Wilayah tampilan mengikuti Live Activity iPhone:
//! - compact: `leading` (kiri) + `trailing` (kanan) di pil satu baris;
//! - minimal: lingkaran kecil saat island terbagi dua (default = compact.leading);
//! - expanded: `leading` (ikon/gambar besar), `trailing`, `center` (judul + subjudul),
//!   `bottom` (teks, progress bar, sampai 3 tombol).

use serde::{Deserialize, Serialize};

use crate::{ApiError, ErrorCode, MAX_IMAGE_BYTES};

/// Ikon bawaan yang boleh dipakai klien.
pub const ICONS: &[&str] = &[
    "music",
    "play",
    "pause",
    "next",
    "previous",
    "stop",
    "timer",
    "stopwatch",
    "bell",
    "phone",
    "download",
    "share",
    "camera",
    "mic",
    "screen",
    "moon",
    "bolt",
    "leaf",
    "wifi",
    "lock",
    "unlock",
    "document",
    "close",
    "repeat",
    "sun",
    "headphones",
    "check",
    "warning",
    "dot",
];

pub const MAX_BUTTONS: usize = 3;
pub const DEFAULT_TTL: f64 = 3600.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    #[default]
    Normal,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SlotSpec {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// PNG/JPEG base64 (boleh data URL), maks 256 KB.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// 0..1 → cincin progress (bila tanpa teks).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<f32>,
    /// Warna ikon/teks/cincin, "#RRGGBB".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompactSpec {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leading: Option<SlotSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trailing: Option<SlotSpec>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CenterSpec {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ButtonSpec {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BottomSpec {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buttons: Option<Vec<ButtonSpec>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExpandedSpec {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leading: Option<SlotSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trailing: Option<SlotSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub center: Option<CenterSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bottom: Option<BottomSpec>,
}

/// Aktivitas di kabel. Untuk `activity.update` hanya bagian yang dikirim yang diganti.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ActivitySpec {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    /// Warna aksen (bar progress, cincin, teks trailing), "#RRGGBB".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compact: Option<CompactSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimal: Option<SlotSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expanded: Option<ExpandedSpec>,
    /// Detik tanpa update sebelum aktivitas berakhir sendiri (10 – 86400, default 3600).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ttl: Option<f64>,
}

/// Slot yang sudah divalidasi. `image` = byte PNG/JPEG yang sudah di-decode dari base64.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slot {
    pub icon: Option<&'static str>,
    pub image: Option<Vec<u8>>,
    pub text: Option<String>,
    pub progress: Option<f32>,
    pub color: Option<Rgb>,
}

impl Slot {
    pub fn is_empty(&self) -> bool {
        self.icon.is_none() && self.image.is_none() && self.text.is_none() && self.progress.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    pub id: String,
    pub label: String,
}

/// Aktivitas yang sudah divalidasi, siap ditampilkan.
#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub id: String,
    pub priority: Priority,
    pub tint: Option<Rgb>,
    pub compact_leading: Slot,
    pub compact_trailing: Slot,
    pub minimal: Slot,
    pub leading: Slot,
    pub trailing: Slot,
    pub title: String,
    pub subtitle: String,
    pub bottom_text: String,
    pub progress: Option<f32>,
    pub buttons: Vec<Button>,
    pub ttl: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertSpec {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    /// Detik tampil (1 – 10).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub title: String,
    pub text: String,
    pub icon: Option<&'static str>,
    pub image: Option<Vec<u8>>,
    pub tint: Option<Rgb>,
    pub duration: f64,
}

fn invalid(msg: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::Invalid, msg)
}

pub fn validate_id(id: &str, what: &str) -> Result<(), ApiError> {
    let ok = (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'));
    if ok {
        Ok(())
    } else {
        Err(invalid(format!("{what} harus 1–64 karakter A-Z a-z 0-9 - _ . :")))
    }
}

pub fn parse_color(s: &str) -> Result<Rgb, ApiError> {
    let hex = s.strip_prefix('#').unwrap_or(s);
    let digit = |i: usize| u8::from_str_radix(&hex[i..i + 1], 16).ok();
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    let rgb = match hex.len() {
        3 if hex.is_ascii() => (|| Some(Rgb(digit(0)? * 17, digit(1)? * 17, digit(2)? * 17)))(),
        6 if hex.is_ascii() => (|| Some(Rgb(byte(0)?, byte(2)?, byte(4)?)))(),
        _ => None,
    };
    rgb.ok_or_else(|| invalid(format!("warna tidak valid: {s} (pakai #RRGGBB)")))
}

/// Potong teks ke `max` karakter (dengan elipsis) dan buang karakter kontrol.
pub fn clean_text(s: &str, max: usize) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).collect();
    let s = s.trim();
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

fn icon(name: &str) -> Result<&'static str, ApiError> {
    ICONS
        .iter()
        .find(|i| i.eq_ignore_ascii_case(name.trim()))
        .copied()
        .ok_or_else(|| invalid(format!("ikon tidak dikenal: {name} (lihat daftar ICONS)")))
}

fn image(b64: &str) -> Result<Vec<u8>, ApiError> {
    let bytes = crate::decode_base64(b64).ok_or_else(|| invalid("gambar bukan base64 yang valid"))?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(ApiError::new(
            ErrorCode::Limit,
            format!("gambar lebih dari {MAX_IMAGE_BYTES} byte"),
        ));
    }
    let png = bytes.starts_with(b"\x89PNG");
    let jpeg = bytes.starts_with(&[0xFF, 0xD8]);
    if !png && !jpeg {
        return Err(invalid("gambar harus PNG atau JPEG"));
    }
    Ok(bytes)
}

fn progress(p: f32) -> Result<f32, ApiError> {
    if p.is_finite() {
        Ok(p.clamp(0.0, 1.0))
    } else {
        Err(invalid("progress harus angka 0–1"))
    }
}

impl SlotSpec {
    fn validate(&self, text_max: usize) -> Result<Slot, ApiError> {
        Ok(Slot {
            icon: self.icon.as_deref().map(icon).transpose()?,
            image: self.image.as_deref().map(image).transpose()?,
            text: self
                .text
                .as_deref()
                .map(|t| clean_text(t, text_max))
                .filter(|t| !t.is_empty()),
            progress: self.progress.map(progress).transpose()?,
            color: self.color.as_deref().map(parse_color).transpose()?,
        })
    }
}

fn merge_slot(dst: &mut Option<SlotSpec>, src: Option<SlotSpec>) {
    if src.is_some() {
        *dst = src;
    }
}

impl ActivitySpec {
    /// Terapkan `activity.update`: bagian yang ada di `patch` menggantikan bagian lama.
    pub fn merge(&mut self, patch: ActivitySpec) {
        if patch.priority.is_some() {
            self.priority = patch.priority;
        }
        if patch.tint.is_some() {
            self.tint = patch.tint;
        }
        if patch.ttl.is_some() {
            self.ttl = patch.ttl;
        }
        merge_slot(&mut self.minimal, patch.minimal);
        if let Some(c) = patch.compact {
            let dst = self.compact.get_or_insert_with(Default::default);
            merge_slot(&mut dst.leading, c.leading);
            merge_slot(&mut dst.trailing, c.trailing);
        }
        if let Some(e) = patch.expanded {
            let dst = self.expanded.get_or_insert_with(Default::default);
            merge_slot(&mut dst.leading, e.leading);
            merge_slot(&mut dst.trailing, e.trailing);
            if let Some(c) = e.center {
                let center = dst.center.get_or_insert_with(Default::default);
                if c.text.is_some() {
                    center.text = c.text;
                }
                if c.subtitle.is_some() {
                    center.subtitle = c.subtitle;
                }
            }
            if let Some(b) = e.bottom {
                let bottom = dst.bottom.get_or_insert_with(Default::default);
                if b.text.is_some() {
                    bottom.text = b.text;
                }
                if b.progress.is_some() {
                    bottom.progress = b.progress;
                }
                if b.buttons.is_some() {
                    bottom.buttons = b.buttons;
                }
            }
        }
    }

    /// Validasi untuk `activity.update` (hanya id; isi divalidasi setelah digabung).
    pub fn validate_patch(&self) -> Result<(), ApiError> {
        validate_id(&self.id, "id")
    }

    /// Validasi aktivitas lengkap (start, atau hasil merge update).
    pub fn validate_start(&self) -> Result<Activity, ApiError> {
        validate_id(&self.id, "id")?;
        let empty = SlotSpec::default();
        let compact = self.compact.clone().unwrap_or_default();
        let expanded = self.expanded.clone().unwrap_or_default();
        let center = expanded.center.clone().unwrap_or_default();
        let bottom = expanded.bottom.clone().unwrap_or_default();
        let compact_leading = compact.leading.as_ref().unwrap_or(&empty).validate(4)?;
        let compact_trailing = compact.trailing.as_ref().unwrap_or(&empty).validate(12)?;
        let minimal = match &self.minimal {
            Some(m) => m.validate(3)?,
            None => compact_leading.clone(),
        };
        let buttons = bottom.buttons.clone().unwrap_or_default();
        if buttons.len() > MAX_BUTTONS {
            return Err(invalid(format!("maksimal {MAX_BUTTONS} tombol")));
        }
        let buttons = buttons
            .iter()
            .map(|b| {
                validate_id(&b.id, "id tombol")?;
                let label = clean_text(&b.label, 16);
                if label.is_empty() {
                    return Err(invalid("label tombol kosong"));
                }
                Ok(Button {
                    id: b.id.clone(),
                    label,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let activity = Activity {
            id: self.id.clone(),
            priority: self.priority.unwrap_or_default(),
            tint: self.tint.as_deref().map(parse_color).transpose()?,
            minimal,
            leading: expanded.leading.as_ref().unwrap_or(&empty).validate(6)?,
            trailing: expanded.trailing.as_ref().unwrap_or(&empty).validate(12)?,
            title: clean_text(center.text.as_deref().unwrap_or(""), 60),
            subtitle: clean_text(center.subtitle.as_deref().unwrap_or(""), 80),
            bottom_text: clean_text(bottom.text.as_deref().unwrap_or(""), 80),
            progress: bottom.progress.map(progress).transpose()?,
            buttons,
            ttl: self
                .ttl
                .filter(|t| t.is_finite())
                .unwrap_or(DEFAULT_TTL)
                .clamp(10.0, 86_400.0),
            compact_leading,
            compact_trailing,
        };
        if activity.compact_leading.is_empty()
            && activity.compact_trailing.is_empty()
            && activity.title.is_empty()
        {
            return Err(invalid(
                "aktivitas kosong: isi compact.leading/trailing atau expanded.center.text",
            ));
        }
        Ok(activity)
    }
}

impl AlertSpec {
    pub fn validate(&self) -> Result<Alert, ApiError> {
        let title = clean_text(&self.title, 40);
        if title.is_empty() {
            return Err(invalid("alert butuh title"));
        }
        let text = clean_text(self.text.as_deref().unwrap_or(""), 100);
        let default = if text.is_empty() { 3.0 } else { 5.0 };
        Ok(Alert {
            title,
            icon: self.icon.as_deref().map(icon).transpose()?,
            image: self.image.as_deref().map(image).transpose()?,
            tint: self.tint.as_deref().map(parse_color).transpose()?,
            duration: self
                .duration
                .filter(|d| d.is_finite())
                .unwrap_or(default)
                .clamp(1.0, 10.0),
            text,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(json: &str) -> ActivitySpec {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn validation_rules() {
        assert!(
            spec(r#"{"id":"a b","compact":{"trailing":{"text":"x"}}}"#)
                .validate_start()
                .is_err()
        );
        assert!(spec(r#"{"id":"a"}"#).validate_start().is_err(), "kosong");
        assert!(
            spec(r#"{"id":"a","compact":{"leading":{"icon":"roket"}}}"#)
                .validate_start()
                .is_err()
        );
        assert!(
            spec(r#"{"id":"a","tint":"merah","compact":{"leading":{"icon":"bell"}}}"#)
                .validate_start()
                .is_err()
        );
        assert!(
            spec(r#"{"id":"a","compact":{"leading":{"image":"aGVsbG8="}}}"#)
                .validate_start()
                .is_err(),
            "bukan PNG"
        );
        let four = r#"{"id":"a","expanded":{"center":{"text":"t"},"bottom":{"buttons":[
            {"id":"1","label":"a"},{"id":"2","label":"b"},{"id":"3","label":"c"},{"id":"4","label":"d"}]}}}"#;
        assert!(spec(four).validate_start().is_err());
        let a = spec(r##"{"id":"a","tint":"#f80","ttl":5,"compact":{"trailing":{"text":"   sangat panjang sekali  ","progress":3}}}"##)
            .validate_start()
            .unwrap();
        assert_eq!(a.tint, Some(Rgb(0xFF, 0x88, 0x00)));
        assert_eq!(a.ttl, 10.0);
        assert_eq!(a.compact_trailing.text.as_deref(), Some("sangat panj…"));
        assert_eq!(a.compact_trailing.progress, Some(1.0));
        assert_eq!(a.minimal, a.compact_leading, "minimal default = compact.leading");
    }

    #[test]
    fn png_image_accepted() {
        // PNG 1×1 transparan.
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
        let json = format!(r#"{{"id":"a","compact":{{"leading":{{"image":"{png}"}}}}}}"#);
        let a = spec(&json).validate_start().unwrap();
        assert!(a.compact_leading.image.as_ref().unwrap().starts_with(b"\x89PNG"));
    }

    #[test]
    fn update_merges_sections() {
        let mut s = spec(
            r#"{"id":"b","compact":{"leading":{"icon":"download"},"trailing":{"text":"10%"}},
                "expanded":{"center":{"text":"Unduh","subtitle":"file.zip"},"bottom":{"progress":0.1}}}"#,
        );
        s.merge(spec(
            r#"{"id":"b","compact":{"trailing":{"text":"55%"}},"expanded":{"bottom":{"progress":0.55}}}"#,
        ));
        let a = s.validate_start().unwrap();
        assert_eq!(a.compact_leading.icon, Some("download"), "leading tetap");
        assert_eq!(a.compact_trailing.text.as_deref(), Some("55%"));
        assert_eq!(a.subtitle, "file.zip", "subjudul tetap");
        assert_eq!(a.progress, Some(0.55));
    }

    #[test]
    fn alert_rules() {
        let a: AlertSpec =
            serde_json::from_str(r#"{"title":"Build selesai","icon":"check","duration":99}"#).unwrap();
        let a = a.validate().unwrap();
        assert_eq!(a.duration, 10.0);
        assert_eq!(a.icon, Some("check"));
        let empty: AlertSpec = serde_json::from_str(r#"{"title":"  "}"#).unwrap();
        assert!(empty.validate().is_err());
    }
}
