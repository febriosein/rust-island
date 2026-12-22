//! Halaman yang terbuka di HP setelah QR dipindai. Satu file langsung mulai diunduh; beberapa file
//! tampil sebagai daftar. Tanpa sumber luar sama sekali.

use crate::http::percent;

/// Teks untuk pemilik HP mengikuti bahasa browsernya.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Id,
    En,
}

impl Lang {
    /// Dari kepala `Accept-Language`; tanpa itu memakai bahasa island.
    pub fn from_header(header: Option<&str>, fallback: Self) -> Self {
        let Some(first) = header.and_then(|h| h.split([',', ';']).next()) else {
            return fallback;
        };
        match first
            .trim()
            .split('-')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "" | "*" => fallback,
            "id" | "in" | "ms" | "jv" | "su" => Self::Id,
            _ => Self::En,
        }
    }
}

/// "2,4 MB" / "2.4 MB" (satuan desimal, seperti di iPhone).
pub fn format_size(bytes: u64, lang: Lang) -> String {
    let mut value = bytes as f64;
    let mut unit = 0;
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    while value >= 999.5 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    let text = if unit < 2 || value >= 99.95 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    };
    let text = if lang == Lang::Id {
        text.replace('.', ",")
    } else {
        text
    };
    format!("{text} {}", UNITS[unit])
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

pub struct Row<'a> {
    pub name: &'a str,
    pub size: u64,
}

const STYLE: &str = "\
:root{color-scheme:light dark;--bg:#f2f2f7;--card:#fff;--text:#000;--dim:#6b6b70;--line:#d8d8dc;--fill:#000;--on:#fff}\
@media(prefers-color-scheme:dark){:root{--bg:#000;--card:#1c1c1e;--text:#fff;--dim:#a1a1a6;--line:#38383a;--fill:#fff;--on:#000}}\
*{box-sizing:border-box}\
body{margin:0;background:var(--bg);color:var(--text);font:17px/1.35 -apple-system,system-ui,sans-serif;-webkit-text-size-adjust:100%}\
main{max-width:480px;margin:0 auto;padding:32px 16px calc(32px + env(safe-area-inset-bottom))}\
h1{font-size:28px;line-height:1.2;margin:0 0 6px;overflow-wrap:anywhere}\
p{margin:0 0 20px;color:var(--dim)}\
a{color:inherit;text-decoration:none}\
.go{display:block;padding:15px;border-radius:14px;background:var(--fill);color:var(--on);text-align:center;font-weight:600}\
ul{list-style:none;margin:20px 0;padding:0 16px;border-radius:14px;background:var(--card)}\
li a{display:flex;gap:12px;align-items:center;min-height:60px;padding:10px 0;border-top:1px solid var(--line)}\
li:first-child a{border-top:0}\
li b{flex:1;min-width:0;font-weight:400;overflow-wrap:anywhere}\
li small{display:block;color:var(--dim);font-size:13px}\
li i{font-style:normal;font-weight:600}\
.note{margin:20px 0 0;font-size:15px}";

/// Mulai unduhan sekali saja; kembali ke halaman ini tidak mengunduh ulang.
const START: &str = "\
addEventListener('load',function(){var k='island:'+location.pathname;\
try{if(sessionStorage.getItem(k))return;sessionStorage.setItem(k,1)}catch(e){}\
setTimeout(function(){location.href=document.getElementById('go').href},400)})";

