//! Global hotkey pipeline (`RegisterHotKey` on a hidden top-level window).
//!
//! One thread owns a hidden `WS_POPUP` window, the message loop and the
//! registration. `WM_HOTKEY` becomes [`HotkeyEvent::Pressed`] over the returned
//! receiver. Rebinding follows the old app's rule: the new combination is
//! registered first and the old one is unregistered **only after success**, so a
//! conflict leaves the working hotkey untouched.
//!
//! `RegisterHotKey`/`UnregisterHotKey` come from `Win32_UI_Input_KeyboardAndMouse`
//! which the workspace `windows` feature set does not enable; the two imports are
//! declared here instead of widening the shared feature list.
//!
//! Combination syntax (the format the settings recorder writes):
//! `ctrl+alt+d`, `ctrl+shift+f1`, single keys (`d`, `5`, `f9`) and named keys
//! (`space`, `up`, `down`, `left`, `right`, `enter`, `tab`, `home`, `end`,
//! `pageup`, `pagedown`, `insert`, `delete`, `esc`). Parsing is case-insensitive;
//! [`HotkeyCombo::display`] emits canonical `Ctrl+Alt+D`.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG,
    PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage, UnregisterClassW, WM_APP,
    WM_CLOSE, WM_DESTROY, WM_HOTKEY, WNDCLASSW, WNDPROC, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_POPUP,
};
use windows::core::PCWSTR;

/// `MOD_ALT` (`MOD_*` modifier bits as passed to `RegisterHotKey`).
pub const MOD_ALT: u32 = 0x0001;
/// `MOD_CONTROL`.
pub const MOD_CONTROL: u32 = 0x0002;
/// `MOD_SHIFT`.
pub const MOD_SHIFT: u32 = 0x0004;
/// `MOD_WIN`.
pub const MOD_WIN: u32 = 0x0008;

/// Added by the pipeline, not stored in [`HotkeyCombo::modifiers`]: holding the
/// key does not repeat `WM_HOTKEY`.
const MOD_NOREPEAT: u32 = 0x4000;

const WM_APP_WAKE: u32 = WM_APP + 1;
const HOTKEY_ID_A: i32 = 1;
const HOTKEY_ID_B: i32 = 2;
const REPLY_TIMEOUT: Duration = Duration::from_secs(2);
const START_TIMEOUT: Duration = Duration::from_secs(5);

static CLASS_SEQ: AtomicU32 = AtomicU32::new(0);

#[link(name = "user32")]
unsafe extern "system" {
    #[link_name = "RegisterHotKey"]
    fn register_hot_key_raw(hwnd: *mut c_void, id: i32, modifiers: u32, vk: u32) -> i32;
    #[link_name = "UnregisterHotKey"]
    fn unregister_hot_key_raw(hwnd: *mut c_void, id: i32) -> i32;
}

/// A parsed modifier + key combination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HotkeyCombo {
    /// `MOD_ALT | MOD_CONTROL | MOD_SHIFT | MOD_WIN` bits.
    pub modifiers: u32,
    /// Win32 virtual-key code (`'D'` = `0x44`, `F1` = `0x70` …).
    pub vk: u32,
}

impl HotkeyCombo {
    /// Parses the settings syntax. `None` for empty input, unknown keys,
    /// duplicate modifiers, or more than one main key.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut modifiers = 0u32;
        let mut vk = None;
        for raw in text.split('+') {
            let token = raw.trim().to_ascii_lowercase();
            if token.is_empty() {
                return None;
            }
            if let Some(bit) = modifier_bit(&token) {
                if modifiers & bit != 0 {
                    return None; // duplicate modifier
                }
                modifiers |= bit;
                continue;
            }
            if vk.is_some() {
                return None; // more than one main key
            }
            vk = Some(vk_from_token(&token)?);
        }
        Some(Self { modifiers, vk: vk? })
    }

    /// Canonical display form, e.g. `Ctrl+Alt+D`, `Ctrl+Shift+F1`,
    /// `Ctrl+Alt+Win+PageUp`. Unknown virtual keys render as `VK_XX`.
    #[must_use]
    pub fn display(&self) -> String {
        let mut parts = Vec::with_capacity(5);
        if self.modifiers & MOD_CONTROL != 0 {
            parts.push("Ctrl");
        }
        if self.modifiers & MOD_ALT != 0 {
            parts.push("Alt");
        }
        if self.modifiers & MOD_SHIFT != 0 {
            parts.push("Shift");
        }
        if self.modifiers & MOD_WIN != 0 {
            parts.push("Win");
        }
        let key = key_label(self.vk);
        parts.push(&key);
        parts.join("+")
    }
}

