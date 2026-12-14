//! VXE design system and GPUI primitives.
//!
//! Step 4a foundation:
//! - [`tokens`] — `tokens.css` parsed into typed values (dark + light);
//! - [`theme`] — theme id paired with its token table;
//! - [`metrics`] — design-pixel → layout scaling per surface;
//! - [`text`] — typography roles, weights and tracked runs.
//!
//! Glass/wallpaper/motion/primitives/icons are implemented in Step 4b.

pub mod glass;
pub mod icons;
pub mod metrics;
pub mod motion;
pub mod primitives;
pub mod text;
pub mod theme;
pub mod tokens;
pub mod veil;
pub mod wallpaper;

pub use metrics::{MAIN_LOGICAL_HEIGHT, MAIN_LOGICAL_WIDTH, MAIN_ZOOM, Metrics, main_outer_size};
pub use text::{TextSpec, TrackedText};
pub use theme::{Theme, ThemeMode, ThemeSource};
pub use tokens::{TokenValue, Tokens};

pub use vxe_core::events::ThemeId;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_smoke() {
        assert_eq!(Theme::dark().tokens.accent(), Tokens::dark().accent());
        assert_eq!(Metrics::main(1.0).zoom, MAIN_ZOOM);
        assert_eq!(TextSpec::body().size, 15.0);
    }
}
