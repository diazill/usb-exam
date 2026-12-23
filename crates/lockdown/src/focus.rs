//! Jendela ujian harus tetap di depan (FR-LCK-02).

/// `true` jika jendela `hwnd` (atau jendela anaknya) sedang di depan.
/// Di luar Windows selalu `true`.
#[cfg(not(windows))]
pub fn is_foreground(_hwnd: isize) -> bool {
    true
}

#[cfg(windows)]
pub fn is_foreground(hwnd: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetForegroundWindow, GA_ROOT};
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        // Sedang berpindah jendela; anggap belum lepas.
        return true;
    }
    let root = unsafe { GetAncestor(fg, GA_ROOT) };
    let ours = HWND(hwnd as *mut core::ffi::c_void);
    fg == ours || root == ours
}
