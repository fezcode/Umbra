//! Everything that differs between Windows, macOS and Linux, behind one set of functions.
//! Where a platform has no way to do something, the function quietly does nothing.

use std::path::PathBuf;

use winit::window::Window;

use crate::settings::KeepAwakeMode;

/// Whether cover windows can be faded in and out on this platform.
pub const CAN_FADE: bool = cfg!(any(windows, target_os = "macos"));

#[cfg(not(windows))]
fn run(program: &str, args: &[&str]) -> bool {
    use std::process::{Command, Stdio};
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

// ── Console ──────────────────────────────────────────────────────────────

/// Connects output to the launching terminal. A windowed Windows program has no console of its own.
pub fn attach_console() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

// ── Window handles ───────────────────────────────────────────────────────

#[cfg(windows)]
fn hwnd(window: &Window) -> Option<windows_sys::Win32::Foundation::HWND> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get() as windows_sys::Win32::Foundation::HWND),
        _ => None,
    }
}

/// Sets how opaque a window is, from 0 (invisible) to 1.
#[allow(unused_variables)]
pub fn set_opacity(window: &Window, opacity: f32) {
    let opacity = opacity.clamp(0.0, 1.0);
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let Some(h) = hwnd(window) else { return };
        // The window toolkit may rewrite the style, so the layered bit is checked every time.
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
        if style & WS_EX_LAYERED as isize == 0 {
            SetWindowLongPtrW(h, GWL_EXSTYLE, style | WS_EX_LAYERED as isize);
        }
        SetLayeredWindowAttributes(h, 0, (opacity * 255.0).round() as u8, LWA_ALPHA);
    }
    #[cfg(target_os = "macos")]
    unsafe {
        use objc2::{msg_send, runtime::AnyObject};
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = window.window_handle() else { return };
        if let RawWindowHandle::AppKit(h) = handle.as_raw() {
            let view = h.ns_view.as_ptr() as *mut AnyObject;
            let ns_window: *mut AnyObject = msg_send![view, window];
            if !ns_window.is_null() {
                let _: () = msg_send![ns_window, setAlphaValue: opacity as f64];
            }
        }
    }
}

/// Puts any of our windows that another window has climbed above back in front.
#[allow(unused_variables)]
pub fn keep_on_top(windows: &[&Window]) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let ours: Vec<_> = windows.iter().filter_map(|w| hwnd(w)).collect();
        for &h in &ours {
            let mut area: RECT = std::mem::zeroed();
            if GetWindowRect(h, &mut area) == 0 {
                continue;
            }
            let mut above = GetWindow(h, GW_HWNDPREV);
            while !above.is_null() {
                let mut r: RECT = std::mem::zeroed();
                let covers = !ours.contains(&above)
                    && IsWindowVisible(above) != 0
                    && GetWindowRect(above, &mut r) != 0
                    && r.right > r.left
                    && r.bottom > r.top
                    && r.left < area.right
                    && r.right > area.left
                    && r.top < area.bottom
                    && r.bottom > area.top;
                if covers {
                    SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
                    break;
                }
                above = GetWindow(above, GW_HWNDPREV);
            }
        }
    }
}

/// The pointer position in screen pixels, where the platform lets any program ask.
pub fn cursor_pos() -> Option<(i32, i32)> {
    #[cfg(windows)]
    unsafe {
        let mut p = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
        if windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p) != 0 {
            return Some((p.x, p.y));
        }
    }
    None
}

// ── Power and session ────────────────────────────────────────────────────

/// Powers the displays off.
#[allow(unused_variables)]
pub fn display_off(window: &Window) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, SC_MONITORPOWER, WM_SYSCOMMAND};
        if let Some(h) = hwnd(window) {
            PostMessageW(h, WM_SYSCOMMAND, SC_MONITORPOWER as usize, 2);
        }
    }
    #[cfg(target_os = "macos")]
    run("pmset", &["displaysleepnow"]);
    #[cfg(all(unix, not(target_os = "macos")))]
    run("xset", &["dpms", "force", "off"]);
}

