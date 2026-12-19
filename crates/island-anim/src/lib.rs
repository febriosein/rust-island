//! Mesin animasi island: spring analitik bergaya SwiftUI.
//!
//! Crate ini sengaja tidak bergantung pada Windows agar bisa di-unit-test dengan cepat
//! dan dipakai ulang oleh renderer, alat `anim-lab`, maupun test snapshot.

mod animated;
mod spring;

pub use animated::Animated;
pub use spring::Spring;
