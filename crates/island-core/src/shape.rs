//! Bentuk island: ukuran target per presentasi dan animasi spring-nya.
//! Semua satuan DIP, koordinat kanvas (kanvas jendela tetap; tidak pernah di-resize).

use island_anim::{Animated, Spring};

use crate::scene::Area;
use crate::{ActivityKind, AlertSize, Motion, Presentation, Rect};

pub const CANVAS_W: f32 = 480.0;
pub const CANVAS_H: f32 = 240.0;
/// Jarak pil dari tepi atas layar.
pub const TOP: f32 = 10.0;
/// Mode notch: lengkung cekung kecil di pertemuan sisi island dengan tepi layar.
pub const SHOULDER: f32 = 8.0;
pub const BAR_H: f32 = 37.0;
pub const IDLE_W: f32 = 126.0;
pub const ALERT_H: f32 = 37.0;
pub const BANNER_H: f32 = 78.0;
/// Ruang ekstra di kanan pil untuk titik indikator privasi.
pub const INDICATOR_W: f32 = 20.0;
/// Lebar island terbuka (iPhone 14 Pro: layar 393 pt − margin ±10,5 pt kiri-kanan).
pub const EXPANDED_W: f32 = 372.0;
pub const BUBBLE_D: f32 = 37.0;
pub const BUBBLE_GAP: f32 = 8.0;
const SPLIT_PILL_W: f32 = 210.0;
const MAX_RADIUS: f32 = 40.0;
/// Garis tipis yang tersisa saat island disembunyikan, menempel ke tepi atas layar.
pub const LINE_W: f32 = 64.0;
pub const LINE_H: f32 = 3.0;
/// Lebar daerah di tepi atas yang memunculkan island: sedikit lebih lebar dari garisnya.
pub const EDGE_W: f32 = 96.0;
/// Tinggi tambahan per pt/dtk kecepatan lebar, dan batasnya (lihat `geometry`).
const BULGE_PER_SPEED: f32 = 0.0026;
const BULGE_MAX: f32 = 1.8;
const GOOEY: f32 = 14.0;
/// Mode notch: sisi pil dan lingkaran kedua sejajar sampai ke atas, jadi perekatnya lebih tipis
/// agar celah di antaranya tetap terlihat.
const GOOEY_NOTCH: f32 = 6.0;
/// Pil membengkak vertikal saat menyerap sampul lagu. Targetnya sedikit di atas ukuran iPhone
/// (37 → 51 pt) karena pegasnya dibalik sebelum benar-benar sampai.
const SWELL: f32 = 16.0;
/// Sebaran bayangan di sekitar bentuk.
pub const SHADOW: f32 = 12.0;
const HOVER_SCALE: f32 = 1.035;
const PRESS_SCALE: f32 = 0.965;
const HIDDEN_SCALE: f32 = 0.8;

/// Mode notch: jarak (px) kanvas digeser ke atas sehingga garis [`TOP`] jatuh di tepi layar.
/// Dibulatkan ke bawah agar isi tidak pernah terpotong.
pub fn notch_shift(scale: f32) -> i32 {
    (TOP * scale).floor() as i32
}

fn compact_width(kind: ActivityKind) -> f32 {
    match kind {
        // iPhone: musik 200–207, timer 258, ikon+isi pendek 190–210 pt.
        ActivityKind::Media => 200.0,
        ActivityKind::Stopwatch => 250.0,
        ActivityKind::Timer => 250.0,
        ActivityKind::Shelf => 210.0,
        ActivityKind::Send => 210.0,
        // iPhone: Personal Hotspot 199 pt.
        ActivityKind::Hotspot => 200.0,
        ActivityKind::External { .. } => 250.0,
    }
}

fn alert_width(size: AlertSize) -> f32 {
    match size {
        // iPhone: Focus 191, Silent 260, Charging 327, banner 370–375 pt.
        AlertSize::Small => 192.0,
        AlertSize::Medium => 260.0,
        AlertSize::Large => 328.0,
        AlertSize::Banner => EXPANDED_W,
    }
}

