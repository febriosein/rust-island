//! Scene: node tampilan yang dianimasikan.
//!
//! - Key sama di layout lama & baru → frame bergerak dengan spring (matched geometry).
//! - Key baru → muncul (presence 0 → 1; renderer menerjemahkan menjadi fade + blur + skala).
//! - Key hilang → keluar dengan cepat, lalu dibuang.

use island_anim::{Animated, Spring};

use crate::view::{Action, Content, Key, Node, TextStyle};
use crate::{Motion, Rect};

/// Isi muncul: buram → tajam ±0,15 dtk (iPhone).
const APPEAR: Spring = Spring::new(0.30, 1.0);
const LEAVE: Spring = Spring::new(0.16, 1.0);

/// Bidang tempat konten ditata: pil dan lingkaran kedua (split).
///
/// Dipakai dua arah: area *target* tempat layout dirancang, dan area *live* (bentuk yang sedang
/// bergerak). Selama transisi, konten yang muncul/keluar dipetakan dari area target ke area live
/// sehingga menempel ke tepi bentuk (ikon kiri ikut tepi kiri, kontrol bawah ikut tepi bawah),
/// bukan muncul di posisi akhirnya sebelum bentuknya sampai.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub pill: Rect,
    pub bubble: Option<Rect>,
}

impl Area {
    /// Pindahkan pusat `f` secara proporsional dari area ini ke `live`; ukuran node tetap (isi
    /// yang lebih lebar dari bentuk dipotong oleh renderer).
    pub fn map(&self, f: Rect, live: &Area) -> Rect {
        let (cx, cy) = (f.center_x(), f.center_y());
        let in_bubble = self.bubble.filter(|b| b.inflate(2.0).contains(cx, cy));
        let (src, dst) = match (in_bubble, live.bubble) {
            (Some(b), Some(lb)) => (b, lb),
            // Lingkaran kedua sedang menyatu ke pil: konten menuju ujung kanan pil.
            (Some(b), None) => (b, Rect::new(live.pill.right() - b.w, live.pill.y, b.w, b.h)),
            _ => (self.pill, live.pill),
        };
        if src.w < 1.0 || src.h < 1.0 || src == dst {
            return f;
        }
        let tx = ((cx - src.x) / src.w).clamp(-0.5, 1.5);
        let ty = ((cy - src.y) / src.h).clamp(-0.5, 1.5);
        let (nx, ny) = (dst.x + tx * dst.w, dst.y + ty * dst.h);
        Rect::new(nx - f.w / 2.0, ny - f.h / 2.0, f.w, f.h)
    }
}

/// Durasi gulir satu karakter (angka bergulir, seperti `numericText` di iOS).
const ROLL: f64 = 0.38;
/// Karakter yang berubah lebih cepat dari ini (mis. perseratus detik stopwatch) diganti tanpa
/// gulir, agar tidak menjadi kabur.
const ROLL_MIN_GAP: f64 = 0.3;

/// Gaya teks angka yang ikut bergulir.
fn rolls(style: TextStyle) -> bool {
    matches!(
        style,
        TextStyle::Time | TextStyle::BigTime | TextStyle::Counter | TextStyle::Mini | TextStyle::Label
    )
}

#[derive(Clone, Copy, Debug)]
struct CharRoll {
    from: char,
    start: f64,
    /// 1 = naik (nilai bertambah: digit baru datang dari bawah), -1 = turun, 0 = tidak bergulir.
    dir: i8,
    changed: f64,
}

impl Default for CharRoll {
    fn default() -> Self {
        Self {
            from: ' ',
            start: f64::NEG_INFINITY,
            dir: 0,
            changed: f64::NEG_INFINITY,
        }
    }
}

/// Teks yang sedang bergulir, untuk renderer.
#[derive(Clone, Debug, PartialEq)]
pub struct Roll {
    /// Teks lama, sepanjang teks baru (karakter yang bergulir diganti karakter asalnya).
    pub old: String,
    /// Per karakter: (progres 0..1 yang sudah dihaluskan, arah: 1 naik, -1 turun, 0 diam).
    pub chars: Vec<(f32, i8)>,
}

/// Kurva gulir: spring teredam kritis (cepat lalu melambat halus), dinormalisasi ke 1 di t = 1.
fn roll_ease(t: f32) -> f32 {
    let w = 6.6;
    let f = |t: f32| 1.0 - (1.0 + w * t) * (-w * t).exp();
    (f(t.clamp(0.0, 1.0)) / f(1.0)).min(1.0)
}

