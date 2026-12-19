//! Scene: node tampilan yang dianimasikan.
//!
//! - Key sama di layout lama & baru → frame bergerak dengan spring (matched geometry).
//! - Key baru → muncul (presence 0 → 1; renderer menerjemahkan menjadi fade + blur + skala).
//! - Key hilang → keluar dengan cepat, lalu dibuang.

use island_anim::{Animated, Spring};

use crate::view::{Action, Key, Node};
use crate::{Motion, Rect};

/// Isi muncul: buram → tajam ±0,15 dtk (iPhone).
const APPEAR: Spring = Spring::new(0.30, 1.0);
const LEAVE: Spring = Spring::new(0.16, 1.0);

struct SceneNode {
    node: Node,
    x: Animated,
    y: Animated,
    w: Animated,
    h: Animated,
    presence: Animated,
    leaving: bool,
}

impl SceneNode {
    fn new(node: Node, now: f64, delay: f64, motion: &Motion) -> Self {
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

    fn animating(&self, now: f64) -> bool {
        [&self.x, &self.y, &self.w, &self.h, &self.presence]
            .iter()
            .any(|a| a.is_animating(now))
    }
}

/// Node yang siap digambar.
pub struct Placed<'a> {
    pub node: &'a Node,
    pub frame: Rect,
    /// 0..1: 1 = tampil penuh; < 1 = sedang muncul/keluar.
    pub presence: f32,
}

#[derive(Default)]
pub struct Scene {
    nodes: Vec<SceneNode>,
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }

    /// Samakan scene dengan layout baru.
    /// `morph`: spring untuk node yang berpindah; `appear_delay`: jeda sebelum node baru muncul.
    /// `replace`: semua isi lama keluar dan isi baru muncul dari awal walau key-nya sama (dipakai
    /// saat island berganti aktivitas, seperti iPhone).
    pub fn sync(
        &mut self,
        layout: Vec<Node>,
        morph: Spring,
        appear_delay: f64,
        replace: bool,
        now: f64,
        motion: &Motion,
    ) {
        let mut old = std::mem::take(&mut self.nodes);
        if replace {
            for s in &mut old {
                if !s.leaving {
                    s.leaving = true;
                    s.presence.animate_to(0.0, motion.spring(LEAVE), now);
                }
            }
            old.extend(
                layout
                    .into_iter()
                    .map(|n| SceneNode::new(n, now, appear_delay, motion)),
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
                    s.retarget(node.frame, morph, now);
                    if s.leaving {
                        s.leaving = false;
                        s.presence.animate_to(1.0, motion.spring(APPEAR), now);
                    }
                    s.node = node;
                    kept.push(s);
                }
                None => kept.push(SceneNode::new(node, now, appear_delay, motion)),
            }
        }
        // Node yang keluar digambar di belakang node aktif.
        for s in &mut old {
            if !s.leaving {
                s.leaving = true;
                s.presence.animate_to(0.0, motion.spring(LEAVE), now);
            }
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

    pub fn placed(&self, now: f64) -> Vec<Placed<'_>> {
        self.nodes
            .iter()
            .map(|s| Placed {
                node: &s.node,
                frame: s.frame(now),
                presence: s.presence.value(now).clamp(0.0, 1.0),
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
            Spring::EXPAND,
            0.0,
            false,
            0.0,
            &m,
        );
        scene.collect(5.0);
        scene.sync(
            vec![node("art", Rect::new(40.0, 30.0, 56.0, 56.0), None)],
            Spring::EXPAND,
            0.0,
            false,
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
        scene.sync(vec![node("ring", old, None)], Spring::RESIZE, 0.0, false, 0.0, &m);
        scene.collect(5.0);
        // Ganti aktivitas: isi lama keluar, isi baru (key sama) menunggu 0,5 dtk.
        scene.sync(vec![node("ring", new, None)], Spring::RESIZE, 0.5, true, 5.0, &m);
        // Sinkronisasi biasa berikutnya (mis. angka berubah) tidak boleh menghidupkan node lama.
        scene.sync(
            vec![node("ring", new, None)],
            Spring::RESIZE,
            0.0,
            false,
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
    fn removed_nodes_fade_out_then_disappear() {
        let m = Motion::default();
        let mut scene = Scene::new();
        scene.sync(
            vec![node("a", Rect::new(0.0, 0.0, 10.0, 10.0), None)],
            Spring::RESIZE,
            0.0,
            false,
            0.0,
            &m,
        );
        scene.collect(5.0);
        scene.sync(
            vec![node("b", Rect::new(0.0, 0.0, 10.0, 10.0), None)],
            Spring::RESIZE,
            0.05,
            false,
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
            Spring::RESIZE,
            0.1,
            false,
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
            Spring::RESIZE,
            0.0,
            false,
            0.0,
            &m,
        );
        assert_eq!(scene.hit(50.0, 50.0, 0.0), None, "belum terlihat");
        scene.collect(5.0);
        assert_eq!(scene.hit(50.0, 50.0, 5.0).map(|h| h.1), Some(Action::MediaToggle));
        assert_eq!(scene.hit(5.0, 5.0, 5.0), None);
    }
}