fn expanded_size(kind: ActivityKind) -> (f32, f32) {
    match kind {
        // iPhone: kartu musik 372×196, banner timer/panggilan ±374×80 (kapsul).
        ActivityKind::Media => (EXPANDED_W, 196.0),
        ActivityKind::Stopwatch => (EXPANDED_W, 80.0),
        ActivityKind::Timer => (EXPANDED_W, 80.0),
        ActivityKind::Shelf => (EXPANDED_W, 160.0),
        // Kotak QR 148 DIP dengan tepi 14 di tiap sisi.
        ActivityKind::Send => (EXPANDED_W, 176.0),
        ActivityKind::Hotspot => (EXPANDED_W, 96.0),
        ActivityKind::External { buttons: true, .. } => (EXPANDED_W, 160.0),
        ActivityKind::External { buttons: false, .. } => (EXPANDED_W, 124.0),
    }
}

/// Ukuran akhir yang dituju bentuk island.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeTarget {
    pub w: f32,
    pub h: f32,
    pub split: bool,
    pub visible: bool,
    pub expanded: bool,
    pub alert: bool,
    /// Pil diperlebar untuk titik indikator privasi (kamera/mikrofon/layar).
    pub indicator: bool,
    /// Garis tipis di tepi atas layar.
    pub tucked: bool,
}

impl ShapeTarget {
    pub fn for_presentation(p: Presentation) -> Self {
        let base = ShapeTarget {
            w: IDLE_W,
            h: BAR_H,
            split: false,
            visible: true,
            expanded: false,
            alert: false,
            indicator: false,
            tucked: false,
        };
        match p {
            Presentation::Hidden => ShapeTarget {
                visible: false,
                ..base
            },
            Presentation::Tucked => ShapeTarget {
                w: LINE_W,
                h: LINE_H,
                tucked: true,
                ..base
            },
            Presentation::Idle => base,
            Presentation::Compact(kind) => ShapeTarget {
                w: compact_width(kind),
                ..base
            },
            Presentation::Split { .. } => ShapeTarget {
                w: SPLIT_PILL_W,
                split: true,
                ..base
            },
            Presentation::Expanded(kind) => {
                let (w, h) = expanded_size(kind);
                ShapeTarget {
                    w,
                    h,
                    expanded: true,
                    ..base
                }
            }
            Presentation::Alert(size) => ShapeTarget {
                w: alert_width(size),
                h: if size == AlertSize::Banner {
                    BANNER_H
                } else {
                    ALERT_H
                },
                alert: true,
                ..base
            },
        }
    }

    /// Tambahkan ruang titik indikator privasi (hanya untuk pil satu baris: idle/compact/split).
    pub fn with_indicator(mut self, on: bool) -> Self {
        if on && self.visible && !self.expanded && !self.alert && !self.tucked {
            self.w += INDICATOR_W;
            self.indicator = true;
        }
        self
    }

    /// Persegi pil pada posisi akhirnya (grup pil + lingkaran selalu di tengah).
    pub fn pill_rect(&self) -> Rect {
        let shift = if self.split {
            (BUBBLE_GAP + BUBBLE_D) / 2.0
        } else {
            0.0
        };
        let top = if self.tucked { 0.0 } else { TOP };
        Rect::new(CANVAS_W / 2.0 - self.w / 2.0 - shift, top, self.w, self.h)
    }

    /// Persegi lingkaran kedua (mode split).
    pub fn bubble_rect(&self) -> Option<Rect> {
        self.split.then(|| {
            let p = self.pill_rect();
            Rect::new(p.right() + BUBBLE_GAP, TOP, BUBBLE_D, BUBBLE_D)
        })
    }

    pub fn bounds(&self) -> Rect {
        let p = self.pill_rect();
        self.bubble_rect().map_or(p, |b| p.union(&b))
    }

    /// Area tata letak bentuk akhir.
    pub fn area(&self) -> Area {
        Area {
            pill: self.pill_rect(),
            bubble: self.bubble_rect(),
        }
    }
}