/// Arah gulir seluruh teks (seperti `countsDown` iOS): nilai angkanya turun → semua digit
/// bergulir turun, naik → naik (9 → 0 saat menghitung naik tetap naik).
fn roll_dir(old: &[char], new: &[char]) -> i8 {
    let digits = |s: &[char]| {
        s.iter()
            .filter_map(|c| c.to_digit(10))
            .fold(0u128, |v, d| v.saturating_mul(10) + d as u128)
    };
    if digits(new) < digits(old) { -1 } else { 1 }
}

struct SceneNode {
    node: Node,
    /// Area target tempat node ini ditata.
    area: Area,
    /// Gulir per karakter (teks angka).
    rolls: Vec<CharRoll>,
    /// Ikut tepi bentuk (node baru / keluar). Node yang dipindah dengan matched geometry tidak,
    /// karena frame-nya sendiri sudah dianimasikan bersama bentuk.
    anchored: bool,
    x: Animated,
    y: Animated,
    w: Animated,
    h: Animated,
    presence: Animated,
    leaving: bool,
}

impl SceneNode {
    fn new(node: Node, area: Area, now: f64, delay: f64, motion: &Motion) -> Self {
        let f = node.frame;
        let mut presence = Animated::new(0.0).with_epsilon(0.002);
        presence.animate_to_after(1.0, motion.spring(APPEAR), now, delay);
        Self {
            node,
            x: Animated::new(f.x),
            y: Animated::new(f.y),
            w: Animated::new(f.w),
            h: Animated::new(f.h),
            presence,
            leaving: false,
            area,
            anchored: true,
            rolls: Vec::new(),
        }
    }

    fn frame(&self, now: f64) -> Rect {
        Rect::new(
            self.x.value(now),
            self.y.value(now),
            self.w.value(now),
            self.h.value(now),
        )
    }

    fn retarget(&mut self, f: Rect, spring: Spring, now: f64) {
        for (a, v) in [
            (&mut self.x, f.x),
            (&mut self.y, f.y),
            (&mut self.w, f.w),
            (&mut self.h, f.h),
        ] {
            if a.target() != v {
                a.animate_to(v, spring, now);
            }
        }
    }

    /// Keluar: memudar sambil tetap menempel ke tepi bentuk (dari area terakhirnya).
    fn leave(&mut self, now: f64, motion: &Motion) {
        if !self.leaving {
            self.leaving = true;
            self.anchored = true;
            self.presence.animate_to(0.0, motion.spring(LEAVE), now);
        }
    }

    /// Teks angka berubah: karakter yang berbeda mulai bergulir (kecuali yang berubah terlalu
    /// sering). Panjang berbeda / karakter di luar BMP → tanpa gulir.
    fn update_roll(&mut self, old: &str, new: &str, now: f64) {
        let o: Vec<char> = old.chars().collect();
        let n: Vec<char> = new.chars().collect();
        if o.len() != n.len() || n.iter().chain(&o).any(|&c| c as u32 > 0xFFFF) {
            self.rolls.clear();
            return;
        }
        if self.rolls.len() != n.len() {
            self.rolls = vec![CharRoll::default(); n.len()];
        }
        let dir = roll_dir(&o, &n);
        for (i, r) in self.rolls.iter_mut().enumerate() {
            if o[i] == n[i] {
                continue;
            }
            let calm = now - r.changed >= ROLL_MIN_GAP;
            r.changed = now;
            if calm {
                r.from = o[i];
                r.start = now;
                r.dir = dir;
            } else {
                r.dir = 0;
            }
        }
    }

    fn rolling(&self, now: f64) -> bool {
        self.rolls.iter().any(|r| r.dir != 0 && now < r.start + ROLL)
    }

    fn roll_view(&self, now: f64) -> Option<Roll> {
        if !self.rolling(now) {
            return None;
        }
        let Content::Text { text, .. } = &self.node.content else {
            return None;
        };
        let mut old = String::with_capacity(text.len());
        let mut chars = Vec::with_capacity(self.rolls.len());
        for (c, r) in text.chars().zip(&self.rolls) {
            let t = ((now - r.start) / ROLL) as f32;
            if r.dir != 0 && t < 1.0 {
                old.push(r.from);
                chars.push((roll_ease(t), r.dir));
            } else {
                old.push(c);
                chars.push((1.0, 0));
            }
        }
        Some(Roll { old, chars })
    }

