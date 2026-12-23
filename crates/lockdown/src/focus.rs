//! Jendela ujian harus tetap di depan (FR-LCK-02).
//!
//! Catatan: `set_focus` dari Tauri (tao) **tidak** dipakai untuk merebut fokus.
//! Jika Windows menolak, tao menekan tombol Alt palsu (`SendInput`) supaya
//! diizinkan. Dipanggil berulang, Alt palsu itu membuat jendela masuk "mode
//! menu" sehingga klik tombol tidak bekerja (ditemukan saat uji di laptop).
//! Di sini dipakai `AttachThreadInput` yang tidak mengirim tombol apa pun.

/// `true` jika jendela `hwnd` (atau jendela milik/anaknya) sedang di depan.
/// Di luar Windows selalu `true`.
#[cfg(not(windows))]
pub fn is_foreground(_hwnd: isize) -> bool {
    true
}

/// Membawa jendela ke depan. Mengembalikan `true` jika berhasil.
#[cfg(not(windows))]
pub fn bring_to_front(_hwnd: isize) -> bool {
    true
}

#[cfg(windows)]
pub use sys::{bring_to_front, is_foreground};

#[cfg(windows)]
mod sys {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetAncestor, GetForegroundWindow, GetWindowThreadProcessId,
        SetForegroundWindow, GA_ROOT, GA_ROOTOWNER,
    };

    fn hwnd(h: isize) -> HWND {
        HWND(h as *mut core::ffi::c_void)
    }

    pub fn is_foreground(h: isize) -> bool {
        let ours = hwnd(h);
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() {
            // Sedang berpindah jendela; anggap belum lepas.
            return true;
        }
        // GA_ROOTOWNER: jendela pop-up milik halaman ujian (mis. daftar pilihan
        // WebView2) dihitung sebagai milik jendela ujian.
        fg == ours
            || unsafe { GetAncestor(fg, GA_ROOT) } == ours
            || unsafe { GetAncestor(fg, GA_ROOTOWNER) } == ours
    }

    pub fn bring_to_front(h: isize) -> bool {
        let ours = hwnd(h);
        unsafe {
            let fg = GetForegroundWindow();
            let fg_thread = if fg.0.is_null() {
                0
            } else {
                GetWindowThreadProcessId(fg, None)
            };
            let me = GetCurrentThreadId();
            // Menumpang antrean input jendela yang sedang di depan supaya
            // Windows mengizinkan SetForegroundWindow.
            let attached = fg_thread != 0
                && fg_thread != me
                && AttachThreadInput(me, fg_thread, true).as_bool();
            let _ = BringWindowToTop(ours);
            let ok = SetForegroundWindow(ours).as_bool();
            if attached {
                let _ = AttachThreadInput(me, fg_thread, false);
            }
            ok
        }
    }
}
