use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Weak, mpsc::Receiver};
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, DisplayId, Entity, Pixels, TitlebarOptions,
    Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations,
    WindowKind as GpuiWindowKind, WindowOptions, point, px, size,
};
use image::RgbaImage;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use vxe_core::events::ThemeId;
use vxe_core::surface::{
    AnchorRule, EnterMotion, FocusPolicy, PhysicalSurface, SizeInputs, SurfaceId, WindowSpec,
    window_spec,
};
use vxe_core::tray_icon::IconStyle;
use vxe_win::hotkey::{self, HotkeyCombo, HotkeyEvent, HotkeyHandle};
use vxe_win::hwnd::Surface;
use vxe_win::sound;
use vxe_win::tray::{TrayHandle, rect_looks_like_chevron};
use vxe_win::winutil;

use crate::services::refresh::{TrayKey, tray_key};
use crate::state::{AppAction, AppState};
use crate::views::MainView;
use crate::views::surfaces::add::AddView;
use crate::views::surfaces::bg::BgEditorView;
use crate::views::surfaces::inspector::InspectorView;
use crate::views::surfaces::menu::MenuView;
use crate::views::surfaces::notification::NotificationView;
use crate::views::surfaces::panels::{PanelMode, PanelView};

const GPU_IDLE: Duration = Duration::from_secs(5);

/// 内置壁纸：编译期嵌入，单 exe 自包含。
/// 自定义背景（`background.dat`）优先；「恢复默认」移除该文件后回落到这张。
const WALLPAPER_JPEG: &[u8] = include_bytes!("../../../src/assets/wallpaper.jpg");

/// Share the full-resolution built-in wallpaper across live views on the UI thread.
///
/// The cache owns no pixels, so the image is freed when the last view drops it.
/// Callers keep their own fallback when the asset cannot be decoded.
pub(crate) fn shared_wallpaper() -> Option<Arc<RgbaImage>> {
    thread_local! {
        static WALLPAPER: RefCell<Weak<RgbaImage>> = const { RefCell::new(Weak::new()) };
    }

    WALLPAPER.with(|cache| {
        let mut cached = cache.borrow_mut();
        if let Some(wallpaper) = cached.upgrade() {
            return Some(wallpaper);
        }

        match image::load_from_memory(WALLPAPER_JPEG) {
            Ok(image) => {
                let (width, height) = (image.width(), image.height());
                let wallpaper = Arc::new(image.to_rgba8());
                println!("[wallpaper] embedded builtin {width}x{height}");
                *cached = Arc::downgrade(&wallpaper);
                Some(wallpaper)
            }
            Err(error) => {
                println!("[wallpaper] embedded decode failed: {error}");
                None
            }
        }
    })
}


/// Root view hosted by one physical window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewKind {
    Main,
    Panel(PanelMode),
    Menu,
    Add,
    Inspector,
    Bg,
    Notification,
}

impl ViewKind {
    /// Root view selected for a logical surface.
    pub fn for_surface(id: SurfaceId) -> Self {
        match id {
            SurfaceId::Main => ViewKind::Main,
            SurfaceId::Popup => ViewKind::Panel(PanelMode::Preview),
            SurfaceId::Tooltip => ViewKind::Panel(PanelMode::Hover),
            SurfaceId::Menu => ViewKind::Menu,
            SurfaceId::Add => ViewKind::Add,
            SurfaceId::Inspector => ViewKind::Inspector,
            SurfaceId::Bg => ViewKind::Bg,
            SurfaceId::Alert => ViewKind::Notification,
        }
    }
}

struct Entry {
    id: SurfaceId,
    physical: PhysicalSurface,
    kind: ViewKind,
    spec: WindowSpec,
    handle: AnyWindowHandle,
    hwnd: isize,
    window_icons: Option<(ThemeId, u32, vxe_win::window_icon::WindowIcons)>,
    hidden_at: Rc<Cell<Option<Instant>>>,
    first_frame_shown: Rc<Cell<bool>>,
    /// Row count used when the surface was sized (popup/tooltip preview).
    rows: usize,
}

impl Entry {
    fn sync_taskbar_icon(&mut self, theme: ThemeId) {
        if !self.spec.taskbar {
            return;
        }
        let dpi = Surface::from_raw(self.hwnd).dpi();
        if dpi == 0
            || self
                .window_icons
                .as_ref()
                .is_some_and(|(active_theme, active_dpi, _)| {
                    (*active_theme, *active_dpi) == (theme, dpi)
                })
        {
            return;
        }
        match vxe_win::window_icon::set_window_icons(self.hwnd, dpi, |side| {
            crate::views::assets::window_icon_rgba(theme, side)
        }) {
            Ok(icons) => self.window_icons = Some((theme, dpi, icons)),
            Err(error) => eprintln!("[shell] cannot set {:?} taskbar icon: {error}", self.id),
        }
    }
}

pub struct Shell {
    entries: Vec<Entry>,
    tray: Option<TrayHandle>,
    hotkey: Option<(HotkeyHandle, Receiver<HotkeyEvent>)>,
    state: Entity<AppState>,
    gpu_attached: bool,
    last_window_gone: Option<Instant>,
    /// Last tray icon key + tooltip applied, so unchanged refreshes skip GDI.
    tray_key: RefCell<Option<(TrayKey, String)>>,
}

impl Shell {
    pub fn new(tray: Option<TrayHandle>, state: Entity<AppState>, gpu_attached: bool) -> Self {
        Self {
            entries: Vec::new(),
            tray,
            hotkey: None,
            state,
            gpu_attached,
            last_window_gone: None,
            tray_key: RefCell::new(None),
        }
    }

    pub fn gpu_attached(&self) -> bool {
        self.gpu_attached
    }

    pub fn on_attached(&mut self) {
        self.gpu_attached = true;
        self.last_window_gone = None;
    }

    pub fn on_detached(&mut self, cx: &App) {
        self.gpu_attached = false;
        self.state.read(cx).release_saved_background();
        crate::views::assets::release_rasters();
        crate::services::vertical_text::release_caches();
        // Hand idle pages back to the OS so the tray process reflects its live
        // set rather than the peak of the last window session.
        unsafe extern "system" {
            fn SetProcessWorkingSetSize(process: isize, min: usize, max: usize) -> i32;
        }
        unsafe {
            SetProcessWorkingSetSize(-1, usize::MAX, usize::MAX);
        }
        println!("[shell] gpu detached (headless)");
    }

