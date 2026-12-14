//! Compact preview and hover cards for the VXE app (Step 6A).
//!
//! Window flags, sizing and placement are handled by `shell.rs`; this view only
//! renders the card content for the physical preview window.
//!
//! Both cards follow the original v3.3.0 design exactly:
//! - preview: `PopupHeader` / `PopupRow` / `PopupFooter`
//!   (49.5 header, 102 hero with an 81.75 ring, 25.5 section, 54 px rows with
//!   6 px gaps, optional "more" line, 33 px footer, 12 px bottom padding);
//! - hover: `TipRow` (8.5 arrow, 32.3 header,
//!   42.5 rows, 3.825 bar).

use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    Context, Entity, FontWeight, Hsla, IntoElement, SharedString, Subscription, Window, div, px,
    svg,
};
use image::RgbaImage;
use serde_json::{Map, Value};
use vxe_core::battery::{BatteryState, DeviceStatus};
use vxe_core::events::ThemeId;
use vxe_core::surface::SurfaceId;
use vxe_core::ui_logic as logic;
use vxe_core::ui_logic::metrics::TOOLTIP_WIDTH;
use vxe_ui::glass;
use vxe_ui::icons::{LineIconName, line_icon};
use vxe_ui::metrics::Metrics;
use vxe_ui::primitives::PressExt;
use vxe_ui::primitives::{
    ControlStyle, OrbTone, PillButtonVariant, RingGaugeSpec, battery_orb, color_mix,
    icon_button_with_glyph, ring_gauge, window_texture,
};
use vxe_ui::text::{FONT_BODY, FONT_NUM, TextSpec};
use vxe_ui::{Theme, Tokens};

use crate::shell::shared_wallpaper;
use crate::state::{AppAction, AppState, MainPage};
use crate::views::main::gradient_bg;
use crate::views::window_motion;

pub const POPUP_MAX_ROWS: usize = 3;
pub const TOOLTIP_MAX_ROWS: usize = 6;

const POPUP_RADIUS: f32 = 20.0;
const POPUP_PAD_X: f32 = 18.0;
const POPUP_HEADER_H: f32 = 49.5;
const POPUP_HERO_H: f32 = 102.0;
const POPUP_SECTION_H: f32 = 25.5;
const POPUP_ROW_H: f32 = 54.0;
const POPUP_ROW_GAP: f32 = 6.0;
const POPUP_EMPTY_H: f32 = 72.0;
const POPUP_MORE_H: f32 = 15.0;
const POPUP_FOOTER_H: f32 = 33.0;
const POPUP_FOOTER_GAP: f32 = 7.5;
const POPUP_BOTTOM: f32 = 12.0;

const TOOLTIP_ARROW_H: f32 = 8.5;
const TOOLTIP_TOP: f32 = 6.8;
const TOOLTIP_PAD: f32 = 17.0;
const TOOLTIP_BOTTOM: f32 = 3.4;
const TOOLTIP_HEADER_H: f32 = 32.3;
const TOOLTIP_ROW_H: f32 = 42.5;
const TOOLTIP_CARD_RADIUS: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelMode {
    Preview,
    Hover,
}

/// Settings the two cards read from the store.
#[derive(Clone)]
struct PanelSettings {
    display: logic::DeviceDisplay,
    band_colors: logic::BandColors,
    good: i32,
    warn: i32,
    last_refresh: Option<String>,
}

impl PanelSettings {
    fn from_state(app: &AppState, key: &str) -> Self {
        let display = app
            .store
            .get(key)
            .and_then(Value::as_str)
            .and_then(logic::DeviceDisplay::from_str)
            .unwrap_or_default();
        let band_colors = band_colors_from(app.store.get("band_colors").and_then(Value::as_object));
        Self {
            display,
            band_colors,
            good: app.store.good_level(),
            warn: app.store.warn_level(),
            last_refresh: app.last_refresh.clone(),
        }
    }
}

pub struct PanelView {
    state: Entity<AppState>,
    mode: PanelMode,
    rows: usize,
    texture: Option<Arc<gpui::RenderImage>>,
    baked_theme: Option<ThemeId>,
    baked_size: (u32, u32),
    baked_scale: f32,
    background_revision: Option<u64>,
    anim_ticker: bool,
    anim_spin: bool,
    anim_orbs: bool,
    _state_observation: Subscription,
}

impl PanelView {
    pub fn new(
        state: Entity<AppState>,
        mode: PanelMode,
        rows: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observation = cx.observe(&state, |_view, _state, cx| cx.notify());
        Self {
            state,
            mode,
            rows: clamp_rows(mode, rows),
            texture: None,
            baked_theme: None,
            baked_size: (0, 0),
            baked_scale: 0.0,
            background_revision: None,
            anim_ticker: false,
            anim_spin: false,
            anim_orbs: false,
            _state_observation: observation,
        }
    }

    pub fn mode(&self) -> PanelMode {
        self.mode
    }

    pub fn set_mode(
        &mut self,
        mode: PanelMode,
        rows: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mode = mode;
        self.rows = clamp_rows(mode, rows);
        // Keep the old image until render replaces and retires it.
        self.baked_theme = None;
        cx.notify();
    }

    /// Whether the view needs 60 fps frames (orb ripples / header spin).
    fn anim_wanted(&self) -> bool {
        self.anim_orbs || self.anim_spin
    }