/// Geometri bentuk pada satu waktu, siap untuk shader SDF.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeGeometry {
    pub cx: f32,
    pub cy: f32,
    pub hw: f32,
    pub hh: f32,
    pub radius: f32,
    /// Lingkaran kedua: (cx, cy, r).
    pub bubble: Option<(f32, f32, f32)>,
    pub gooey: f32,
    pub opacity: f32,
    /// Skala konten (hover × tekan × sembunyi), berporos di tengah-atas pil.
    pub content_scale: f32,
    /// Geseran horizontal (gesture swipe); `cx` sudah termasuk geseran ini.
    pub shift_x: f32,
    /// Geseran vertikal: diseret ke atas/bawah, atau naik ke tepi layar menjadi garis. `cy` sudah
    /// termasuk geseran ini.
    pub lift: f32,
    /// 0 = pil hitam, 1 = garis tipis (warnanya ditentukan renderer).
    pub line: f32,
    /// Menempel ke tepi atas layar: sisi atas lurus sampai ke tepi, bukan membulat.
    pub notch: bool,
}

impl ShapeGeometry {
    pub fn pill(&self) -> Rect {
        Rect::new(self.cx - self.hw, self.cy - self.hh, self.hw * 2.0, self.hh * 2.0)
    }

    pub fn bubble_rect(&self) -> Option<Rect> {
        self.bubble
            .map(|(x, y, r)| Rect::new(x - r, y - r, r * 2.0, r * 2.0))
    }

    pub fn bounds(&self) -> Rect {
        let p = self.pill();
        self.bubble_rect().map_or(p, |b| p.union(&b))
    }
}

pub struct ShapeAnim {
    target: ShapeTarget,
    w: Animated,
    h: Animated,
    split: Animated,
    opacity: Animated,
    vis_scale: Animated,
    hover: Animated,
    press: Animated,
    /// Geseran horizontal saat island diseret (swipe).
    drag: Animated,
    /// Tinggi tambahan sesaat (menyerap sampul lagu).
    swell: Animated,
    /// Geseran vertikal (lihat [`ShapeGeometry::lift`]).
    lift: Animated,
    notch: bool,
}

impl ShapeAnim {
    pub fn new(target: ShapeTarget) -> Self {
        let visible = if target.visible { 1.0 } else { 0.0 };
        Self {
            target,
            w: Animated::new(target.w),
            h: Animated::new(target.h),
            split: Animated::new(if target.split { 1.0 } else { 0.0 }).with_epsilon(0.0005),
            opacity: Animated::new(visible).with_epsilon(0.002),
            vis_scale: Animated::new(if target.visible { 1.0 } else { HIDDEN_SCALE }).with_epsilon(0.0005),
            hover: Animated::new(1.0).with_epsilon(0.0002),
            press: Animated::new(1.0).with_epsilon(0.0002),
            drag: Animated::new(0.0).with_epsilon(0.01),
            swell: Animated::new(0.0),
            lift: Animated::new(0.0),
            notch: false,
        }
    }

    /// Mulai (`true`) atau akhiri pembengkakan saat sampul lagu masuk ke island.
    pub fn set_swell(&mut self, on: bool, now: f64, motion: &Motion) {
        let (target, spring) = if on {
            (SWELL, Spring::new(0.24, 1.0))
        } else {
            (0.0, Spring::new(0.36, 0.85))
        };
        if target != self.swell.target() {
            self.swell.animate_to(target, motion.spring(spring), now);
        }
    }

    /// Gaya notch (menempel tepi atas) atau pil mengambang.
    pub fn set_notch(&mut self, on: bool) {
        if self.notch != on {
            self.notch = on;
            // Jendelanya sendiri ikut pindah, jadi garisnya langsung di tempat yang benar.
            self.lift.set(self.rest_lift());
        }
    }

    /// Geseran vertikal saat diam. Garis tipis menempel ke tepi layar, yang di mode notch adalah
    /// [`TOP`] itu sendiri.
    fn rest_lift(&self) -> f32 {
        if self.target.tucked && !self.notch {
            -TOP
        } else {
            0.0
        }
    }

    pub fn notch(&self) -> bool {
        self.notch
    }

    pub fn target(&self) -> ShapeTarget {
        self.target
    }

