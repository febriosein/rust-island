//! Format waktu untuk tampilan.

/// `75.4` → `"1:15"`, `3725` → `"1:02:05"`.
pub fn clock(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let (h, m, s) = (total / 3600, (total / 60) % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Sisa waktu bergaya iPhone: `"-2:10"`.
pub fn remaining(position: f64, duration: f64) -> String {
    let left = (duration - position.floor()).max(0.0).ceil();
    format!("-{}", clock(left))
}

/// Stopwatch dengan seperseratus detik: `"1:05,42"`.
pub fn stopwatch(secs: f64) -> String {
    let secs = secs.max(0.0);
    let centis = ((secs.fract()) * 100.0).floor() as u64;
    format!("{},{centis:02}", clock(secs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(75.9), "1:15");
        assert_eq!(clock(3725.0), "1:02:05");
        assert_eq!(remaining(50.3, 180.0), "-2:10");
        assert_eq!(remaining(200.0, 180.0), "-0:00");
        assert_eq!(stopwatch(65.429), "1:05,42");
    }
}