    fn ensure_textures(&mut self, theme: Theme, window: &mut Window, zoom: f32, cx: &gpui::App) {
        let app = self.state.read(cx);
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width).max(1.0);
        let height = f32::from(viewport.height).max(1.0);
        let scale = window.scale_factor();
        let physical_w = (width * scale).round().max(1.0) as u32;
        let card_height = match self.mode {
            PanelMode::Preview => height,
            PanelMode::Hover => (height - TOOLTIP_TOP * zoom).max(1.0),
        };
        let physical_h = (card_height * scale).round().max(1.0) as u32;
        if self.texture.is_some()
            && self.baked_theme == Some(theme.id)
            && self.baked_size == (physical_w, physical_h)
            && self.baked_scale == scale
            && self.background_revision == Some(app.background_revision)
        {
            return;
        }
        let saved = app.load_saved_background();
        let (custom, params) = app.centered_background_layer(saved.as_deref(), theme.is_dark());
        let builtin = custom.is_none().then(shared_wallpaper).flatten();
        let fallback;
        let source = if let Some(source) = custom.or(builtin.as_deref()) {
            source
        } else {
            fallback = fallback_wallpaper(theme);
            &fallback
        };
        let texture = glass::bake_window(source, &theme, physical_w, physical_h, scale, params);
        self.background_revision = Some(app.background_revision);
        if let Some(old) = self.texture.replace(texture) {
            crate::views::retire_glass_images(window, [old]);
        }
        self.baked_theme = Some(theme.id);
        self.baked_size = (physical_w, physical_h);
        self.baked_scale = scale;
    }
}

impl Render for PanelView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, settings, statuses, refresh_started, base_metrics) = {
            let app = self.state.read(cx);
            let key = match self.mode {
                PanelMode::Preview => "display_popup",
                PanelMode::Hover => "display_tip",
            };
            (
                Theme::from_id(app.theme),
                PanelSettings::from_state(app, key),
                app.statuses.clone(),
                app.refresh_started,
                match self.mode {
                    PanelMode::Preview => {
                        Metrics::surface(SurfaceId::Popup, app.store.popup_scale() as f32)
                    }
                    PanelMode::Hover => {
                        Metrics::surface(SurfaceId::Tooltip, app.store.tip_scale() as f32)
                    }
                },
            )
        };
        self.ensure_textures(theme, window, base_metrics.zoom, cx);
        let viewport = window.viewport_size();
        let window_size = (f32::from(viewport.width), f32::from(viewport.height));
        let tokens = theme.tokens;
        let spin_ms = refresh_started.map(|start| start.elapsed().as_secs_f32() * 1000.0);
        let spin_active = spin_ms.is_some_and(|ms| ms < 1330.0);
        let spin_deg = spin_ms
            .map(vxe_ui::motion::refresh_spin_rotation)
            .unwrap_or(0.0);
        self.anim_orbs = self.mode == PanelMode::Preview;
        self.anim_spin = spin_active;
        if !self.anim_ticker {
            self.anim_ticker = true;
            cx.spawn_in(window, async move |weak, cx| {
                loop {
                    let Some(entity) = weak.upgrade() else {
                        break;
                    };
                    let visible = cx.update(|window, _| window.is_visible()).unwrap_or(false);
                    let wanted = cx
                        .update(|_, app| entity.read(app).anim_wanted())
                        .unwrap_or(false);
                    if visible && wanted {
                        cx.update(|_, app| {
                            entity.update(app, |_, cx| cx.notify());
                        })
                        .ok();
                        cx.background_executor()
                            .timer(Duration::from_millis(16))
                            .await;
                    } else {
                        cx.background_executor()
                            .timer(Duration::from_millis(150))
                            .await;
                    }
                }
            })
            .detach();
        }

        let surface = match self.mode {
            PanelMode::Preview => SurfaceId::Popup,
            PanelMode::Hover => SurfaceId::Tooltip,
        };
        let motion = window_motion::frame(self.state.read(cx), surface);
        let metrics = window_motion::metrics(base_metrics, &motion);
        let style = ControlStyle::new(theme, metrics);
        let texture = self.texture.clone();

        window_motion::wrap(
            match self.mode {
                PanelMode::Preview => preview_root(
                    texture,
                    preview_card(
                        &statuses,
                        theme,
                        tokens,
                        metrics,
                        style,
                        &settings,
                        &self.state,
                        spin_active,
                        spin_deg,
                    )
                    .into_any_element(),
                    tokens,
                    metrics,
                    window_size,
                )
                .into_any_element(),
                PanelMode::Hover => hover_root(
                    texture,
                    hover_card(&statuses, tokens, metrics, &settings).into_any_element(),
                    tokens,
                    metrics,
                    window_size,
                )
                .into_any_element(),
            },
            &motion,
            metrics,
        )
    }
}

fn preview_root(
    texture: Option<std::sync::Arc<gpui::RenderImage>>,
    content: gpui::AnyElement,
    tokens: &'static Tokens,
    metrics: Metrics,
    window_size: (f32, f32),
) -> impl IntoElement {
    let mut root = div()
        .relative()
        .size_full()
        .overflow_hidden()
        .rounded(px(metrics.s(POPUP_RADIUS)))
        .when(tokens.theme().is_light(), |el| {
            el.border_1().border_color(tokens.color("card-line"))
        })
        .font_family(FONT_BODY)
        .when(texture.is_none() || tokens.theme().is_light(), |el| {
            el.bg(tokens.color("bg"))
        });
    if let Some(texture) = texture {
        root = root.child(window_texture(texture, window_size, POPUP_RADIUS, metrics));
    }
    root.child(div().relative().size_full().child(content))
}