    /// Pindah ke target baru. Mengembalikan spring yang dipakai, agar konten
    /// (matched geometry) bergerak dengan karakter yang sama.
    pub fn retarget(&mut self, t: ShapeTarget, now: f64, motion: &Motion) -> Spring {
        let spring = if t.expanded && !self.target.expanded {
            Spring::EXPAND
        } else if t.tucked {
            Spring::TUCK
        } else if self.target.tucked {
            Spring::UNTUCK
        } else if self.target.expanded && !t.expanded {
            Spring::COLLAPSE
        } else {
            Spring::RESIZE
        };
        self.retarget_with(t, spring, now, motion)
    }

    /// Seperti [`retarget`](Self::retarget) dengan spring pilihan pemanggil (mis. mengecil dulu
    /// ke ukuran diam saat isi berganti).
    pub fn retarget_with(&mut self, t: ShapeTarget, spring: Spring, now: f64, motion: &Motion) -> Spring {
        let spring = motion.spring(spring);
        if t == self.target {
            return spring;
        }
        // Gerak dikurangi: pil dan garis bertukar tempat dengan memudar, tanpa meluncur.
        if motion.reduced && t.visible && t.tucked != self.target.tucked {
            self.target = t;
            self.w.set(t.w);
            self.h.set(t.h);
            self.split.set(if t.split { 1.0 } else { 0.0 });
            self.lift.set(self.rest_lift());
            for a in [&mut self.vis_scale, &mut self.hover, &mut self.press] {
                a.set(1.0);
            }
            self.opacity.set(0.0);
            self.opacity.animate_to(1.0, motion.spring(Spring::FADE), now);
            return spring;
        }
        if t.w != self.w.target() {
            self.w.animate_to(t.w, spring, now);
        }
        if t.h != self.h.target() {
            self.h.animate_to(t.h, spring, now);
        }
        let split = if t.split { 1.0 } else { 0.0 };
        if split != self.split.target() {
            self.split.animate_to(split, motion.spring(Spring::SPLIT), now);
        }
        let (opacity, scale) = if t.visible {
            (1.0, 1.0)
        } else {
            (0.0, HIDDEN_SCALE)
        };
        if opacity != self.opacity.target() {
            self.opacity
                .animate_to(opacity, motion.spring(Spring::new(0.3, 1.0)), now);
            self.vis_scale
                .animate_to(scale, motion.spring(Spring::RESIZE), now);
        }
        if t.expanded || t.tucked {
            self.hover.animate_to(1.0, motion.spring(Spring::HOVER), now);
        }
        self.target = t;
        let lift = self.rest_lift();
        if lift != self.lift.target() {
            self.lift.animate_to(lift, spring, now);
        }
        spring
    }

    pub fn set_hover(&mut self, hovering: bool, now: f64, motion: &Motion) {
        let target = if hovering && !self.target.expanded && !self.target.tucked {
            HOVER_SCALE
        } else {
            1.0
        };
        if target != self.hover.target() {
            self.hover.animate_to(target, motion.spring(Spring::HOVER), now);
        }
    }

    /// Ikuti jari/kursor saat diseret; makin jauh makin berat (efek karet).
    pub fn set_drag(&mut self, dx: f32) {
        let max = 46.0;
        let rubber = max * (dx / max).tanh();
        self.drag.set(rubber);
    }

    /// Lepas seretan: kembali ke tengah dengan spring (sedikit memantul).
    pub fn release_drag(&mut self, now: f64, motion: &Motion) {
        self.drag.animate_to(0.0, motion.spring(Spring::BOUNCE), now);
    }

    /// Ikuti jari/kursor yang menyeret ke atas (sembunyikan) atau ke bawah, dengan efek karet.
    pub fn set_lift(&mut self, dy: f32) {
        let max = if dy < 0.0 { 8.0 } else { 6.0 };
        self.lift.set(max * (dy / (max * 2.5)).tanh());
    }

    /// Lepas seretan vertikal tanpa menyembunyikan.
    pub fn release_lift(&mut self, now: f64, motion: &Motion) {
        let rest = self.rest_lift();
        if rest != self.lift.target() {
            self.lift.animate_to(rest, motion.spring(Spring::BOUNCE), now);
        }
    }

    pub fn set_pressed(&mut self, pressed: bool, now: f64, motion: &Motion) {
        if pressed {
            self.press
                .animate_to(PRESS_SCALE, motion.spring(Spring::PRESS), now);
        } else {
            self.press.animate_to(1.0, motion.spring(Spring::BOUNCE), now);
        }
    }