/// Locks the session so the next thing the user sees is the sign-in screen.
pub fn lock_session() {
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::System::Shutdown::LockWorkStation();
    }
    // macOS has no public lock call; sleeping the displays locks when a password is required on wake.
    #[cfg(target_os = "macos")]
    run("pmset", &["displaysleepnow"]);
    #[cfg(all(unix, not(target_os = "macos")))]
    if !run("loginctl", &["lock-session"]) {
        run("xdg-screensaver", &["lock"]);
    }
}

/// Keeps the computer (and optionally the displays) awake until dropped.
pub struct KeepAwake {
    #[cfg(not(windows))]
    child: Option<std::process::Child>,
}

impl KeepAwake {
    pub fn start(mode: KeepAwakeMode) -> Option<KeepAwake> {
        if mode == KeepAwakeMode::Off {
            return None;
        }
        let displays = mode == KeepAwakeMode::SystemAndDisplay;
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::Power::*;
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | if displays { ES_DISPLAY_REQUIRED } else { 0 });
            Some(KeepAwake {})
        }
        #[cfg(not(windows))]
        {
            use std::process::{Command, Stdio};
            #[cfg(target_os = "macos")]
            let mut command = {
                let mut c = Command::new("caffeinate");
                c.arg(if displays { "-di" } else { "-i" });
                c
            };
            #[cfg(not(target_os = "macos"))]
            let mut command = {
                use std::os::unix::process::CommandExt;
                let mut c = Command::new("systemd-inhibit");
                c.args([if displays { "--what=idle:sleep" } else { "--what=sleep" }, "--who=Umbra"]);
                c.args(["--why=Screen protection is running", "sleep", "infinity"]);
                c.process_group(0); // its own group, so the helper it starts can be stopped with it
                c
            };
            let child = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
            Some(KeepAwake { child })
        }
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::Power::*;
            SetThreadExecutionState(ES_CONTINUOUS);
        }
        #[cfg(not(windows))]
        if let Some(mut child) = self.child.take() {
            #[cfg(not(target_os = "macos"))]
            run("kill", &["-TERM", "--", &format!("-{}", child.id())]);
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

// ── Idle detection ───────────────────────────────────────────────────────

/// Milliseconds since the last keyboard or mouse input anywhere in the session.
/// None when the platform gives no answer (for example a Wayland session).
pub fn idle_ms() -> Option<u64> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::SystemInformation::GetTickCount;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
        let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if GetLastInputInfo(&mut info) == 0 {
            return None;
        }
        Some(GetTickCount().wrapping_sub(info.dwTime) as u64)
    }
    #[cfg(target_os = "macos")]
    unsafe {
        #[link(name = "CoreGraphics", kind = "framework")]
        extern "C" {
            fn CGEventSourceSecondsSinceLastEventType(state: i32, event_type: u32) -> f64;
        }
        // Combined session state, any input event.
        let seconds = CGEventSourceSecondsSinceLastEventType(0, u32::MAX);
        (seconds.is_finite() && seconds >= 0.0).then(|| (seconds * 1000.0) as u64)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    unsafe {
        // Under Wayland the X server only sees input aimed at X programs, so its idle time would be wrong.
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return None;
        }
        let xlib = x11_dl::xlib::Xlib::open().ok()?;
        let xss = x11_dl::xss::Xss::open().ok()?;
        let display = (xlib.XOpenDisplay)(std::ptr::null());
        if display.is_null() {
            return None;
        }
        let info = (xss.XScreenSaverAllocInfo)();
        let mut idle = None;
        if !info.is_null() {
            if (xss.XScreenSaverQueryInfo)(display, (xlib.XDefaultRootWindow)(display), info) != 0 {
                idle = Some((*info).idle as u64);
            }
            (xlib.XFree)(info as *mut _);
        }
        (xlib.XCloseDisplay)(display);
        idle
    }
}

/// True while a full-screen app, game or presentation is in front. Only Windows reports this.
pub fn fullscreen_app_running() -> bool {
    #[cfg(windows)]
    unsafe {
        let mut state = 0;
        if windows_sys::Win32::UI::Shell::SHQueryUserNotificationState(&mut state) == 0 {
            return matches!(state, 2..=4); // busy, D3D full screen, presentation mode
        }
    }
    false
}

