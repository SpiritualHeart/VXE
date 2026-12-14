//! Single-instance guard: named mutex + hidden window + `WM_COPYDATA` forwarding.
//!
//! The first process creates a named mutex (`Local\` namespace, per session) and
//! keeps the handle for its lifetime. A second process sees
//! `ERROR_ALREADY_EXISTS`, finds the first process' hidden top-level window by
//! class/title and sends its command line through `WM_COPYDATA`. The first
//! process decodes the payload into `Vec<String>` and pushes it to the receiver
//! returned with [`SingleInstance`]; the second instance reports
//! [`Acquire::Second`] and should exit with code 0.
//!
//! Payload encoding is NUL-separated UTF-8 (the receiver also accepts a JSON
//! string array for forward compatibility). Empty arguments are dropped.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    FindWindowW, GetMessageW, MSG, MSGFLT_ALLOW, PostQuitMessage, RegisterClassW, SendMessageW,
    TranslateMessage, UnregisterClassW, WM_CLOSE, WM_COPYDATA, WM_DESTROY, WNDCLASSW, WNDPROC,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::PCWSTR;

const WINDOW_CLASS: &str = "VXE.SingleInstance.HiddenWindow";
const OBJECT_PREFIX: &str = r"Local\VXE.";
const TITLE_PREFIX: &str = "VXE.SingleInstance.";
/// NUL-separated payloads are tiny; anything larger is not a command line.
const MAX_ARGS_BYTES: usize = 32 * 1024;
const MAX_NAME_CHARS: usize = 64;
const COPYDATA_MAGIC: usize = 0x5658_4531; // "VXE1"
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(2);
const LOOKUP_INTERVAL: Duration = Duration::from_millis(100);
const START_TIMEOUT: Duration = Duration::from_secs(5);

/// Result of [`acquire`].
pub enum Acquire {
    /// This process is the first instance and owns the guard.
    First(SingleInstance),
    /// Another instance already owns the name. `forwarded` is `true` when the
    /// command line reached the first instance's hidden window.
    Second { forwarded: bool },
}

/// Single-instance startup failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceError {
    /// The name is empty or contains no usable ASCII alphanumeric character.
    EmptyName,
    /// `CreateMutexW` failed.
    Mutex(String),
    /// Hidden window setup failed.
    Window(String),
    /// The guard thread could not be spawned.
    Spawn(String),
    /// The guard thread did not answer the startup handshake.
    StartupTimeout,
}

impl std::fmt::Display for InstanceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyName => write!(f, "single-instance name is empty"),
            Self::Mutex(message) => write!(f, "create single-instance mutex failed: {message}"),
            Self::Window(message) => write!(f, "single-instance window setup failed: {message}"),
            Self::Spawn(message) => write!(f, "spawn single-instance thread failed: {message}"),
            Self::StartupTimeout => {
                write!(f, "single-instance thread did not signal ready in time")
            }
        }
    }
}

impl std::error::Error for InstanceError {}

/// Guard owned by the first instance. Drop (or [`Self::shutdown`]) destroys the
/// hidden window, joins the guard thread and releases the mutex name.
pub struct SingleInstance {
    args_rx: Receiver<Vec<String>>,
    hwnd: isize,
    join: Option<JoinHandle<()>>,
    mutex: Option<HANDLE>,
}

impl SingleInstance {
    /// Command lines forwarded by later instances (already decoded, in order).
    pub fn second_args_rx(&self) -> &Receiver<Vec<String>> {
        &self.args_rx
    }

    /// Stops the guard thread and releases the mutex.
    pub fn shutdown(mut self) {
        self.stop();
    }

