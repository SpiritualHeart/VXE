//! Tray menu view (212 × 170).
//!
//! Glass card over the wallpaper: 34 px header (app icon + VXE + 本地 HID),
//! two 37 px actions (`打开面板` / `立即刷新`), a hairline separator and the
//! red-tinted `退出应用` row. The window itself is the card.

use gpui::prelude::*;
use gpui::{
    Context, Entity, FontWeight, Hsla, ImageSource, IntoElement, ObjectFit, Subscription, Window,
    div, img, px,
};
use vxe_core::surface::SurfaceId;
use vxe_ui::Theme;
use vxe_ui::icons::{LineIconName, line_icon};
use vxe_ui::metrics::Metrics;
use vxe_ui::primitives::PressExt;
use vxe_ui::primitives::{color_mix, window_texture};
use vxe_ui::text::FONT_BODY;

use crate::state::{AppAction, AppState, MainPage};
use crate::views::{AuxiliaryBackdrop, assets, window_motion};

type MenuClick = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static>;

pub const MENU_WIDTH: f32 = 212.0;
pub const MENU_HEIGHT: f32 = 170.0;
pub const MENU_ITEM_H: f32 = 37.0;
pub const MENU_HEAD_H: f32 = 34.0;
pub const MENU_PAD: f32 = 8.0;
pub const MENU_SEP_H: f32 = 1.0;
pub const MENU_SEP_MARGIN: f32 = 4.0;

/// Decide whether a keystroke dismisses the tray menu.
///
/// The tray menu closes on Escape; GPUI reports that key as `"escape"`.
pub fn menu_close_key(key: &str) -> bool {
    key.eq_ignore_ascii_case("escape")
}

pub struct MenuView {
    state: Entity<AppState>,
    _state_observation: Subscription,
    _activation_observation: Subscription,
    backdrop: AuxiliaryBackdrop,
}

impl MenuView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let observation = cx.observe(&state, |_view, _state, cx| cx.notify());
        // The menu is a popup with `FocusPolicy::Always`, so it becomes the
        // active OS window. Deactivation means the user clicked elsewhere:
        // dismiss the menu instead of leaving it floating on the desktop.
        let activation = cx.observe_window_activation(window, |view, window, _cx| {
            if !window.is_window_active() {
                view.hide();
            }
        });
        Self {
            state,
            _state_observation: observation,
            _activation_observation: activation,
            backdrop: AuxiliaryBackdrop::default(),
        }
    }

    /// Dismiss the tray menu without touching app state.
    fn hide(&self) {
        crate::state::send_global_action(AppAction::Hide(SurfaceId::Menu));
    }
}

