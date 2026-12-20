//! Pengecekan versi baru (hanya pemberitahuan; tidak mengunduh atau memasang apa pun).
//!
//! Bagian Rust murni: perbandingan versi semver, jadwal paling sering sekali sehari, catatan
//! waktu cek terakhir, dan alamat halaman release. Permintaan HTTP-nya (WinHTTP, thread latar)
//! ada di `island-app`.

use std::cmp::Ordering;
use std::fmt;

/// Host & path GitHub API: release terbaru (bukan draft / prerelease).
pub const API_HOST: &str = "api.github.com";
pub const API_PATH: &str = "/repos/febriosein/rust-island/releases/latest";
/// User-Agent generik (GitHub API menolak permintaan tanpa User-Agent). Tanpa versi, nama
/// pengguna, atau identitas lain.
pub const USER_AGENT: &str = "DynamicIsland";
/// Halaman daftar release (cadangan bila tag tidak bisa dipakai di URL).
pub const RELEASES_PAGE: &str = "https://github.com/febriosein/rust-island/releases";
/// Jarak minimal antar-cek (detik): sekali sehari.
pub const CHECK_INTERVAL: u64 = 24 * 60 * 60;

/// Versi semver `MAJOR.MINOR.PATCH[-pre][+build]`; awalan `v` pada tag diabaikan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// Identitas prerelease (`-beta.2` → `[Alpha("beta"), Num(2)]`); kosong = rilis final.
    pub pre: Vec<PreId>,
}

/// Satu identitas prerelease. Urutan semver: angka < teks; angka dibandingkan sebagai angka.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PreId {
    Num(u64),
    Alpha(String),
}

impl Version {
    /// `None` bila bukan semver tiga angka (mis. "1.2", "v1.x.0", "").
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let text = text
            .strip_prefix('v')
            .or_else(|| text.strip_prefix('V'))
            .unwrap_or(text);
        // Metadata build (`+...`) tidak memengaruhi urutan.
        let text = text.split_once('+').map_or(text, |(v, _)| v);
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let mut nums = core.split('.').map(number);
        let (major, minor, patch) = (nums.next()??, nums.next()??, nums.next()??);
        if nums.next().is_some() {
            return None;
        }
        let pre = match pre {
            None => Vec::new(),
            Some(pre) => pre.split('.').map(pre_id).collect::<Option<Vec<_>>>()?,
        };
        Some(Version {
            major,
            minor,
            patch,
            pre,
        })
    }
}

fn number(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn pre_id(s: &str) -> Option<PreId> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    Some(match number(s) {
        Some(n) => PreId::Num(n),
        None => PreId::Alpha(s.to_string()),
    })
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                // Rilis final lebih baru daripada prerelease versi yang sama.
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        for (i, id) in self.pre.iter().enumerate() {
            f.write_str(if i == 0 { "-" } else { "." })?;
            match id {
                PreId::Num(n) => write!(f, "{n}")?,
                PreId::Alpha(s) => f.write_str(s)?,
            }
        }
        Ok(())
    }
}

/// Versi `latest_tag` (dari GitHub) lebih baru daripada `current` (`CARGO_PKG_VERSION`)?
/// Tag yang tidak bisa dibaca tidak pernah dianggap lebih baru.
pub fn newer_version(latest_tag: &str, current: &str) -> Option<Version> {
    let latest = Version::parse(latest_tag)?;
    let current = Version::parse(current)?;
    (latest > current).then_some(latest)
}

/// Detik sampai cek berikutnya boleh dilakukan (0 = sekarang). `last_check` dan `now` dalam
/// detik Unix. Jam yang mundur sedikit tidak memicu cek ulang; catatan yang jauh di masa depan
/// (jam pernah salah / file rusak) diabaikan agar cek tidak tertahan selamanya.
pub fn due_in(last_check: Option<u64>, now: u64) -> u64 {
    match last_check {
        None => 0,
        Some(last) if last > now.saturating_add(CHECK_INTERVAL) => 0,
        Some(last) => CHECK_INTERVAL.saturating_sub(now.saturating_sub(last)),
    }
}

/// Isi file catatan cek (`kunci=nilai`, sama seperti `state.txt`).
pub fn encode_last_check(unix: u64) -> String {
    format!("last_check={unix}\n")
}

pub fn decode_last_check(text: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "last_check")
            .then(|| value.trim().parse().ok())
            .flatten()
    })
}