    fn stop(&mut self) {
        if let Some(join) = self.join.take() {
            if self.hwnd != 0 {
                // SAFETY: posted to our own live hidden window; WM_CLOSE is
                // handled on the guard thread and leads to PostQuitMessage.
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                        Some(HWND(self.hwnd as *mut c_void)),
                        WM_CLOSE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
            let _ = join.join();
            self.hwnd = 0;
        }
        if let Some(mutex) = self.mutex.take() {
            // SAFETY: the handle was created by CreateMutexW and is owned here.
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(mutex);
            }
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Tries to become the first instance of `name`.
///
/// On [`Acquire::Second`] the caller should exit with code 0; a failed forward
/// (`forwarded == false`) is not fatal (the first instance may still be
/// starting, or UIPI blocked the message).
pub fn acquire(name: &str) -> Result<Acquire, InstanceError> {
    let sanitized = sanitize_name(name)?;
    let object = wide(&format!("{OBJECT_PREFIX}{sanitized}"));

    // SAFETY: the name is a valid NUL-terminated UTF-16 string owned by `object`;
    // `None` security attributes and no initial ownership are used.
    let mutex = unsafe { CreateMutexW(None, false, PCWSTR(object.as_ptr())) }
        .map_err(|error| InstanceError::Mutex(error_text(&error)))?;
    // Must be read immediately after CreateMutexW, before any other Win32 call.
    // SAFETY: GetLastError is thread-local and has no preconditions.
    let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;

    if already_exists {
        // SAFETY: `mutex` was just created and is not used elsewhere.
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(mutex);
        }
        let forwarded = forward_second_instance(&sanitized, &process_args());
        return Ok(Acquire::Second { forwarded });
    }

    let (ready_tx, ready_rx) = mpsc::channel::<Result<isize, InstanceError>>();
    let (args_tx, args_rx) = mpsc::channel::<Vec<String>>();
    let title = window_title(&sanitized);
    let spawned = thread::Builder::new()
        .name("vxe-single-instance".to_owned())
        .spawn(move || guard_thread(title, args_tx, ready_tx));

    let join = match spawned {
        Ok(join) => join,
        Err(error) => {
            // SAFETY: `mutex` is owned here and no guard thread exists.
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(mutex);
            }
            return Err(InstanceError::Spawn(error.to_string()));
        }
    };

    match ready_rx.recv_timeout(START_TIMEOUT) {
        Ok(Ok(hwnd)) => Ok(Acquire::First(SingleInstance {
            args_rx,
            hwnd,
            join: Some(join),
            mutex: Some(mutex),
        })),
        Ok(Err(error)) => {
            let _ = join.join();
            // SAFETY: the guard thread exited without owning the mutex; the
            // handle is still ours.
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(mutex);
            }
            Err(error)
        }
        Err(_) => {
            // Handshake lost; release the name so a later launch can retry. The
            // detached thread exits with the process.
            // SAFETY: `mutex` is owned here and not used by the thread.
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(mutex);
            }
            Err(InstanceError::StartupTimeout)
        }
    }
}

thread_local! {
    static SINGLE_INSTANCE: RefCell<Option<GuardState>> = const { RefCell::new(None) };
}

struct GuardState {
    window: HiddenWindow,
    args: Sender<Vec<String>>,
}

