#![allow(unsafe_code)]
// This is the sole FFI boundary. Callers pass a live Tauri window on its UI thread.
use ::windows::Win32::{
    Foundation::{COLORREF, E_INVALIDARG, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::{
        Dwm::{
            DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
            DWMWCP_ROUND, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
        },
        Gdi::{
            CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, InvalidateRect,
            MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, MonitorFromWindow,
            SetWindowRgn,
        },
    },
    UI::{
        Controls::{
            MARGINS, SetWindowThemeAttribute, WTA_NONCLIENT, WTA_OPTIONS, WTNCA_NODRAWCAPTION,
            WTNCA_NODRAWICON,
        },
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::GetDoubleClickTime,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetClientRect, GetWindowRect, IsIconic, IsZoomed, MINMAXINFO, NCCALCSIZE_PARAMS,
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOMOVE, SWP_NOZORDER,
            SetWindowPos, WM_DPICHANGED, WM_GETMINMAXINFO, WM_NCACTIVATE, WM_NCCALCSIZE,
            WM_NCDESTROY, WM_NCPAINT, WM_SIZE,
        },
    },
};
use tauri::WebviewWindow;

pub enum Frame {
    Modern,
    Legacy,
}

// Called once on the owning thread before first show. Tao keeps WS_CAPTION
// and WS_THICKFRAME for resizing even with decorations disabled.
pub fn install_frame(window: &WebviewWindow) -> Option<Frame> {
    if window.label() != "main" {
        return None;
    }
    configure_frame(window.hwnd().ok()?)
}

fn configure_frame(hwnd: HWND) -> Option<Frame> {
    // SAFETY: The HWND is live, the preference has the matching DWM type, and
    // the subclass stores a boolean, never a pointer into the Rust stack.
    unsafe {
        let corners = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&DWMWCP_ROUND).cast(),
            std::mem::size_of_val(&DWMWCP_ROUND) as u32,
        );
        // A region disables native DWM rounding. Only use it when the attribute
        // itself is unsupported (Windows 10), never on a transient DWM error.
        let legacy = corners.is_err_and(|e| e.code() == E_INVALIDARG);
        // Tao includes the shadow gutters in the initial outer rect. Preserve
        // the actual WebView size when the subclass removes those insets.
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client).ok()?;
        if !SetWindowSubclass(hwnd, Some(frame_proc), 1, usize::from(legacy)).as_bool() {
            return None;
        }
        // Keep the frame styles for DWM and resizing, but give WebView2 sole
        // ownership of the visible caption. Leave the system menu available.
        let flags = WTNCA_NODRAWCAPTION | WTNCA_NODRAWICON;
        let options = WTA_OPTIONS {
            dwFlags: flags,
            dwMask: flags,
        };
        let _ = SetWindowThemeAttribute(
            hwnd,
            WTA_NONCLIENT,
            std::ptr::from_ref(&options).cast(),
            std::mem::size_of_val(&options) as u32,
        );
        let frame = if legacy {
            Some(Frame::Legacy)
        } else {
            // Mica must cover the client behind WebView2, not just a 1px rim.
            // Negative margins extend inward without reserving resize gutters.
            let margins = MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            };
            DwmExtendFrameIntoClientArea(hwnd, &margins)
                .ok()
                .map(|()| Frame::Modern)
        };
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            client.right,
            client.bottom,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOCOPYBITS | SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .ok()?;
        // Removing the gutters can change the outer size without changing
        // the client size, in which case Windows need not send WM_SIZE.
        if legacy {
            update_region(hwnd);
        }
        frame
    }
}

// UxTheme can paint a title or a frame independently of WM_NCPAINT. These
// undocumented message IDs match SDL's borderless window handler.
const WM_NCUAHDRAWCAPTION: u32 = 0x00AE;
const WM_NCUAHDRAWFRAME: u32 = 0x00AF;

