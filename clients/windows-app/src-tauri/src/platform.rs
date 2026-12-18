//! What differs on Windows: the real backends, the running-app list for
//! Private mode, and keeping Freefall's own windows out of screen capture.
//! Elsewhere (development on macOS or Linux) the core's fakes stand in, so
//! the whole app runs against a real brain without touching the machine.

use serde::Serialize;

use crate::agent::{Prepared, TaskOptions};

#[derive(Serialize, Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RunningApp {
    /// What Private mode binds by: the executable's file stem.
    pub name: String,
}

/// Executables that are never offered for Private mode.
const SKIP: &[&str] = &[
    "freefall-desktop",
    "explorer",
    "applicationframehost",
    "textinputhost",
    "shellexperiencehost",
    "searchhost",
    "startmenuexperiencehost",
    "systemsettings",
    "lockapp",
    "windowsterminal", // refused by the core: its tabs hold other programs
];

/// Distinct, sorted app names from executable paths, without system shells.
pub fn app_names(paths: impl IntoIterator<Item = String>) -> Vec<RunningApp> {
    let mut names: Vec<RunningApp> = paths
        .into_iter()
        .filter_map(|p| {
            let file = p.rsplit(['\\', '/']).next()?.to_string();
            let stem = file
                .strip_suffix(".exe")
                .or_else(|| file.strip_suffix(".EXE"))
                .unwrap_or(&file)
                .to_string();
            (!stem.is_empty() && !SKIP.contains(&stem.to_ascii_lowercase().as_str())).then_some(stem)
        })
        .map(|name| RunningApp { name })
        .collect();
    names.sort_by_key(|a| a.name.to_ascii_lowercase());
    names.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    names
}

#[cfg(windows)]
mod imp {
    use super::*;
    use freefall_client_core::privacy::private_display;
    use freefall_client_core::protocol::Mode;
    use freefall_windows::win;

    pub fn running_apps() -> Vec<RunningApp> {
        let windows = win::probe::windows();
        let paths = windows
            .iter()
            .filter(|(_, w)| w.on_screen)
            .filter_map(|(_, w)| win::probe::image_path(w.owner.pid));
        app_names(paths)
    }

    pub fn prepare(opts: &TaskOptions) -> Result<Prepared, String> {
        win::init()?;
        let binding = opts.private.as_deref().map(win::find_target).transpose()?;
        let backends = win::backends(binding, opts.mode == Mode::Background)?;
        let display = match binding {
            Some(b) => {
                let displays = backends.capture.displays();
                match displays.as_slice() {
                    [] => return Err("没有找到显示器".into()),
                    [only] => only.id,
                    many => private_display(b, many, &backends.capture.windows())
                        .ok_or("这个应用的窗口不在任何屏幕上")?,
                }
            }
            None => 1,
        };
        let monitor = std::rc::Rc::new(win::monitor::Monitor::start()?);
        let m = monitor.clone();
        Ok(Prepared {
            backends,
            binding,
            display,
            open_notepad: Some(open_notepad),
            monitor: Some(Box::new(move || m.drain())),
            keep: Some(Box::new(monitor)),
        })
    }