    /// Raw main HWND plus its current visibility (theme reveal target).
    pub fn main_surface(&self) -> Option<(isize, bool)> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.id == SurfaceId::Main)?;
        Some((entry.hwnd, Surface::from_raw(entry.hwnd).is_visible()))
    }

    /// Refresh the icons of all taskbar windows for the current theme and their own DPI.
    pub fn sync_taskbar_icons(&mut self, theme: ThemeId) {
        sync_taskbar_icons(&mut self.entries, theme);
    }

    /// The main view entity (theme pre-bake / reveal orchestration).
    pub fn main_view(&self, cx: &App) -> Option<Entity<MainView>> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.id == SurfaceId::Main)?;
        let handle = entry.handle.downcast::<MainView>()?;
        handle.entity(cx).ok()
    }

    /// Theme currently baked by the main view (the reveal paint gate).
    pub fn main_baked_theme(&self, cx: &App) -> Option<ThemeId> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.id == SurfaceId::Main)?;
        let handle = entry.handle.downcast::<MainView>()?;
        handle.read(cx).ok().and_then(|view| view.baked_theme())
    }

    /// Send a rasterized 64×64 RGBA frame to the tray thread.
    pub fn set_tray_icon(&self, rgba: &[u8]) -> bool {
        self.tray.as_ref().is_some_and(|tray| tray.set_icon(rgba))
    }

    /// Replace the tray hover text (`NIF_TIP`).
    pub fn set_tray_tooltip(&self, text: &str) -> bool {
        self.tray
            .as_ref()
            .is_some_and(|tray| tray.set_tooltip(text))
    }

    /// Recompute the tray icon + tooltip from the current statuses and settings.
    ///
    /// The icon comes from the core rasterizer with the 5% level bucket and the
    /// configured good/warn tiers; a neutral blue icon means no readable device.
    /// Unchanged keys skip the GDI round-trip. Returns `true` when a tray command
    /// was applied.
    pub fn refresh_tray(&self, state: &AppState) -> bool {
        let (key, tooltip) = tray_key(&state.store, &state.statuses);
        let (icon_changed, tip_changed) = match self.tray_key.borrow().as_ref() {
            Some((cached, cached_tip)) => (*cached != key, cached_tip != &tooltip),
            None => (true, true),
        };
        if !icon_changed && !tip_changed {
            return false;
        }
        let icon_ok = !icon_changed || self.set_tray_icon(&key.icon());
        let tip_ok = !tip_changed || self.set_tray_tooltip(&tooltip);
        println!(
            "[shell] tray style={} level={} neutral={} icon={} tooltip={}",
            key.style.as_str(),
            key.level,
            key.neutral,
            icon_ok,
            tooltip
        );
        *self.tray_key.borrow_mut() = Some((key, tooltip));
        icon_ok && tip_ok
    }

    /// Show the low-battery capsule (Step 7C).
    ///
    /// A hidden capsule still hosts the previous [`NotificationView`], whose
    /// 5850 ms timeline has already settled; dropping it before reopening gives
    /// the next queued payload a fresh animation. A visible capsule is reused.
    pub fn show_alert(&mut self, cx: &mut App) {
        let stale = self
            .entries
            .iter()
            .position(|entry| entry.id == SurfaceId::Alert && entry.hidden_at.get().is_some());
        if let Some(index) = stale {
            let entry = self.entries.remove(index);
            println!("[shell] dropped stale alert hwnd=0x{:X}", entry.hwnd);
            let _ = entry
                .handle
                .update(cx, |_, window, _| window.remove_window());
        }
        self.open(cx, SurfaceId::Alert, 1, None);
    }

    /// Hide the capsule once its 5850 ms display window ends.
    ///
    /// The window is destroyed instead of parked hidden: the alert spec disables
    /// the 5 s reaper, and a lingering hidden window would also keep the GPU
    /// attached. The next queued payload then gets a fresh
    /// [`NotificationView`] timeline.
    pub fn hide_alert(&mut self, cx: &mut App) {
        self.hide(SurfaceId::Alert);
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.id == SurfaceId::Alert)
        {
            let entry = self.entries.remove(index);
            println!("[shell] closed alert hwnd=0x{:X}", entry.hwnd);
            let _ = entry
                .handle
                .update(cx, |_, window, _| window.remove_window());
        }
    }

    /// Start the tray low-battery blink with the configured icon style.
    pub fn blink_tray(&self, seconds: u32, style: IconStyle) -> bool {
        self.tray
            .as_ref()
            .is_some_and(|tray| tray.blink_with_style(seconds, style))
    }

    /// Enter interactive alert positioning: the capsule becomes focusable and
    /// click-through is disabled until the caller commits / cancels.
    pub fn enter_alert_position(&mut self, _cx: &mut App) {
        let Some(entry) = self
            .entries
            .iter()
            .find(|entry| entry.id == SurfaceId::Alert)
        else {
            println!("[alert] position mode: no alert window");
            return;
        };
        let surface = Surface::from_raw(entry.hwnd);
        surface.set_no_activate(false);
        surface.set_click_through(false);
        surface.show(true);
        println!("[alert] position mode on hwnd=0x{:X}", entry.hwnd);
    }

    /// Move the alert window by a physical-pixel delta (keyboard positioning).
    pub fn alert_move_by(&mut self, dx: i32, dy: i32) {
        let Some(entry) = self
            .entries
            .iter()
            .find(|entry| entry.id == SurfaceId::Alert)
        else {
            return;
        };
        let surface = Surface::from_raw(entry.hwnd);
        if let Some(rect) = surface.outer_rect() {
            surface.move_resize(
                rect.left + dx,
                rect.top + dy,
                rect.right - rect.left,
                rect.bottom - rect.top,
            );
        }
    }

    /// Persist the current alert centre (physical px) and close the capsule.
    pub fn save_alert_position(&mut self, cx: &mut App) {
        if let Some((left, top, right, bottom)) = self.surface_rect(SurfaceId::Alert) {
            let center = ((left + right) / 2, (top + bottom) / 2);
            self.state.update(cx, |app, _| {
                let _ = app
                    .store
                    .set("alert_pos", serde_json::json!([center.0, center.1]));
            });
            println!("[alert] position saved {center:?}");
        }
        self.hide_alert(cx);
    }

    /// Close the capsule without saving the current position.
    pub fn cancel_alert_position(&mut self, cx: &mut App) {
        println!("[alert] position cancelled");
        self.hide_alert(cx);
    }

    /// Play the configured alert sound (external `sound/` first, embedded wav fallback).
    pub fn play_alert_sound(&self, requested: &str) -> bool {
        sound::play_requested(&alert_sound_dirs(), requested)
    }

    /// Rebind the global hotkey to `accelerator`; keeps the old one on conflict.
    pub fn rebind_hotkey(&mut self, accelerator: &str) -> bool {
        let Some(combo) = HotkeyCombo::parse(accelerator) else {
            return false;
        };
        if let Some((handle, _)) = &self.hotkey {
            return handle.rebind(combo);
        }
        match hotkey::start(combo) {
            Ok(binding) => {
                self.hotkey = Some(binding);
                true
            }
            Err(error) => {
                eprintln!("[shell] hotkey registration failed: {error}");
                false
            }
        }
    }

    pub fn release_hotkey(&mut self) {
        if let Some((handle, _)) = self.hotkey.take() {
            handle.shutdown();
        }
    }

    pub fn take_hotkey_event(&self) -> bool {
        self.hotkey
            .as_ref()
            .is_some_and(|(_, rx)| rx.try_recv().is_ok())
    }

    /// Show or create a surface. `position` overrides anchoring (debug grids).
    ///
    /// `Main` hosts [`MainView`], the overlay / menu / add / inspector / bg
    /// surfaces host their Step 6 views, and the alert surface hosts the
    /// low-battery notification capsule. Reusing a physical surface whose GPUI
    /// window was destroyed (e.g. the header close button) transparently creates
    /// a fresh one.
    pub fn open(&mut self, cx: &mut App, id: SurfaceId, rows: usize, position: Option<(f32, f32)>) {
        self.open_surface(cx, id, rows, position, None);
    }

    pub fn open_trigger(&mut self, cx: &mut App, key: String) {
        let id = match crate::fluid::Capsule::from_key(&key) {
            crate::fluid::Capsule::Background => SurfaceId::Bg,
            crate::fluid::Capsule::Inspector => {
                let Some(device) = key.strip_prefix("cfg-") else {
                    return;
                };
                if !self
                    .state
                    .update(cx, |app, cx| app.select_inspector(device, cx))
                {
                    return;
                }
                SurfaceId::Inspector
            }
            _ => SurfaceId::Add,
        };
        cx.default_global::<crate::fluid::Triggers>().pending = Some(key);
        self.open(cx, id, 1, None);
    }

    pub fn open_hover(&mut self, cx: &mut App, rows: usize, tray: (i32, i32, i32, i32)) {
        self.open_surface(cx, SurfaceId::Tooltip, rows, None, Some(tray));
    }

    pub fn flight(&self, cx: &App, id: SurfaceId, closing: bool) -> Option<crate::fluid::Flight> {
        if !crate::fluid::panel(id) || cx.reduce_motion() {
            return None;
        }
        let entry = self.entries.iter().find(|e| e.id == id)?;
        let motion = self.state.read(cx).window_motion.get(&id);
        let source = || {
            let main = self.beside_main_anchor(0)?;
            let b = cx.try_global::<crate::fluid::Triggers>()?.source(id)?;
            let d = main.dpi;
            Some([
                main.main.left as f32 + f32::from(b.origin.x) * d,
                main.main.top as f32 + f32::from(b.origin.y) * d,
                f32::from(b.size.width) * d,
                f32::from(b.size.height) * d,
            ])
        };
        if closing
            && let Some(m) = motion
            && let Some(mut f) = m.flight
        {
            if m.kind == crate::state::WindowMotionKind::Settled {
                let rect = Surface::from_raw(entry.hwnd).outer_rect()?;
                f = f.return_from([rect.left, rect.top], source()?);
            }
            f.spring = m.sample()?.spring;
            return Some(f);
        }
        let source = source()?;
        let surface = Surface::from_raw(entry.hwnd);
        let rect = surface.outer_rect()?;
        let (iw, ih) = surface.frame_inset()?;
        let panel = [
            rect.left as f32,
            rect.top as f32,
            (rect.right - rect.left - iw) as f32,
            (rect.bottom - rect.top - ih) as f32,
        ];
        if panel[2] < source[2] || panel[3] < source[3] {
            return None;
        }
        Some(crate::fluid::Flight {
            capsule: crate::fluid::Capsule::from_key(
                cx.global::<crate::fluid::Triggers>().active.get(&id)?,
            ),
            hwnd: entry.hwnd,
            retained_canvas: None,
            source,
            panel,
            radius: if id == SurfaceId::Inspector {
                source[3] * 0.3
            } else {
                source[3] / 2.
            },
            spring: if closing {
                crate::fluid::Spring::open()
            } else {
                Default::default()
            },
        })
    }

    fn open_surface(
        &mut self,
        cx: &mut App,
        id: SurfaceId,
        rows: usize,
        position: Option<(f32, f32)>,
        hover_anchor: Option<(i32, i32, i32, i32)>,
    ) {
        let spec = window_spec(id);
        let kind = ViewKind::for_surface(id);
        let state = self.state.clone();
        let app = state.read(cx);
        let store = &app.store;
        let activate = spec.focus == FocusPolicy::Always
            || (spec.focus == FocusPolicy::UnlessHold && app.scale_preview != Some(id));
        let scale = scale_for_surface(
            id,
            store.ui_scale(),
            store.popup_scale(),
            store.tip_scale(),
            store.alert_scale(),
        )
        .unwrap_or(1.0);
        let (width, height) = spec.resolve_size(SizeInputs::new(rows, scale));
        let held = app.scale_preview == Some(id);
        let tray_bounds = matches!(spec.anchor, AnchorRule::Tray { .. })
            .then(|| self.tray_bounds(spec, width, height, held))
            .flatten();
        let bounds = self.initial_bounds(cx, spec, width as f32, height as f32, position);
        let target_x = f32::from(bounds.origin.x);
        let target_y = f32::from(bounds.origin.y);
        let target_w = f32::from(bounds.size.width);
        let target_h = f32::from(bounds.size.height);

        let main_anchor = match (position, spec.anchor) {
            (None, AnchorRule::BesideMain { gap }) => self.beside_main_anchor(gap.round() as i32),
            (None, AnchorRule::Center) if id == SurfaceId::Add => self.beside_main_anchor(0),
            _ => None,
        };
        if crate::fluid::panel(id) {
            let triggers = cx.default_global::<crate::fluid::Triggers>();
            let key = triggers.pending.take();
            if self.surface_visible(id)
                && !state.read(cx).window_is_leaving(id)
                && let Some(entry) = self.entries.iter().find(|e| e.id == id)
            {
                Surface::from_raw(entry.hwnd).show(activate);
                return;
            }
            let triggers = cx.default_global::<crate::fluid::Triggers>();
            triggers.release(id);
            if let Some(key) = key
                && !cx.reduce_motion()
            {
                let triggers = cx.default_global::<crate::fluid::Triggers>();
                triggers.active.insert(id, key);
            }
        }
        let existing = self
            .entries
            .iter()
            .position(|entry| entry.physical == spec.physical);
        if let Some(index) = existing {
            let alive = self.entries[index].handle.update(cx, |_, _, _| ()).is_ok();
            if alive {
                let entry = &mut self.entries[index];
                // A cold window whose show was cancelled may not have painted
                // the current enter frame. Recreate it rather than reusing its gate.
                let cancelled_cold_open = !entry.first_frame_shown.get()
                    && (entry.hidden_at.get().is_some() || state.read(cx).window_is_leaving(id));
                if entry.kind == kind && !cancelled_cold_open && !crate::fluid::panel(id) {
                    entry.hidden_at.set(None);
                    entry.id = id;
                    let surface = Surface::from_raw(entry.hwnd);

                    if matches!(spec.anchor, AnchorRule::Tray { .. }) {
                        let (inset_w, inset_h) = surface.frame_inset().unwrap_or((0, 0));
                        let (x, y, w, h) = tray_bounds.unwrap_or((
                            target_x as i32,
                            target_y as i32,
                            target_w as i32,
                            target_h as i32,
                        ));
                        surface.move_resize(x, y, w + inset_w, h + inset_h);
                        let _ = entry
                            .handle
                            .update(cx, |_, window, cx| window.bounds_changed(cx));
                        entry.rows = rows;
                    }
                    let show_start = Instant::now();
                    // Reused windows already contain a painted frame: replay the
                    // enter immediately. The alert capsule has no window-level
                    // motion (its 5850 ms pill timeline owns the entry).
                    if entry.first_frame_shown.get() && spec.enter == EnterMotion::Window {
                        let animate = should_enter(spec, cx.reduce_motion());
                        state.update(cx, |app, cx| {
                            if animate {
                                app.begin_window_enter(id);
                                if let Some(motion) = app.window_motion.get_mut(&id) {
                                    motion.window = Some(entry.handle);
                                }
                            } else {
                                app.clear_window_motion(id);
                            }
                            cx.notify();
                        });
                        if animate {
                            crate::services::window_motion::start_ticker(cx, &state);
                        }
                    }
                    entry.sync_taskbar_icon(state.read(cx).theme);
                    surface.show(activate);
                    println!(
                        "[shell] shown {:?} hwnd=0x{:X} show_ms={:.1}",
                        id,
                        entry.hwnd,
                        show_start.elapsed().as_secs_f64() * 1000.0
                    );
                    return;
                }
            }
            let stale = self.entries.remove(index);
            if alive {
                let _ = stale
                    .handle
                    .update(cx, |_, window, _| window.remove_window());
            }
            println!(
                "[shell] dropped stale {:?} hwnd=0x{:X} (alive={alive})",
                stale.id, stale.hwnd
            );
        }

        let create_start = Instant::now();
        let bounds = main_anchor.map_or(bounds, |anchor| {
            let (x, y, w, h) = anchor.placement(width, height, (0, 0));
            let logical = |value: i32| px(value as f32 / anchor.dpi);
            Bounds::new(point(logical(x), logical(y)), size(logical(w), logical(h)))
        });
        let animate = should_enter(spec, cx.reduce_motion());
        let enter_gate = state.update(cx, |app, _| {
            if matches!(id, SurfaceId::Tooltip | SurfaceId::Popup) {
                app.clear_window_motion(SurfaceId::Tooltip);
                app.clear_window_motion(SurfaceId::Popup);
            }
            if animate {
                Some(app.prepare_window_enter(id))
            } else {
                app.clear_window_motion(id);
                None
            }
        });
        // Keep the native window hidden while GPUI builds its root view.
        let hwnd_cell = Rc::new(Cell::new(0isize));
        let ready = Rc::new(Cell::new(false));
        let handle = open_root(
            cx,
            spec,
            kind,
            creation_bounds(bounds),
            main_anchor.map(|anchor| anchor.display_id),
            hwnd_cell.clone(),
            ready.clone(),
            state.clone(),
            rows,
        );
        if id == SurfaceId::Main || id == SurfaceId::Alert || crate::fluid::panel(id) {
            // Let GPUI release native resources before the HWND is destroyed.
            // Taskbar-close on the tool popups (Add / Inspector / Bg) closes
            // directly instead of playing the retract motion.
            let direct = crate::fluid::panel(id);
            let _ = handle.update(cx, |_, window, cx| {
                window.on_window_should_close(cx, move |_, _| {
                    if direct {
                        crate::state::send_global_action(AppAction::CloseNow(id));
                    } else {
                        crate::state::send_global_action(AppAction::Hide(id));
                    }
                    false
                });
            });
        }
        let hwnd = hwnd_cell.get();
        assert_ne!(hwnd, 0, "GPUI window has no Win32 handle");
        let surface = Surface::from_raw(hwnd);
        surface.hide_shape();
        // Strip any native edge styles before measuring the inset. GPUI owns
        // the visible outline, including the Tooltip's separate arrow.
        surface.remove_standard_frame();
        surface.set_no_activate(spec.no_activate);
        surface.set_click_through(spec.click_through);
        surface.set_topmost(spec.topmost());
        // Keep the design client size: raw SetWindowPos takes outer pixels, so add the
        // measured non-client inset (GPUI border offset) instead of shrinking the client.
        let (inset_w, inset_h) = surface.frame_inset().unwrap_or((0, 0));
        println!(
            "[shell] created {:?} kind={kind:?} hwnd=0x{:X} ex=0x{:X} open_ms={:.1} (gated)",
            id,
            hwnd,
            surface.ex_style(),
            create_start.elapsed().as_secs_f64() * 1000.0
        );
        let hidden_at = Rc::new(Cell::new(None));
        let first_frame_shown = Rc::new(Cell::new(false));
        let mut entry = Entry {
            id,
            physical: spec.physical,
            kind,
            spec,
            handle,
            hwnd,
            window_icons: None,
            hidden_at: hidden_at.clone(),
            first_frame_shown: first_frame_shown.clone(),
            rows,
        };
        let (x, y, w, h) = if let Some(anchor) = main_anchor {
            anchor.placement(width, height, (inset_w, inset_h))
        } else {
            tray_bounds.unwrap_or((
                target_x as i32,
                target_y as i32,
                target_w as i32,
                target_h as i32,
            ))
        };
        surface.sync_resize(x, y, w + inset_w, h + inset_h);
        // WM_SIZE may run while GPUI's App is already borrowed.
        let _ = handle.update(cx, |_, window, cx| window.bounds_changed(cx));
        // The final placement determines DPI. Set icons before the taskbar sees the window.
        entry.sync_taskbar_icon(state.read(cx).theme);
        self.entries.push(entry);
        let mut reveal_key = None;
        if animate {
            let flight = self.flight(cx, id, false);
            if crate::fluid::panel(id) {
                // Keep the source visible while the new HWND is clipped for its first paint.
                reveal_key = cx
                    .default_global::<crate::fluid::Triggers>()
                    .active
                    .remove(&id)
                    .filter(|_| flight.is_some());
            }
            if let Some(f) = flight {
                let _ = handle.update(cx, |_, window, cx| {
                    f.set_bounds(f.canvas(), window, cx);
                    vxe_win::hwnd::Surface::from_raw(f.hwnd).thumbnail_clip(f.panel_clip());
                });
            }
            state.update(cx, |app, _| {
                if let Some(entry) = app.window_motion.get_mut(&id) {
                    entry.window = Some(handle);
                    entry.flight = flight;
                }
            });
        }
        self.last_window_gone = None;
        surface.show(activate);
        // A clipped window may not receive a desktop-initiated paint, even if
        // activation was requested. Wake the first draw without changing focus.
        surface.invalidate();
        state.update(cx, |_, cx| cx.notify());
        cx.spawn(async move |cx| {
            if id != SurfaceId::Main {
                let ready = ready.clone();
                cx.update(|cx| {
                    let _ = handle.update(cx, |_, window, _| {
                        window.on_next_frame(move |window, _| {
                            window.on_next_frame(move |_, _| ready.set(true));
                        });
                        window.refresh();
                    });
                });
            }
            let deadline = Instant::now() + Duration::from_millis(3000);
            while !ready.get() && Instant::now() < deadline {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
            }
            cx.update(|cx| {
                // A closed/replaced GPUI window must not act on its old HWND
                // or touch a newer window's motion generation.
                if handle.update(cx, |_, _, _| ()).is_err() {
                    crate::services::window_motion::cancel_prepared_enter(
                        cx, &state, id, enter_gate,
                    );
                    return;
                }
                if !ready.get() {
                    eprintln!("[shell] {id:?} render readiness timed out");
                    surface.hide();
                    hidden_at.set(Some(Instant::now()));
                    crate::services::window_motion::cancel_prepared_enter(
                        cx, &state, id, enter_gate,
                    );
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                    return;
                }
                if let Some(rect) = hover_anchor
                    && state.read(cx).scale_preview != Some(id)
                    && !qa_tray_hover()
                    && !winutil::cursor_pos().is_some_and(|pos| point_in_rect(rect, pos))
                {
                    surface.hide();
                    hidden_at.set(Some(Instant::now()));
                }
                if hidden_at.get().is_some() || state.read(cx).window_is_leaving(id) {
                    crate::services::window_motion::cancel_prepared_enter(
                        cx, &state, id, enter_gate,
                    );
                    return;
                }

                // The prepared frame is already painted. Drop the clip and
                // start its clock without a second show/activation call.
                surface.clear_shape();
                if let Some(key) = reveal_key
                    && !cx.reduce_motion()
                {
                    cx.default_global::<crate::fluid::Triggers>()
                        .active
                        .insert(id, key);
                }
                first_frame_shown.set(true);
                crate::services::window_motion::release_prepared_enter(cx, &state, id, enter_gate);
                println!(
                    "[shell] {id:?} revealed (+{:.1} ms)",
                    create_start.elapsed().as_secs_f64() * 1000.0
                );
            });
        })
        .detach();
    }

    /// Whether a logical surface is currently visible (not hidden / reaped).
    pub fn surface_visible(&self, id: SurfaceId) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.id == id && entry.hidden_at.get().is_none())
    }

    pub fn popup_focused(&self) -> Option<bool> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.id == SurfaceId::Popup && entry.hidden_at.get().is_none())?;
        if !entry.first_frame_shown.get() || !Surface::from_raw(entry.hwnd).is_visible() {
            return None;
        }
        // SAFETY: GetForegroundWindow takes no arguments and the HWND is only compared.
        let foreground = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        Some(foreground.0 as isize == entry.hwnd)
    }

    /// Outer screen rect of a visible surface (physical pixels).
    pub fn motion_window(&self, id: SurfaceId) -> Option<AnyWindowHandle> {
        self.entries
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| entry.handle)
    }

    pub fn surface_rect(&self, id: SurfaceId) -> Option<(i32, i32, i32, i32)> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.id == id && entry.hidden_at.get().is_none())?;
        let rect = Surface::from_raw(entry.hwnd).outer_rect()?;
        Some((rect.left, rect.top, rect.right, rect.bottom))
    }

    pub fn relayout_surface(&mut self, cx: &mut App, id: SurfaceId) {
        self.resize_surface(cx, id, None);
    }

    pub fn refresh_tray_card_sizes(
        &mut self,
        cx: &mut App,
        popup_rows: usize,
        tooltip_rows: usize,
    ) {
        for (id, rows) in [
            (SurfaceId::Popup, popup_rows),
            (SurfaceId::Tooltip, tooltip_rows),
        ] {
            self.resize_surface(cx, id, Some(rows));
        }
    }

    fn resize_surface(&mut self, cx: &mut App, id: SurfaceId, rows: Option<usize>) {
        let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.id == id && entry.hidden_at.get().is_none())
        else {
            return;
        };
        let app = self.state.read(cx);
        let store = &app.store;
        let entry = &self.entries[index];
        let Some(scale) = scale_for_surface(
            id,
            store.ui_scale(),
            store.popup_scale(),
            store.tip_scale(),
            store.alert_scale(),
        ) else {
            return;
        };
        let row_count = rows.unwrap_or(entry.rows);
        let (width, height) = entry.spec.resolve_size(SizeInputs::new(row_count, scale));
        let tray = self.tray_bounds(entry.spec, width, height, app.scale_preview == Some(id));
        let entry = &mut self.entries[index];
        entry.rows = row_count;
        let surface = Surface::from_raw(entry.hwnd);
        if let Some(rect) = surface.outer_rect() {
            let (inset_w, inset_h) = surface.frame_inset().unwrap_or((0, 0));
            let dpi = f64::from(surface.scale_factor());
            if let Some((x, y, w, h)) = tray {
                if (x, y, w + inset_w, h + inset_h)
                    != (rect.left, rect.top, rect.width(), rect.height())
                {
                    surface.move_resize(x, y, w + inset_w, h + inset_h);
                    let _ = entry
                        .handle
                        .update(cx, |_, window, cx| window.bounds_changed(cx));
                }
                return;
            }
            let w = (width * dpi).round() as i32 + inset_w;
            let h = (height * dpi).round() as i32 + inset_h;
            if (w, h) == (rect.width(), rect.height()) {
                return;
            }
            let (x, y, _, _) =
                centered_resize((rect.left, rect.top, rect.right, rect.bottom), w, h);
            surface.move_resize(x, y, w, h);
            let _ = entry
                .handle
                .update(cx, |_, window, cx| window.bounds_changed(cx));
        }
    }

    /// Tray icon rect (physical pixels), used by the hover service.
    pub fn tray_rect(&self) -> Option<(i32, i32, i32, i32)> {
        self.tray.as_ref().and_then(|tray| tray.icon_rect())
    }

    pub fn hide(&mut self, id: SurfaceId) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            Surface::from_raw(entry.hwnd).hide();
            entry.hidden_at.set(Some(Instant::now()));
            println!("[shell] hidden {:?} hwnd=0x{:X}", id, entry.hwnd);
        }
    }

    pub fn close_surface(&mut self, cx: &mut App, id: SurfaceId) {
        self.hide(id);
        if let Some(index) = self.entries.iter().position(|entry| entry.id == id) {
            let entry = self.entries.remove(index);
            let _ = entry
                .handle
                .update(cx, |_, window, _| window.remove_window());
        }
    }

    pub fn hide_all(&mut self) {
        let ids: Vec<SurfaceId> = self.entries.iter().map(|entry| entry.id).collect();
        for id in ids {
            self.hide(id);
        }
    }

    pub fn close_all(&mut self, cx: &mut App) {
        for entry in self.entries.drain(..) {
            let _ = entry
                .handle
                .update(cx, |_, window, _| window.remove_window());
        }
        if self.last_window_gone.is_none() {
            self.last_window_gone = Some(Instant::now());
        }
    }

    /// Destroy closed / hidden windows and report whether the GPU should detach.
    ///
    /// A window can disappear through its own chrome (the main header close
    /// button calls `Window::remove_window`), so entries whose root view is gone
    /// are pruned before the hidden-window reaper runs.
    pub fn reap(&mut self, cx: &mut App) -> bool {
        let now = Instant::now();
        let mut dead = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            if entry.handle.update(cx, |_, _, _| ()).is_err() {
                dead.push(index);
            }
        }
        for index in dead.into_iter().rev() {
            let entry = self.entries.remove(index);
            println!(
                "[shell] window closed {:?} hwnd=0x{:X}",
                entry.id, entry.hwnd
            );
        }

        let mut remove = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            let Some(hidden_at) = entry.hidden_at.get() else {
                continue;
            };
            let Some(secs) = entry.spec.reaped_after_secs else {
                continue;
            };
            if reap_due(hidden_at, now, secs) {
                remove.push(index);
            }
        }
        for index in remove.into_iter().rev() {
            let entry = self.entries.remove(index);
            println!("[shell] reap {:?} hwnd=0x{:X}", entry.id, entry.hwnd);
            let _ = entry
                .handle
                .update(cx, |_, window, _| window.remove_window());
        }
        if self.entries.is_empty() {
            let gone = *self.last_window_gone.get_or_insert(now);
            if self.gpu_attached && now.duration_since(gone) >= GPU_IDLE {
                return true;
            }
        } else {
            self.last_window_gone = None;
        }
        false
    }

    pub fn shutdown(&mut self) {
        if let Some(tray) = self.tray.take() {
            tray.shutdown();
        }
        self.release_hotkey();
    }

    fn beside_main_anchor(&self, gap: i32) -> Option<MainAnchor> {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        };
        use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, USER_DEFAULT_SCREEN_DPI};

        let main = self
            .entries
            .iter()
            .find(|entry| entry.id == SurfaceId::Main && entry.hidden_at.get().is_none())?;
        let surface = Surface::from_raw(main.hwnd);
        let hwnd = HWND(main.hwnd as *mut _);
        // SAFETY: The HWND is borrowed from the shell's live window entry.
        if !surface.is_visible() || unsafe { IsIconic(hwnd).as_bool() } {
            return None;
        }
        let rect = surface.outer_rect()?;
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: The HWND is borrowed and the monitor info buffer has its required size.
        let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        if !unsafe { GetMonitorInfoW(monitor, &mut info).as_bool() } {
            return None;
        }
        let (mut dpi_x, mut dpi_y) = (0, 0);
        // SAFETY: The monitor comes from Win32 and both out pointers are writable.
        unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }.ok()?;
        Some(MainAnchor {
            main: winutil::Rect {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            },
            work: winutil::Rect {
                left: info.rcWork.left,
                top: info.rcWork.top,
                right: info.rcWork.right,
                bottom: info.rcWork.bottom,
            },
            dpi: dpi_x as f32 / USER_DEFAULT_SCREEN_DPI as f32,
            gap,
            // GPUI's Windows display IDs are the native HMONITOR values.
            display_id: DisplayId::new(monitor.0 as u64),
        })
    }

    fn initial_bounds(
        &self,
        cx: &mut App,
        spec: WindowSpec,
        width: f32,
        height: f32,
        override_position: Option<(f32, f32)>,
    ) -> Bounds<gpui::Pixels> {
        let size = size(px(width), px(height));
        if let Some((x, y)) = override_position {
            return Bounds::new(point(px(x), px(y)), size);
        }
        match spec.anchor {
            AnchorRule::Tray { gap } => {
                if let Some(rect) = self.tray_anchor_rect() {
                    let (x, y) = winutil::anchor_for_rect(
                        rect.0,
                        width.round() as i32,
                        height.round() as i32,
                        gap.round() as i32,
                        rect.1,
                        rect.2,
                    );
                    return Bounds::new(point(px(x as f32), px(y as f32)), size);
                }
                // Overflow / chevron rect: anchor to the cursor inside the
                // notification area instead of the window centre (plan R7).
                let cursor = if std::env::var_os("VXE_QA_HOVER").is_some() {
                    self.tray.as_ref().and_then(|tray| {
                        tray.icon_rect()
                            .map(|rect| ((rect.0 + rect.2) / 2, (rect.1 + rect.3) / 2))
                    })
                } else {
                    winutil::cursor_pos()
                };
                if let Some((cursor_x, cursor_y)) = cursor
                    && let Some((monitor, work)) =
                        winutil::monitor_and_work_area_for_point(cursor_x, cursor_y)
                {
                    let (x, y) = winutil::anchor_for_cursor(
                        (cursor_x, cursor_y),
                        width.round() as i32,
                        height.round() as i32,
                        gap.round() as i32,
                        monitor,
                        work,
                    );
                    return Bounds::new(point(px(x as f32), px(y as f32)), size);
                }
            }
            AnchorRule::Alert => {
                let (sw, sh) = winutil::primary_screen_size();
                let work = winutil::monitor_and_work_area_for_point(sw / 2, sh / 2)
                    .map(|(_, work)| work)
                    .unwrap_or(winutil::Rect {
                        left: 0,
                        top: 0,
                        right: sw,
                        bottom: sh,
                    });
                let factor = winutil::system_scale_factor();
                let pw = (width * factor).round() as i32;
                let ph = (height * factor).round() as i32;
                let saved = self.state.read(cx).store.alert_pos();
                let (px_x, px_y) = match saved {
                    // `alert_pos` stores the physical window centre; clamp the
                    // frame into the work area like `saved_alert_position`.
                    Some((cx_, cy_)) => {
                        let max_x = (work.right - pw).max(work.left);
                        let max_y = (work.bottom - ph).max(work.top);
                        (
                            (cx_ - pw / 2).clamp(work.left, max_x),
                            (cy_ - ph / 2).clamp(work.top, max_y),
                        )
                    }
                    None => (
                        work.left + (work.width() - pw) / 2,
                        work.bottom - ph + (20.0 * factor).round() as i32,
                    ),
                };
                return Bounds::new(
                    point(px(px_x as f32 / factor), px(px_y as f32 / factor)),
                    size,
                );
            }
            _ => {}
        }
        Bounds::centered(None, size, cx)
    }

    fn tray_bounds(
        &self,
        spec: WindowSpec,
        width: f64,
        height: f64,
        held: bool,
    ) -> Option<(i32, i32, i32, i32)> {
        let AnchorRule::Tray { gap } = spec.anchor else {
            return None;
        };
        let anchor = if held {
            self.tray_rect().or_else(winutil::notification_area_rect)
        } else {
            self.tray_anchor_rect()
                .map(|(r, _, _)| (r.left, r.top, r.right, r.bottom))
        }?;
        let (left, top, right, bottom) = anchor;
        let (cx, cy) = ((left + right) / 2, (top + bottom) / 2);
        let (monitor, work) = winutil::monitor_and_work_area_for_point(cx, cy)?;
        let dpi = f64::from(winutil::scale_for_point(cx, cy));
        let (w, h, gap) = (
            (width * dpi).round() as i32,
            (height * dpi).round() as i32,
            (gap * dpi).round() as i32,
        );
        let (x, y) = winutil::anchor_for_rect(
            winutil::Rect {
                left,
                top,
                right,
                bottom,
            },
            w,
            h,
            gap,
            monitor,
            work,
        );
        Some((x, y, w, h))
    }

    fn tray_anchor_rect(&self) -> Option<(winutil::Rect, winutil::Rect, winutil::Rect)> {
        let tray = self.tray.as_ref()?;
        let (left, top, right, bottom) = tray.icon_rect()?;
        let width = right - left;
        let height = bottom - top;
        if rect_looks_like_chevron(width, height) {
            return None;
        }
        let rect = winutil::Rect {
            left,
            top,
            right,
            bottom,
        };
        let (monitor, work) =
            winutil::monitor_and_work_area_for_point((left + right) / 2, (top + bottom) / 2)?;
        Some((rect, monitor, work))
    }
}