fn monitor_info(hwnd: HWND, proposed: Option<&RECT>) -> Option<MONITORINFO> {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: hwnd is owned by this thread. The proposed rect (if any) and
    // the sized output buffer remain valid for these synchronous queries.
    unsafe {
        let monitor = match proposed {
            Some(rect) => MonitorFromRect(rect, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
        };
        GetMonitorInfoW(monitor, &mut info)
            .as_bool()
            .then_some(info)
    }
}

fn maximize_bounds(limits: &mut MINMAXINFO, info: &MONITORINFO) {
    // MINMAXINFO uses monitor-relative positions, unlike WM_NCCALCSIZE.
    let work = info.rcWork;
    limits.ptMaxPosition.x = work.left - info.rcMonitor.left;
    limits.ptMaxPosition.y = work.top - info.rcMonitor.top;
    limits.ptMaxSize.x = work.right - work.left;
    limits.ptMaxSize.y = work.bottom - work.top;
}

unsafe extern "system" fn frame_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    legacy: usize,
) -> LRESULT {
    // SAFETY: comctl32 invokes this on the owning thread. Windows supplies
    // writable MINMAXINFO / NCCALCSIZE_PARAMS buffers for the respective
    // messages. Never hold a reference across DefSubclassProc.
    unsafe {
        match msg {
            WM_GETMINMAXINFO if lp.0 != 0 => {
                // Keep Tao's min/max tracking limits. Without a non-client
                // inset, the maximized *outer* rect must also fit rcWork.
                let result = DefSubclassProc(hwnd, msg, wp, lp);
                if let Some(info) = monitor_info(hwnd, None) {
                    maximize_bounds(&mut *(lp.0 as *mut MINMAXINFO), &info);
                }
                return result;
            }
            WM_NCCALCSIZE if wp.0 == 0 => return LRESULT(0),
            WM_NCCALCSIZE if lp.0 != 0 => {
                if IsZoomed(hwnd).as_bool() {
                    let rect = &mut (*(lp.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                    if let Some(info) = monitor_info(hwnd, Some(rect)) {
                        *rect = info.rcWork;
                    }
                }
                return LRESULT(0);
            }
            WM_NCUAHDRAWCAPTION | WM_NCUAHDRAWFRAME => return LRESULT(0),
            // A rounded region makes Windows 10 paint a classic non-client
            // frame even when the entire client is already occupied by WebView2.
            WM_NCPAINT if legacy != 0 => return LRESULT(0),
            // Keep Tao's activation handling, but prevent DefWindowProc from
            // repainting the caption behind the translucent WebView.
            WM_NCACTIVATE if !IsIconic(hwnd).as_bool() => {
                return DefSubclassProc(hwnd, msg, wp, LPARAM(-1));
            }
            WM_SIZE | WM_DPICHANGED if legacy != 0 => {
                // Let Wry position the WebView before SetWindowRgn can re-enter.
                let result = DefSubclassProc(hwnd, msg, wp, lp);
                update_region(hwnd);
                return result;
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(frame_proc), id);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

fn update_region(hwnd: HWND) {
    // SetWindowRgn can synchronously re-enter the window procedure.
    thread_local! { static UPDATING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
    // SAFETY: hwnd belongs to this UI thread. The OS takes ownership of a
    // successful region; only a rejected handle remains ours to delete.
    unsafe {
        let mut rect = RECT::default();
        if IsIconic(hwnd).as_bool()
            || GetWindowRect(hwnd, &mut rect).is_err()
            || UPDATING.replace(true)
        {
            return;
        }
        if IsZoomed(hwnd).as_bool() {
            SetWindowRgn(hwnd, None, true);
        } else {
            let diameter = (16 * GetDpiForWindow(hwnd) as i32 + 48) / 96;
            // CreateRoundRectRgn excludes the right and bottom edges.
            let region = CreateRoundRectRgn(
                0,
                0,
                rect.right - rect.left + 1,
                rect.bottom - rect.top + 1,
                diameter,
                diameter,
            );
            if !region.is_invalid() && SetWindowRgn(hwnd, Some(region), true) == 0 {
                let _ = DeleteObject(region.into());
            }
        }
        UPDATING.set(false);
    }
}

pub fn appearance(window: &WebviewWindow, dark: bool) -> Result<(), ()> {
    // The transparent tray owns its rounded card and shadow entirely in CSS.
    if window.label() != "main" {
        return Ok(());
    }
    let hwnd = window.hwnd().map_err(|_| ())?;
    let dark = i32::from(dark);
    let border = COLORREF(if dark != 0 { 0x00363940 } else { 0x00DCDFE4 });
    // SAFETY: Tauri owns this live HWND. Each pointer references a correctly sized
    // value for the named DWM attribute and remains valid throughout the call.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            std::ptr::from_ref(&dark).cast(),
            std::mem::size_of_val(&dark) as u32,
        )
        .map_err(|_| ())?;
        // Tao 0.35 refreshes a theme via DefWindowProcW(WM_NCACTIVATE),
        // bypassing our subclass. Have the next paint erase any cached caption
        // with the host's transparent black brush, without a synchronous redraw.
        let _ = InvalidateRect(Some(hwnd), None, true);
        // SAFETY: COLORREF uses 0x00BBGGRR. Its pointer and byte count agree.
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&border as *const COLORREF).cast(),
            std::mem::size_of_val(&border) as u32,
        )
        .map_err(|_| ())?;
    }
    Ok(())
}

pub fn double_click_ms() -> u32 {
    // SAFETY: This Win32 query takes no pointers and does not mutate application memory.
    unsafe { GetDoubleClickTime() }
}

pub fn open_file(path: &std::path::Path) -> Result<(), isize> {
    use ::windows::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        core::{HSTRING, PCWSTR, w},
    };
    let file = HSTRING::from(path.as_os_str());
    // SAFETY: The validated absolute file path is a live, NUL-terminated HSTRING.
    // No parameters or working directory are accepted. "open" uses the system
    // association on Tauri's COM-initialized UI thread. The return value is checked.
    let status = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &file,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    }
    .0 as isize;
    if status > 32 { Ok(()) } else { Err(status) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::windows::{
        Win32::{
            Foundation::POINT,
            UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, IsWindowVisible, SendMessageW, WS_EX_WINDOWEDGE,
                WS_OVERLAPPEDWINDOW,
            },
        },
        core::w,
    };

    #[test]
    fn maximize_respects_taskbars_and_negative_monitor_origins() {
        let monitor = MONITORINFO {
            rcMonitor: RECT {
                left: -1920,
                top: -200,
                right: 0,
                bottom: 880,
            },
            rcWork: RECT {
                left: -1872,
                top: -168,
                right: 0,
                bottom: 880,
            },
            ..Default::default()
        };
        let min = POINT { x: 920, y: 620 };
        let mut limits = MINMAXINFO {
            ptMinTrackSize: min,
            ..Default::default()
        };
        maximize_bounds(&mut limits, &monitor);
        assert_eq!(limits.ptMaxPosition, POINT { x: 48, y: 32 });
        assert_eq!(limits.ptMaxSize, POINT { x: 1872, y: 1048 });
        assert_eq!(limits.ptMinTrackSize, min);
    }

    #[test]
    fn hidden_frame_keeps_client_size_and_filters_native_caption_paint() {
        // Observe what would reach the host beneath our real subclass.
        unsafe extern "system" fn host(
            hwnd: HWND,
            msg: u32,
            wp: WPARAM,
            lp: LPARAM,
            _: usize,
            _: usize,
        ) -> LRESULT {
            match msg {
                WM_NCUAHDRAWCAPTION | WM_NCUAHDRAWFRAME => LRESULT(1),
                WM_NCACTIVATE => LRESULT(lp.0),
                // SAFETY: Forward unmodified parameters within the subclass callback.
                _ => unsafe { DefSubclassProc(hwnd, msg, wp, lp) },
            }
        }
        // SAFETY: Only a private, never-shown HWND is used, created and destroyed
        // on this test thread. All message parameters outlive synchronous dispatch.
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_WINDOWEDGE,
                w!("STATIC"),
                w!("frame-test"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                1120,
                740,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let mut initial = RECT::default();
            GetClientRect(hwnd, &mut initial).unwrap();
            assert!(SetWindowSubclass(hwnd, Some(host), 2, 0).as_bool());
            configure_frame(hwnd).expect("frame");
            let mut client = RECT::default();
            let mut outer = RECT::default();
            GetClientRect(hwnd, &mut client).unwrap();
            GetWindowRect(hwnd, &mut outer).unwrap();
            assert_eq!(client, initial);
            assert_eq!(outer.right - outer.left, client.right);
            assert_eq!(outer.bottom - outer.top, client.bottom);
            let info = monitor_info(hwnd, None).unwrap();
            let mut limits = MINMAXINFO::default();
            SendMessageW(
                hwnd,
                WM_GETMINMAXINFO,
                None,
                Some(LPARAM(std::ptr::from_mut(&mut limits) as isize)),
            );
            let x = info.rcMonitor.left + limits.ptMaxPosition.x;
            let y = info.rcMonitor.top + limits.ptMaxPosition.y;
            assert_eq!(
                RECT {
                    left: x,
                    top: y,
                    right: x + limits.ptMaxSize.x,
                    bottom: y + limits.ptMaxSize.y
                },
                info.rcWork
            );
            for msg in [WM_NCUAHDRAWCAPTION, WM_NCUAHDRAWFRAME] {
                assert_eq!(SendMessageW(hwnd, msg, None, None), LRESULT(0));
            }
            assert_eq!(
                SendMessageW(hwnd, WM_NCACTIVATE, Some(WPARAM(1)), None),
                LRESULT(-1)
            );
            assert!(!IsWindowVisible(hwnd).as_bool());
            DestroyWindow(hwnd).unwrap();
        }
    }
}