impl Render for MenuView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.state.read(cx);
        let theme = Theme::from_id(app.theme);
        let texture = self.backdrop.texture(theme, window, app);
        let viewport = window.viewport_size();
        let window_size = (f32::from(viewport.width), f32::from(viewport.height));
        let tokens = theme.tokens;
        let motion = window_motion::frame(self.state.read(cx), SurfaceId::Menu);
        let metrics = window_motion::metrics(
            Metrics {
                zoom: 1.0,
                reduced_motion: false,
            },
            &motion,
        );
        let ink: Hsla = tokens.ink().into();
        let ink3: Hsla = tokens.ink3().into();
        let hover_bg: Hsla = tokens.color("surface-hover").into();
        let low: Hsla = tokens.color("low").into();
        let card: Hsla = tokens.color("card").into();
        let quit_hover_bg = color_mix(low, card, 0.12);
        let quit_color: Hsla = tokens.color("ink-low").into();
        let icon = assets::app_icon_at(theme.id, false, metrics.s(24.0), window.scale_factor());
        let state_open = self.state.clone();
        let state_refresh = self.state.clone();
        let state_quit = self.state.clone();

        let item = |id: &'static str,
                    glyph: LineIconName,
                    label: &'static str,
                    color: Hsla,
                    hover_bg: Hsla,
                    hover_color: Hsla,
                    on_click: MenuClick| {
            div()
                .id(id)
                .h(px(metrics.s(MENU_ITEM_H)))
                .px(px(metrics.s(10.0)))
                .rounded(px(metrics.s(12.0)))
                .flex()
                .items_center()
                .gap(px(metrics.s(10.0)))
                .cursor_pointer()
                .text_color(color)
                .hover(move |style| style.bg(hover_bg).text_color(hover_color))
                .on_click(on_click)
                .child(line_icon(glyph, metrics.s(17.0), color))
                .child(
                    div()
                        .font_family(FONT_BODY)
                        .text_size(px(metrics.s(14.0)))
                        .font_weight(FontWeight::BOLD)
                        .child(label),
                )
                .press_feedback()
        };

        let body = div()
            .relative()
            .size_full()
            .p(px(metrics.s(MENU_PAD)))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .h(px(metrics.s(MENU_HEAD_H)))
                    .px(px(metrics.s(6.0)))
                    .flex()
                    .items_center()
                    .gap(px(metrics.s(9.0)))
                    .when_some(icon, |el, image| {
                        el.child(
                            div()
                                .flex_none()
                                .w(px(metrics.s(24.0)))
                                .h(px(metrics.s(24.0)))
                                .child(
                                    img(ImageSource::Render(image))
                                        .size_full()
                                        .object_fit(ObjectFit::Contain),
                                ),
                        )
                    })
                    .child(
                        div()
                            .font_family(FONT_BODY)
                            .text_size(px(metrics.s(13.0)))
                            .font_weight(FontWeight::BOLD)
                            .text_color(ink)
                            .child("VXE"),
                    )
                    .child(
                        div()
                            .ml_auto()
                            .font_family(FONT_BODY)
                            .text_size(px(metrics.s(11.5)))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(ink3)
                            .child("本地 HID"),
                    ),
            )
            .child(item(
                "menu-overview",
                LineIconName::Gauge,
                "打开面板",
                ink,
                hover_bg,
                ink,
                Box::new(move |_, _, cx| {
                    let app = state_open.read(cx);
                    app.send_action(AppAction::Hide(SurfaceId::Menu));
                    app.send_action(AppAction::OpenMain(Some(MainPage::Summary)));
                }),
            ))
            .child(item(
                "menu-refresh",
                LineIconName::Refresh,
                "立即刷新",
                ink,
                hover_bg,
                ink,
                Box::new(move |_, _, cx| {
                    let app = state_refresh.read(cx);
                    app.send_action(AppAction::RefreshNow);
                    app.send_action(AppAction::Hide(SurfaceId::Menu));
                }),
            ))
            .child(
                div()
                    .flex_none()
                    .h(px(metrics.s(MENU_SEP_H)))
                    .mx(px(metrics.s(6.0)))
                    .my(px(metrics.s(MENU_SEP_MARGIN)))
                    .bg(tokens.color("surface-stroke")),
            )
            .child(item(
                "menu-quit",
                LineIconName::Power,
                "退出应用",
                ink,
                quit_hover_bg,
                quit_color,
                Box::new(move |_, _, cx| {
                    state_quit.read(cx).send_action(AppAction::Quit);
                }),
            ));

        let root = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .rounded(px(metrics.s(16.0)))
            .when(tokens.theme().is_light(), |el| {
                el.border_1().border_color(tokens.color("card-line"))
            })
            .font_family(FONT_BODY)
            .when(tokens.theme().is_light(), |el| el.bg(tokens.color("bg")))
            .child(window_texture(texture, window_size, 16.0, metrics));
        // Key events fall back to the root dispatch node when nothing inside
        // the menu is focused, so the Escape listener belongs here.
        let escape_entity = cx.entity();
        window_motion::wrap(root.child(body), &motion, metrics).on_key_down(move |event, _, cx| {
            if menu_close_key(&event.keystroke.key) {
                cx.stop_propagation();
                escape_entity.update(cx, |view, _| view.hide());
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vxe_core::events::ThemeId;

    #[test]
    fn menu_geometry_matches_vue() {
        assert_eq!(MENU_WIDTH, 212.0);
        assert_eq!(MENU_HEIGHT, 170.0);
        assert_eq!(MENU_ITEM_H, 37.0);
        assert_eq!(MENU_HEAD_H, 34.0);
    }

    #[test]
    fn sections_fill_the_menu_height() {
        // 8 + 34 + 3×37 + (1 + 2×4) + 8 = 170
        let total =
            MENU_PAD * 2.0 + MENU_HEAD_H + MENU_ITEM_H * 3.0 + MENU_SEP_H + MENU_SEP_MARGIN * 2.0;
        assert!((total - MENU_HEIGHT).abs() < 0.01);
    }

    #[test]
    fn theme_id_drives_tokens() {
        let light = Theme::from_id(ThemeId::Light);
        let dark = Theme::from_id(ThemeId::Dark);
        assert_ne!(light.tokens.ink(), dark.tokens.ink());
    }

    #[test]
    fn menu_close_key_only_matches_escape() {
        // Only Escape dismisses the tray menu; other keys must not.
        let cases = [
            ("escape", true),
            ("Escape", true),
            ("ESCAPE", true),
            ("enter", false),
            ("up", false),
            ("", false),
        ];
        for (key, expected) in cases {
            assert_eq!(menu_close_key(key), expected, "key={key:?}");
        }
    }
}