fn hover_root(
    texture: Option<std::sync::Arc<gpui::RenderImage>>,
    content: gpui::AnyElement,
    tokens: &'static Tokens,
    metrics: Metrics,
    window_size: (f32, f32),
) -> impl IntoElement {
    let card_line = tokens.color("card-line");
    let card = tokens.color("card");
    let arrow = arrow_svg(card_line, card);
    let mut card_body = div()
        .relative()
        .w_full()
        .h_full()
        .overflow_hidden()
        .rounded(px(metrics.s(TOOLTIP_CARD_RADIUS)))
        .when(tokens.theme().is_light(), |el| {
            el.border_1().border_color(card_line)
        })
        .when(texture.is_none() || tokens.theme().is_light(), |el| {
            el.bg(tokens.color("bg"))
        });
    if let Some(texture) = texture {
        let card_size = (
            window_size.0,
            (window_size.1 - metrics.s(TOOLTIP_TOP)).max(1.0),
        );
        card_body = card_body.child(window_texture(
            texture,
            card_size,
            TOOLTIP_CARD_RADIUS,
            metrics,
        ));
    }
    div()
        .relative()
        .size_full()
        .font_family(FONT_BODY)
        .child(
            svg()
                .data(arrow.as_bytes())
                .absolute()
                .left(px(metrics.s(TOOLTIP_WIDTH as f32 / 2.0 - 7.0)))
                .top(px(metrics.s(TOOLTIP_TOP - 7.0)))
                .size(px(metrics.s(14.0))),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(metrics.s(TOOLTIP_TOP)))
                .bottom_0()
                .child(card_body),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .pt(px(metrics.s(TOOLTIP_TOP)))
                .child(content),
        )
}