    fn all(&self) -> [&Animated; 10] {
        [
            &self.w,
            &self.h,
            &self.split,
            &self.opacity,
            &self.vis_scale,
            &self.hover,
            &self.press,
            &self.drag,
            &self.swell,
            &self.lift,
        ]
    }

    pub fn is_animating(&self, now: f64) -> bool {
        self.all().iter().any(|a| a.is_animating(now))
    }

    pub fn settle(&mut self, now: f64) {
        for a in [
            &mut self.w,
            &mut self.h,
            &mut self.split,
            &mut self.opacity,
            &mut self.vis_scale,
            &mut self.hover,
            &mut self.press,
            &mut self.drag,
            &mut self.swell,
            &mut self.lift,
        ] {
            a.settle(now);
        }
    }

    /// Opacity akhir 0 dan sudah diam → jendela boleh disembunyikan sepenuhnya.
    pub fn fully_hidden(&self, now: f64) -> bool {
        !self.target.visible && !self.opacity.is_animating(now)
    }

    /// Bentuk saat ini tanpa skala hover/tekan dan tanpa geseran swipe (keduanya diterapkan
    /// renderer ke konten): acuan untuk menempelkan konten ke tepi bentuk.
    pub fn live_area(&self, now: f64) -> Area {
        let w = self.w.value(now).max(1.0);
        let h = self.h.value(now).max(1.0);
        let p = self.split.value(now);
        let cx = CANVAS_W / 2.0 - p.clamp(0.0, 1.2) * (BUBBLE_GAP + BUBBLE_D) / 2.0;
        let pill = Rect::new(cx - w / 2.0, TOP, w, h);
        let bubble = (p > 0.001).then(|| {
            let r = BUBBLE_D / 2.0;
            let bx = cx + w / 2.0 - r + p * (BUBBLE_GAP + 2.0 * r);
            Rect::new(bx - r, TOP, 2.0 * r, 2.0 * r)
        });
        Area { pill, bubble }
    }

