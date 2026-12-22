//! Menyimpan timer, stopwatch, dan preferensi kecil ke
//! `%LOCALAPPDATA%\DynamicIsland\state.txt` agar bertahan saat island ditutup / PC restart.
//! Format teks `kunci=nilai` sederhana (tanpa dependensi serde).

use std::path::PathBuf;

use crate::app::SavedState;

fn path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("DynamicIsland").join("state.txt"))
}

pub fn encode(s: &SavedState, unix_now: f64) -> String {
    let mut out = format!("saved={unix_now:.3}\nlast_timer={}\n", s.last_timer);
    if s.tuck_hints > 0 {
        out += &format!("tuck_hints={}\n", s.tuck_hints);
    }
    if let Some((duration, remaining, running)) = s.timer {
        out += &format!("timer={duration:.3};{remaining:.3};{}\n", running as u8);
    }
    if let Some((elapsed, running)) = s.stopwatch {
        out += &format!("stopwatch={elapsed:.3};{}\n", running as u8);
    }
    out
}

/// `(status, detik sejak disimpan)`.
pub fn decode(text: &str, unix_now: f64) -> Option<(SavedState, f64)> {
    let mut s = SavedState {
        last_timer: 300.0,
        ..Default::default()
    };
    let mut saved = None;
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let parts: Vec<&str> = value.split(';').collect();
        let num = |i: usize| parts.get(i).and_then(|v| v.trim().parse::<f64>().ok());
        let flag = |i: usize| parts.get(i).map(|v| v.trim() == "1");
        match key.trim() {
            "saved" => saved = num(0),
            "last_timer" => s.last_timer = num(0).unwrap_or(300.0),
            "tuck_hints" => s.tuck_hints = num(0).unwrap_or(0.0) as u32,
            "timer" => {
                if let (Some(d), Some(r), Some(run)) = (num(0), num(1), flag(2)) {
                    s.timer = Some((d, r, run));
                }
            }
            "stopwatch" => {
                if let (Some(e), Some(run)) = (num(0), flag(1)) {
                    s.stopwatch = Some((e, run));
                }
            }
            _ => {}
        }
    }
    Some((s, (unix_now - saved?).max(0.0)))
}

pub fn load(unix_now: f64) -> Option<(SavedState, f64)> {
    decode(&std::fs::read_to_string(path()?).ok()?, unix_now)
}

pub fn save(s: &SavedState, unix_now: f64) {
    let Some(path) = path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Tulis ke file sementara lalu ganti, agar file tidak rusak bila listrik mati.
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, encode(s, unix_now)).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let s = SavedState {
            timer: Some((300.0, 123.5, true)),
            stopwatch: Some((42.25, false)),
            last_timer: 600.0,
            tuck_hints: 2,
        };
        let (back, ago) = decode(&encode(&s, 1000.0), 1010.0).unwrap();
        assert_eq!(back, s);
        assert!((ago - 10.0).abs() < 1e-6);
        assert!(decode("rusak", 0.0).is_none());
    }
}