    fn animating(&self, now: f64) -> bool {
        self.rolling(now)
            || [&self.x, &self.y, &self.w, &self.h, &self.presence]
                .iter()
                .any(|a| a.is_animating(now))
    }
}

/// Cara layout baru masuk ke scene.
#[derive(Clone, Copy, Debug)]
pub struct Transition {
    /// Area target tempat layout baru dirancang.
    pub area: Area,
    /// Bentuk saat ini (serah terima node yang berhenti menempel, tanpa melompat).
    pub live: Area,
    /// Spring untuk node yang berpindah (matched geometry).
    pub morph: Spring,
    /// Jeda sebelum node baru muncul.
    pub appear_delay: f64,
    /// Semua isi lama keluar dan isi baru muncul dari awal walau key-nya sama (ganti aktivitas).
    pub replace: bool,
}

/// Node yang siap digambar.
pub struct Placed<'a> {
    pub node: &'a Node,
    pub frame: Rect,
    /// 0..1: 1 = tampil penuh; < 1 = sedang muncul/keluar.
    pub presence: f32,
    /// Angka yang sedang bergulir.
    pub roll: Option<Roll>,
}

#[derive(Default)]
pub struct Scene {
    nodes: Vec<SceneNode>,
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }

    /// Samakan scene dengan layout baru (lihat [`Transition`]).
    pub fn sync(&mut self, layout: Vec<Node>, t: Transition, now: f64, motion: &Motion) {
        let mut old = std::mem::take(&mut self.nodes);
        if t.replace {
            for s in &mut old {
                s.leave(now, motion);
            }
            old.extend(
                layout
                    .into_iter()
                    .map(|n| SceneNode::new(n, t.area, now, t.appear_delay, motion)),
            );
            self.nodes = old;
            return;
        }
        let mut kept = Vec::with_capacity(layout.len());
        for node in layout {
            // Utamakan node yang masih aktif: setelah `replace`, node lama yang sedang keluar dan node
            // baru yang sedang menunggu muncul bisa ber-key sama. Node yang keluar hanya dihidupkan lagi
            // bila tidak ada yang aktif.
            let found = old
                .iter()
                .position(|s| s.node.key == node.key && !s.leaving)
                .or_else(|| old.iter().position(|s| s.node.key == node.key));
            match found {
                Some(i) => {
                    let mut s = old.swap_remove(i);
                    if s.area != t.area {
                        // Tata letak berpindah (mis. compact → terbuka): node dipindah dengan matched
                        // geometry. Mulai dari posisi yang sedang tampil agar tidak melompat.
                        if s.anchored {
                            let shown = s.area.map(s.frame(now), &t.live);
                            s.x.set(shown.x);
                            s.y.set(shown.y);
                            s.anchored = false;
                        }
                        s.area = t.area;
                    }
                    s.retarget(node.frame, t.morph, now);
                    if let (
                        Content::Text {
                            text: a,
                            style,
                            marquee: false,
                            ..
                        },
                        Content::Text { text: b, .. },
                    ) = (&s.node.content, &node.content)
                        && a != b
                        && rolls(*style)
                        && !motion.reduced
                    {
                        let (a, b) = (a.clone(), b.clone());
                        s.update_roll(&a, &b, now);
                    }
                    if s.leaving {
                        s.leaving = false;
                        s.presence.animate_to(1.0, motion.spring(APPEAR), now);
                    }
                    s.node = node;
                    kept.push(s);
                }
                None => kept.push(SceneNode::new(node, t.area, now, t.appear_delay, motion)),
            }
        }
        // Node yang keluar digambar di belakang node aktif.
        for s in &mut old {
            s.leave(now, motion);
        }
        old.extend(kept);
        self.nodes = old;
    }

    /// Buang node yang sudah selesai keluar dan kunci animasi yang sudah diam.
    pub fn collect(&mut self, now: f64) {
        self.nodes
            .retain(|s| !(s.leaving && !s.presence.is_animating(now)));
        for s in &mut self.nodes {
            for a in [&mut s.x, &mut s.y, &mut s.w, &mut s.h, &mut s.presence] {
                a.settle(now);
            }
        }
    }

    pub fn is_animating(&self, now: f64) -> bool {
        self.nodes.iter().any(|s| s.animating(now))
    }

    /// Node yang tampil, dengan node yang menempel dipetakan ke bentuk `live`.
    pub fn placed_in(&self, now: f64, live: &Area) -> Vec<Placed<'_>> {
        self.nodes
            .iter()
            .map(|s| {
                let f = s.frame(now);
                Placed {
                    node: &s.node,
                    frame: if s.anchored { s.area.map(f, live) } else { f },
                    presence: s.presence.value(now).clamp(0.0, 1.0),
                    roll: s.roll_view(now),
                }
            })
            .filter(|p| p.presence > 0.001)
            .collect()
    }

    /// Node yang tampil di posisi tata letaknya (tanpa pemetaan ke bentuk).
    pub fn placed(&self, now: f64) -> Vec<Placed<'_>> {
        self.nodes
            .iter()
            .map(|s| Placed {
                node: &s.node,
                frame: s.frame(now),
                presence: s.presence.value(now).clamp(0.0, 1.0),
                roll: s.roll_view(now),
            })
            .filter(|p| p.presence > 0.001)
            .collect()
    }

    /// Node interaktif di titik (x, y). Area sentuh diperbesar sedikit.
    pub fn hit(&self, x: f32, y: f32, now: f64) -> Option<(Key, Action)> {
        self.nodes
            .iter()
            .rev()
            .filter(|s| !s.leaving && s.presence.value(now) > 0.5)
            .find_map(|s| {
                let action = s.node.action?;
                s.frame(now)
                    .inflate(6.0)
                    .contains(x, y)
                    .then_some((s.node.key, action))
            })
    }

    pub fn frame_of(&self, key: Key, now: f64) -> Option<Rect> {
        self.nodes
            .iter()
            .find(|s| s.node.key == key && !s.leaving)
            .map(|s| s.frame(now))
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;
    use crate::view::{Content, Glyph};

    fn tr(morph: Spring, appear_delay: f64, replace: bool) -> Transition {
        Transition {
            area: Area::default(),
            live: Area::default(),
            morph,
            appear_delay,
            replace,
        }
    }

    fn node(key: &str, frame: Rect, action: Option<Action>) -> Node {
        Node {
            key: Key::of(key),
            frame,
            content: Content::Glyph {
                glyph: Glyph::Play,
                color: Color::WHITE,
                background: None,
            },
            action,
        }
    }

    #[test]
    fn matched_node_moves_continuously() {
        let m = Motion::default();
        let mut scene = Scene::new();
        scene.sync(
            vec![node("art", Rect::new(10.0, 10.0, 24.0, 24.0), None)],
            tr(Spring::EXPAND, 0.0, false),
            0.0,
            &m,
        );
        scene.collect(5.0);
        scene.sync(
            vec![node("art", Rect::new(40.0, 30.0, 56.0, 56.0), None)],
            tr(Spring::EXPAND, 0.0, false),
            5.0,
            &m,
        );
        let start = scene.placed(5.0)[0].frame;
        assert_eq!(start, Rect::new(10.0, 10.0, 24.0, 24.0), "tidak melompat");
        assert!(
            scene.placed(5.0)[0].presence > 0.99,
            "node yang cocok tidak ikut fade"
        );
        let mid = scene.placed(5.1)[0].frame;
        assert!(mid.x > 10.0 && mid.x < 45.0);
        scene.collect(10.0);
        assert_eq!(scene.placed(10.0)[0].frame, Rect::new(40.0, 30.0, 56.0, 56.0));
    }

    #[test]
    fn replace_keeps_old_leaving_and_new_waiting_across_later_syncs() {
        let m = Motion::default();
        let mut scene = Scene::new();
        let old = Rect::new(0.0, 0.0, 20.0, 20.0);
        let new = Rect::new(100.0, 0.0, 20.0, 20.0);
        scene.sync(
            vec![node("ring", old, None)],
            tr(Spring::RESIZE, 0.0, false),
            0.0,
            &m,
        );
        scene.collect(5.0);
        // Ganti aktivitas: isi lama keluar, isi baru (key sama) menunggu 0,5 dtk.
        scene.sync(
            vec![node("ring", new, None)],
            tr(Spring::RESIZE, 0.5, true),
            5.0,
            &m,
        );
        // Sinkronisasi biasa berikutnya (mis. angka berubah) tidak boleh menghidupkan node lama.
        scene.sync(
            vec![node("ring", new, None)],
            tr(Spring::RESIZE, 0.0, false),
            5.05,
            &m,
        );
        let at = |scene: &Scene, t: f64| -> Vec<(Rect, f32)> {
            scene.placed(t).iter().map(|p| (p.frame, p.presence)).collect()
        };
        assert!(
            at(&scene, 5.3).iter().all(|(f, _)| *f == old),
            "selama jeda hanya isi lama (yang memudar) yang tampil: {:?}",
            at(&scene, 5.3)
        );
        assert!(
            at(&scene, 5.3).iter().all(|(_, p)| *p < 0.2),
            "isi lama sudah hampir hilang"
        );
        scene.collect(10.0);
        assert_eq!(
            at(&scene, 10.0),
            vec![(new, 1.0)],
            "akhirnya hanya isi baru, di posisi baru"
        );
    }

    #[test]
    fn area_map_follows_edges_proportionally() {
        let target = Area {
            pill: Rect::new(0.0, 10.0, 200.0, 37.0),
            bubble: None,
        };
        let icon = Rect::new(10.0, 18.0, 20.0, 20.0);
        assert_eq!(target.map(icon, &target), icon, "bentuk diam: tidak bergeser");
        // Pil masih 100 lebar dan berpusat sama: ikon kiri ikut tepi kiri, ukurannya tetap.
        let live = Area {
            pill: Rect::new(50.0, 10.0, 100.0, 37.0),
            bubble: None,
        };
        let m = target.map(icon, &live);
        assert_eq!((m.w, m.h), (20.0, 20.0));
        assert!((m.center_x() - (50.0 + 0.1 * 100.0)).abs() < 0.01, "{m:?}");
        assert!((m.center_y() - icon.center_y()).abs() < 0.01);
        // Kartu yang sedang membuka: kontrol di bawah ikut tepi bawah.
        let card = Area {
            pill: Rect::new(0.0, 10.0, 372.0, 196.0),
            bubble: None,
        };
        let half = Area {
            pill: Rect::new(0.0, 10.0, 372.0, 98.0),
            bubble: None,
        };
        let controls = Rect::new(156.0, 140.0, 60.0, 60.0);
        let c = card.map(controls, &half);
        assert!(
            c.center_y() < controls.center_y() && c.center_y() > 10.0 + 49.0,
            "{c:?}"
        );
    }

    #[test]
    fn new_nodes_stick_to_the_growing_shape_and_hand_over_without_jumping() {
        let m = Motion::default();
        let mut scene = Scene::new();
        let compact = Area {
            pill: Rect::new(140.0, 10.0, 200.0, 37.0),
            bubble: None,
        };
        let idle = Area {
            pill: Rect::new(177.0, 10.0, 126.0, 37.0),
            bubble: None,
        };
        let art = Rect::new(147.0, 16.0, 24.0, 24.0);
        let t = Transition {
            area: compact,
            live: idle,
            morph: Spring::RESIZE,
            appear_delay: 0.0,
            replace: false,
        };
        scene.sync(vec![node("art", art, None)], t, 0.0, &m);
        // Selama pil masih seukuran diam, artwork menempel di dalam tepi kirinya.
        let shown = scene.placed_in(0.05, &idle)[0].frame;
        assert!(shown.x > art.x && shown.x < 177.0 + 20.0, "{shown:?}");
        assert_eq!(scene.placed_in(0.05, &compact)[0].frame, art);
        // Layout pindah (compact → terbuka) saat masih menempel: mulai dari posisi yang tampil.
        let card = Area {
            pill: Rect::new(54.0, 10.0, 372.0, 196.0),
            bubble: None,
        };
        let t2 = Transition {
            area: card,
            live: idle,
            ..t
        };
        scene.sync(
            vec![node("art", Rect::new(75.0, 31.0, 66.0, 66.0), None)],
            t2,
            0.05,
            &m,
        );
        let after = scene.placed_in(0.05, &card)[0].frame;
        assert!(
            (after.x - shown.x).abs() < 0.01 && (after.y - shown.y).abs() < 0.01,
            "{after:?} vs {shown:?}"
        );
    }

    fn text(key: &str, s: &str) -> Node {
        Node {
            key: Key::of(key),
            frame: Rect::new(0.0, 0.0, 100.0, 40.0),
            content: Content::Text {
                text: s.into(),
                style: TextStyle::BigTime,
                color: crate::Color::WHITE,
                align: crate::view::Align::Trailing,
                marquee: false,
            },
            action: None,
        }
    }

    #[test]
    fn digits_roll_like_an_odometer_but_fast_digits_just_swap() {
        let m = Motion::default();
        let mut scene = Scene::new();
        let t = tr(Spring::RESIZE, 0.0, false);
        scene.sync(vec![text("clock", "0:09")], t, 0.0, &m);
        scene.collect(5.0);
        // Detik bertambah: 0:09 → 0:10. Dua digit bergulir naik, ":" dan "0" diam.
        scene.sync(vec![text("clock", "0:10")], t, 5.0, &m);
        let roll = scene.placed(5.1)[0].roll.clone().expect("sedang bergulir");
        assert_eq!(roll.old, "0:09");
        let dirs: Vec<i8> = roll.chars.iter().map(|c| c.1).collect();
        assert_eq!(dirs, vec![0, 0, 1, 1]);
        assert!(roll.chars[3].0 > 0.0 && roll.chars[3].0 < 1.0);
        assert!(scene.is_animating(5.1));
        assert!(scene.placed(5.6)[0].roll.is_none(), "selesai setelah ±0,4 dtk");
        // Hitung mundur 1:00 → 0:59: turun, 0 → 5 lewat selisih terpendek tetap turun.
        scene.sync(vec![text("clock", "1:00")], t, 6.0, &m);
        scene.sync(vec![text("clock", "0:59")], t, 7.0, &m);
        let dirs: Vec<i8> = scene.placed(7.05)[0]
            .roll
            .clone()
            .unwrap()
            .chars
            .iter()
            .map(|c| c.1)
            .collect();
        assert_eq!(dirs, vec![-1, 0, -1, -1]);
        // Perseratus detik yang berubah tiap frame tidak bergulir.
        scene.sync(vec![text("clock", "0:01,10")], t, 10.0, &m);
        scene.sync(vec![text("clock", "0:01,11")], t, 10.016, &m);
        scene.sync(vec![text("clock", "0:01,12")], t, 10.032, &m);
        let last = scene.placed(10.04)[0].roll.clone().map(|r| r.chars[6].1);
        assert_eq!(last.unwrap_or(0), 0, "digit cepat diganti langsung");
        // Panjang berubah (9 → 10): tanpa gulir.
        scene.sync(vec![text("pct", "9%")], t, 20.0, &m);
        scene.collect(21.0);
        scene.sync(vec![text("pct", "10%")], t, 21.0, &m);
        assert!(scene.placed(21.1).iter().all(|p| p.roll.is_none()));
    }

    #[test]
    fn removed_nodes_fade_out_then_disappear() {
        let m = Motion::default();
        let mut scene = Scene::new();
        scene.sync(
            vec![node("a", Rect::new(0.0, 0.0, 10.0, 10.0), None)],
            tr(Spring::RESIZE, 0.0, false),
            0.0,
            &m,
        );
        scene.collect(5.0);
        scene.sync(
            vec![node("b", Rect::new(0.0, 0.0, 10.0, 10.0), None)],
            tr(Spring::RESIZE, 0.05, false),
            5.0,
            &m,
        );
        assert_eq!(scene.len(), 2);
        scene.collect(10.0);
        assert_eq!(scene.len(), 1);
        assert!(!scene.is_animating(10.0));
    }

    #[test]
    fn new_nodes_wait_for_delay() {
        let m = Motion::default();
        let mut scene = Scene::new();
        scene.sync(
            vec![node("a", Rect::new(0.0, 0.0, 10.0, 10.0), None)],
            tr(Spring::RESIZE, 0.1, false),
            0.0,
            &m,
        );
        assert!(scene.placed(0.05).is_empty(), "belum muncul selama delay");
        assert!(scene.is_animating(0.05));
        assert_eq!(scene.placed(3.0).len(), 1);
    }

    #[test]
    fn hit_finds_visible_buttons_only() {
        let m = Motion::default();
        let mut scene = Scene::new();
        scene.sync(
            vec![
                node("deco", Rect::new(0.0, 0.0, 100.0, 100.0), None),
                node(
                    "btn",
                    Rect::new(40.0, 40.0, 20.0, 20.0),
                    Some(Action::MediaToggle),
                ),
            ],
            tr(Spring::RESIZE, 0.0, false),
            0.0,
            &m,
        );
        assert_eq!(scene.hit(50.0, 50.0, 0.0), None, "belum terlihat");
        scene.collect(5.0);
        assert_eq!(scene.hit(50.0, 50.0, 5.0).map(|h| h.1), Some(Action::MediaToggle));
        assert_eq!(scene.hit(5.0, 5.0, 5.0), None);
    }
}
