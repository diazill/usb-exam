//! Anti tangkap layar (FR-LCK-03).
//!
//! Dipanggil langsung, bukan lewat Tauri `set_content_protected`: fungsi itu
//! tidak melaporkan kegagalan. Di sini hasilnya dibaca kembali dari Windows.

/// Membuat jendela tampak hitam/hilang di screenshot dan rekaman layar.
/// `Err` berisi alasan jika Windows menolak. Aman dipanggil berulang.
pub fn protect(hwnd: isize) -> Result<(), String> {
    sys::protect(hwnd)
}

/// Mengizinkan jendela ditangkap lagi.
pub fn release(hwnd: isize) {
    sys::release(hwnd);
}

#[cfg(not(windows))]
mod sys {
    pub fn protect(_hwnd: isize) -> Result<(), String> {
        Ok(())
    }
    pub fn release(_hwnd: isize) {}
}

#[cfg(windows)]
mod sys {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowDisplayAffinity, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_MONITOR,
        WDA_NONE,
    };

    fn is_protected(hwnd: HWND) -> bool {
        let mut affinity = WDA_NONE.0;
        unsafe { GetWindowDisplayAffinity(hwnd, &mut affinity) }.is_ok() && affinity != WDA_NONE.0
    }

    pub fn protect(hwnd: isize) -> Result<(), String> {
        let hwnd = HWND(hwnd as *mut _);
        if is_protected(hwnd) {
            return Ok(());
        }
        // WDA_MONITOR (jendela hitam) untuk Windows 10 sebelum versi 2004.
        let set = unsafe {
            SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)
                .or_else(|_| SetWindowDisplayAffinity(hwnd, WDA_MONITOR))
        };
        match set {
            Ok(()) if is_protected(hwnd) => Ok(()),
            Ok(()) => Err("tidak diterapkan Windows".into()),
            Err(e) => Err(e.message()),
        }
    }

    pub fn release(hwnd: isize) {
        let _ = unsafe { SetWindowDisplayAffinity(HWND(hwnd as *mut _), WDA_NONE) };
    }
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn failure_is_reported() {
        assert!(super::protect(0).is_err(), "bukan jendela");
    }
}
