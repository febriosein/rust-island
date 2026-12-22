//! Memutuskan apa yang tampil: idle, satu aktivitas, split (2 aktivitas), atau expanded.

use crate::{ActivityEntry, ActivityKind, AlertSize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Presentation {
    Hidden,
    Idle,
    Compact(ActivityKind),
    Split {
        primary: ActivityKind,
        secondary: ActivityKind,
    },
    Expanded(ActivityKind),
    /// HUD sistem sementara (volume, baterai, jaringan, …).
    Alert(AlertSize),
}

impl Presentation {
    /// Aktivitas ini terlihat, sebagai pil, lingkaran, atau kartu.
    pub fn shows(self, kind: ActivityKind) -> bool {
        match self {
            Self::Compact(k) | Self::Expanded(k) => k == kind,
            Self::Split { primary, secondary } => primary == kind || secondary == kind,
            Self::Hidden | Self::Idle | Self::Alert(_) => false,
        }
    }
}

/// Urutan tampil: prioritas tertinggi dulu; jika sama, yang lebih dulu mulai tetap primer
/// (agar island tidak "melompat" saat aktivitas baru datang).
pub fn ordered(activities: &[ActivityEntry]) -> Vec<ActivityEntry> {
    let mut list = activities.to_vec();
    list.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.since.total_cmp(&b.since)));
    list
}

pub fn present(
    activities: &[ActivityEntry],
    expanded: Option<ActivityKind>,
    hidden: bool,
    alert: Option<AlertSize>,
) -> Presentation {
    if hidden {
        return Presentation::Hidden;
    }
    // Pengguna sedang berinteraksi (expanded) → alert tidak menyela.
    if let Some(kind) = expanded
        && activities.iter().any(|a| a.kind == kind)
    {
        return Presentation::Expanded(kind);
    }
    if let Some(size) = alert {
        return Presentation::Alert(size);
    }
    let list = ordered(activities);
    match list.as_slice() {
        [] => Presentation::Idle,
        [only] => Presentation::Compact(only.kind),
        [primary, secondary, ..] => Presentation::Split {
            primary: primary.kind,
            secondary: secondary.kind,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Priority;

    fn entry(kind: ActivityKind, priority: Priority, since: f64) -> ActivityEntry {
        ActivityEntry {
            kind,
            priority,
            since,
        }
    }

    #[test]
    fn idle_compact_split() {
        assert_eq!(present(&[], None, false, None), Presentation::Idle);
        let media = entry(ActivityKind::Media, Priority::Normal, 1.0);
        let sw = entry(ActivityKind::Stopwatch, Priority::Normal, 2.0);
        assert_eq!(
            present(&[media], None, false, None),
            Presentation::Compact(ActivityKind::Media)
        );
        assert_eq!(
            present(&[sw, media], None, false, None),
            Presentation::Split {
                primary: ActivityKind::Media,
                secondary: ActivityKind::Stopwatch
            }
        );
    }

    #[test]
    fn higher_priority_wins_primary() {
        let media = entry(ActivityKind::Media, Priority::Normal, 1.0);
        let sw = entry(ActivityKind::Stopwatch, Priority::High, 5.0);
        assert_eq!(
            present(&[media, sw], None, false, None),
            Presentation::Split {
                primary: ActivityKind::Stopwatch,
                secondary: ActivityKind::Media
            }
        );
    }

    #[test]
    fn expanded_requires_existing_activity() {
        let media = entry(ActivityKind::Media, Priority::Normal, 1.0);
        assert_eq!(
            present(&[media], Some(ActivityKind::Media), false, None),
            Presentation::Expanded(ActivityKind::Media)
        );
        assert_eq!(
            present(&[media], Some(ActivityKind::Stopwatch), false, None),
            Presentation::Compact(ActivityKind::Media)
        );
    }

    #[test]
    fn hidden_overrides_everything() {
        let media = entry(ActivityKind::Media, Priority::Critical, 1.0);
        assert_eq!(
            present(&[media], Some(ActivityKind::Media), true, None),
            Presentation::Hidden
        );
    }
}

#[cfg(test)]
mod alert_tests {
    use super::*;
    use crate::Priority;

    #[test]
    fn alert_shows_over_compact_but_not_over_expanded_or_hidden() {
        let media = ActivityEntry {
            kind: ActivityKind::Media,
            priority: Priority::Normal,
            since: 0.0,
        };
        let a = Some(AlertSize::Large);
        assert_eq!(
            present(&[media], None, false, a),
            Presentation::Alert(AlertSize::Large)
        );
        assert_eq!(
            present(&[], None, false, a),
            Presentation::Alert(AlertSize::Large)
        );
        assert_eq!(
            present(&[media], Some(ActivityKind::Media), false, a),
            Presentation::Expanded(ActivityKind::Media)
        );
        assert_eq!(present(&[media], None, true, a), Presentation::Hidden);
    }
}

#[cfg(test)]
mod queue_tests {
    use super::*;
    use crate::Priority;

    fn e(kind: ActivityKind, priority: Priority, since: f64) -> ActivityEntry {
        ActivityEntry {
            kind,
            priority,
            since,
        }
    }

    #[test]
    fn third_activity_waits_in_queue() {
        let media = e(ActivityKind::Media, Priority::Normal, 1.0);
        let sw = e(ActivityKind::Stopwatch, Priority::Normal, 2.0);
        let timer = e(ActivityKind::Timer, Priority::Normal, 3.0);
        assert_eq!(
            present(&[timer, sw, media], None, false, None),
            Presentation::Split {
                primary: ActivityKind::Media,
                secondary: ActivityKind::Stopwatch
            }
        );
        // Media selesai → timer yang mengantre naik.
        assert_eq!(
            present(&[timer, sw], None, false, None),
            Presentation::Split {
                primary: ActivityKind::Stopwatch,
                secondary: ActivityKind::Timer
            }
        );
    }

    #[test]
    fn critical_activity_jumps_the_queue() {
        let media = e(ActivityKind::Media, Priority::Normal, 1.0);
        let sw = e(ActivityKind::Stopwatch, Priority::Normal, 2.0);
        let ringing = e(ActivityKind::Timer, Priority::Critical, 3.0);
        assert_eq!(
            present(&[media, sw, ringing], None, false, None),
            Presentation::Split {
                primary: ActivityKind::Timer,
                secondary: ActivityKind::Media
            }
        );
    }
}