fn arrow_svg(card_line: gpui::Rgba, card: gpui::Rgba) -> String {
    let color = |c: gpui::Rgba| {
        format!(
            "rgba({},{},{},{})",
            (c.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (c.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (c.b.clamp(0.0, 1.0) * 255.0).round() as u8,
            c.a.clamp(0.0, 1.0)
        )
    };
    format!(
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14">"#,
            r##"<polygon points="7,0 14,7 7,14 0,7" fill="{}"/>"##,
            r##"<polygon points="7,1.4 12.6,7 7,12.6 1.4,7" fill="{}"/>"##,
            r#"</svg>"#
        ),
        color(card_line),
        color(card)
    )
}

#[allow(clippy::too_many_arguments)]
fn preview_card(
    statuses: &[DeviceStatus],
    theme: Theme,
    tokens: &'static Tokens,
    metrics: Metrics,
    style: ControlStyle,
    settings: &PanelSettings,
    state: &Entity<AppState>,
    spin_active: bool,
    spin_deg: f32,
) -> impl IntoElement {
    let shown = popup_statuses(statuses, settings.display);
    let visible: Vec<&DeviceStatus> = shown.iter().take(POPUP_MAX_ROWS).collect();
    let more = shown.len().saturating_sub(visible.len());
    let summary = summary_figures(statuses);
    let ink: Hsla = tokens.ink().into();
    let ink2: Hsla = tokens.ink2().into();
    let ink3: Hsla = tokens.ink3().into();
    let accent: Hsla = tokens.accent().into();

    let hero_color: Hsla = if summary.total == 0 {
        tokens.color("faint").into()
    } else {
        band_token(
            tokens,
            logic::band_of(
                Some(summary.avg as f64),
                good_f64(settings),
                warn_f64(settings),
            ),
        )
        .into()
    };
    let tone = if summary.total == 0 {
        OrbTone::None
    } else {
        match logic::band_of(
            Some(summary.avg as f64),
            good_f64(settings),
            warn_f64(settings),
        ) {
            logic::BatteryBand::Good => OrbTone::Good,
            logic::BatteryBand::Mid => OrbTone::Mid,
            logic::BatteryBand::Low => OrbTone::Low,
        }
    };
    let online_dot: Hsla = if summary.online > 0 {
        tokens.color("good").into()
    } else {
        tokens.color("gray").into()
    };
    let min_dot: Hsla = match summary.min {
        Some(min) => band_token(
            tokens,
            logic::band_of(Some(min), good_f64(settings), warn_f64(settings)),
        )
        .into(),
        None => tokens.color("gray").into(),
    };
    let track: Hsla = tokens.color("track").into();
    let state_add = state.clone();

    let rows: Vec<gpui::AnyElement> = visible
        .iter()
        .map(|status| preview_row(status, theme, tokens, metrics, settings).into_any_element())
        .collect();

    let mut rows_body = div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(metrics.s(POPUP_ROW_GAP)))
        .children(rows);
    if visible.is_empty() {
        rows_body = rows_body.child(
            div()
                .id("panel-empty")
                .h(px(metrics.s(POPUP_EMPTY_H)))
                .px(px(metrics.s(13.5)))
                .rounded(px(metrics.s(14.0)))
                .border_1()
                .border_color(tokens.color("card-line"))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(metrics.s(7.5)))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    let app = state_add.read(cx);
                    app.send_action(AppAction::Hide(SurfaceId::Popup));
                    app.send_action(AppAction::OpenAdd);
                })
                .child(txt(
                    "还没有添加设备",
                    TextSpec::new(FONT_BODY, 11.25, FontWeight::BOLD).scaled(metrics),
                    ink,
                ))
                .child(txt(
                    "点下面的「添加设备」开始",
                    TextSpec::new(FONT_BODY, 9.75, FontWeight::NORMAL).scaled(metrics),
                    ink3,
                ))
                .press_feedback(),
        );
    }

    let more_row = (more > 0).then(|| {
        let state_more = state.clone();
        div()
            .id("panel-more")
            .flex_none()
            .w_full()
            .h(px(metrics.s(POPUP_MORE_H)))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                let app = state_more.read(cx);
                app.send_action(AppAction::Hide(SurfaceId::Popup));
                app.send_action(AppAction::OpenMain(Some(MainPage::Summary)));
            })
            .child(txt(
                format!("还有 {more} 台设备 · 打开面板查看"),
                TextSpec::new(FONT_BODY, 9.75, FontWeight::NORMAL).scaled(metrics),
                ink3,
            ))
            .press_feedback()
    });

    let state_add_footer = state.clone();
    let state_open_footer = state.clone();

    div()
        .size_full()
        .flex()
        .flex_col()
        .pb(px(metrics.s(POPUP_BOTTOM)))
        // Header: 49.5 with a 13.5 title, 9.75 meta and two 33 px ghost buttons.
        .child(
            div()
                .relative()
                .flex_none()
                .h(px(metrics.s(POPUP_HEADER_H)))
                .mx(px(metrics.s(POPUP_PAD_X)))
                .child(
                    div()
                        .absolute()
                        .top(px(metrics.s(12.0)))
                        .left_0()
                        .child(txt(
                            "VXE",
                            TextSpec::new(FONT_BODY, 13.5, FontWeight::BOLD).scaled(metrics),
                            ink,
                        ))
                        .child(div().mt(px(metrics.s(6.0))).child(txt(
                            "无线设备概览",
                            TextSpec::new(FONT_BODY, 9.75, FontWeight::NORMAL).scaled(metrics),
                            ink3,
                        ))),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(metrics.s(8.25)))
                        .right_0()
                        .flex()
                        .items_center()
                        .gap(px(metrics.s(3.0)))
                        .child(icon_button_with_glyph(
                            "panel-refresh",
                            33,
                            PillButtonVariant::Soft,
                            false,
                            move |color| {
                                let data = vxe_ui::icons::refresh_svg(
                                    metrics.s(9.75),
                                    spin_active,
                                    spin_deg,
                                );
                                svg()
                                    .data(data.as_bytes())
                                    .size(px(metrics.s(9.75)))
                                    .text_color(color)
                                    .into_any_element()
                            },
                            |_, _, _| crate::state::send_global_action(AppAction::RefreshNow),
                            style,
                        ))
                        .child(icon_button_with_glyph(
                            "panel-close",
                            33,
                            PillButtonVariant::Soft,
                            false,
                            move |color| {
                                line_icon(LineIconName::Close, metrics.s(9.0), color)
                                    .into_any_element()
                            },
                            |_, _, _| {
                                crate::state::send_global_action(AppAction::Hide(SurfaceId::Popup))
                            },
                            style,
                        )),
                ),
        )
        // Hero: 102 px, ring at (13.5, 19.5), readout at x 110.25, stats at 217.5.
        .child(
            div()
                .relative()
                .flex_none()
                .h(px(metrics.s(POPUP_HERO_H)))
                .mx(px(metrics.s(POPUP_PAD_X)))
                .child(
                    div()
                        .absolute()
                        .top(px(metrics.s(19.5)))
                        .left(px(metrics.s(13.5)))
                        .size(px(metrics.s(81.75)))
                        .child(ring_gauge(
                            &theme,
                            metrics,
                            Some(summary.avg as f32),
                            hero_color,
                            track,
                            RingGaugeSpec {
                                size: 81.75,
                                thickness: 6.3,
                                show_text: false,
                                ..Default::default()
                            },
                        ))
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(battery_orb(
                                    &theme,
                                    metrics,
                                    tone,
                                    hero_color,
                                    metrics.s(37.5),
                                    vxe_ui::motion::orb_clock_ms(),
                                )),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(metrics.s(31.5)))
                        .left(px(metrics.s(110.25)))
                        .flex()
                        .items_baseline()
                        .gap(px(metrics.s(3.0)))
                        .child(txt(
                            summary.avg.to_string(),
                            TextSpec::new(FONT_NUM, 24.0, FontWeight::BOLD).scaled(metrics),
                            ink,
                        ))
                        .child(txt(
                            "%",
                            TextSpec::new(FONT_NUM, 11.25, FontWeight::BOLD).scaled(metrics),
                            hero_color,
                        )),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(metrics.s(60.0)))
                        .left(px(metrics.s(110.25)))
                        .whitespace_nowrap()
                        .child(txt(
                            format!("{} / {} 台设备在线", summary.online, summary.total),
                            TextSpec::new(FONT_BODY, 9.75, FontWeight::NORMAL).scaled(metrics),
                            ink2,
                        )),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(metrics.s(39.0)))
                        .left(px(metrics.s(217.5)))
                        .flex()
                        .flex_col()
                        .gap(px(metrics.s(12.0)))
                        .child(hero_stat_row(
                            metrics,
                            online_dot,
                            "在线设备",
                            format!("{} 台", summary.online),
                            ink2,
                            ink,
                        ))
                        .child(hero_stat_row(
                            metrics,
                            min_dot,
                            "最低电量",
                            percent_text(summary.min),
                            ink2,
                            ink,
                        )),
                ),
        )
        // 设备 / + 添加
        .child(
            div()
                .flex_none()
                .h(px(metrics.s(POPUP_SECTION_H)))
                .px(px(metrics.s(POPUP_PAD_X)))
                .flex()
                .items_center()
                .justify_between()
                .child(txt(
                    "设备",
                    TextSpec::new(FONT_BODY, 11.25, FontWeight::BOLD).scaled(metrics),
                    ink,
                ))
                .child(
                    div()
                        .id("panel-add-link")
                        .h_full()
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .on_click(|_, _, _| crate::state::send_global_action(AppAction::OpenAdd))
                        .child(txt(
                            "+ 添加",
                            TextSpec::new(FONT_BODY, 11.25, FontWeight::BOLD).scaled(metrics),
                            accent,
                        ))
                        .press_feedback(),
                ),
        )
        .child(
            div()
                .flex_none()
                .mx(px(metrics.s(POPUP_PAD_X)))
                .mb(px(metrics.s(POPUP_ROW_GAP)))
                .child(rows_body),
        )
        .when_some(more_row, |el, row| el.child(row))
        .child(
            div()
                .flex_none()
                .mt(px(metrics.s(POPUP_FOOTER_GAP)))
                .h(px(metrics.s(POPUP_FOOTER_H)))
                .px(px(metrics.s(POPUP_PAD_X)))
                .flex()
                .items_center()
                .gap(px(metrics.s(7.5)))
                .child(
                    action_button(
                        "panel-add",
                        "添加设备",
                        false,
                        Some(LineIconName::Plus),
                        metrics,
                        tokens,
                    )
                    .on_click(move |_, _, cx| {
                        let app = state_add_footer.read(cx);
                        app.send_action(AppAction::Hide(SurfaceId::Popup));
                        app.send_action(AppAction::OpenAdd);
                    })
                    .press_feedback(),
                )
                .child(
                    action_button("panel-open", "打开面板", true, None, metrics, tokens)
                        .on_click(move |_, _, cx| {
                            let app = state_open_footer.read(cx);
                            app.send_action(AppAction::Hide(SurfaceId::Popup));
                            app.send_action(AppAction::OpenMain(Some(MainPage::Summary)));
                        })
                        .press_feedback(),
                ),
        )
}

