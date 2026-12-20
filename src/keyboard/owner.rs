//! An owned window stays above its owner and never covers other applications;
//! egui viewports cannot be given an owner, so it is set on the native window.

/// Makes our window titled `owner` own our window titled `title`; false while either is not
/// found.
#[cfg(windows)]
pub(super) fn adopt(owner: &str, title: &str) -> bool {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    type Hwnd = *mut c_void;
    const GWLP_HWNDPARENT: i32 = -8;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowExW(parent: Hwnd, after: Hwnd, class: *const u16, title: *const u16) -> Hwnd;
        fn GetWindowThreadProcessId(window: Hwnd, process: *mut u32) -> u32;
        fn SetWindowLongPtrW(window: Hwnd, index: i32, value: isize) -> isize;
        fn SetWindowPos(
            window: Hwnd,
            after: Hwnd,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }
    /// Our top-level window titled `title`.
    fn find(title: &str) -> Option<Hwnd> {
        let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
        let mut window = null_mut();
        loop {
            // SAFETY: the handles come from the window manager and are only passed back to it.
            window = unsafe { FindWindowExW(null_mut(), window, null(), title.as_ptr()) };
            if window.is_null() {
                return None;
            }
            let mut process = 0;
            // SAFETY: a stale handle only yields no process id.
            unsafe { GetWindowThreadProcessId(window, &mut process) };
            if process == std::process::id() {
                return Some(window);
            }
        }
    }
    let (Some(owner), Some(window)) = (find(owner), find(title)) else {
        return false;
    };
    // SAFETY: both handles are live windows of this process.
    unsafe {
        SetWindowLongPtrW(window, GWLP_HWNDPARENT, owner as isize);
        // A new owner does not reorder; bring the window above it without activating it.
        let flags = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE;
        SetWindowPos(window, null_mut(), 0, 0, 0, 0, flags);
    }
    true
}

#[cfg(not(windows))]
pub(super) fn adopt(_: &str, _: &str) -> bool {
    true
}
