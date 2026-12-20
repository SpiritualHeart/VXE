//! Theme selection for the design system.
//!
//! [`Theme`] pairs a [`ThemeId`] from `vxe-core` with the matching static
//! [`Tokens`] table. Theme scheduling (manual / system / schedule) stays in
//! `vxe_core::theme_schedule`; this module only exposes the types and the
//! token pair a render pass needs.

use vxe_core::events::ThemeId;

use crate::tokens::Tokens;

pub use vxe_core::events::ThemeSource;
pub use vxe_core::theme_schedule::ThemeMode;

/// A resolved theme plus its static token table.
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub id: ThemeId,
    pub tokens: &'static Tokens,
}

impl Theme {
    /// Dark theme (the CSS root, default).
    pub fn dark() -> Self {
        Self {
            id: ThemeId::Dark,
            tokens: Tokens::dark(),
        }
    }

    /// Light theme (`.theme-light` overrides over the dark base).
    pub fn light() -> Self {
        Self {
            id: ThemeId::Light,
            tokens: Tokens::light(),
        }
    }

    /// Follow the OS: `system_is_light` is the `AppsUseLightTheme` decision
    /// already made by `vxe_core::theme_schedule::resolve_theme`.
    pub fn auto(system_is_light: bool) -> Self {
        if system_is_light {
            Self::light()
        } else {
            Self::dark()
        }
    }

    /// Pick the theme for an explicit id.
    pub fn from_id(id: ThemeId) -> Self {
        if id.is_light() {
            Self::light()
        } else {
            Self::dark()
        }
    }

    /// Minimal-style theme: same id, flat solid token table.
    pub fn minimal(id: ThemeId) -> Self {
        Self {
            id,
            tokens: Tokens::minimal(id),
        }
    }

    pub fn is_dark(&self) -> bool {
        self.id == ThemeId::Dark
    }

    pub fn is_light(&self) -> bool {
        self.id == ThemeId::Light
    }

    /// The static token table for this theme.
    pub fn tokens(&self) -> &'static Tokens {
        self.tokens
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

impl PartialEq for Theme {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Theme {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_pair_their_token_tables() {
        let dark = Theme::dark();
        assert_eq!(dark.id, ThemeId::Dark);
        assert!(dark.is_dark());
        assert!(!dark.is_light());
        assert!(std::ptr::eq(dark.tokens(), Tokens::dark()));

        let light = Theme::light();
        assert_eq!(light.id, ThemeId::Light);
        assert!(light.is_light());
        assert!(std::ptr::eq(light.tokens(), Tokens::light()));
        assert_ne!(
            dark.tokens().accent(),
            light.tokens().accent(),
            "the two themes must expose different accents"
        );
        assert_eq!(Theme::default(), dark);
    }

    #[test]
    fn auto_follows_the_system_decision() {
        assert_eq!(Theme::auto(true).id, ThemeId::Light);
        assert_eq!(Theme::auto(false).id, ThemeId::Dark);
        assert!(std::ptr::eq(Theme::auto(true).tokens, Tokens::light()));
        assert!(std::ptr::eq(Theme::auto(false).tokens, Tokens::dark()));
    }

    #[test]
    fn from_id_and_equal_identity() {
        assert_eq!(Theme::from_id(ThemeId::Dark), Theme::dark());
        assert_eq!(Theme::from_id(ThemeId::Light), Theme::light());
        assert_ne!(Theme::dark(), Theme::light());
        assert_eq!(Theme::light().tokens().theme(), ThemeId::Light);
        assert_eq!(Theme::dark().tokens().theme(), ThemeId::Dark);
    }

    #[test]
    fn theme_mode_and_source_are_reused_from_core() {
        assert_eq!(ThemeMode::default(), ThemeMode::Manual);
        assert_eq!(ThemeSource::from(ThemeMode::Manual), ThemeSource::Manual);
        assert_eq!(ThemeSource::from(ThemeMode::System), ThemeSource::System);
        assert_eq!(
            ThemeSource::from(ThemeMode::Schedule),
            ThemeSource::Schedule
        );
        assert_eq!(ThemeSource::System.as_str(), "system");
    }
}