fn hero_stat_row(
    metrics: Metrics,
    dot: Hsla,
    label: &'static str,
    value: String,
    label_color: Hsla,
    value_color: Hsla,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(metrics.s(4.5)))
        .child(
            div()
                .flex_none()
                .w(px(metrics.s(5.0)))
                .flex()
                .items_center()
                .child(div().size(px(metrics.s(3.75))).rounded_full().bg(dot)),
        )
        .child(div().flex_none().w(px(metrics.s(58.0))).child(txt(
            label,
            TextSpec::new(FONT_BODY, 11.25, FontWeight::NORMAL).scaled(metrics),
            label_color,
        )))
        .child(txt(
            value,
            TextSpec::new(FONT_NUM, 11.25, FontWeight::BOLD).scaled(metrics),
            value_color,
        ))
}

fn preview_row(
    status: &DeviceStatus,
    theme: Theme,
    tokens: &'static Tokens,
    metrics: Metrics,
    settings: &PanelSettings,
) -> impl IntoElement {
    let mapped = to_logic(status);
    let display = logic::level_of(&mapped);
    let level = display.level.map(|value| value as f32);
    let live = display.live;
    let charging = logic::is_charging(&mapped);
    let name = if status.label.is_empty() {
        status.id.clone()
    } else {
        status.label.clone()
    };
    let device_colors = band_colors_from(Some(&status.colors));
    let key = logic::level_color(
        display.level,
        good_f64(settings),
        warn_f64(settings),
        &settings.band_colors,
        &device_colors,
    );
    let base: Hsla = match key {
        Some(key) => key_token(tokens, key).into(),
        None => tokens.color("faint").into(),
    };
    let card: Hsla = tokens.color("card").into();
    let ring_color = if live {
        base
    } else {
        color_mix(base, card, 0.55)
    };
    let pct_color = if live {
        base
    } else {
        color_mix(base, card, 0.65)
    };
    let num_color: Hsla = if live {
        tokens.ink().into()
    } else {
        tokens.color("muted").into()
    };
    let ink: Hsla = tokens.ink().into();
    let state_color = state_color(tokens, status);
    let state_text = state_label(status);
    // Device lightning always uses the current battery-band colour (accent retired).
    let bolt_color = base;
    let track: Hsla = tokens.color("track").into();
    let state_devices = status.id.clone();

    div()
        .id(format!("panel-row-{state_devices}"))
        .flex_none()
        .relative()
        .w_full()
        .h(px(metrics.s(POPUP_ROW_H)))
        .rounded(px(metrics.s(14.0)))
        .border_1()
        .border_color(tokens.color("card-line"))
        .cursor_pointer()
        .hover(move |el| {
            el.border_color(tokens.color("card-line-hover"))
                .top(px(-metrics.s(1.0)))
        })
        .on_click(|_, _, _| {
            crate::state::send_global_action(AppAction::Hide(SurfaceId::Popup));
            crate::state::send_global_action(AppAction::OpenMain(Some(MainPage::Devices)));
        })
        .child(
            div()
                .absolute()
                .top(px(metrics.s(10.5)))
                .left(px(metrics.s(12.0)))
                .size(px(metrics.s(33.0)))
                .flex()
                .items_center()
                .justify_center()
                .child(ring_gauge(
                    &theme,
                    metrics,
                    level,
                    ring_color,
                    track,
                    RingGaugeSpec {
                        size: 30.0,
                        thickness: 3.0,
                        show_text: false,
                        ..Default::default()
                    },
                ))
                .child(
                    svg()
                        .data(BOLT_SVG.as_bytes())
                        .absolute()
                        .left(px(metrics.s(9.75)))
                        .top(px(metrics.s(9.75)))
                        .size(px(metrics.s(13.5)))
                        .text_color(bolt_color),
                ),
        )
        .child(
            div()
                .absolute()
                .top(px(metrics.s(13.5)))
                .left(px(metrics.s(55.5)))
                .w(px(metrics.s(177.0)))
                .flex()
                .flex_col()
                .gap(px(metrics.s(6.0)))
                .child(
                    txt(
                        name,
                        TextSpec::new(FONT_BODY, 11.25, FontWeight::BOLD).scaled(metrics),
                        ink,
                    )
                    .w_full()
                    .overflow_hidden()
                    .truncate(),
                )
                .child(txt(
                    state_text,
                    TextSpec::new(FONT_BODY, 9.75, FontWeight::NORMAL).scaled(metrics),
                    state_color,
                )),
        )
        .child(
            div()
                .absolute()
                .top(px(metrics.s(12.75)))
                .right(px(metrics.s(12.0)))
                .flex()
                .items_center()
                .gap(px(metrics.s(3.0)))
                .when(charging, |el| {
                    el.child(line_icon(
                        LineIconName::Bolt,
                        metrics.s(8.25),
                        tokens.color("good"),
                    ))
                })
                .child(txt(
                    level_text(display.level),
                    TextSpec::new(FONT_NUM, 15.75, FontWeight::BOLD).scaled(metrics),
                    num_color,
                ))
                .child(txt(
                    "%",
                    TextSpec::new(FONT_BODY, 9.0, FontWeight::BOLD).scaled(metrics),
                    pct_color,
                )),
        )
        .press_feedback()
}

