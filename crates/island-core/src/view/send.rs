//! Kirim file ke HP: kartu QR, kemajuan, dan pil compact-nya.

use super::*;

/// Lewat apa HP mencapai laptop ini.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendNetwork {
    /// Nama Wi-Fi laptop; kosong bila Windows tidak memberitahukannya.
    Wifi(String),
    Cable,
    /// Hotspot seluler yang dipancarkan laptop ini.
    Hotspot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendProblem {
    NoNetwork,
    Unreadable,
    TooBig,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SendStage {
    Preparing,
    /// QR tampil, menunggu dipindai.
    Waiting(SendNetwork),
    /// Seperti `Waiting`, tetapi Windows Firewall belum mengizinkan island menerima koneksi.
    Blocked,
    /// HP sudah membuka halamannya.
    Opened,
    /// Terkirim 0..1.
    Sending(f32),
    Sent,
    Failed(SendProblem),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SendView {
    /// Nama file, atau "3 file".
    pub name: String,
    /// "2,4 MB"; kosong sebelum diketahui.
    pub size: String,
    /// Id gambar QR.
    pub qr: Option<u64>,
    pub stage: SendStage,
    /// (sudah terkirim, semua).
    pub delivered: (usize, usize),
}

/// Sisi kotak QR: 37 modul × 4 DIP, jadi tiap modul tepat sekian piksel di skala 100–200%.
const QR_SIZE: f32 = 148.0;
const PAD: f32 = 14.0;

fn glyph(key: impl Hash, frame: Rect, glyph: Glyph, color: Color, background: Option<Color>) -> Node {
    let content = Content::Glyph {
        glyph,
        color,
        background,
    };
    Node::new(Key::of(key), frame, content)
}

fn percent(value: f32) -> String {
    format!("{:.0}%", (value.clamp(0.0, 1.0) * 100.0).floor())
}

/// (ikon, warna) keadaan yang tidak punya kemajuan.
fn mark(stage: &SendStage) -> (Glyph, Color) {
    match stage {
        SendStage::Sent => (Glyph::Check, Color::GREEN),
        SendStage::Failed(SendProblem::NoNetwork) => (Glyph::WifiOff, Color::ORANGE),
        SendStage::Failed(_) | SendStage::Blocked => (Glyph::Warning, Color::ORANGE),
        _ => (Glyph::Share, Color::BLUE),
    }
}

pub(super) fn compact(s: &SendView, r: Rect) -> Vec<Node> {
    let icon = Rect::new(r.x + 10.0, r.center_y() - 10.0, 20.0, 20.0);
    let t = i18n::s();
    let (glyph_kind, color) = mark(&s.stage);
    let leading = match s.stage {
        SendStage::Sending(value) => Node::new(
            Key::of("send-ring"),
            icon,
            Content::Ring {
                value,
                color: Color::BLUE,
            },
        ),
        _ => glyph(("send-icon", glyph_kind as u8), icon, glyph_kind, color, None),
    };
    let (label, tint) = match &s.stage {
        SendStage::Sending(v) => (percent(*v), Color::BLUE),
        SendStage::Sent => (t.send_sent.to_string(), Color::GREEN),
        SendStage::Failed(_) => (t.send_failed_short.to_string(), Color::ORANGE),
        _ => (t.send_scan_short.to_string(), Color::WHITE),
    };
    vec![
        leading,
        text(
            "send-status",
            Rect::new(
                icon.right() + 8.0,
                r.y,
                r.right() - 14.0 - icon.right() - 8.0,
                r.h,
            ),
            label,
            TextStyle::Label,
            tint,
            Align::Trailing,
        ),
    ]
}

pub(super) fn minimal(s: &SendView, b: Rect) -> Node {
    match s.stage {
        SendStage::Sending(value) => Node::new(
            Key::of("send-ring"),
            b.inflate(-5.0),
            Content::Ring {
                value,
                color: Color::BLUE,
            },
        ),
        _ => {
            let (kind, color) = mark(&s.stage);
            glyph(("send-icon", kind as u8), b.inflate(-8.0), kind, color, None)
        }
    }
}

/// Dua baris penjelasan di kanan QR: redup, lalu yang ditekankan.
fn lines(s: &SendView) -> (String, String, Color) {
    let t = i18n::s();
    let (a, b) = match &s.stage {
        SendStage::Preparing => ("", ""),
        SendStage::Waiting(network) => {
            let to = match network {
                SendNetwork::Wifi(name) if !name.is_empty() => {
                    return (t.send_connect_wifi.into(), name.clone(), Color::WHITE);
                }
                SendNetwork::Wifi(_) => t.send_same_wifi,
                SendNetwork::Cable => t.send_same_network,
                SendNetwork::Hotspot => t.send_this_hotspot,
            };
            (t.send_connect_to, to)
        }
        SendStage::Blocked => {
            return (t.send_blocked.0.into(), t.send_blocked.1.into(), Color::ORANGE);
        }
        SendStage::Opened | SendStage::Sending(_) => t.send_tap_download,
        SendStage::Sent => t.send_look_in_files,
        SendStage::Failed(p) => match p {
            SendProblem::NoNetwork => t.send_no_network,
            SendProblem::Unreadable => t.send_unreadable,
            SendProblem::TooBig => t.send_too_big,
            SendProblem::Other => t.send_other_problem,
        },
    };
    (a.into(), b.into(), Color::WHITE)
}

pub(super) fn expanded(s: &SendView, r: Rect) -> Vec<Node> {
    let t = i18n::s();
    let left = Rect::new(r.x + PAD, r.y + PAD, QR_SIZE, QR_SIZE);
    let middle = |size: f32| {
        Rect::new(
            left.center_x() - size / 2.0,
            left.center_y() - size / 2.0,
            size,
            size,
        )
    };
    let mut nodes = Vec::new();
    match &s.stage {
        SendStage::Sending(value) => {
            nodes.push(Node::new(
                Key::of("send-ring"),
                middle(112.0),
                Content::Ring {
                    value: *value,
                    color: Color::BLUE,
                },
            ));
            nodes.push(text(
                "send-percent",
                middle(92.0),
                percent(*value),
                TextStyle::Counter,
                Color::WHITE,
                Align::Center,
            ));
        }
        SendStage::Sent | SendStage::Failed(_) => {
            let (kind, color) = mark(&s.stage);
            nodes.push(glyph(
                ("send-mark", kind as u8),
                middle(96.0),
                kind,
                color,
                Some(color.with_alpha(0.18)),
            ));
        }
        // Belum ada gambarnya (sekejap) → kotak redup di tempat yang sama.
        _ => nodes.push(Node::new(
            Key::of("send-qr"),
            left,
            Content::Artwork {
                id: s.qr.unwrap_or(0),
                corner: 18.0 / QR_SIZE,
            },
        )),
    }

    let close = Rect::new(r.right() - PAD - 28.0, r.y + PAD, 28.0, 28.0);
    nodes.push(
        glyph("send-close", close, Glyph::Close, Color::WHITE, Some(Color::FILL))
            .action(Some(Action::SendClose)),
    );
    let x = left.right() + 16.0;
    let w = r.right() - PAD - 4.0 - x;
    let title = match &s.stage {
        SendStage::Opened => t.send_connected,
        SendStage::Sending(_) => t.send_sending,
        SendStage::Sent => t.send_sent,
        SendStage::Failed(_) => t.send_failed,
        _ => t.send_scan,
    };
    let (first, second, accent) = lines(s);
    let (done, all) = s.delivered;
    let partly = all > 1 && done > 0 && done < all;
    let first = if partly && !matches!(s.stage, SendStage::Failed(_)) {
        i18n::sent_of(done, all)
    } else {
        first
    };
    // Ukuran punya kolom sendiri di kanan, jadi nama yang panjang tidak memotongnya.
    let size_w = if s.size.is_empty() { 0.0 } else { 58.0 };
    let title_w = close.x - 6.0 - x;
    for (key, y, h, w, content, style, color, align) in [
        (
            "send-title",
            PAD + 3.0,
            22.0,
            title_w,
            title.to_string(),
            TextStyle::Label,
            Color::WHITE,
            Align::Leading,
        ),
        (
            "send-name",
            43.0,
            18.0,
            w - size_w,
            s.name.clone(),
            TextStyle::Body,
            Color::DIM,
            Align::Leading,
        ),
        (
            "send-size",
            43.0,
            18.0,
            w,
            s.size.clone(),
            TextStyle::Body,
            Color::DIM,
            Align::Trailing,
        ),
        (
            "send-line-1",
            73.0,
            18.0,
            w,
            first,
            TextStyle::Body,
            Color::DIM,
            Align::Leading,
        ),
        (
            "send-line-2",
            92.0,
            20.0,
            w,
            second,
            TextStyle::Label,
            accent,
            Align::Leading,
        ),
    ] {
        if !content.is_empty() {
            nodes.push(text(
                key,
                Rect::new(x, r.y + y, w, h),
                content,
                style,
                color,
                align,
            ));
        }
    }

    // Tombol bawah: jalan lain bila QR tidak cocok, atau pintasan ke pengaturan firewall.
    let button = match &s.stage {
        SendStage::Blocked => Some((t.send_open_firewall, Action::SendFirewall)),
        SendStage::Sending(_) | SendStage::Sent => None,
        _ => Some((t.send_other_way, Action::SendOther)),
    };
    if let Some((label, action)) = button {
        let frame = Rect::new(x, left.bottom() - 34.0, w, 34.0);
        nodes.push(
            Node::new(
                Key::of("send-button"),
                frame,
                Content::Pill { color: Color::FILL },
            )
            .action(Some(action)),
        );
        nodes.push(text(
            "send-button-label",
            frame,
            label.into(),
            TextStyle::Label,
            Color::WHITE,
            Align::Center,
        ));
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::super::phase5_tests::{base, fits};
    use super::*;

    fn view(stage: SendStage) -> SendView {
        SendView {
            name: "laporan akhir semester yang panjang.pdf".into(),
            size: "2,4 MB".into(),
            qr: Some(9),
            stage,
            delivered: (0, 1),
        }
    }

    fn stages() -> Vec<SendStage> {
        vec![
            SendStage::Preparing,
            SendStage::Waiting(SendNetwork::Wifi("Rumah".into())),
            SendStage::Waiting(SendNetwork::Wifi(String::new())),
            SendStage::Waiting(SendNetwork::Cable),
            SendStage::Waiting(SendNetwork::Hotspot),
            SendStage::Blocked,
            SendStage::Opened,
            SendStage::Sending(0.45),
            SendStage::Sent,
            SendStage::Failed(SendProblem::NoNetwork),
            SendStage::Failed(SendProblem::Unreadable),
            SendStage::Failed(SendProblem::TooBig),
            SendStage::Failed(SendProblem::Other),
        ]
    }

    fn card(s: &SendView) -> Vec<Node> {
        let p = Presentation::Expanded(ActivityKind::Send);
        let mut vm = base();
        vm.send = Some(s);
        build(p, &ShapeTarget::for_presentation(p), &vm)
    }

    #[test]
    fn every_stage_fits_and_can_be_closed() {
        for stage in stages() {
            let s = view(stage);
            let mut vm = base();
            vm.send = Some(&s);
            for p in [
                Presentation::Compact(ActivityKind::Send),
                Presentation::Expanded(ActivityKind::Send),
                Presentation::Split {
                    primary: ActivityKind::Media,
                    secondary: ActivityKind::Send,
                },
            ] {
                fits(p, &vm);
            }
            let nodes = card(&s);
            assert!(
                nodes.iter().any(|n| n.action == Some(Action::SendClose)),
                "{:?}: tidak bisa ditutup",
                s.stage
            );
            // Tidak ada tulisan atau tombol yang menindih kotak QR.
            let qr = nodes[0].frame;
            for n in nodes.iter().filter(|n| n.key != Key::of("send-percent")).skip(1) {
                assert!(n.frame.x >= qr.right(), "{:?}: {:?}", s.stage, n.content);
            }
        }
    }

    #[test]
    fn the_code_shows_only_while_it_can_be_scanned() {
        let has_code = |stage| {
            card(&view(stage))
                .iter()
                .any(|n| matches!(n.content, Content::Artwork { id: 9, .. }))
        };
        assert!(has_code(SendStage::Waiting(SendNetwork::Cable)));
        assert!(has_code(SendStage::Blocked) && has_code(SendStage::Opened));
        for stage in [
            SendStage::Sending(0.1),
            SendStage::Sent,
            SendStage::Failed(SendProblem::Other),
        ] {
            assert!(!has_code(stage));
        }
    }

    #[test]
    fn code_modules_land_on_whole_pixels() {
        let p = Presentation::Expanded(ActivityKind::Send);
        let left = card(&view(SendStage::Opened))[0].frame;
        assert_eq!((left.w, left.h), (QR_SIZE, QR_SIZE));
        let pill = ShapeTarget::for_presentation(p).pill_rect();
        assert_eq!((left.x - pill.x, left.y - pill.y), (PAD, PAD));
        for scale in [1.0f32, 1.25, 1.5, 1.75, 2.0] {
            let module = QR_SIZE / 37.0 * scale;
            assert_eq!(module.fract(), 0.0, "skala {scale}");
        }
    }

    #[test]
    fn several_files_tell_how_many_are_done() {
        let mut s = view(SendStage::Opened);
        s.delivered = (1, 3);
        let says = |s: &SendView, what: &str| {
            card(s)
                .iter()
                .any(|n| matches!(&n.content, Content::Text { text, .. } if text == what))
        };
        assert!(says(&s, "1 dari 3 terkirim"));
        s.delivered = (0, 3);
        assert!(!says(&s, "0 dari 3 terkirim"));
        assert_eq!(percent(0.999), "99%", "100% hanya bila benar-benar selesai");
    }
}