// ── Start at login ───────────────────────────────────────────────────────

/// Adds or removes the entry that launches `umbra --tray` at sign-in.
pub fn set_start_at_login(enabled: bool) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    #[cfg(windows)]
    {
        let (key, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
        if enabled {
            key.set_value("Umbra", &format!("\"{}\" --tray", exe.display()))
        } else {
            match key.delete_value("Umbra") {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        }
    }
    #[cfg(not(windows))]
    {
        let home = dirs::home_dir().ok_or_else(|| std::io::Error::other("no home directory"))?;
        #[cfg(target_os = "macos")]
        let (file, content) = (
            home.join("Library/LaunchAgents/studio.fezcode.umbra.plist"),
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\"><dict>\n\
                 <key>Label</key><string>studio.fezcode.umbra</string>\n\
                 <key>ProgramArguments</key><array><string>{}</string><string>--tray</string></array>\n\
                 <key>RunAtLoad</key><true/>\n\
                 </dict></plist>\n",
                exe.display().to_string().replace('&', "&amp;").replace('<', "&lt;")
            ),
        );
        #[cfg(not(target_os = "macos"))]
        let (file, content) = (
            dirs::config_dir().unwrap_or_else(|| home.join(".config")).join("autostart/umbra.desktop"),
            format!(
                "[Desktop Entry]\nType=Application\nName=Umbra\nComment=OLED screen protector\nExec=\"{}\" --tray\nX-GNOME-Autostart-enabled=true\n",
                exe.display()
            ),
        );
        if enabled {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(file, content)
        } else {
            match std::fs::remove_file(file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        }
    }
}

// ── One resident instance, and a way to poke it ──────────────────────────

#[cfg(windows)]
fn event_name() -> Vec<u16> {
    "Local\\Umbra.ProtectNow\0".encode_utf16().collect()
}

#[cfg(unix)]
fn socket_path() -> PathBuf {
    dirs::runtime_dir().unwrap_or_else(std::env::temp_dir).join("umbra-fezcode.sock")
}

/// Held by the tray instance for as long as it runs.
pub struct Resident {
    #[cfg(unix)]
    socket: PathBuf,
}

impl Drop for Resident {
    fn drop(&mut self) {
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.socket);
    }
}

/// Makes this process the resident (tray) instance. None if one is already running.
/// `on_signal` runs on another thread each time a later launch asks for protection.
pub fn become_resident(on_signal: impl Fn() + Send + 'static) -> Option<Resident> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
        let handle = CreateEventW(std::ptr::null(), 0, 0, event_name().as_ptr());
        if handle.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return None;
        }
        let handle = handle as usize;
        std::thread::spawn(move || {
            while WaitForSingleObject(handle as _, INFINITE) == 0 {
                on_signal();
            }
        });
        Some(Resident {})
    }
    #[cfg(unix)]
    {
        use std::io::{Read, Write};
        use std::os::unix::net::{UnixListener, UnixStream};
        let socket = socket_path();
        if let Ok(mut other) = UnixStream::connect(&socket) {
            let _ = other.write_all(b"?");
            return None;
        }
        let _ = std::fs::remove_file(&socket); // left behind by an instance that didn't exit cleanly
        let listener = UnixListener::bind(&socket).ok()?;
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                let mut byte = [0u8; 1];
                if stream.read_exact(&mut byte).is_ok() && byte[0] == b'p' {
                    on_signal();
                }
            }
        });
        Some(Resident { socket })
    }
}

/// Asks the resident instance to protect now. True if there was one to ask.
pub fn signal_resident() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
        let handle = OpenEventW(EVENT_MODIFY_STATE, 0, event_name().as_ptr());
        if handle.is_null() {
            return false;
        }
        let sent = SetEvent(handle) != 0;
        CloseHandle(handle);
        sent
    }
    #[cfg(unix)]
    {
        use std::io::Write;
        std::os::unix::net::UnixStream::connect(socket_path()).and_then(|mut s| s.write_all(b"p")).is_ok()
    }
}

/// A scratch file for trying settings without saving them.
pub fn preview_config_path() -> PathBuf {
    std::env::temp_dir().join("umbra-preview-settings.json")
}