fn hover_card(
    statuses: &[DeviceStatus],
    tokens: &'static Tokens,
    metrics: Metrics,
    settings: &PanelSettings,
) -> impl IntoElement {
    let shown = popup_statuses(statuses, settings.display);
    let visible: Vec<&DeviceStatus> = shown.iter().take(TOOLTIP_MAX_ROWS).collect();
    let ink3: Hsla = tokens.ink3().into();
    let sync_text = match settings.last_refresh.as_deref() {
        Some(stamp) => format!("刷新 {stamp}"),
        None => "刷新 --:--:--".to_owned(),
    };

    let rows: Vec<gpui::AnyElement> = visible
        .iter()
        .map(|status| hover_row(status, tokens, metrics, settings).into_any_element())
        .collect();

    let mut body = div()
        .size_full()
        .px(px(metrics.s(TOOLTIP_PAD)))
        .pb(px(metrics.s(TOOLTIP_BOTTOM)))
        .flex()
        .flex_col()
        .child(
            div()
                .flex_none()
                .h(px(metrics.s(TOOLTIP_HEADER_H)))
                .flex()
                .items_center()
                .justify_between()
                .child(txt(
                    "VXE",
                    TextSpec::new(FONT_BODY, 11.05, FontWeight::NORMAL).scaled(metrics),
                    ink3,
                ))
                .child(txt(
                    sync_text,
                    TextSpec::new(FONT_BODY, 11.05, FontWeight::NORMAL).scaled(metrics),
                    ink3,
                )),
        )
        .children(rows);
    if visible.is_empty() {
        body = body.child(
            div()
                .flex_none()
                .h(px(metrics.s(TOOLTIP_ROW_H)))
                .flex()
                .items_center()
                .child(txt(
                    "还没有添加设备",
                    TextSpec::new(FONT_BODY, 11.05, FontWeight::NORMAL).scaled(metrics),
                    ink3,
                )),
        );
    }
    body
}

fn hover_row(
    status: &DeviceStatus,
    tokens: &'static Tokens,
    metrics: Metrics,
    settings: &PanelSettings,
) -> impl IntoElement {
    let mapped = to_logic(status);
    let display = logic::level_of(&mapped);
    let live = display.live;
    let charging = logic::is_charging(&mapped);
    let name = if status.label.is_empty() {
        status.id.clone()
    } else {
        status.label.clone()
    };
    let device_colors = band_colors_from(Some(&status.colors));
    let key = logic::level_color(
        display.level,
        good_f64(settings),
        warn_f64(settings),
        &settings.band_colors,
        &device_colors,
    );
    let base: Hsla = match key {
        Some(key) => key_token(tokens, key).into(),
        None => tokens.color("faint").into(),
    };
    let bar_color = if live {
        base
    } else {
        color_mix(base, tokens.color("card-soft").into(), 0.5)
    };
    let ink: Hsla = tokens.ink().into();
    let ink3: Hsla = tokens.ink3().into();
    let level_color: Hsla = if display.level.is_some() { ink } else { ink3 };
    let fill = display
        .level
        .map(|value| (value / 100.0) as f32)
        .unwrap_or(0.0);
    let track: Hsla = tokens.color("track").into();
    let bar_w = TOOLTIP_WIDTH as f32 - 2.0 * TOOLTIP_PAD;

    div()
        .flex_none()
        .relative()
        .h(px(metrics.s(TOOLTIP_ROW_H)))
        .pt(px(metrics.s(4.25)))
        .flex()
        .flex_col()
        .hover(move |el| el.top(px(-metrics.s(1.0))))
        .child(
            div()
                .flex_none()
                .h(px(metrics.s(10.2)))
                .flex()
                .items_center()
                .gap(px(metrics.s(5.1)))
                .child(
                    txt(
                        name,
                        TextSpec::new(FONT_BODY, 11.05, FontWeight::BOLD).scaled(metrics),
                        ink,
                    )
                    .flex_none()
                    .max_w(px(metrics.s(127.5)))
                    .overflow_hidden()
                    .truncate(),
                )
                .child(txt(
                    state_label(status),
                    TextSpec::new(FONT_BODY, 11.05, FontWeight::NORMAL).scaled(metrics),
                    ink3,
                ))
                .child(
                    div()
                        .ml_auto()
                        .flex()
                        .items_center()
                        .gap(px(metrics.s(2.55)))
                        .when(charging, |el| {
                            el.child(line_icon(
                                LineIconName::Bolt,
                                metrics.s(9.35),
                                tokens.color("good"),
                            ))
                        })
                        .child(txt(
                            percent_text(display.level),
                            TextSpec::new(FONT_NUM, 11.05, FontWeight::BOLD).scaled(metrics),
                            level_color,
                        )),
                ),
        )
        .child(
            div()
                .mt(px(metrics.s(7.65)))
                .relative()
                .w(px(metrics.s(bar_w)))
                .h(px(metrics.s(3.825)))
                .rounded(px(metrics.s(1.912)))
                .overflow_hidden()
                .bg(track)
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(px(metrics.s(bar_w) * fill.clamp(0.0, 1.0)))
                        .rounded(px(metrics.s(1.912)))
                        .bg(bar_color),
                ),
        )
}