fn sync_taskbar_icons(entries: &mut [Entry], theme: ThemeId) {
    for entry in entries {
        entry.sync_taskbar_icon(theme);
    }
}

#[cfg(test)]
fn is_overlay(physical: PhysicalSurface) -> bool {
    matches!(physical, PhysicalSurface::Overlay)
}

/// Sound search root for the low-battery effect (`sound/` is appended by
/// [`sound::search_dirs`]): the program dir beside the exe.
pub(crate) fn alert_sound_dirs() -> Vec<PathBuf> {
    sound::search_dirs(Some(&vxe_core::config::program_dir()), None, None)
}

pub(crate) fn qa_tray_hover() -> bool {
    cfg!(debug_assertions) && std::env::var_os("VXE_QA_HOVER").is_some()
}

pub(crate) fn point_in_rect(
    (left, top, right, bottom): (i32, i32, i32, i32),
    (x, y): (i32, i32),
) -> bool {
    x >= left && x < right && y >= top && y < bottom
}

fn should_enter(spec: WindowSpec, reduced_motion: bool) -> bool {
    spec.enter == EnterMotion::Window && !reduced_motion
}

fn reap_due(hidden_at: Instant, now: Instant, secs: u32) -> bool {
    now.duration_since(hidden_at) >= Duration::from_secs(secs as u64)
}