/// Global hotkey events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    Pressed,
}

/// Hotkey startup / command errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyError {
    /// `RegisterHotKey` failed, typically because another process owns the combo.
    Conflict,
    /// The hotkey thread could not be spawned.
    Spawn(String),
    /// Hidden window setup failed.
    Window(String),
    /// The thread did not answer the startup handshake.
    StartupTimeout,
}

impl std::fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Conflict => write!(f, "hotkey is already registered by another application"),
            Self::Spawn(message) => write!(f, "spawn hotkey thread failed: {message}"),
            Self::Window(message) => write!(f, "hotkey window setup failed: {message}"),
            Self::StartupTimeout => write!(f, "hotkey thread did not signal ready in time"),
        }
    }
}

impl std::error::Error for HotkeyError {}

/// Registration primitive used by [`rebind_binding`]. Implemented by the hotkey
/// thread over Win32; tests use a recording mock.
pub trait HotkeyBinding {
    /// Attempts to register `combo` under a free id. `None` means the OS refused
    /// it (conflict) and nothing changed.
    fn register(&mut self, combo: HotkeyCombo) -> Option<u32>;
    /// Unregisters a previously returned id.
    fn unregister(&mut self, id: u32);
}

/// Register-first rebinding policy. Returns `true` when `next` is active.
///
/// * `next` equal to the active combo is a no-op success.
/// * On conflict the previous registration is untouched.
/// * On success the previous registration is retired.
pub fn rebind_binding(
    active: &mut Option<(HotkeyCombo, u32)>,
    next: HotkeyCombo,
    binding: &mut impl HotkeyBinding,
) -> bool {
    if active.is_some_and(|(current, _)| current == next) {
        return true;
    }
    let Some(id) = binding.register(next) else {
        return false;
    };
    if let Some((_, old_id)) = active.take() {
        binding.unregister(old_id);
    }
    *active = Some((next, id));
    true
}

/// A hotkey handle. `rebind` and `shutdown` are serialized on the hotkey thread.
pub struct HotkeyHandle {
    commands: Sender<HotkeyCommand>,
    hwnd: isize,
    join: Option<JoinHandle<()>>,
}

impl HotkeyHandle {
    /// Registers `combo`, keeping the current one on conflict.
    pub fn rebind(&self, combo: HotkeyCombo) -> bool {
        let (reply, reply_rx) = mpsc::channel();
        if self
            .commands
            .send(HotkeyCommand::Rebind { combo, reply })
            .is_err()
        {
            return false;
        }
        wake(self.hwnd);
        reply_rx.recv_timeout(REPLY_TIMEOUT).unwrap_or(false)
    }

    /// Unregisters the hotkey, destroys the hidden window and stops the thread.
    pub fn shutdown(mut self) {
        self.stop();
    }

    fn stop(&mut self) {
        let Some(join) = self.join.take() else {
            return;
        };
        let _ = self.commands.send(HotkeyCommand::Shutdown);
        wake(self.hwnd);
        let _ = join.join();
        self.hwnd = 0;
    }
}

impl Drop for HotkeyHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Starts the hotkey thread with `combo` already registered.
pub fn start(combo: HotkeyCombo) -> Result<(HotkeyHandle, Receiver<HotkeyEvent>), HotkeyError> {
    let (ready_tx, ready_rx) = mpsc::channel::<Result<isize, HotkeyError>>();
    let (events_tx, events_rx) = mpsc::channel::<HotkeyEvent>();
    let (commands_tx, commands_rx) = mpsc::channel::<HotkeyCommand>();

    let join = thread::Builder::new()
        .name("vxe-hotkey".to_owned())
        .spawn(move || hotkey_thread(combo, commands_rx, events_tx, ready_tx))
        .map_err(|error| HotkeyError::Spawn(error.to_string()))?;

    match ready_rx.recv_timeout(START_TIMEOUT) {
        Ok(Ok(hwnd)) => Ok((
            HotkeyHandle {
                commands: commands_tx,
                hwnd,
                join: Some(join),
            },
            events_rx,
        )),
        Ok(Err(error)) => {
            let _ = join.join();
            Err(error)
        }
        Err(_) => Err(HotkeyError::StartupTimeout),
    }
}