/// One footer pill: 33 px tall, fill 1, control gradient (or the CTA gradient),
/// 11.25 bold label and an optional 9.75 leading glyph.
fn action_button(
    id: &'static str,
    label: &'static str,
    primary: bool,
    icon: Option<LineIconName>,
    metrics: Metrics,
    tokens: &'static Tokens,
) -> gpui::Stateful<gpui::Div> {
    let fg = if primary {
        tokens.color("cta-fg")
    } else {
        tokens.ink()
    };
    let border = if primary {
        tokens.color("cta-line")
    } else {
        tokens.color("ctrl-line")
    };
    let bg = if primary {
        gradient_bg(tokens, "cta-bg", tokens.color("card-hi"))
    } else {
        gradient_bg(tokens, "ctrl-bg", tokens.color("card"))
    };
    let base = div()
        .id(id)
        .flex_1()
        .h(px(metrics.s(POPUP_FOOTER_H)))
        .rounded_full()
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_color(fg)
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(metrics.s(4.5)))
        .px(px(metrics.s(7.5)));
    let base = base.when_some(icon, |el, glyph| {
        el.child(line_icon(glyph, metrics.s(9.75), fg))
    });
    base.child(txt(
        label,
        TextSpec::new(FONT_BODY, 11.25, FontWeight::BOLD).scaled(metrics),
        fg,
    ))
}

fn txt(text: impl Into<SharedString>, spec: TextSpec, color: impl Into<Hsla>) -> gpui::Div {
    div()
        .font_family(spec.family)
        .text_size(px(spec.size))
        .line_height(px(spec.size))
        .font_weight(spec.weight)
        .text_color(color)
        .whitespace_nowrap()
        .child(text.into())
}

pub(crate) fn band_colors_from(map: Option<&Map<String, Value>>) -> logic::BandColors {
    let mut colors = logic::BandColors::default();
    let Some(map) = map else {
        return colors;
    };
    for (key, band) in [
        ("good", logic::BatteryBand::Good),
        ("mid", logic::BatteryBand::Mid),
        ("low", logic::BatteryBand::Low),
    ] {
        if let Some(color) = map
            .get(key)
            .and_then(Value::as_str)
            .and_then(logic::ColorKey::from_str)
        {
            colors = colors.with(band, color);
        }
    }
    colors
}

fn to_logic(status: &DeviceStatus) -> logic::DeviceStatus {
    logic::DeviceStatus {
        id: status.id.clone(),
        label: status.label.clone(),
        state: Some(match status.state {
            BatteryState::Ok => logic::BatteryState::Ok,
            BatteryState::Sleep => logic::BatteryState::Sleep,
            BatteryState::Absent => logic::BatteryState::Absent,
            BatteryState::Error => logic::BatteryState::Error,
        }),
        level: status.level.map(f64::from),
        last: status.last.map(f64::from),
        charging: status.charging,
        link: status.link.clone(),
    }
}

fn popup_statuses(statuses: &[DeviceStatus], display: logic::DeviceDisplay) -> Vec<DeviceStatus> {
    if display.includes_absent() {
        return statuses.to_vec();
    }
    statuses
        .iter()
        .filter(|status| logic::is_device_present(Some(&to_logic(status))))
        .cloned()
        .collect()
}

struct Summary {
    total: usize,
    online: usize,
    min: Option<f64>,
    avg: i64,
}

fn summary_figures(statuses: &[DeviceStatus]) -> Summary {
    let mapped: Vec<logic::DeviceStatus> = statuses.iter().map(to_logic).collect();
    let stats = logic::stats(&mapped);
    Summary {
        total: statuses.len(),
        online: stats.online,
        min: stats.min,
        avg: stats.avg,
    }
}

fn good_f64(settings: &PanelSettings) -> f64 {
    f64::from(settings.good)
}

fn warn_f64(settings: &PanelSettings) -> f64 {
    f64::from(settings.warn)
}

fn band_token(tokens: &'static Tokens, band: logic::BatteryBand) -> gpui::Rgba {
    match band {
        logic::BatteryBand::Good => tokens.color("good"),
        logic::BatteryBand::Mid => tokens.color("mid"),
        logic::BatteryBand::Low => tokens.color("low"),
    }
}