    pub fn geometry(&self, now: f64) -> ShapeGeometry {
        let scale = self.hover.value(now) * self.press.value(now) * self.vis_scale.value(now);
        let w = self.w.value(now).max(1.0) * scale;
        // "Bulge" cair: saat pil melebar/menyempit cepat, tingginya sedikit menggembung (sebanding
        // kecepatan, maks. 1,8 pt) lalu kembali tepat saat diam. Hanya untuk pil, bukan kartu.
        let base_h = self.h.value(now).max(1.0);
        let pill = 1.0 - ((base_h - BAR_H) / 30.0).clamp(0.0, 1.0);
        let bulge = (self.w.velocity(now).abs() * BULGE_PER_SPEED).min(BULGE_MAX) * pill;
        let swell = self.swell.value(now);
        let h = (base_h + bulge + swell).max(1.0) * scale;
        let p = self.split.value(now);

        let hw = w / 2.0;
        let hh = h / 2.0;
        let shift = p.clamp(0.0, 1.2) * (BUBBLE_GAP + BUBBLE_D) / 2.0;
        // Kartu lebar yang terbuka selagi diseret: geseran dibatasi agar bentuk beserta bayangannya
        // tidak terpotong tepi kanvas.
        let room = (CANVAS_W / 2.0 - hw - shift - SHADOW).max(0.0);
        let shift_x = self.drag.value(now).clamp(-room, room);
        let cx = CANVAS_W / 2.0 - shift + shift_x;
        // Pil mengambang membengkak ke atas dan ke bawah; notch hanya bisa ke bawah.
        let rise = if self.notch { 0.0 } else { swell / 2.0 * scale };
        // Pantulan pegas tidak boleh mendorong sisi atas melewati tepi layar.
        let lift = self.lift.value(now).max(rise - TOP);
        let cy = TOP + hh - rise + lift;
        // Kapsul selama pendek; saat tinggi radius dibatasi agar sudut tetap terlihat "kontinu".
        let radius = hh.min(hw).min(MAX_RADIUS);
        // Lingkaran kedua ikut mengempis bersama pil yang menjadi garis.
        let slim = ((base_h - LINE_H) / (30.0 - LINE_H)).clamp(0.0, 1.0);
        let bubble = (p > 0.001).then(|| {
            let r = BUBBLE_D / 2.0 * scale * slim;
            let offset = -r + p * (BUBBLE_GAP + 2.0 * r);
            (cx + hw + offset, TOP + r + lift, r)
        });

        ShapeGeometry {
            cx,
            cy,
            hw,
            hh,
            radius,
            bubble,
            gooey: if self.notch { GOOEY_NOTCH } else { GOOEY },
            opacity: self.opacity.value(now).clamp(0.0, 1.0),
            content_scale: scale,
            shift_x,
            lift,
            // Berubah warna di ujung gerakan saja, saat bentuknya sudah hampir setipis garis.
            line: ((LINE_H * 4.0 - h) / (LINE_H * 3.0)).clamp(0.0, 1.0),
            notch: self.notch,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_are_centered() {
        let t = ShapeTarget::for_presentation(Presentation::Compact(ActivityKind::Media));
        assert_eq!(t.pill_rect().center_x(), CANVAS_W / 2.0);
        let s = ShapeTarget::for_presentation(Presentation::Split {
            primary: ActivityKind::Media,
            secondary: ActivityKind::Stopwatch,
        });
        assert!(
            (s.bounds().center_x() - CANVAS_W / 2.0).abs() < 0.01,
            "grup split di tengah"
        );
    }

    #[test]
    fn geometry_matches_target_when_settled() {
        let t = ShapeTarget::for_presentation(Presentation::Split {
            primary: ActivityKind::Media,
            secondary: ActivityKind::Stopwatch,
        });
        let mut anim = ShapeAnim::new(ShapeTarget::for_presentation(Presentation::Idle));
        anim.retarget(t, 0.0, &Motion::default());
        assert!(anim.is_animating(0.1));
        let g = anim.geometry(10.0);
        let pill = g.pill();
        let target = t.pill_rect();
        assert!((pill.x - target.x).abs() < 0.05 && (pill.w - target.w).abs() < 0.05);
        let b = g.bubble_rect().unwrap();
        let tb = t.bubble_rect().unwrap();
        assert!((b.x - tb.x).abs() < 0.05 && (b.w - tb.w).abs() < 0.05);
    }

    #[test]
    fn everything_fits_in_canvas() {
        for p in [
            Presentation::Expanded(ActivityKind::Media),
            Presentation::Expanded(ActivityKind::Stopwatch),
            Presentation::Alert(AlertSize::Large),
            Presentation::Split {
                primary: ActivityKind::Media,
                secondary: ActivityKind::Stopwatch,
            },
        ] {
            let b = ShapeTarget::for_presentation(p).bounds().inflate(20.0);
            assert!(
                b.x >= 0.0 && b.right() <= CANVAS_W && b.bottom() <= CANVAS_H,
                "{p:?}"
            );
        }
    }

    #[test]
    fn notch_keeps_the_layout_and_only_changes_the_outline() {
        let t = ShapeTarget::for_presentation(Presentation::Split {
            primary: ActivityKind::Media,
            secondary: ActivityKind::Timer,
        });
        let mut anim = ShapeAnim::new(t);
        let pill = anim.geometry(0.0);
        anim.set_notch(true);
        let notch = anim.geometry(0.0);
        assert!(notch.notch && !pill.notch);
        assert_eq!((notch.pill(), notch.bubble), (pill.pill(), pill.bubble));
        // Celah antara pil dan lingkaran kedua tetap terbuka (perekat < setengah celah).
        assert!(notch.gooey / 4.0 < BUBBLE_GAP / 4.0);
        // Garis TOP jatuh tepat di tepi layar atau sedikit di bawahnya, tidak pernah di atasnya.
        for (scale, px) in [(1.0, 10), (1.25, 12), (1.5, 15), (1.75, 17), (2.0, 20)] {
            assert_eq!(notch_shift(scale), px);
            assert!(notch_shift(scale) as f32 <= TOP * scale);
        }
    }

    #[test]
    fn swell_grows_like_the_iphone_and_returns_exactly() {
        let motion = Motion::default();
        for notch in [false, true] {
            let mut anim = ShapeAnim::new(ShapeTarget::for_presentation(Presentation::Idle));
            anim.set_notch(notch);
            let rest = anim.geometry(0.0);
            anim.set_swell(true, 0.0, &motion);
            let peak = anim.geometry(0.13);
            anim.set_swell(false, 0.13, &motion);
            assert!(
                (49.0..53.0).contains(&(peak.hh * 2.0)),
                "puncak {}",
                peak.hh * 2.0
            );
            assert_eq!(peak.hw, rest.hw, "hanya vertikal");
            let top = peak.cy - peak.hh;
            assert!(if notch {
                (top - TOP).abs() < 1e-3
            } else {
                top > 0.0 && top < TOP
            });
            anim.settle(3.0);
            assert_eq!(anim.geometry(3.0), rest);
        }
    }

    /// Ditemukan fuzzing: swipe tepat saat kartu terbuka mendorong pantulannya keluar kanvas.
    #[test]
    fn dragging_while_opening_stays_in_the_canvas() {
        let motion = Motion::default();
        for dx in [-400.0, 400.0] {
            let mut anim = ShapeAnim::new(ShapeTarget::for_presentation(Presentation::Idle));
            anim.set_drag(dx);
            assert!(anim.geometry(0.0).shift_x.abs() > 40.0, "pil tetap bebas digeser");
            anim.retarget(
                ShapeTarget::for_presentation(Presentation::Expanded(ActivityKind::Media)),
                0.0,
                &motion,
            );
            for i in 0..200 {
                let b = anim.geometry(i as f64 * 0.005).bounds();
                assert!(
                    b.x >= SHADOW - 0.01 && b.right() <= CANVAS_W - SHADOW + 0.01,
                    "{b:?}"
                );
            }
        }
    }

    #[test]
    fn tucking_leaves_a_thin_line_at_the_screen_edge() {
        let motion = Motion::default();
        let split = ShapeTarget::for_presentation(Presentation::Split {
            primary: ActivityKind::Media,
            secondary: ActivityKind::Timer,
        });
        let line = ShapeTarget::for_presentation(Presentation::Tucked);
        assert_eq!(
            line.with_indicator(true),
            line,
            "garis tidak melebar untuk titik privasi"
        );
        for notch in [false, true] {
            let edge = if notch { TOP } else { 0.0 };
            let mut anim = ShapeAnim::new(split);
            anim.set_notch(notch);
            let rest = anim.geometry(0.0);
            assert_eq!((rest.line, rest.lift), (0.0, 0.0));
            anim.set_lift(-30.0); // sedang diseret ke atas
            anim.retarget(line, 0.0, &motion);
            for i in 0..200 {
                let g = anim.geometry(i as f64 * 0.005);
                let b = g.bounds();
                assert!(b.y >= -1e-3 && g.hh > 0.0, "{b:?}");
                // Lingkaran kedua tidak tertinggal besar di samping garis.
                if g.hh < 4.0 {
                    assert!(g.bubble.is_none_or(|(_, _, r)| r < 4.0), "{g:?}");
                }
            }
            // Yang di belakang pil sudah terlihat ±0,3 dtk setelah digeser.
            assert!(anim.geometry(0.3).pill().bottom() < edge + 8.0);
            anim.settle(3.0);
            let g = anim.geometry(3.0);
            assert_eq!((g.line, g.opacity), (1.0, 1.0));
            let p = g.pill();
            assert_eq!((p.y, p.w, p.h), (edge, LINE_W, LINE_H));

            anim.retarget(split, 3.0, &motion);
            anim.settle(9.0);
            assert_eq!(anim.geometry(9.0), rest, "kembali persis");
        }
    }

    #[test]
    fn reduced_motion_fades_instead_of_sliding() {
        let motion = Motion { reduced: true };
        let idle = ShapeTarget::for_presentation(Presentation::Idle);
        let line = ShapeTarget::for_presentation(Presentation::Tucked);
        let mut anim = ShapeAnim::new(idle);
        for (now, t) in [(0.0, line), (1.0, idle)] {
            anim.retarget(t, now, &motion);
            let (first, mid) = (anim.geometry(now), anim.geometry(now + 0.08));
            assert_eq!(first.pill(), t.pill_rect());
            assert_eq!(mid.pill(), t.pill_rect());
            assert!(first.opacity < 0.01 && mid.opacity > 0.05 && mid.opacity < 1.0);
            anim.settle(now + 0.9);
        }
    }

    #[test]
    fn lifting_follows_the_finger_a_little_and_springs_back() {
        let motion = Motion::default();
        let mut anim = ShapeAnim::new(ShapeTarget::for_presentation(Presentation::Idle));
        for (dy, range) in [(-12.0, -8.0..-3.0), (-500.0, -8.1..-7.5), (40.0, 4.0..6.1)] {
            anim.set_lift(dy);
            assert!(range.contains(&anim.geometry(0.0).lift), "{dy}");
        }
        anim.release_lift(0.0, &motion);
        anim.settle(3.0);
        assert_eq!(anim.geometry(3.0).lift, 0.0);
    }

    #[test]
    fn hiding_fades_out() {
        let mut anim = ShapeAnim::new(ShapeTarget::for_presentation(Presentation::Idle));
        anim.retarget(
            ShapeTarget::for_presentation(Presentation::Hidden),
            0.0,
            &Motion::default(),
        );
        assert!(!anim.fully_hidden(0.05));
        assert!(anim.fully_hidden(5.0));
        assert!(anim.geometry(5.0).opacity < 0.01);
    }
}

#[cfg(test)]
mod iphone_fidelity {
    use super::*;

    #[test]
    fn pill_bulges_slightly_while_moving_fast_and_settles_exactly() {
        let motion = Motion::default();
        let idle = ShapeTarget::for_presentation(Presentation::Idle);
        let mut anim = ShapeAnim::new(idle);
        anim.retarget(ShapeTarget { w: 328.0, ..idle }, 0.0, &motion);
        let peak = (1..60)
            .map(|i| anim.geometry(i as f64 * 0.01).hh * 2.0)
            .fold(0.0f32, f32::max);
        assert!(peak > 37.5 && peak <= 37.0 + BULGE_MAX + 0.01, "puncak {peak}");
        assert!(
            (anim.geometry(5.0).hh * 2.0 - 37.0).abs() < 1e-3,
            "diam: tinggi kembali persis"
        );
        // Kartu tidak menggembung.
        let card = ShapeTarget::for_presentation(Presentation::Expanded(ActivityKind::Media));
        let mut c = ShapeAnim::new(card);
        c.retarget(ShapeTarget { w: 200.0, ..card }, 0.0, &motion);
        assert!((c.geometry(0.1).hh * 2.0 - card.h).abs() < 1e-3);
    }

    /// Titik hasil ukur Dynamic Island iPhone 14 Pro (rekaman 60 fps, adegan Personal Hotspot):
    /// diam 126 pt → compact 199,1 pt. (detik sejak mulai, lebar pt)
    const HOTSPOT: [(f64, f32); 16] = [
        (0.038, 131.2),
        (0.072, 137.1),
        (0.105, 145.6),
        (0.138, 154.7),
        (0.172, 162.6),
        (0.205, 170.4),
        (0.238, 177.6),
        (0.272, 182.8),
        (0.305, 188.7),
        (0.338, 191.9),
        (0.372, 195.2),
        (0.405, 197.2),
        (0.438, 198.5),
        (0.472, 199.8),
        (0.538, 200.4),
        (0.872, 199.1),
    ];

    #[test]
    fn compact_expansion_follows_iphone_curve() {
        let motion = Motion::default();
        let idle = ShapeTarget::for_presentation(Presentation::Idle);
        assert_eq!((idle.w, idle.h), (126.0, 37.0), "ukuran diam iPhone 126×37 pt");
        let mut anim = ShapeAnim::new(idle);
        let target = ShapeTarget { w: 199.1, ..idle };
        anim.retarget(target, 0.0, &motion);
        let mut worst = 0.0f32;
        for (t, w) in HOTSPOT {
            let ours = anim.geometry(t).hw * 2.0;
            worst = worst.max((ours - w).abs());
        }
        // Selisih maksimum < 4,5 pt di sepanjang kurva (±6% dari jarak 73 pt).
        assert!(worst < 4.5, "selisih terbesar dengan iPhone {worst:.1} pt");
    }
}