/// Halaman release untuk `tag`. Tag hanya dipakai bila berisi karakter aman untuk path URL;
/// selain itu halaman daftar release.
pub fn release_page(tag: &str) -> String {
    let safe = !tag.is_empty()
        && tag.len() <= 64
        && tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+'));
    if safe {
        format!("{RELEASES_PAGE}/tag/{tag}")
    } else {
        format!("{RELEASES_PAGE}/latest")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap_or_else(|| panic!("{s} harus valid"))
    }

    #[test]
    fn parse_versions() {
        assert_eq!(v("0.9.0").to_string(), "0.9.0");
        assert_eq!(v("v1.2.3").to_string(), "1.2.3");
        assert_eq!(v(" V10.20.30 ").to_string(), "10.20.30");
        assert_eq!(v("1.0.0-beta.2+build.7").to_string(), "1.0.0-beta.2");
        assert_eq!(v("1.0.0+20261220").pre, Vec::new());
        for bad in [
            "",
            "v",
            "1",
            "1.2",
            "1.2.3.4",
            "1.x.0",
            "1..0",
            "-1.0.0",
            "1.0.0-",
            "1.0.0-a..b",
            "1.0.0-ä",
        ] {
            assert!(Version::parse(bad).is_none(), "{bad:?} harus ditolak");
        }
    }

    #[test]
    fn semver_order() {
        // Contoh urutan dari spesifikasi semver 2.0.0 §11.
        let chain = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
            "1.0.1",
            "1.1.0",
            "2.0.0",
        ];
        for pair in chain.windows(2) {
            assert!(v(pair[0]) < v(pair[1]), "{} < {}", pair[0], pair[1]);
        }
        // Angka dibandingkan sebagai angka, bukan teks.
        assert!(v("0.10.0") > v("0.9.0"));
        assert!(v("0.9.10") > v("0.9.9"));
        // Build metadata tidak memengaruhi urutan.
        assert_eq!(v("1.0.0+a").cmp(&v("1.0.0+b")), Ordering::Equal);
    }

    #[test]
    fn newer_than_current() {
        assert_eq!(newer_version("v0.10.0", "0.9.0"), Some(v("0.10.0")));
        assert_eq!(
            newer_version("1.0.0", "0.9.0").map(|v| v.to_string()),
            Some("1.0.0".into())
        );
        assert_eq!(newer_version("v0.9.0", "0.9.0"), None, "versi sama");
        assert_eq!(newer_version("v0.8.5", "0.9.0"), None, "versi lebih lama");
        assert_eq!(newer_version("v1.0.0", "1.0.0-rc.1"), Some(v("1.0.0")));
        assert_eq!(newer_version("v1.0.0-rc.1", "1.0.0"), None);
        assert_eq!(newer_version("nightly", "0.9.0"), None, "tag tak terbaca");
        assert_eq!(newer_version("v1.0.0", "bukan-versi"), None);
    }

    #[test]
    fn checks_at_most_once_a_day() {
        let day = CHECK_INTERVAL;
        let t = 1_766_200_000;
        assert_eq!(due_in(None, t), 0, "belum pernah cek");
        assert_eq!(due_in(Some(t), t), day, "baru saja cek");
        assert_eq!(due_in(Some(t), t + 3600), day - 3600);
        assert_eq!(due_in(Some(t), t + day - 1), 1);
        assert_eq!(due_in(Some(t), t + day), 0, "tepat sehari");
        assert_eq!(due_in(Some(t), t + 5 * day), 0);
        // Jam mundur sedikit (sinkronisasi NTP): tunggu sehari penuh, bukan cek lagi.
        assert_eq!(due_in(Some(t + 120), t), day);
        // Catatan jauh di masa depan (jam pernah salah): jangan tertahan selamanya.
        assert_eq!(due_in(Some(t + 30 * day), t), 0);
        assert_eq!(due_in(Some(u64::MAX), t), 0);
    }

    #[test]
    fn last_check_file() {
        let text = encode_last_check(1_766_200_000);
        assert_eq!(decode_last_check(&text), Some(1_766_200_000));
        assert_eq!(decode_last_check("lain=1\n last_check = 42 \n"), Some(42));
        assert_eq!(decode_last_check(""), None);
        assert_eq!(decode_last_check("last_check=kemarin"), None);
    }

    #[test]
    fn release_urls() {
        assert_eq!(
            release_page("v0.10.0"),
            "https://github.com/febriosein/rust-island/releases/tag/v0.10.0"
        );
        assert_eq!(
            release_page("v1.0.0-rc.1"),
            "https://github.com/febriosein/rust-island/releases/tag/v1.0.0-rc.1"
        );
        for odd in [
            "",
            "../../evil",
            "v1.0.0?x=1",
            "v1 0",
            "v1.0.0#a",
            &"9".repeat(65),
        ] {
            assert_eq!(
                release_page(odd),
                "https://github.com/febriosein/rust-island/releases/latest",
                "{odd:?}"
            );
        }
    }
}