/// Create the GPUI window for one physical surface and return its type-erased handle.
#[allow(clippy::too_many_arguments)]
fn open_root(
    cx: &mut App,
    spec: WindowSpec,
    kind: ViewKind,
    bounds: Bounds<gpui::Pixels>,
    display_id: Option<DisplayId>,
    hwnd_cell: Rc<Cell<isize>>,
    ready: Rc<Cell<bool>>,
    state: Entity<AppState>,
    rows: usize,
) -> AnyWindowHandle {
    let options = WindowOptions {
        display_id,
        ..window_options(spec, bounds)
    };
    match kind {
        ViewKind::Main => {
            let state = state;
            cx.open_window(options, move |window, cx| {
                hwnd_cell.set(raw_hwnd(window));
                cx.new(|cx| MainView::new(state, window, cx, ready))
            })
            .expect("open main surface")
            .into()
        }
        ViewKind::Panel(mode) => cx
            .open_window(options, move |window, cx| {
                hwnd_cell.set(raw_hwnd(window));
                cx.new(|cx| PanelView::new(state, mode, rows, window, cx))
            })
            .expect("open preview panel")
            .into(),
        ViewKind::Menu => cx
            .open_window(options, move |window, cx| {
                hwnd_cell.set(raw_hwnd(window));
                cx.new(|cx| MenuView::new(state, window, cx))
            })
            .expect("open menu surface")
            .into(),
        ViewKind::Add => cx
            .open_window(options, move |window, cx| {
                hwnd_cell.set(raw_hwnd(window));
                cx.new(|cx| AddView::new(state, window, cx))
            })
            .expect("open add surface")
            .into(),
        ViewKind::Inspector => cx
            .open_window(options, move |window, cx| {
                hwnd_cell.set(raw_hwnd(window));
                cx.new(|cx| InspectorView::new(state, window, cx))
            })
            .expect("open inspector surface")
            .into(),
        ViewKind::Bg => cx
            .open_window(options, move |window, cx| {
                hwnd_cell.set(raw_hwnd(window));
                cx.new(|cx| BgEditorView::new(state, window, cx))
            })
            .expect("open bg surface")
            .into(),
        ViewKind::Notification => cx
            .open_window(options, move |window, cx| {
                hwnd_cell.set(raw_hwnd(window));
                cx.new(|cx| NotificationView::new(state, window, cx))
            })
            .expect("open notification surface")
            .into(),
    }
}