/// `all`: ukuran ZIP berisi semuanya, bila bisa dibuat.
pub fn render(token: &str, rows: &[Row], all: Option<u64>, lang: Lang, nonce: &str) -> String {
    let id = lang == Lang::Id;
    let t = |a: &'static str, b: &'static str| if id { a } else { b };
    let href = |i: usize, name: &str| format!("/{token}/{i}/{}", percent(name));
    let note = t(
        "Bila browser bertanya, ketuk Unduh. File tersimpan di app File, folder Unduhan. \
         Biarkan QR di laptop tetap terbuka sampai selesai.",
        "If your browser asks, tap Download. The file is saved in the Files app, in Downloads. \
         Keep the QR code open on the laptop until it finishes.",
    );
    let (title, body, script) = match rows {
        [one] => (
            escape(one.name),
            format!(
                "<p>{}</p><a class=\"go\" id=\"go\" href=\"{}\">{}</a>",
                format_size(one.size, lang),
                href(0, one.name),
                t("Unduh", "Download"),
            ),
            format!("<script nonce=\"{nonce}\">{START}</script>"),
        ),
        _ => {
            let total: u64 = rows.iter().map(|r| r.size).sum();
            let title = format!("{} {}", rows.len(), t("file", "files"));
            let mut body = format!("<p>{}</p>", format_size(total, lang));
            if all.is_some() {
                body.push_str(&format!(
                    "<a class=\"go\" href=\"/{token}/zip/{}\">{}</a>",
                    percent(ALL_NAME),
                    t("Unduh semua (ZIP)", "Download all (ZIP)"),
                ));
            }
            body.push_str("<ul>");
            for (i, r) in rows.iter().enumerate() {
                body.push_str(&format!(
                    "<li><a href=\"{}\"><b>{}<small>{}</small></b><i>{}</i></a></li>",
                    href(i, r.name),
                    escape(r.name),
                    format_size(r.size, lang),
                    t("Unduh", "Download"),
                ));
            }
            body.push_str("</ul>");
            (title, body, String::new())
        }
    };
    format!(
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1,viewport-fit=cover\">\
         <title>{title}</title><style nonce=\"{nonce}\">{STYLE}</style></head>\
         <body><main><h1>{title}</h1>{body}<p class=\"note\">{note}</p></main>{script}</body></html>",
        t("id", "en"),
    )
}

/// Nama ZIP berisi semua file.
pub const ALL_NAME: &str = "Island.zip";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_like_on_a_phone() {
        let id = |n| format_size(n, Lang::Id);
        assert_eq!(id(0), "0 B");
        assert_eq!(id(999), "999 B");
        assert_eq!(id(1_000), "1 KB");
        assert_eq!(id(999_600), "1,0 MB");
        assert_eq!(id(2_440_000), "2,4 MB");
        assert_eq!(id(238_000_000), "238 MB");
        assert_eq!(format_size(4_700_000_000, Lang::En), "4.7 GB");
    }

    #[test]
    fn follows_the_phone_language() {
        let pick = |h| Lang::from_header(h, Lang::Id);
        assert_eq!(pick(Some("id-ID,id;q=0.9,en;q=0.8")), Lang::Id);
        assert_eq!(pick(Some("en-US,en;q=0.9")), Lang::En);
        assert_eq!(pick(Some("ja")), Lang::En);
        assert_eq!(pick(Some("*")), Lang::Id);
        assert_eq!(pick(None), Lang::Id);
        assert_eq!(Lang::from_header(None, Lang::En), Lang::En);
    }

    #[test]
    fn file_names_are_escaped_and_only_single_files_start_by_themselves() {
        let evil = Row {
            name: "<img src=x onerror=alert(1)>\"'.pdf",
            size: 5,
        };
        let one = render("tok", &[evil], None, Lang::Id, "n0");
        assert!(!one.contains("<img"), "{one}");
        assert!(one.contains("&lt;img src=x onerror=alert(1)&gt;&quot;&#39;.pdf"));
        assert!(one.contains("href=\"/tok/0/%3Cimg%20src%3Dx%20onerror%3Dalert%281%29%3E%22%27.pdf\""));
        assert!(one.contains("<script nonce=\"n0\">"));

        let rows = [
            Row {
                name: "a.txt",
                size: 5,
            },
            Row {
                name: "b.txt",
                size: 6,
            },
        ];
        let many = render("tok", &rows, Some(300), Lang::En, "n0");
        assert!(!many.contains("<script"));
        assert!(many.contains("Download all (ZIP)") && many.contains("/tok/1/b.txt"));
        assert!(!render("tok", &rows, None, Lang::En, "n0").contains("ZIP"));
        // Tidak ada yang dimuat dari luar.
        assert!(!many.contains("http://") && !many.contains("https://"));
    }
}