    fn open_notepad(stop: &std::sync::atomic::AtomicBool) -> Result<(), String> {
        use std::sync::atomic::Ordering;
        use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

        let mut buf = [0u16; 512];
        // SAFETY: the API receives the size of the writable buffer.
        let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
        if n == 0 || n >= buf.len() {
            return Err("无法定位 Windows 系统目录".into());
        }
        let exe = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n])).join("notepad.exe");
        if stop.load(Ordering::SeqCst) {
            return Ok(());
        }
        // No shell or user-supplied arguments. The Windows 11 stub may hand
        // off to a different process, so check the foreground executable.
        std::process::Command::new(exe).spawn().map_err(|e| format!("启动系统记事本失败：{e}"))?;
        for _ in 0..60 {
            if stop.load(Ordering::SeqCst) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            let mut pid = 0;
            // SAFETY: foreground query with a writable process ID.
            unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
            if pid != 0 && win::probe::image_path(pid).is_some_and(|path| {
                path.rsplit('\\').next().is_some_and(|s| s.eq_ignore_ascii_case("notepad.exe"))
            }) {
                return Ok(());
            }
        }
        Err("未能确认 Windows 记事本在前台，已停止，避免在其他窗口输入。".into())
    }

    /// Show a window without taking the focus from the app the agent works in.
    pub fn show_no_activate(hwnd: isize) {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            HWND_TOPMOST, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, ShowWindow,
        };
        let h = HWND(hwnd as *mut core::ffi::c_void);
        // SAFETY: hwnd is a live top-level window of this process.
        unsafe {
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
        }
    }

    static LAST_OTHER: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    /// Remember the last foreground window of another program, so a Drive
    /// task started from the panel can hand the focus back to it.
    pub fn track_foreground() {
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        let own = std::process::id();
        let _ = std::thread::Builder::new().name("freefall-foreground".into()).spawn(move || {
            loop {
                // SAFETY: plain queries of the foreground window.
                unsafe {
                    let h = GetForegroundWindow();
                    if !h.0.is_null() {
                        let mut pid = 0u32;
                        GetWindowThreadProcessId(h, Some(&mut pid));
                        if pid != 0 && pid != own {
                            LAST_OTHER.store(h.0 as isize, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        });
    }

    /// Give the focus back to that window (true when it took it). The panel
    /// stays where it is, behind it.
    pub fn restore_foreground() -> bool {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{IsWindow, SetForegroundWindow};
        let raw = LAST_OTHER.load(std::sync::atomic::Ordering::Relaxed);
        if raw == 0 {
            return false;
        }
        let h = HWND(raw as *mut core::ffi::c_void);
        // SAFETY: IsWindow checks the handle is still a window first.
        unsafe { IsWindow(Some(h)).as_bool() && SetForegroundWindow(h).as_bool() }
    }

    /// Hide a window shown with `show_no_activate` (Tauri's own state does
    /// not know it is visible, so its hide would do nothing).
    pub fn hide_window(hwnd: isize) {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
        // SAFETY: hwnd is a live top-level window of this process.
        unsafe {
            let _ = ShowWindow(HWND(hwnd as *mut core::ffi::c_void), SW_HIDE);
        }
    }

    /// Keep a window out of every screen capture (the model never sees
    /// Freefall's own panel or overlay). Windows 10 2004 or later.
    pub fn exclude_from_capture(hwnd: isize, exclude: bool) -> Result<(), String> {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};
        let affinity = if exclude { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        // SAFETY: hwnd is a live top-level window of this process.
        unsafe { SetWindowDisplayAffinity(HWND(hwnd as *mut core::ffi::c_void), affinity) }.map_err(|e| e.to_string())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    use freefall_client_core::fakes;
    use freefall_client_core::runner::FAKE_TARGET;

    pub fn running_apps() -> Vec<RunningApp> {
        app_names(["C:\\Windows\\notepad.exe".to_string(), "FixtureApp".to_string()])
    }

    pub fn prepare(opts: &TaskOptions) -> Result<Prepared, String> {
        let binding = opts.private.as_ref().map(|_| FAKE_TARGET);
        Ok(Prepared {
            backends: fakes::backends(binding).0,
            binding,
            display: 1,
            open_notepad: None,
            monitor: None,
            keep: None,
        })
    }

    pub fn exclude_from_capture(_hwnd: isize, _exclude: bool) -> Result<(), String> {
        Ok(())
    }

    pub fn track_foreground() {}

    pub fn restore_foreground() -> bool {
        false
    }
}

#[cfg(windows)]
pub use imp::{hide_window, show_no_activate};
pub use imp::{exclude_from_capture, prepare, restore_foreground, running_apps, track_foreground};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_names_are_distinct_stems_without_shells() {
        let got = app_names(
            [
                "C:\\Windows\\System32\\notepad.exe",
                "C:\\Windows\\explorer.exe",
                "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
                "C:\\x\\Notepad.EXE",
                "C:\\Program Files\\WindowsApps\\Terminal\\WindowsTerminal.exe",
            ]
            .map(String::from),
        );
        let names: Vec<&str> = got.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["chrome", "notepad"]);
    }
}