fn key_token(tokens: &'static Tokens, key: logic::ColorKey) -> gpui::Rgba {
    match key {
        logic::ColorKey::Green => tokens.color("good"),
        logic::ColorKey::Blue => tokens.color("mid"),
        logic::ColorKey::Red => tokens.color("low"),
        logic::ColorKey::Purple => tokens.color("pal-purple"),
        logic::ColorKey::Amber => tokens.color("pal-amber"),
        logic::ColorKey::Cyan => tokens.color("pal-cyan"),
    }
}

fn state_color(tokens: &'static Tokens, status: &DeviceStatus) -> Hsla {
    let charging =
        status.charging && matches!(status.state, BatteryState::Ok | BatteryState::Sleep);
    if charging {
        return tokens.color("ink-good").into();
    }
    match status.state {
        BatteryState::Ok => tokens.color("ink-good").into(),
        BatteryState::Sleep => tokens.color("ink-sleep").into(),
        BatteryState::Absent => tokens.color("muted").into(),
        BatteryState::Error => tokens.color("ink-low").into(),
    }
}

fn state_label(status: &DeviceStatus) -> &'static str {
    match status.state {
        BatteryState::Ok if status.charging => "充电中",
        BatteryState::Ok => "已连接",
        BatteryState::Sleep if status.charging => "充电中",
        BatteryState::Sleep => "休眠",
        BatteryState::Absent => "未连接",
        BatteryState::Error => "读取失败",
    }
}

fn level_text(level: Option<f64>) -> String {
    match level {
        Some(level) => format!("{}", level.round() as i64),
        None => "--".to_owned(),
    }
}

fn percent_text(level: Option<f64>) -> String {
    match level {
        Some(level) => format!("{}%", level.round() as i64),
        None => "--".to_owned(),
    }
}

fn clamp_rows(mode: PanelMode, rows: usize) -> usize {
    match mode {
        PanelMode::Preview => rows.clamp(0, POPUP_MAX_ROWS),
        PanelMode::Hover => rows.clamp(1, TOOLTIP_MAX_ROWS),
    }
}

const BOLT_SVG: &str = concat!(
    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">"#,
    r#"<path d="M13.5 2.5 L6 13.5 H11 L10 21.5 L18 10.5 H12.5 L13.5 2.5 Z" "#,
    r#"fill="currentColor" stroke="none"/></svg>"#
);

fn fallback_wallpaper(theme: Theme) -> RgbaImage {
    let bg = theme.tokens.color("bg");
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    RgbaImage::from_pixel(
        256,
        256,
        image::Rgba([channel(bg.r), channel(bg.g), channel(bg.b), channel(bg.a)]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use vxe_core::ui_logic::metrics::POPUP_WIDTH;
    use vxe_core::ui_logic::metrics::{popup_design_height_for_count, tooltip_height};

    fn status(level: u8, state: BatteryState) -> DeviceStatus {
        DeviceStatus {
            id: "id".into(),
            label: "设备".into(),
            vid: "0000".into(),
            pid: "0000".into(),
            state,
            level: Some(level),
            charging: false,
            link: "2.4G".into(),
            color: "blue".into(),
            colors: Default::default(),
            profile: "p".into(),
            icon: "mouse".into(),
            last: Some(level),
            channels: Vec::new(),
        }
    }

    fn settings() -> PanelSettings {
        PanelSettings {
            display: logic::DeviceDisplay::All,
            band_colors: logic::BandColors::FACTORY,
            good: 80,
            warn: 20,
            last_refresh: None,
        }
    }

    #[test]
    fn rows_clamp_per_mode() {
        assert_eq!(clamp_rows(PanelMode::Preview, 99), 3);
        assert_eq!(clamp_rows(PanelMode::Hover, 0), 1);
        assert_eq!(clamp_rows(PanelMode::Hover, 99), 6);
    }

    #[test]
    fn card_widths_come_from_core_metrics() {
        assert_eq!(POPUP_WIDTH, 345.0);
        assert_eq!(TOOLTIP_WIDTH, 243.1);
        assert!(popup_design_height_for_count(3) > popup_design_height_for_count(1));
    }

    #[test]
    fn tooltip_height_grows_with_rows() {
        assert!(tooltip_height(6, 1.0) > tooltip_height(1, 1.0));
    }

    #[test]
    fn percent_and_level_text() {
        assert_eq!(percent_text(Some(92.4)), "92%");
        assert_eq!(percent_text(None), "--");
        assert_eq!(level_text(Some(92.4)), "92");
        assert_eq!(level_text(None), "--");
    }

    #[test]
    fn summary_uses_all_statuses() {
        let list = vec![
            status(80, BatteryState::Ok),
            status(60, BatteryState::Sleep),
        ];
        let summary = summary_figures(&list);
        assert_eq!(summary.total, 2);
        assert_eq!(summary.online, 2);
        assert_eq!(summary.avg, 70);
        assert_eq!(summary.min, Some(60.0));
    }

    #[test]
    fn connected_display_hides_absent() {
        let list = vec![
            status(80, BatteryState::Ok),
            status(0, BatteryState::Absent),
            status(50, BatteryState::Error),
        ];
        assert_eq!(popup_statuses(&list, logic::DeviceDisplay::All).len(), 3);
        assert_eq!(
            popup_statuses(&list, logic::DeviceDisplay::Connected).len(),
            2
        );
    }
}
