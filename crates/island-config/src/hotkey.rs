//! Teks hotkey ("Ctrl+Alt+Q") ↔ modifier + virtual-key Windows.

use std::fmt;

/// Hotkey yang sudah diurai. `vk` = kode virtual-key Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HotkeySpec {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseHotkeyError {
    UnknownKey(String),
    NoKey,
    NoModifier,
}

impl fmt::Display for ParseHotkeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseHotkeyError::UnknownKey(k) => write!(f, "tombol tidak dikenal: {k}"),
            ParseHotkeyError::NoKey => write!(f, "tidak ada tombol utama"),
            ParseHotkeyError::NoModifier => write!(f, "butuh Ctrl, Alt, Shift, atau Win (kecuali F1–F24)"),
        }
    }
}

/// Nama tombol non-huruf/angka → VK.
const NAMED: &[(&str, u32)] = &[
    ("Space", 0x20),
    ("Enter", 0x0D),
    ("Tab", 0x09),
    ("Esc", 0x1B),
    ("Backspace", 0x08),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("Home", 0x24),
    ("End", 0x23),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("Pause", 0x13),
    ("PrintScreen", 0x2C),
    (",", 0xBC),
    (".", 0xBE),
    ("-", 0xBD),
    ("=", 0xBB),
    (";", 0xBA),
    ("/", 0xBF),
    ("`", 0xC0),
    ("[", 0xDB),
    ("]", 0xDD),
    ("\\", 0xDC),
    ("'", 0xDE),
];

const ALIASES: &[(&str, &str)] = &[
    ("escape", "Esc"),
    ("return", "Enter"),
    ("del", "Delete"),
    ("ins", "Insert"),
    ("pgup", "PageUp"),
    ("pgdn", "PageDown"),
    ("prtsc", "PrintScreen"),
    ("comma", ","),
    ("period", "."),
    ("minus", "-"),
    ("plus", "="),
];

fn key_vk(name: &str) -> Option<u32> {
    let upper = name.to_ascii_uppercase();
    if upper.len() == 1 {
        let c = upper.as_bytes()[0];
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(c as u32);
        }
    }
    if let Some(n) = upper.strip_prefix('F').and_then(|n| n.parse::<u32>().ok())
        && (1..=24).contains(&n)
    {
        return Some(0x70 + n - 1);
    }
    let name = ALIASES
        .iter()
        .find(|(a, _)| a.eq_ignore_ascii_case(name))
        .map_or(name, |(_, n)| n);
    NAMED
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, vk)| *vk)
}

fn key_name(vk: u32) -> String {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk).map(String::from).unwrap_or_default(),
        0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
        _ => NAMED
            .iter()
            .find(|(_, v)| *v == vk)
            .map_or_else(|| format!("VK{vk:02X}"), |(n, _)| n.to_string()),
    }
}

impl HotkeySpec {
    /// `Ok(None)` untuk teks kosong (hotkey dimatikan).
    pub fn parse(text: &str) -> Result<Option<Self>, ParseHotkeyError> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let mut spec = HotkeySpec {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            vk: 0,
        };
        // "+" sendiri sebagai tombol: "Ctrl+Alt++" → kunci "=" (tombol +/= di keyboard US).
        let normalized = text.replace("++", "+=");
        for part in normalized.split('+').map(str::trim).filter(|p| !p.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "ctl" => spec.ctrl = true,
                "alt" => spec.alt = true,
                "shift" => spec.shift = true,
                "win" | "windows" | "super" | "meta" | "cmd" => spec.win = true,
                _ => {
                    if spec.vk != 0 {
                        return Err(ParseHotkeyError::UnknownKey(part.to_string()));
                    }
                    spec.vk = key_vk(part).ok_or_else(|| ParseHotkeyError::UnknownKey(part.to_string()))?;
                }
            }
        }
        if spec.vk == 0 {
            return Err(ParseHotkeyError::NoKey);
        }
        let function_key = (0x70..=0x87).contains(&spec.vk);
        if !(spec.ctrl || spec.alt || spec.shift || spec.win || function_key) {
            return Err(ParseHotkeyError::NoModifier);
        }
        Ok(Some(spec))
    }
}

impl fmt::Display for HotkeySpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".into());
        }
        if self.alt {
            parts.push("Alt".into());
        }
        if self.shift {
            parts.push("Shift".into());
        }
        if self.win {
            parts.push("Win".into());
        }
        parts.push(key_name(self.vk));
        write!(f, "{}", parts.join("+"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format() {
        let h = HotkeySpec::parse("ctrl + alt + q").unwrap().unwrap();
        assert!(h.ctrl && h.alt && !h.shift && !h.win);
        assert_eq!(h.vk, 'Q' as u32);
        assert_eq!(h.to_string(), "Ctrl+Alt+Q");
        assert_eq!(
            HotkeySpec::parse("Win+Shift+F5").unwrap().unwrap().to_string(),
            "Shift+Win+F5"
        );
        assert_eq!(HotkeySpec::parse("F12").unwrap().unwrap().vk, 0x7B);
        assert_eq!(HotkeySpec::parse("Ctrl+Escape").unwrap().unwrap().vk, 0x1B);
        assert_eq!(HotkeySpec::parse("Ctrl+Alt++").unwrap().unwrap().vk, 0xBB);
        assert_eq!(HotkeySpec::parse("  ").unwrap(), None);
    }

    #[test]
    fn errors() {
        assert_eq!(HotkeySpec::parse("Q"), Err(ParseHotkeyError::NoModifier));
        assert_eq!(HotkeySpec::parse("Ctrl+Alt"), Err(ParseHotkeyError::NoKey));
        assert!(matches!(
            HotkeySpec::parse("Ctrl+Foo"),
            Err(ParseHotkeyError::UnknownKey(_))
        ));
        assert!(matches!(
            HotkeySpec::parse("Ctrl+A+B"),
            Err(ParseHotkeyError::UnknownKey(_))
        ));
    }

    #[test]
    fn defaults_parse() {
        let h = crate::Hotkeys::default();
        for s in [h.quit, h.stopwatch, h.timer, h.expand, h.debug] {
            assert!(HotkeySpec::parse(&s).unwrap().is_some(), "{s}");
        }
    }
}
