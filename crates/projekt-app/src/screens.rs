//! Screen detection for the output windows.
//!
//! egui does not list monitors. The index of a screen is used by `ViewportBuilder::monitor` and
//! `ViewportCommand::SetMonitor`, which take the n-th of winit's `available_monitors()`:
//! - on Windows, the real screens are enumerated with `EnumDisplayMonitors` (the API winit
//! queries, in the same order);
//! - on Linux, `xrandr --listmonitors` is read (same source as winit under X11);
//! - elsewhere, or if nothing is found, a generic primary screen.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// Position of the top left corner in the virtual desktop.
    pub x: i32,
    pub y: i32,
    pub main: bool,
}

impl Screen {
    pub fn label(&self) -> String {
        let main = if self.main { projekt_i18n::t!("screens.main_suffix") } else { String::new() };
        if self.width > 0 {
            format!("{} ({}x{}{main})", self.name, self.width, self.height)
        } else {
            self.name.clone()
        }
    }
}

pub fn detect() -> Vec<Screen> {
    #[cfg(windows)]
    {
        let list = windows::list();
        if !list.is_empty() {
            return list;
        }
    }
    #[cfg(target_os = "linux")]
    if let Ok(output) = std::process::Command::new("xrandr").arg("--listmonitors").output()
        && output.status.success()
    {
        let list = parse_xrandr(&String::from_utf8_lossy(&output.stdout));
        if !list.is_empty() {
            return list;
        }
    }
    vec![Screen { name: projekt_i18n::t!("screens.main").into(), width: 0, height: 0, x: 0, y: 0, main: true }]
}

/// Lines such as ` 0: +*HDMI-1 1920/527x1080/296+0+0  HDMI-1` (`*`: primary screen).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn parse_xrandr(text: &str) -> Vec<Screen> {
    text
        .lines()
        .filter_map(|l| {
            let (_, remains) = l.split_once(':')?;
            let mut words = remains.split_whitespace();
            let flags = words.next()?; // +*NAME
            let geometry = words.next()?;
            let name = words.next().map(str::to_string).unwrap_or_default();
            let (w_, h_) = geometry.split_once('x')?;
            let width = w_.split('/').next()?.parse().ok()?;
            let mut pieces = h_.split('+');
            let height = pieces.next()?.split('/').next()?.parse().ok()?;
            let x = pieces.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            let y = pieces.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            Some(Screen { name, width, height, x, y, main: flags.contains('*') })
        })
        .collect()
}

/// Screen described by `GetMonitorInfoW`: device name (UTF-16 terminated by 0, e.g.
/// `\\.\DISPLAY1`), rectangle (left, top, right, bottom) and flags (1: primary).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn screen_from_info(index: usize, device: &[u16], rect: [i32; 4], flags: u32) -> Screen {
    let end = device.iter().position(|c| *c == 0).unwrap_or(device.len());
    let raw = String::from_utf16_lossy(&device[..end]);
    let short = raw.trim_start_matches(r"\\.\").to_string();
    let name = if short.is_empty() { projekt_i18n::t!("screens.n", number = index + 1) } else { format!("{} : {short}", index + 1) };
    let [left, top, right, bottom] = rect;
    Screen {
        name,
        width: (right - left).max(0) as u32,
        height: (bottom - top).max(0) as u32,
        x: left,
        y: top,
        main: flags & 1 != 0,
    }
}

#[cfg(windows)]
mod windows {
    //! `EnumDisplayMonitors` and `GetMonitorInfoW` (user32), declared by hand: no
    //! extra dependency for two functions.

    use std::ffi::c_void;

    use super::{Screen, screen_from_info};

    type Hmonitor = *mut c_void;
    type Hdc = *mut c_void;
    type Lparam = isize;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MonitorInfoExW {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
        sz_device: [u16; 32],
    }

    type Callback = unsafe extern "system" fn(Hmonitor, Hdc, *mut Rect, Lparam) -> i32;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumDisplayMonitors(hdc: Hdc, clip: *const Rect, callback: Option<Callback>, data: Lparam) -> i32;
        fn GetMonitorInfoW(monitor: Hmonitor, info: *mut MonitorInfoExW) -> i32;
    }

    unsafe extern "system" fn callback(monitor: Hmonitor, _hdc: Hdc, _rect: *mut Rect, data: Lparam) -> i32 {
        // SAFETY: `data` is the `&mut Vec<Screen>` passed by `list`, alive during the call.
        let list = unsafe { &mut *(data as *mut Vec<Screen>) };
        let mut info = MonitorInfoExW {
            cb_size: size_of::<MonitorInfoExW>() as u32,
            rc_monitor: Rect::default(),
            rc_work: Rect::default(),
            dw_flags: 0,
            sz_device: [0; 32],
        };
        // SAFETY: `info` is a valid MONITORINFOEXW whose `cbSize` is set.
        if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
            let r = info.rc_monitor;
            let _ = info.rc_work;
            list.push(screen_from_info(list.len(), &info.sz_device, [r.left, r.top, r.right, r.bottom], info.dw_flags));
        }
        1 // continue the enumeration
    }

    /// Screens in the order of `EnumDisplayMonitors`, the one of winit.
    pub fn list() -> Vec<Screen> {
        let mut list: Vec<Screen> = Vec::new();
        // SAFETY: synchronous callback; `list` lives until EnumDisplayMonitors returns.
        unsafe {
            EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(callback), &mut list as *mut Vec<Screen> as Lparam);
        }
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xrandr_is_parsed() {
        let t = "Monitors: 2\n 0: +*DP-1 2560/597x1440/336+0+0  DP-1\n 1: +HDMI-1 1920/527x1080/296+2560+0  HDMI-1\n";
        let e = parse_xrandr(t);
        assert_eq!(e.len(), 2);
        assert_eq!(e[1], Screen { name: "HDMI-1".into(), width: 1920, height: 1080, x: 2560, y: 0, main: false });
        assert!(e[0].main);
    }

    #[test]
    fn a_windows_screen_is_described_from_its_info() {
        let name: Vec<u16> = r"\\.\DISPLAY2".encode_utf16().chain([0, 0, 0]).collect();
        let e = screen_from_info(1, &name, [1920, 0, 1920 + 2560, 1440], 0);
        assert_eq!(e, Screen { name: "2 : DISPLAY2".into(), width: 2560, height: 1440, x: 1920, y: 0, main: false });
        assert_eq!(e.label(), "2 : DISPLAY2 (2560x1440)");
        let p = screen_from_info(0, &[0; 32], [0, 0, 1920, 1080], 1);
        assert!(p.main && p.name == "Écran 1");
    }
}