enum HotkeyCommand {
    Rebind {
        combo: HotkeyCombo,
        reply: Sender<bool>,
    },
    Shutdown,
}

thread_local! {
    static HOTKEY: RefCell<Option<HotkeyState>> = const { RefCell::new(None) };
}

struct HotkeyState {
    window: HiddenWindow,
    binding: Binding,
    active: Option<(HotkeyCombo, u32)>,
    commands: Receiver<HotkeyCommand>,
    events: Sender<HotkeyEvent>,
}

impl HotkeyState {
    fn drain_commands(&mut self) -> bool {
        loop {
            let command = match self.commands.try_recv() {
                Ok(command) => command,
                Err(_) => return true,
            };
            match command {
                HotkeyCommand::Rebind { combo, reply } => {
                    let ok = rebind_binding(&mut self.active, combo, &mut self.binding);
                    let _ = reply.send(ok);
                }
                HotkeyCommand::Shutdown => return false,
            }
        }
    }
}

impl Drop for HotkeyState {
    fn drop(&mut self) {
        if let Some((_, id)) = self.active.take() {
            self.binding.unregister(id);
        }
    }
}

/// Registration state on the hotkey thread. Probe ids alternate so a new combo
/// can be tried while the old registration is still live.
struct Binding {
    hwnd: HWND,
    probe: i32,
}

impl HotkeyBinding for Binding {
    fn register(&mut self, combo: HotkeyCombo) -> Option<u32> {
        let id = self.probe;
        // SAFETY: `hwnd` is the live window owned by this thread.
        if unsafe {
            register_hot_key_raw(self.hwnd.0, id, combo.modifiers | MOD_NOREPEAT, combo.vk)
        } == 0
        {
            return None;
        }
        self.probe = if id == HOTKEY_ID_A {
            HOTKEY_ID_B
        } else {
            HOTKEY_ID_A
        };
        Some(id as u32)
    }

    fn unregister(&mut self, id: u32) {
        // SAFETY: `id` was returned by `register` on this same window.
        unsafe {
            let _ = unregister_hot_key_raw(self.hwnd.0, id as i32);
        }
    }
}

