//! Native session lock events are latched until the root UI consumes them.
use std::sync::atomic::{AtomicBool, Ordering};
static UI: std::sync::OnceLock<eframe::egui::Context> = std::sync::OnceLock::new();
pub fn install(ctx: &eframe::egui::Context) {
    if UI.set(ctx.clone()).is_ok() {
        register();
    }
}
static LOCK: AtomicBool = AtomicBool::new(false);
pub static UNAVAILABLE: AtomicBool = AtomicBool::new(false);
pub fn take() -> bool {
    LOCK.swap(false, Ordering::AcqRel)
}
fn locked() {
    LOCK.store(true, Ordering::Release);
    if let Some(ui) = UI.get() {
        ui.request_repaint_of(eframe::egui::ViewportId::ROOT);
    }
}
#[cfg(target_os = "macos")]
fn register() {
    use std::ffi::c_void;
    type Ptr = *const c_void;
    extern "C" fn callback(_: Ptr, _: Ptr, _: Ptr, _: Ptr, _: Ptr) {
        locked();
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFNotificationCenterGetDistributedCenter() -> Ptr;
        fn CFStringCreateWithCString(alloc: Ptr, text: *const i8, encoding: u32) -> Ptr;
        fn CFNotificationCenterAddObserver(
            center: Ptr,
            observer: Ptr,
            cb: extern "C" fn(Ptr, Ptr, Ptr, Ptr, Ptr),
            name: Ptr,
            object: Ptr,
            behavior: isize,
        );
        fn CFRelease(obj: Ptr);
    }
    // Called on the GUI thread. The observer and callback live for the process lifetime.
    unsafe {
        let name = CFStringCreateWithCString(
            std::ptr::null(),
            c"com.apple.screenIsLocked".as_ptr(),
            0x08000100,
        );
        CFNotificationCenterAddObserver(
            CFNotificationCenterGetDistributedCenter(),
            (&LOCK as *const AtomicBool).cast(),
            callback,
            name,
            std::ptr::null(),
            4,
        );
        CFRelease(name);
    }
}
#[cfg(windows)]
fn register() {
    std::thread::spawn(|| unsafe {
        use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
        use windows_sys::Win32::{
            System::RemoteDesktop::WTSRegisterSessionNotification, UI::WindowsAndMessaging::*,
        };
        unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if msg == WM_WTSSESSION_CHANGE && w == WTS_SESSION_LOCK as usize {
                locked();
                return 0;
            }
            DefWindowProcW(hwnd, msg, w, l)
        }
        let class = windows_sys::core::w!("VaimSessionLock");
        let instance =
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            UNAVAILABLE.store(true, Ordering::Release);
            return;
        }
        let window = CreateWindowExW(
            0,
            class,
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if window.is_null() || WTSRegisterSessionNotification(window, 0) == 0 {
            UNAVAILABLE.store(true, Ordering::Release);
            return;
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
        locked();
        UNAVAILABLE.store(true, Ordering::Release);
    });
}
#[cfg(target_os = "linux")]
fn register() {
    std::thread::spawn(|| {
        use dbus::{blocking::Connection, message::MatchRule, Path};
        use std::time::Duration;
        let run = || -> anyhow::Result<()> {
            let c = Connection::new_system()?;
            let manager = c.with_proxy(
                "org.freedesktop.login1",
                "/org/freedesktop/login1",
                Duration::from_secs(3),
            );
            let (path,): (Path<'static>,) = manager.method_call(
                "org.freedesktop.login1.Manager",
                "GetSessionByPID",
                (std::process::id(),),
            )?;
            let mut signal =
                MatchRule::new_signal("org.freedesktop.DBus.Properties", "PropertiesChanged");
            signal.path = Some(path.clone());
            signal.sender = Some("org.freedesktop.login1".into());
            c.add_match(
                signal,
                |(iface, changes, _): (String, dbus::arg::PropMap, Vec<String>), _, _| {
                    if iface == "org.freedesktop.login1.Session"
                        && changes.get("LockedHint").and_then(|v| v.0.as_i64()) == Some(1)
                    {
                        locked();
                    }
                    true
                },
            )?;
            let mut signal = MatchRule::new_signal("org.freedesktop.login1.Session", "Lock");
            signal.path = Some(path);
            c.add_match(signal, |(): (), _, _| {
                locked();
                true
            })?;
            UNAVAILABLE.store(false, Ordering::Release);
            loop {
                c.process(Duration::from_secs(30))?;
            }
        };
        loop {
            if run().is_err() {
                if !UNAVAILABLE.swap(true, Ordering::AcqRel) {
                    locked();
                }
                std::thread::sleep(Duration::from_secs(30));
            }
        }
    });
}
