//! Native window access GPUI does not offer: the raw handle, and placement that its
//! Windows backend gets wrong.
//!
//! GPUI on Windows creates a window on the primary monitor (`CW_USEDEFAULT`) and then
//! moves it into place. If the target monitor has a different DPI, the move triggers
//! `WM_DPICHANGED`, and GPUI applies the system's suggested rectangle, which scales the
//! window by the DPI ratio: a 1024 x 1280 window placed on a 100 % monitor from a
//! 125 % primary ends up 819 x 1024. The kit re-applies the placement afterwards
//! (see `dev::settle_test_window`). Firefly issue: "GPUI 0.3 on Windows shrinks a window
//! placed on a monitor whose DPI differs from the primary's".

use crate::gpui::Window;

/// The native handle of `window`, to act on outside a GPUI window update.
#[cfg(windows)]
pub fn native_handle(window: &Window) -> anyhow::Result<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window)
        .map_err(|e| anyhow::anyhow!("no window handle: {e:?}"))?
        .as_raw()
    else {
        anyhow::bail!("not a Win32 window");
    };
    Ok(handle.hwnd.get())
}

/// Make the window cover its monitor exactly, keeping it topmost, without activating it.
///
/// Call it OUTSIDE `update_window`: the move sends `WM_SIZE` synchronously, and GPUI
/// drops the resize while the window is borrowed, leaving the layout at the old size.
#[cfg(windows)]
pub fn fill_monitor(hwnd: isize) -> anyhow::Result<()> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SetWindowPos,
    };

    let hwnd = HWND(hwnd as *mut _);
    // SAFETY: `hwnd` is a live window of this process; the calls only read monitor
    // information and move that window.
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            // l10n: literal (a developer's error)
            anyhow::bail!("GetMonitorInfoW failed");
        }
        let r = info.rcMonitor;
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        )?;
    }
    Ok(())
}

/// Give the window a client area of `width` x `height` physical pixels, its frame
/// around it, at the top-left corner of its monitor; topmost, without activating it.
/// For snapshots at a set size (a phone's, say). Same rule as [`fill_monitor`]: outside
/// `update_window`.
#[cfg(windows)]
pub fn place_client(hwnd: isize, width: i32, height: i32) -> anyhow::Result<()> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SetWindowPos,
    };

    let hwnd = HWND(hwnd as *mut _);
    // A move across monitors with different DPI rescales the frame (WM_DPICHANGED);
    // once on the target monitor a second pass sticks.
    for _ in 0..2 {
        // SAFETY: `hwnd` is a live window of this process; the calls read its
        // rectangles and its monitor's, and move that window.
        unsafe {
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                // l10n: literal (a developer's error)
                anyhow::bail!("GetMonitorInfoW failed");
            }
            let [l, t, r, b] = window_rect(hwnd.0 as isize)?;
            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client)?;
            let frame_w = (r - l) - (client.right - client.left);
            let frame_h = (b - t) - (client.bottom - client.top);
            let m = info.rcMonitor;
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                m.left,
                m.top,
                width + frame_w,
                height + frame_h,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )?;
            GetClientRect(hwnd, &mut client)?;
            if client.right - client.left == width && client.bottom - client.top == height {
                break;
            }
        }
    }
    Ok(())
}

/// A window's outer rectangle in physical pixels: left, top, right, bottom.
pub type PhysicalRect = [i32; 4];

/// The window's outer rectangle in physical pixels.
#[cfg(windows)]
pub fn window_rect(hwnd: isize) -> anyhow::Result<PhysicalRect> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let mut rect = RECT::default();
    // SAFETY: reads the rectangle of a live window of this process.
    unsafe { GetWindowRect(HWND(hwnd as *mut _), &mut rect)? };
    Ok([rect.left, rect.top, rect.right, rect.bottom])
}

/// Move and size the window to `rect` (physical pixels) without activating it or
/// changing its z-order. Same rule as [`fill_monitor`]: outside `update_window`.
#[cfg(windows)]
pub fn set_window_rect(hwnd: isize, rect: PhysicalRect) -> anyhow::Result<()> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};
    let [l, t, r, b] = rect;
    // A move across monitors with different DPI makes GPUI apply the system's rescaled
    // rectangle (WM_DPICHANGED); once on the target monitor a second move sticks.
    for _ in 0..2 {
        // SAFETY: moves a live window of this process.
        unsafe {
            SetWindowPos(
                HWND(hwnd as *mut _),
                None,
                l,
                t,
                r - l,
                b - t,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )?
        };
        if window_rect(hwnd)? == rect {
            break;
        }
    }
    Ok(())
}

/// What a window's caption buttons ask of the system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptionCommand {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Ask the system for what a caption button does (`WM_SYSCOMMAND`, as the buttons
/// themselves ask), so a close goes through the app's own close handling: the kit's
/// window controls pressed from the keyboard.
#[cfg(windows)]
pub fn caption_command(hwnd: isize, command: CaptionCommand) -> anyhow::Result<()> {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        PostMessageW, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE, WM_SYSCOMMAND,
    };
    let sc = match command {
        CaptionCommand::Minimize => SC_MINIMIZE,
        CaptionCommand::Maximize => SC_MAXIMIZE,
        CaptionCommand::Restore => SC_RESTORE,
        CaptionCommand::Close => SC_CLOSE,
    };
    // SAFETY: posts a message to a live window of this process; nothing is borrowed.
    unsafe {
        PostMessageW(
            Some(HWND(hwnd as *mut _)),
            WM_SYSCOMMAND,
            WPARAM(sc as usize),
            LPARAM(0),
        )?;
    }
    Ok(())
}

/// Whether the window can be seen: visible and not minimised.
#[cfg(windows)]
pub fn is_shown(hwnd: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
    let hwnd = HWND(hwnd as *mut _);
    // SAFETY: both only read the window's state; a stale handle answers false.
    unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() }
}

#[cfg(not(windows))]
pub fn is_shown(_hwnd: isize) -> bool {
    true
}

#[cfg(not(windows))]
pub fn caption_command(_hwnd: isize, _command: CaptionCommand) -> anyhow::Result<()> {
    anyhow::bail!("not available on this platform")
}

/// The Windows build number (22621 is Windows 11 22H2), read without the
/// compatibility shims `GetVersionEx` applies.
#[cfg(windows)]
pub fn windows_build() -> Option<u32> {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: fills a correctly sized structure this function owns.
    let status = unsafe { RtlGetVersion(&mut info) };
    status.is_ok().then_some(info.dwBuildNumber)
}

#[cfg(not(windows))]
pub fn windows_build() -> Option<u32> {
    None
}

#[cfg(not(windows))]
pub fn window_rect(_hwnd: isize) -> anyhow::Result<PhysicalRect> {
    anyhow::bail!("not available on this platform")
}

#[cfg(not(windows))]
pub fn set_window_rect(_hwnd: isize, _rect: PhysicalRect) -> anyhow::Result<()> {
    anyhow::bail!("not available on this platform")
}

#[cfg(not(windows))]
pub fn native_handle(_window: &Window) -> anyhow::Result<isize> {
    anyhow::bail!("not available on this platform")
}

#[cfg(not(windows))]
pub fn place_client(_hwnd: isize, _width: i32, _height: i32) -> anyhow::Result<()> {
    anyhow::bail!("not available on this platform")
}

#[cfg(not(windows))]
pub fn fill_monitor(_hwnd: isize) -> anyhow::Result<()> {
    anyhow::bail!("not available on this platform")
}
