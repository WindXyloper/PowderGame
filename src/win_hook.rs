#[cfg(windows)]
pub mod win_resize_hook {
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    pub static IS_SIZING: AtomicBool = AtomicBool::new(false);
    static mut OLD_PROC: Option<WNDPROC> = None;

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match msg {
            WM_ENTERSIZEMOVE => IS_SIZING.store(true, Ordering::SeqCst),
            WM_EXITSIZEMOVE => IS_SIZING.store(false, Ordering::SeqCst),
            _ => {}
        }
        if let Some(old_proc) = OLD_PROC {
            CallWindowProcW(old_proc, hwnd, msg, w, l)
        } else {
            DefWindowProcW(hwnd, msg, w, l)
        }
    }

    pub unsafe fn install(hwnd: HWND) {
        let new_proc: WNDPROC = Some(wndproc);
        let old = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, std::mem::transmute(new_proc));
        OLD_PROC = Some(std::mem::transmute(old));
    }
}