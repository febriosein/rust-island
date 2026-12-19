//! Inti island yang tidak bergantung pada Windows: model aktivitas, penjadwal presentasi,
//! target bentuk, tata letak tampilan (view) dan scene beranimasi.
//!
//! Alur per frame:
//! `aktivitas → scheduler::present → shape::ShapeTarget + view::build → scene::Scene::sync`
//! lalu renderer menggambar `ShapeAnim::geometry` + `Scene::placed`.

pub mod activity;
pub mod alert;
pub mod color;
pub mod format;
pub mod geom;
pub mod i18n;
pub mod media;
pub mod motion;
pub mod scene;
pub mod scheduler;
pub mod shape;
pub mod view;

pub use activity::{ActivityEntry, ActivityKind, Countdown, Priority, Stopwatch};
pub use alert::{Alert, AlertKind, AlertSize, LockKey, PrivacyKind};
pub use geom::{Color, Rect};
pub use media::{Artwork, MediaSnapshot, PlaybackStatus};
pub use motion::Motion;
pub use scene::{Placed, Scene};
pub use scheduler::Presentation;
pub use shape::{ShapeAnim, ShapeGeometry, ShapeTarget};
pub use view::{Action, Content, Glyph, Key, Node, TextStyle, ViewModel};