fn guard_thread(
    title: String,
    args: Sender<Vec<String>>,
    ready: Sender<Result<isize, InstanceError>>,
) {
    let window = match HiddenWindow::create(WINDOW_CLASS, &title, Some(window_proc)) {
        Ok(window) => window,
        Err(error) => {
            let _ = ready.send(Err(InstanceError::Window(error)));
            return;
        }
    };
    let hwnd = window.hwnd;
    SINGLE_INSTANCE.with(|slot| {
        *slot.borrow_mut() = Some(GuardState { window, args });
    });
    let _ = ready.send(Ok(hwnd.0 as isize));

    message_loop();

    let taken = SINGLE_INSTANCE.with(|slot| slot.borrow_mut().take());
    drop(taken);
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

#[repr(C)]
struct CopyDataStruct {
    dw_data: usize,
    cb_data: u32,
    lp_data: *mut c_void,
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COPYDATA => {
            if lparam.0 == 0 {
                return LRESULT(0);
            }
            // SAFETY: for WM_COPYDATA the system delivers lParam as a pointer to
            // a COPYDATASTRUCT valid only for the duration of this message. The
            // payload cb_data <= MAX_ARGS_BYTES is validated before reading.
            let data = unsafe { &*(lparam.0 as *const CopyDataStruct) };
            if data.dw_data != COPYDATA_MAGIC || data.cb_data as usize > MAX_ARGS_BYTES {
                return LRESULT(0);
            }
            let args = if data.cb_data == 0 || data.lp_data.is_null() {
                Vec::new()
            } else {
                // SAFETY: the sender provided `cb_data` bytes, which the OS has
                // marshalled into this process for the duration of the call.
                let bytes = unsafe {
                    std::slice::from_raw_parts(data.lp_data.cast::<u8>(), data.cb_data as usize)
                };
                decode_args(bytes)
            };
            SINGLE_INSTANCE.with(|slot| {
                if let Some(state) = slot.borrow().as_ref() {
                    let _ = state.args.send(args);
                }
            });
            LRESULT(1)
        }
        WM_CLOSE => {
            SINGLE_INSTANCE.with(|slot| {
                if let Some(state) = slot.borrow_mut().as_mut() {
                    state.window.window_created = false;
                }
            });
            // SAFETY: `hwnd` belongs to this window procedure and stays valid
            // until DestroyWindow returns.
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
        _ => {
            // SAFETY: default handling for messages the guard does not consume.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn forward_second_instance(name: &str, args: &[String]) -> bool {
    let class = wide(WINDOW_CLASS);
    let title = wide(&window_title(name));
    let deadline = Instant::now() + LOOKUP_TIMEOUT;

    let mut target = HWND::default();
    while Instant::now() < deadline {
        // SAFETY: both strings are NUL-terminated and only read by FindWindowW.
        let found = unsafe { FindWindowW(PCWSTR(class.as_ptr()), PCWSTR(title.as_ptr())) };
        if let Ok(found) = found
            && !found.0.is_null()
        {
            target = found;
            break;
        }
        // The first instance may still be creating its window.
        thread::sleep(LOOKUP_INTERVAL);
    }
    if target.0.is_null() {
        return false;
    }

    let payload = encode_args(args);
    if payload.len() > MAX_ARGS_BYTES {
        return false;
    }
    let data = CopyDataStruct {
        dw_data: COPYDATA_MAGIC,
        cb_data: payload.len() as u32,
        lp_data: payload.as_ptr() as *mut c_void,
    };
    // SAFETY: WM_COPYDATA must be sent, not posted. SendMessageW delivers it
    // synchronously; the OS marshals `payload` while `data` and `payload` are
    // still alive here. A returned LRESULT(1) means the receiver accepted it.
    unsafe {
        SendMessageW(
            target,
            WM_COPYDATA,
            Some(WPARAM(0)),
            Some(LPARAM(&data as *const CopyDataStruct as isize)),
        )
        .0 == 1
    }
}

fn process_args() -> Vec<String> {
    std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

/// Encodes arguments as NUL-separated UTF-8. Empty arguments are not
/// representable.
#[must_use]
pub fn encode_args(args: &[String]) -> Vec<u8> {
    args.join("\u{0}").into_bytes()
}

/// Decodes a NUL-separated UTF-8 payload, or a JSON string array. Invalid UTF-8
/// becomes U+FFFD instead of failing.
#[must_use]
pub fn decode_args(bytes: &[u8]) -> Vec<String> {
    if bytes.is_empty() {
        return Vec::new();
    }
    if bytes.first() == Some(&b'[')
        && !bytes.contains(&0)
        && let Ok(args) = serde_json::from_slice::<Vec<String>>(bytes)
    {
        return args;
    }
    bytes
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect()
}

/// Sanitizes a caller-supplied instance name: ASCII alphanumerics, `-`, `_` and
/// `.` are kept, everything else becomes `_`. Names without any ASCII
/// alphanumeric character (including empty / whitespace) are rejected.
fn sanitize_name(name: &str) -> Result<String, InstanceError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(InstanceError::EmptyName);
    }
    let mut sanitized = String::with_capacity(trimmed.len().min(MAX_NAME_CHARS));
    let mut has_alphanumeric = false;
    for character in trimmed.chars() {
        if sanitized.len() >= MAX_NAME_CHARS {
            break;
        }
        if character.is_ascii_alphanumeric() {
            sanitized.push(character);
            has_alphanumeric = true;
        } else if matches!(character, '-' | '_' | '.') {
            sanitized.push(character);
        } else {
            sanitized.push('_');
        }
    }
    if !has_alphanumeric {
        return Err(InstanceError::EmptyName);
    }
    Ok(sanitized)
}

fn window_title(sanitized: &str) -> String {
    format!("{TITLE_PREFIX}{sanitized}")
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn error_text(error: &windows::core::Error) -> String {
    error.to_string()
}

/// Hidden top-level `WS_POPUP` window that receives `WM_COPYDATA`.
struct HiddenWindow {
    hinstance: windows::Win32::Foundation::HINSTANCE,
    class_name: Vec<u16>,
    class_registered: bool,
    hwnd: HWND,
    window_created: bool,
}

impl HiddenWindow {
    fn create(class: &str, title: &str, proc: WNDPROC) -> Result<Self, String> {
        // SAFETY: a null module name requests the current process module.
        let module =
            unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(PCWSTR::null()) }
                .map_err(|error| format!("GetModuleHandleW: {error}"))?;
        let hinstance = windows::Win32::Foundation::HINSTANCE(module.0);

        let class_name = wide(class);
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

        // UIPI: allow WM_COPYDATA from a lower-integrity second instance.
        // SAFETY: the window is live; a null CHANGEFILTERSTRUCT is optional.
        let _ = unsafe { ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, None) };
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

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn encode_decode_round_trip_keeps_every_argument() {
        let args = strings(&["--tray", "--show", "设置", "two words"]);
        let encoded = encode_args(&args);
        assert!(!encoded.contains(&b'"'), "NUL-separated, not JSON");
        assert_eq!(decode_args(&encoded), args);
    }

    #[test]
    fn empty_argument_list_round_trips() {
        assert!(encode_args(&[]).is_empty());
        assert_eq!(decode_args(&[]), Vec::<String>::new());
    }

    #[test]
    fn decode_accepts_nul_separated_payload_with_stray_separators() {
        let bytes = b"\0--tray\0--show\0";
        assert_eq!(decode_args(bytes), strings(&["--tray", "--show"]));
        // A single argument needs no separator.
        assert_eq!(decode_args(b"--tray"), strings(&["--tray"]));
    }

    #[test]
    fn decode_accepts_json_array_for_forward_compatibility() {
        let json = r#"["--tray","--show","设置"]"#;
        assert_eq!(
            decode_args(json.as_bytes()),
            strings(&["--tray", "--show", "设置"])
        );
        // A JSON array containing a non-string falls back to NUL splitting.
        let mixed = br#"["--tray",1]"#;
        assert_eq!(decode_args(mixed), strings(&[r#"["--tray",1]"#]));
        // A NUL-separated payload whose first argument starts with '[' is not JSON.
        let nul = encode_args(&strings(&["[a]", "b"]));
        assert_eq!(decode_args(&nul), strings(&["[a]", "b"]));
    }

    #[test]
    fn decode_is_lossy_for_invalid_utf8_and_never_panics() {
        let decoded = decode_args(&[0xFF, 0xFE, b'x']);
        assert_eq!(decoded.len(), 1);
        assert!(decoded[0].ends_with('x'));
        assert!(decoded[0].contains('\u{FFFD}'));
    }

    #[test]
    fn object_name_uses_local_prefix_and_keeps_safe_characters() {
        let name = sanitize_name("VXE").unwrap();
        assert_eq!(format!("{OBJECT_PREFIX}{name}"), r"Local\VXE.VXE");
        assert_eq!(window_title(&name), "VXE.SingleInstance.VXE");

        let dotted = sanitize_name("VXE.App_2").unwrap();
        assert_eq!(dotted, "VXE.App_2");
        assert_eq!(format!("{OBJECT_PREFIX}{dotted}"), r"Local\VXE.VXE.App_2");
    }

    #[test]
    fn sanitize_replaces_unsafe_characters() {
        assert_eq!(sanitize_name("VXE App").unwrap(), "VXE_App");
        assert_eq!(sanitize_name("  a/b\\c:d  ").unwrap(), "a_b_c_d");
        assert_eq!(sanitize_name("VXE\tApp").unwrap(), "VXE_App");
        assert_eq!(sanitize_name("a b").unwrap(), "a_b");
    }

    #[test]
    fn empty_and_unusable_names_are_rejected() {
        for name in ["", "   ", "\t\n", "///", "\\\\", "设置"] {
            assert_eq!(
                sanitize_name(name),
                Err(InstanceError::EmptyName),
                "must reject {name:?}"
            );
        }
        assert!(!InstanceError::EmptyName.to_string().is_empty());
    }

    #[test]
    fn long_names_are_bounded() {
        let long = "a".repeat(500);
        let sanitized = sanitize_name(&long).unwrap();
        assert_eq!(sanitized.len(), MAX_NAME_CHARS);
        assert!(sanitized.chars().all(|character| character == 'a'));
        assert!(window_title(&sanitized).len() < 128);
        assert!(format!("{OBJECT_PREFIX}{sanitized}").len() < 128);
    }

    #[test]
    fn acquire_rejects_empty_name_before_touching_win32() {
        assert!(matches!(acquire(""), Err(InstanceError::EmptyName)));
        assert!(matches!(acquire("   "), Err(InstanceError::EmptyName)));
    }

    #[test]
    fn instance_errors_display_without_panicking() {
        for error in [
            InstanceError::EmptyName,
            InstanceError::Mutex("denied".to_owned()),
            InstanceError::Window("class".to_owned()),
            InstanceError::Spawn("io".to_owned()),
            InstanceError::StartupTimeout,
        ] {
            assert!(!error.to_string().is_empty());
            assert!(!format!("{error:?}").is_empty());
        }
    }
}