fn hotkey_thread(
    combo: HotkeyCombo,
    commands: Receiver<HotkeyCommand>,
    events: Sender<HotkeyEvent>,
    ready: Sender<Result<isize, HotkeyError>>,
) {
    let state = match build_state(combo, commands, events) {
        Ok(state) => state,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let hwnd = state.window.hwnd;
    HOTKEY.with(|slot| *slot.borrow_mut() = Some(state));
    let _ = ready.send(Ok(hwnd.0 as isize));

    message_loop();

    let taken = HOTKEY.with(|slot| slot.borrow_mut().take());
    drop(taken);
}

fn build_state(
    combo: HotkeyCombo,
    commands: Receiver<HotkeyCommand>,
    events: Sender<HotkeyEvent>,
) -> Result<HotkeyState, HotkeyError> {
    let window = HiddenWindow::create("VXE.Hotkey.", "VXE hotkey", Some(window_proc))
        .map_err(HotkeyError::Window)?;
    let mut binding = Binding {
        hwnd: window.hwnd,
        probe: HOTKEY_ID_A,
    };
    let mut active = None;
    if !rebind_binding(&mut active, combo, &mut binding) {
        return Err(HotkeyError::Conflict);
    }
    Ok(HotkeyState {
        window,
        binding,
        active,
        commands,
        events,
    })
}

fn message_loop() {
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` is a valid MSG; (None, 0, 0) retrieves all thread messages.
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if result.0 == 0 || result.0 == -1 {
            break;
        }
        // SAFETY: standard translation/dispatch for the message just retrieved.
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLOSE => {
            HOTKEY.with(|slot| {
                if let Some(state) = slot.borrow_mut().as_mut() {
                    if let Some((_, id)) = state.active.take() {
                        state.binding.unregister(id);
                    }
                    state.window.window_created = false;
                }
            });
            // SAFETY: `hwnd` belongs to this window procedure and is valid until
            // DestroyWindow returns.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: WM_DESTROY is always dispatched on the owning thread.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        WM_HOTKEY => {
            let id = wparam.0 as u32;
            HOTKEY.with(|slot| {
                if let Some(state) = slot.borrow().as_ref()
                    && state.active.is_some_and(|(_, active)| active == id)
                {
                    let _ = state.events.send(HotkeyEvent::Pressed);
                }
            });
            LRESULT(0)
        }
        WM_APP_WAKE => {
            let keep_running = HOTKEY.with(|slot| {
                slot.borrow_mut()
                    .as_mut()
                    .map(|state| state.drain_commands())
                    .unwrap_or(false)
            });
            if !keep_running {
                // SAFETY: posted to our own live window; WM_CLOSE unregisters the
                // hotkey, destroys the window and leads to PostQuitMessage.
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        _ => {
            // SAFETY: default handling for messages the pipeline does not consume.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn wake(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    // SAFETY: PostMessageW is thread-safe; a dead HWND only makes it fail.
    unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd as *mut c_void)),
            WM_APP_WAKE,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

fn modifier_bit(token: &str) -> Option<u32> {
    match token {
        "ctrl" | "control" => Some(MOD_CONTROL),
        "alt" | "option" => Some(MOD_ALT),
        "shift" => Some(MOD_SHIFT),
        "win" | "windows" | "super" | "meta" | "cmd" | "command" => Some(MOD_WIN),
        _ => None,
    }
}

fn vk_from_token(token: &str) -> Option<u32> {
    let mut characters = token.chars();
    if let (Some(character), None) = (characters.next(), characters.next()) {
        if character.is_ascii_alphabetic() {
            return Some(character.to_ascii_uppercase() as u32);
        }
        if character.is_ascii_digit() {
            return Some(character as u32);
        }
    }
    if let Some(number) = token.strip_prefix('f')
        && let Ok(number) = number.parse::<u32>()
        && (1..=24).contains(&number)
    {
        return Some(0x70 + number - 1);
    }
    Some(match token {
        "space" | "spacebar" => 0x20,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "enter" | "return" => 0x0D,
        "tab" => 0x09,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "insert" | "ins" => 0x2D,
        "delete" | "del" => 0x2E,
        "esc" | "escape" => 0x1B,
        _ => return None,
    })
}

fn key_label(vk: u32) -> String {
    if (0x30..=0x39).contains(&vk) {
        return char::from(vk as u8).to_string();
    }
    if (0x41..=0x5A).contains(&vk) {
        return char::from(vk as u8).to_string();
    }
    if (0x70..=0x87).contains(&vk) {
        return format!("F{}", vk - 0x70 + 1);
    }
    let named = match vk {
        0x20 => Some("Space"),
        0x26 => Some("Up"),
        0x28 => Some("Down"),
        0x25 => Some("Left"),
        0x27 => Some("Right"),
        0x0D => Some("Enter"),
        0x09 => Some("Tab"),
        0x24 => Some("Home"),
        0x23 => Some("End"),
        0x21 => Some("PageUp"),
        0x22 => Some("PageDown"),
        0x2D => Some("Insert"),
        0x2E => Some("Delete"),
        0x1B => Some("Esc"),
        _ => None,
    };
    named.map_or_else(|| format!("VK_{vk:02X}"), str::to_owned)
}

/// Hidden top-level `WS_POPUP` window that owns the hotkey registration.
struct HiddenWindow {
    hinstance: HINSTANCE,
    class_name: Vec<u16>,
    class_registered: bool,
    hwnd: HWND,
    window_created: bool,
}

impl HiddenWindow {
    fn create(prefix: &str, title: &str, proc: WNDPROC) -> Result<Self, String> {
        // SAFETY: a null module name requests the current process module.
        let module = unsafe { GetModuleHandleW(PCWSTR::null()) }
            .map_err(|error| format!("GetModuleHandleW: {error}"))?;
        let hinstance = HINSTANCE(module.0);

        let class_name = wide(&format!(
            "{prefix}{}",
            CLASS_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        // SAFETY: WNDCLASSW is plain data; zeroed is the documented "not set" state.
        let wndclass = WNDCLASSW {
            lpfnWndProc: proc,
            hInstance: hinstance,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: `class_name` is NUL-terminated and stays alive in `Self`.
        let atom = unsafe { RegisterClassW(&wndclass) };
        if atom == 0 {
            return Err(format!(
                "RegisterClassW: {}",
                windows::core::Error::from_thread()
            ));
        }
        let mut window = Self {
            hinstance,
            class_name,
            class_registered: true,
            hwnd: HWND::default(),
            window_created: false,
        };

        let title = wide(title);
        // SAFETY: class/title are NUL-terminated; parent None keeps this a
        // hidden top-level WS_POPUP window.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(window.class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinstance),
                None,
            )
        }
        .map_err(|error| format!("CreateWindowExW: {error}"))?;
        window.hwnd = hwnd;
        window.window_created = true;
        Ok(window)
    }
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        if self.window_created {
            self.window_created = false;
            // SAFETY: the window belongs to this thread and is not used after Drop.
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
        if self.class_registered {
            self.class_registered = false;
            // SAFETY: no windows of this class remain on this thread.
            unsafe {
                let _ = UnregisterClassW(PCWSTR(self.class_name.as_ptr()), Some(self.hinstance));
            }
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ctrl_alt_d_reads_win32_bits() {
        let combo = HotkeyCombo::parse("ctrl+alt+d").expect("valid combo");
        assert_eq!(combo.modifiers, MOD_CONTROL | MOD_ALT);
        assert_eq!(combo.vk, u32::from(b'D'));
        assert_eq!(combo.display(), "Ctrl+Alt+D");
    }

    #[test]
    fn parse_normalizes_case_and_whitespace() {
        for text in ["Ctrl+Alt+D", "CTRL+ALT+d", " ctrl + alt + d "] {
            let combo = HotkeyCombo::parse(text).expect("case-insensitive parse");
            assert_eq!(combo.modifiers, MOD_CONTROL | MOD_ALT);
            assert_eq!(combo.vk, u32::from(b'D'));
            assert_eq!(combo.display(), "Ctrl+Alt+D");
        }
    }

    #[test]
    fn parse_supports_letters_digits_and_f1_to_f24() {
        assert_eq!(HotkeyCombo::parse("d").unwrap().vk, 0x44);
        assert_eq!(HotkeyCombo::parse("5").unwrap().vk, 0x35);
        assert_eq!(HotkeyCombo::parse("f1").unwrap().vk, 0x70);
        assert_eq!(HotkeyCombo::parse("f12").unwrap().vk, 0x7B);
        assert_eq!(HotkeyCombo::parse("f13").unwrap().vk, 0x7C);
        assert_eq!(HotkeyCombo::parse("f24").unwrap().vk, 0x87);
        assert_eq!(
            HotkeyCombo::parse("ctrl+shift+f1").unwrap().modifiers,
            MOD_CONTROL | MOD_SHIFT
        );
        assert_eq!(
            HotkeyCombo::parse("ctrl+shift+f1").unwrap().display(),
            "Ctrl+Shift+F1"
        );
    }

    #[test]
    fn parse_supports_named_keys_from_the_settings_recorder() {
        let cases = [
            ("ctrl+space", 0x20),
            ("alt+up", 0x26),
            ("ctrl+down", 0x28),
            ("shift+left", 0x25),
            ("ctrl+right", 0x27),
            ("ctrl+enter", 0x0D),
            ("alt+tab", 0x09),
            ("ctrl+home", 0x24),
            ("ctrl+end", 0x23),
            ("ctrl+pageup", 0x21),
            ("ctrl+pagedown", 0x22),
            ("shift+insert", 0x2D),
            ("shift+delete", 0x2E),
            ("ctrl+esc", 0x1B),
        ];
        for (text, vk) in cases {
            let combo = HotkeyCombo::parse(text).unwrap_or_else(|| panic!("parse {text}"));
            assert_eq!(combo.vk, vk, "{text}");
        }
    }

    #[test]
    fn parse_rejects_invalid_input() {
        for text in [
            "",
            "   ",
            "ctrl+",
            "+d",
            "d+e",
            "ctrl+ctrl+d",
            "ctrl+alt",
            "ctrl+unknown",
            "f0",
            "f25",
            "f1x",
            "ctrl+alt+super+hyper+d",
            "ctrl+д",
        ] {
            assert_eq!(HotkeyCombo::parse(text), None, "must reject {text:?}");
        }
    }

    #[test]
    fn display_canonicalizes_modifier_order() {
        let combo = HotkeyCombo {
            modifiers: MOD_WIN | MOD_SHIFT | MOD_ALT | MOD_CONTROL,
            vk: 0x21,
        };
        assert_eq!(combo.display(), "Ctrl+Alt+Shift+Win+PageUp");
        assert_eq!(HotkeyCombo::parse(&combo.display()).unwrap(), combo);
    }

    #[test]
    fn display_round_trips_every_valid_combo_shape() {
        for text in [
            "ctrl+alt+d",
            "ctrl+shift+f1",
            "alt+f24",
            "d",
            "5",
            "ctrl+space",
            "ctrl+alt+super+pageup",
            "shift+insert",
            "ctrl+esc",
        ] {
            let combo = HotkeyCombo::parse(text).unwrap_or_else(|| panic!("parse {text}"));
            let display = combo.display();
            assert_eq!(
                HotkeyCombo::parse(&display),
                Some(combo),
                "display {display:?} must parse back"
            );
        }
    }

    #[test]
    fn display_unknown_vk_is_stable_but_not_parseable() {
        let combo = HotkeyCombo {
            modifiers: MOD_ALT,
            vk: 0xFE,
        };
        assert_eq!(combo.display(), "Alt+VK_FE");
        assert_eq!(HotkeyCombo::parse(&combo.display()), None);
    }

    #[derive(Default)]
    struct MockBinding {
        attempted: Vec<HotkeyCombo>,
        registered: Vec<HotkeyCombo>,
        unregistered: Vec<u32>,
        fail: bool,
        next_id: u32,
    }

    impl HotkeyBinding for MockBinding {
        fn register(&mut self, combo: HotkeyCombo) -> Option<u32> {
            self.attempted.push(combo);
            if self.fail {
                return None;
            }
            let id = self.next_id;
            self.next_id += 1;
            self.registered.push(combo);
            Some(id)
        }

        fn unregister(&mut self, id: u32) {
            self.unregistered.push(id);
        }
    }

    fn combo(modifiers: u32, vk: u32) -> HotkeyCombo {
        HotkeyCombo { modifiers, vk }
    }

    #[test]
    fn rebind_first_registers_then_retires_the_old_id() {
        let old = combo(MOD_CONTROL | MOD_ALT, 0x44);
        let next = combo(MOD_CONTROL | MOD_SHIFT, 0x70);
        let mut mock = MockBinding {
            next_id: 7,
            ..Default::default()
        };
        let mut active = Some((old, 1));
        assert!(rebind_binding(&mut active, next, &mut mock));
        assert_eq!(mock.registered, vec![next]);
        assert_eq!(mock.unregistered, vec![1], "old id retired after success");
        assert_eq!(active, Some((next, 7)));
    }

    #[test]
    fn rebind_conflict_keeps_the_old_binding() {
        let old = combo(MOD_CONTROL | MOD_ALT, 0x44);
        let next = combo(MOD_WIN, 0x46);
        let mut mock = MockBinding {
            fail: true,
            ..Default::default()
        };
        let mut active = Some((old, 3));
        assert!(!rebind_binding(&mut active, next, &mut mock));
        assert_eq!(active, Some((old, 3)));
        assert!(
            mock.unregistered.is_empty(),
            "old hotkey must stay registered"
        );
        assert_eq!(mock.attempted, vec![next], "the attempt happened");
    }

    #[test]
    fn rebind_to_the_same_combo_is_a_noop_success() {
        let current = combo(MOD_CONTROL, 0x44);
        let mut mock = MockBinding::default();
        let mut active = Some((current, 9));
        assert!(rebind_binding(&mut active, current, &mut mock));
        assert_eq!(active, Some((current, 9)));
        assert!(mock.registered.is_empty());
        assert!(mock.unregistered.is_empty());
    }

    #[test]
    fn rebind_without_a_previous_binding_keeps_the_new_one() {
        let first = combo(MOD_CONTROL | MOD_SHIFT, 0x70);
        let mut mock = MockBinding::default();
        let mut active = None;
        assert!(rebind_binding(&mut active, first, &mut mock));
        assert_eq!(active, Some((first, 0)));
        assert!(mock.unregistered.is_empty());
    }

    #[test]
    fn hotkey_errors_display_without_panicking() {
        for error in [
            HotkeyError::Conflict,
            HotkeyError::Spawn("io".to_owned()),
            HotkeyError::Window("class".to_owned()),
            HotkeyError::StartupTimeout,
        ] {
            assert!(!error.to_string().is_empty());
            assert!(!format!("{error:?}").is_empty());
        }
    }
}