fn window_options(spec: WindowSpec, bounds: Bounds<gpui::Pixels>) -> WindowOptions {
    let kind = if spec.is_popup() {
        GpuiWindowKind::PopUp
    } else {
        GpuiWindowKind::Normal
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("VXE".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        focus: false,
        show: false,
        kind,
        is_movable: false,
        is_resizable: false,
        is_minimizable: spec.id == SurfaceId::Main,
        window_background: WindowBackgroundAppearance::Transparent,
        window_decorations: Some(WindowDecorations::Client),
        ..Default::default()
    }
}

struct CaptionDrag {
    window: gpui::AnyWindowHandle,
    anchor: gpui::Point<Pixels>,
}

#[derive(Default)]
struct CaptionDragState(Option<CaptionDrag>);
impl gpui::Global for CaptionDragState {}

pub(crate) fn drag_caption(event: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App) {
    cx.set_global(CaptionDragState(Some(CaptionDrag {
        window: Window::window_handle(window),
        anchor: event.position,
    })));
}

pub(crate) fn track_caption_drag(window: &mut Window) {
    window.on_mouse_event(|event: &gpui::MouseMoveEvent, phase, window, cx| {
        if phase != gpui::DispatchPhase::Capture {
            return;
        }
        let Some(drag) = cx
            .try_global::<CaptionDragState>()
            .and_then(|state| state.0.as_ref())
        else {
            return;
        };
        if drag.window != Window::window_handle(window) {
            return;
        }
        if event.pressed_button != Some(gpui::MouseButton::Left) {
            cx.global_mut::<CaptionDragState>().0 = None;
            return;
        }
        let delta = event.position - drag.anchor;
        let scale = window.scale_factor();
        Surface::from_raw(raw_hwnd(window)).move_by(
            (f32::from(delta.x) * scale).round() as i32,
            (f32::from(delta.y) * scale).round() as i32,
        );
    });
    window.on_mouse_event(|event: &gpui::MouseUpEvent, phase, window, cx| {
        if phase == gpui::DispatchPhase::Capture
            && event.button == gpui::MouseButton::Left
            && cx
                .try_global::<CaptionDragState>()
                .and_then(|state| state.0.as_ref())
                .is_some_and(|drag| drag.window == Window::window_handle(window))
        {
            cx.global_mut::<CaptionDragState>().0 = None;
        }
    });
}

fn raw_hwnd(window: &Window) -> isize {
    match HasWindowHandle::window_handle(window)
        .expect("window handle")
        .as_raw()
    {
        RawWindowHandle::Win32(handle) => handle.hwnd.get(),
        other => panic!("unexpected raw window handle: {other:?}"),
    }
}

/// GPUI rejects bounds whose centre is outside a monitor and replaces them with
/// a 1536×1095 default window, so cold creation must use the final target rect.
fn creation_bounds(target: Bounds<Pixels>) -> Bounds<Pixels> {
    target
}

fn scale_for_surface(id: SurfaceId, ui: f64, popup: f64, tip: f64, alert: f64) -> Option<f64> {
    match id {
        SurfaceId::Main => Some(ui),
        SurfaceId::Popup => Some(popup),
        SurfaceId::Tooltip => Some(tip),
        SurfaceId::Alert => Some(alert),
        _ => None,
    }
}

fn centered_resize(rect: (i32, i32, i32, i32), width: i32, height: i32) -> (i32, i32, i32, i32) {
    let cx = (rect.0 + rect.2) / 2;
    let cy = (rect.1 + rect.3) / 2;
    let x = cx - width / 2;
    let y = cy - height / 2;
    (x, y, x + width, y + height)
}

#[derive(Clone, Copy)]
struct MainAnchor {
    main: winutil::Rect,
    work: winutil::Rect,
    dpi: f32,
    gap: i32,
    display_id: DisplayId,
}

impl MainAnchor {
    fn placement(
        self,
        width: f64,
        height: f64,
        (inset_w, inset_h): (i32, i32),
    ) -> (i32, i32, i32, i32) {
        let dpi = f64::from(self.dpi);
        let w = ((width * dpi).round() as i32).min((self.work.width() - inset_w).max(1));
        let h = ((height * dpi).round() as i32)
            .min((self.work.bottom - self.work.top - inset_h).max(1));
        let (x, y) = if self.gap == 0 {
            let center = |a: i32, b: i32, lo: i32, hi: i32, len: i32| {
                ((a + b - len) / 2).clamp(lo, (hi - len).max(lo))
            };
            (
                center(
                    self.main.left,
                    self.main.right,
                    self.work.left,
                    self.work.right,
                    w + inset_w,
                ),
                center(
                    self.main.top,
                    self.main.bottom,
                    self.work.top,
                    self.work.bottom,
                    h + inset_h,
                ),
            )
        } else {
            beside_main(self.main, self.work, (w + inset_w, h + inset_h), self.gap)
        };
        (x, y, w, h)
    }
}

fn beside_main(
    main: winutil::Rect,
    work: winutil::Rect,
    (width, height): (i32, i32),
    gap: i32,
) -> (i32, i32) {
    let right = main.right + gap;
    let left = main.left - gap - width;
    let max_x = (work.right - width).max(work.left);
    let max_y = (work.bottom - height).max(work.top);
    let x = if right > max_x && left >= work.left {
        left
    } else {
        right
    };
    let y = main.top + (main.bottom - main.top - height) / 2;
    (x.clamp(work.left, max_x), y.clamp(work.top, max_y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspector_opens_beside_main_within_its_monitor_work_area() {
        let rect = |left, top, right, bottom| winutil::Rect {
            left,
            top,
            right,
            bottom,
        };
        let work = rect(0, 0, 1920, 1040);
        let cases = [
            (
                "right",
                rect(400, 300, 1200, 900),
                work,
                (400, 630),
                (1212, 285),
            ),
            (
                "left",
                rect(900, 300, 1700, 900),
                work,
                (400, 630),
                (488, 285),
            ),
            (
                "neither side",
                rect(220, 300, 1750, 900),
                work,
                (400, 630),
                (1520, 285),
            ),
            (
                "bottom edge",
                rect(400, 780, 1200, 1020),
                work,
                (400, 630),
                (1212, 410),
            ),
            (
                "top taskbar on a monitor to the left",
                rect(-1690, 48, -890, 848),
                rect(-1920, 48, 0, 1080),
                (600, 945),
                (-878, 48),
            ),
        ];
        for (name, main, work, size, expected) in cases {
            assert_eq!(beside_main(main, work, size, 12), expected, "{name}");
        }
    }

    #[test]
    fn inspector_uses_monitor_dpi_and_caps_the_outer_frame_to_the_work_area() {
        let mut anchor = MainAnchor {
            main: winutil::Rect {
                left: -1690,
                top: 90,
                right: -890,
                bottom: 540,
            },
            work: winutil::Rect {
                left: -1920,
                top: 42,
                right: 0,
                bottom: 1080,
            },
            dpi: 1.5,
            gap: 12,
            display_id: DisplayId::new(0),
        };
        assert_eq!(anchor.placement(400.0, 630.0, (4, 8)), (-878, 42, 600, 945));
        anchor.work.bottom = 680;
        assert_eq!(anchor.placement(400.0, 630.0, (4, 8)), (-878, 42, 600, 630));
    }

    #[test]
    fn shared_wallpaper_reuses_pixels_only_while_owned() {
        let first = shared_wallpaper().expect("the built-in wallpaper asset should decode");
        let second = shared_wallpaper().expect("a live wallpaper should be available");
        assert!(
            Arc::ptr_eq(&first, &second),
            "live views must share one image"
        );

        let weak = Arc::downgrade(&first);
        drop(first);
        drop(second);
        assert!(
            weak.upgrade().is_none(),
            "the cache must not own the pixels"
        );
    }

    #[test]
    fn main_and_tray_windows_share_enter_policy_but_alert_keeps_its_timeline() {
        for id in [SurfaceId::Main, SurfaceId::Popup, SurfaceId::Tooltip] {
            assert!(should_enter(window_spec(id), false), "{id:?}");
            assert!(!should_enter(window_spec(id), true), "{id:?}");
        }
        assert!(!should_enter(window_spec(SurfaceId::Alert), false));
    }

    #[test]
    fn icon_sync_skips_unavailable_and_non_taskbar_windows_and_caches_per_window() {
        use windows::Win32::Foundation::{HWND, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, ICON_BIG, ICON_SMALL, SendMessageW, WM_GETICON,
            WS_EX_NOACTIVATE, WS_POPUP,
        };
        use windows::core::w;

        struct HiddenWindow(HWND);
        impl HiddenWindow {
            fn new() -> Self {
                // SAFETY: STATIC is a system class; the window starts hidden and cannot activate.
                let hwnd = unsafe {
                    CreateWindowExW(
                        WS_EX_NOACTIVATE,
                        w!("STATIC"),
                        w!(""),
                        WS_POPUP,
                        0,
                        0,
                        100,
                        100,
                        None,
                        None,
                        None,
                        None,
                    )
                }
                .expect("create hidden icon test window");
                Self(hwnd)
            }

            fn icons(&self) -> [isize; 2] {
                [ICON_BIG, ICON_SMALL].map(|kind| {
                    // SAFETY: This test owns the HWND on the current thread.
                    unsafe { SendMessageW(self.0, WM_GETICON, Some(WPARAM(kind as usize)), None) }.0
                })
            }
        }
        impl Drop for HiddenWindow {
            fn drop(&mut self) {
                // SAFETY: This test owns the HWND on the current thread.
                let _ = unsafe { DestroyWindow(self.0) };
            }
        }

        let entry = |id, hwnd| {
            let spec = window_spec(id);
            Entry {
                id,
                physical: spec.physical,
                kind: ViewKind::for_surface(id),
                spec,
                // Icon sync only uses the HWND, not the GPUI window handle.
                handle: gpui::WindowHandle::<MainView>::new(gpui::WindowId::default()).into(),
                hwnd,
                window_icons: None,
                hidden_at: Rc::new(Cell::new(None)),
                first_frame_shown: Rc::new(Cell::new(false)),
                rows: 1,
            }
        };
        // Drop the native windows before the entries that own the icons.
        let mut entries = vec![entry(SurfaceId::Main, 0)];
        let cases = [
            (SurfaceId::Main, true),
            (SurfaceId::Menu, false),
            (SurfaceId::Add, true),
            (SurfaceId::Popup, false),
            (SurfaceId::Inspector, true),
            (SurfaceId::Tooltip, false),
            (SurfaceId::Bg, true),
            (SurfaceId::Alert, false),
        ];
        let windows = cases.map(|_| HiddenWindow::new());
        entries.extend(
            cases
                .into_iter()
                .zip(&windows)
                .map(|((id, _), window)| entry(id, window.0.0 as isize)),
        );

        sync_taskbar_icons(&mut entries, ThemeId::Light);
        let light = windows.each_ref().map(HiddenWindow::icons);
        for ((id, taskbar), icons) in cases.into_iter().zip(light) {
            assert_eq!(icons.map(|icon| icon != 0), [taskbar; 2], "{id:?}");
        }
        assert!(
            entries[0].window_icons.is_none(),
            "zero-DPI entry must stay uncached"
        );

        // Simulate a monitor change by making Add's cached DPI stale.
        let add = entries
            .iter_mut()
            .find(|entry| entry.id == SurfaceId::Add)
            .unwrap();
        add.window_icons.as_mut().unwrap().1 += 1;
        sync_taskbar_icons(&mut entries, ThemeId::Light);
        let resized = windows.each_ref().map(HiddenWindow::icons);
        for (i, (id, _)) in cases.into_iter().enumerate() {
            assert_eq!(
                resized[i] != light[i],
                id == SurfaceId::Add,
                "DPI change for {id:?}"
            );
        }

        sync_taskbar_icons(&mut entries, ThemeId::Dark);
        let dark = windows.each_ref().map(HiddenWindow::icons);
        for (i, (id, taskbar)) in cases.into_iter().enumerate() {
            assert_eq!(dark[i] != resized[i], taskbar, "theme change for {id:?}");
        }
    }

    #[test]
    fn native_window_starts_hidden_until_the_shell_can_clip_it() {
        let bounds = Bounds::new(point(px(544.), px(272.)), size(px(832.), px(576.)));
        for id in [SurfaceId::Main, SurfaceId::Popup, SurfaceId::Alert] {
            assert!(!window_options(window_spec(id), bounds).show, "{id:?}");
        }
    }

    #[test]
    fn creation_bounds_uses_the_final_target_size_on_screen() {
        let target = Bounds::new(point(px(544.), px(272.)), size(px(832.), px(576.)));
        let got = creation_bounds(target);
        assert_eq!(got.origin.x, px(544.));
        assert_eq!(got.origin.y, px(272.));
        assert_eq!(got.size.width, px(832.));
        assert_eq!(got.size.height, px(576.));
    }

    #[test]
    fn relayout_scale_uses_ui_scale_for_main() {
        assert_eq!(
            scale_for_surface(SurfaceId::Main, 1.4, 1.1, 1.2, 1.3),
            Some(1.4)
        );
        assert_eq!(
            scale_for_surface(SurfaceId::Popup, 1.4, 1.1, 1.2, 1.3),
            Some(1.1)
        );
        assert_eq!(
            scale_for_surface(SurfaceId::Tooltip, 1.4, 1.1, 1.2, 1.3),
            Some(1.2)
        );
        assert_eq!(
            scale_for_surface(SurfaceId::Alert, 1.4, 1.1, 1.2, 1.3),
            Some(1.3)
        );
        assert_eq!(scale_for_surface(SurfaceId::Bg, 1.4, 1.1, 1.2, 1.3), None);
    }

    #[test]
    fn centered_resize_keeps_the_window_centre() {
        assert_eq!(
            centered_resize((544, 272, 1376, 848), 1200, 800),
            (360, 160, 1560, 960)
        );
    }

    #[test]
    fn reap_after_spec_seconds() {
        let base = Instant::now();
        assert!(!reap_due(base, base + Duration::from_secs(4), 5));
        assert!(reap_due(base, base + Duration::from_secs(5), 5));
        assert!(!reap_due(base, base + Duration::from_secs(1), 2));
        assert!(reap_due(base, base + Duration::from_secs(2), 2));
    }

    #[test]
    fn overlay_is_the_shared_physical_surface() {
        assert!(is_overlay(PhysicalSurface::Overlay));
        assert!(!is_overlay(PhysicalSurface::Main));
        assert_eq!(SurfaceId::Popup.physical(), PhysicalSurface::Overlay);
        assert_eq!(SurfaceId::Tooltip.physical(), PhysicalSurface::Overlay);
    }

    #[test]
    fn main_hosts_the_real_view() {
        assert_eq!(ViewKind::for_surface(SurfaceId::Main), ViewKind::Main);
        assert_eq!(
            ViewKind::for_surface(SurfaceId::Popup),
            ViewKind::Panel(PanelMode::Preview)
        );
        assert_eq!(
            ViewKind::for_surface(SurfaceId::Tooltip),
            ViewKind::Panel(PanelMode::Hover)
        );
        assert_eq!(ViewKind::for_surface(SurfaceId::Menu), ViewKind::Menu);
        assert_eq!(ViewKind::for_surface(SurfaceId::Add), ViewKind::Add);
        assert_eq!(
            ViewKind::for_surface(SurfaceId::Inspector),
            ViewKind::Inspector
        );
        assert_eq!(ViewKind::for_surface(SurfaceId::Bg), ViewKind::Bg);
        assert_eq!(
            ViewKind::for_surface(SurfaceId::Alert),
            ViewKind::Notification,
            "the alert surface hosts the notification capsule"
        );
    }

    #[test]
    fn new_views_keep_the_fixed_surface_specs() {
        let cases = [
            (SurfaceId::Add, (459.0, 586.5)),
            (SurfaceId::Inspector, (400.0, 630.0)),
            (SurfaceId::Bg, (400.0, 630.0)),
        ];
        for (id, want) in cases {
            let spec = window_spec(id);
            let got = spec.resolve_size(SizeInputs::new(1, 1.25));
            assert_eq!(got, want, "{id:?}");
            assert!(spec.is_normal(), "{id:?}");
            assert!(spec.taskbar, "{id:?}");
            assert_eq!(spec.reaped_after_secs, Some(5), "{id:?}");
            assert_eq!(spec.physical, id.physical(), "{id:?}");
        }
        assert_eq!(
            window_spec(SurfaceId::Inspector).anchor,
            AnchorRule::BesideMain { gap: 12.0 }
        );
        assert_eq!(
            window_spec(SurfaceId::Bg).anchor,
            AnchorRule::BesideMain { gap: 12.0 }
        );
        assert_eq!(window_spec(SurfaceId::Add).anchor, AnchorRule::Center);
    }
}
