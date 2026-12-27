//! Pemblokir tombol (FR-LCK-01).
//!
//! Memakai hook keyboard tingkat rendah Windows di thread tersendiri.
//! Fungsi hook harus selesai sangat cepat (Windows mencabut hook yang lambat),
//! jadi semua aturan disimpan di variabel atom dan tidak ada yang ditunggu.
//!
//! Windows+L ikut tertahan selama tombol Windows ditahan (`windows_key`).
//! Ctrl+Alt+Del **tidak bisa** diblokir dengan hook, dan sengaja dibiarkan
//! untuk menolong laptop yang macet (docs/KEAMANAN.md 3b).

use seb_config::{KeyPolicy, SecureAttentionPolicy};

// Kode tombol Windows (virtual-key), ditulis di sini supaya logika bisa dites di Linux.
const VK_TAB: u32 = 0x09;
const VK_ESCAPE: u32 = 0x1B;
const VK_SNAPSHOT: u32 = 0x2C;
const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;
const VK_APPS: u32 = 0x5D;
const VK_F1: u32 = 0x70;
const VK_F4: u32 = 0x73;
const VK_F12: u32 = 0x7B;

/// Aturan tombol: `true` = diblokir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyRules {
    pub alt_tab: bool,
    pub alt_esc: bool,
    pub alt_f4: bool,
    pub ctrl_esc: bool,
    pub ctrl_shift_esc: bool,
    pub esc: bool,
    pub windows_key: bool,
    pub menu_key: bool,
    pub print_screen: bool,
    /// Bit 0 = F1 ... bit 11 = F12.
    pub function_keys: u16,
}

impl KeyRules {
    pub fn from_config(k: &KeyPolicy, sas: &SecureAttentionPolicy) -> Self {
        let mut function_keys = 0u16;
        for (i, allowed) in k.function_keys.iter().enumerate() {
            if !allowed {
                function_keys |= 1 << i;
            }
        }
        Self {
            alt_tab: !k.alt_tab,
            alt_esc: !k.alt_esc,
            alt_f4: !k.alt_f4,
            ctrl_esc: !k.ctrl_esc,
            ctrl_shift_esc: !sas.task_manager,
            esc: !k.esc,
            windows_key: !k.start_menu,
            menu_key: !k.right_mouse,
            print_screen: !k.print_screen,
            function_keys,
        }
    }

    fn to_bits(self) -> u32 {
        let flags = [
            self.alt_tab,
            self.alt_esc,
            self.alt_f4,
            self.ctrl_esc,
            self.ctrl_shift_esc,
            self.esc,
            self.windows_key,
            self.menu_key,
            self.print_screen,
        ];
        let mut bits = u32::from(self.function_keys) << 16;
        for (i, f) in flags.iter().enumerate() {
            if *f {
                bits |= 1 << i;
            }
        }
        bits
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn from_bits(bits: u32) -> Self {
        let b = |i: u32| bits & (1 << i) != 0;
        Self {
            alt_tab: b(0),
            alt_esc: b(1),
            alt_f4: b(2),
            ctrl_esc: b(3),
            ctrl_shift_esc: b(4),
            esc: b(5),
            windows_key: b(6),
            menu_key: b(7),
            print_screen: b(8),
            function_keys: (bits >> 16) as u16,
        }
    }

    /// Keputusan untuk satu tombol (ditekan maupun dilepas).
    pub fn blocks(&self, vk: u32, alt: bool, ctrl: bool, shift: bool) -> bool {
        match vk {
            VK_TAB if alt => self.alt_tab,
            VK_ESCAPE if alt => self.alt_esc,
            VK_ESCAPE if ctrl && shift => self.ctrl_shift_esc,
            VK_ESCAPE if ctrl => self.ctrl_esc,
            VK_ESCAPE => self.esc,
            VK_F4 if alt => self.alt_f4 || self.function_keys & (1 << 3) != 0,
            VK_LWIN | VK_RWIN => self.windows_key,
            VK_APPS => self.menu_key,
            VK_SNAPSHOT => self.print_screen,
            VK_F1..=VK_F12 => self.function_keys & (1 << (vk - VK_F1)) != 0,
            _ => false,
        }
    }
}

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);
static RULES: AtomicU32 = AtomicU32::new(0);
static INSTALLED: AtomicBool = AtomicBool::new(false);
/// Hook benar-benar terpasang di Windows.
static HOOKED: AtomicBool = AtomicBool::new(false);
/// Jumlah tombol yang ditahan sejak hitungan terakhir direset (untuk cek laptop).
static BLOCKED: AtomicU32 = AtomicU32::new(0);
/// Jumlah Alt+Tab yang sampai ke hook (diblokir atau tidak). Untuk diagnosis:
/// jika Alt+Tab ditekan tapi angka ini 0, hook tidak menerima tombol sama sekali.
static ALT_TAB_SEEN: AtomicU32 = AtomicU32::new(0);
/// Jumlah semua tombol (ditekan) yang sampai ke hook selama memblokir.
/// Jika jauh lebih kecil dari yang diketik, hook tidak menerima semua tombol.
static KEYS_SEEN: AtomicU32 = AtomicU32::new(0);

/// Memasang hook (sekali) dan mulai memblokir sesuai aturan.
pub fn enable(rules: KeyRules) {
    RULES.store(rules.to_bits(), Ordering::SeqCst);
    ENABLED.store(true, Ordering::SeqCst);
    install();
}

/// Memasang ulang hook. Windows **diam-diam mencabut** hook yang terlambat
/// menjawab (mis. laptop sedang sibuk), sehingga Alt+Tab bisa lolos lagi.
/// Dipanggil berkala selama tombol diblokir.
pub fn refresh() {
    if INSTALLED.load(Ordering::SeqCst) {
        sys::refresh();
    }
}

/// Memasang hook tanpa memblokir apa pun (untuk cek laptop).
pub fn install() {
    if !INSTALLED.swap(true, Ordering::SeqCst) {
        sys::install();
    }
}

/// Berhenti memblokir (hook tetap terpasang tapi meneruskan semua tombol).
pub fn disable() {
    ENABLED.store(false, Ordering::SeqCst);
}

/// Hook terpasang di Windows pada percobaan terakhir (`install`/`refresh`).
pub fn hooked() -> bool {
    HOOKED.load(Ordering::SeqCst)
}

/// Menunggu hook terpasang, paling lama 1 detik: `install` bekerja di thread lain.
pub fn wait_hooked() -> bool {
    for _ in 0..20 {
        if hooked() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    hooked()
}

/// Jumlah tombol yang ditahan sejak `reset_blocked_count`.
pub fn blocked_count() -> u32 {
    BLOCKED.load(Ordering::SeqCst)
}

/// Jumlah Alt+Tab yang sampai ke hook sejak `reset_blocked_count`.
pub fn alt_tab_seen() -> u32 {
    ALT_TAB_SEEN.load(Ordering::SeqCst)
}

/// Jumlah semua tombol yang sampai ke hook sejak `reset_blocked_count`.
pub fn keys_seen() -> u32 {
    KEYS_SEEN.load(Ordering::SeqCst)
}

pub fn reset_blocked_count() {
    BLOCKED.store(0, Ordering::SeqCst);
    ALT_TAB_SEEN.store(0, Ordering::SeqCst);
    KEYS_SEEN.store(0, Ordering::SeqCst);
}

/// Aturan sebelum ujian (layar awal, password masuk) dan untuk tes keyboard.
/// Config belum terbuka, jadi semua tombol untuk keluar dari jendela diblokir.
/// Esc tetap boleh, supaya dialog "Pilih file ujian" bisa dibatalkan.
pub fn start_rules() -> KeyRules {
    KeyRules {
        alt_tab: true,
        alt_esc: true,
        alt_f4: true,
        ctrl_esc: true,
        ctrl_shift_esc: true,
        esc: false,
        windows_key: true,
        menu_key: true,
        print_screen: true,
        function_keys: 0,
    }
}

#[cfg(not(windows))]
mod sys {
    pub fn install() {}
    pub fn refresh() {}
}

#[cfg(windows)]
mod sys {
    use super::{KeyRules, ALT_TAB_SEEN, BLOCKED, ENABLED, HOOKED, KEYS_SEEN, RULES, VK_TAB};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{
        GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
        TranslateMessage, UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN,
        LLKHF_UP, MSG, WH_KEYBOARD_LL, WM_APP,
    };

    unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 && ENABLED.load(Ordering::Relaxed) {
            let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
            // Bendera Alt dari Windows, ditambah status tombol Alt saat ini
            // sebagai cadangan.
            let alt = kb.flags.0 & LLKHF_ALTDOWN.0 != 0
                || unsafe { GetAsyncKeyState(i32::from(VK_MENU.0)) } < 0;
            let ctrl = unsafe { GetAsyncKeyState(i32::from(VK_CONTROL.0)) } < 0;
            let shift = unsafe { GetAsyncKeyState(i32::from(VK_SHIFT.0)) } < 0;
            if kb.flags.0 & LLKHF_UP.0 == 0 {
                KEYS_SEEN.fetch_add(1, Ordering::Relaxed);
                if kb.vkCode == VK_TAB && alt {
                    ALT_TAB_SEEN.fetch_add(1, Ordering::Relaxed);
                }
            }
            let rules = KeyRules::from_bits(RULES.load(Ordering::Relaxed));
            if rules.blocks(kb.vkCode, alt, ctrl, shift) {
                // Hanya saat ditekan, supaya satu tekanan dihitung sekali.
                if kb.flags.0 & LLKHF_UP.0 == 0 {
                    BLOCKED.fetch_add(1, Ordering::Relaxed);
                }
                return LRESULT(1);
            }
        }
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }

    /// Thread hook (untuk mengirim pesan "pasang ulang").
    static THREAD_ID: AtomicU32 = AtomicU32::new(0);
    /// Kegagalan memasang hook sudah dicatat di log.
    static FAILED: AtomicBool = AtomicBool::new(false);
    const WM_REHOOK: u32 = WM_APP + 1;

    unsafe fn set_hook() -> Option<HHOOK> {
        let module = unsafe { GetModuleHandleW(None) }.ok().map(Into::into);
        match unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), module, 0) } {
            Ok(h) => {
                HOOKED.store(true, Ordering::SeqCst);
                Some(h)
            }
            Err(e) => {
                // Dicoba lagi setiap 2 detik; cukup dicatat sekali per kegagalan.
                if HOOKED.swap(false, Ordering::SeqCst) || !FAILED.swap(true, Ordering::SeqCst) {
                    tracing::error!(error = %e, "hook keyboard gagal dipasang");
                }
                None
            }
        }
    }

    pub fn install() {
        std::thread::Builder::new()
            .name("keyboard-hook".into())
            .spawn(|| unsafe {
                // Prioritas tinggi: hook yang lambat menjawab (laptop sibuk/HDD)
                // dicabut Windows diam-diam.
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
                let mut current = set_hook();
                if current.is_some() {
                    tracing::info!("hook keyboard terpasang");
                }
                THREAD_ID.store(GetCurrentThreadId(), Ordering::SeqCst);
                // Hook tingkat rendah butuh antrean pesan di thread yang memasangnya.
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    if msg.message == WM_REHOOK {
                        // Hook baru dulu, baru hook lama dilepas: tidak ada celah.
                        if let Some(fresh) = set_hook() {
                            if let Some(old) = current.replace(fresh) {
                                let _ = UnhookWindowsHookEx(old);
                            }
                        }
                        continue;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            })
            .expect("thread hook keyboard");
    }

    /// Meminta thread hook memasang ulang hook-nya.
    pub fn refresh() {
        let id = THREAD_ID.load(Ordering::SeqCst);
        if id != 0 {
            let _ = unsafe { PostThreadMessageW(id, WM_REHOOK, WPARAM(0), LPARAM(0)) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strict() -> KeyRules {
        KeyRules {
            alt_tab: true,
            alt_esc: true,
            alt_f4: true,
            ctrl_esc: true,
            ctrl_shift_esc: true,
            esc: false,
            windows_key: true,
            menu_key: true,
            print_screen: true,
            function_keys: 0b1111_1110_1111, // F5 boleh
        }
    }

    #[test]
    fn blocks_switching_keys() {
        let r = strict();
        assert!(r.blocks(VK_TAB, true, false, false), "Alt+Tab");
        assert!(
            !r.blocks(VK_TAB, false, false, false),
            "Tab biasa tetap jalan"
        );
        assert!(r.blocks(VK_LWIN, false, false, false));
        assert!(r.blocks(VK_RWIN, false, false, false));
        assert!(r.blocks(VK_ESCAPE, false, true, false), "Ctrl+Esc");
        assert!(
            r.blocks(VK_ESCAPE, false, true, true),
            "Ctrl+Shift+Esc (Task Manager)"
        );
        assert!(
            !r.blocks(VK_ESCAPE, false, false, false),
            "Esc diizinkan config"
        );
        assert!(r.blocks(VK_F4, true, false, false), "Alt+F4");
        assert!(r.blocks(VK_SNAPSHOT, false, false, false));
        assert!(!r.blocks(0x41, true, true, false), "huruf biasa");
    }

    #[test]
    fn start_rules_block_leaving_but_not_typing() {
        let r = start_rules();
        assert!(r.blocks(VK_TAB, true, false, false), "Alt+Tab");
        assert!(r.blocks(VK_F4, true, false, false), "Alt+F4");
        assert!(r.blocks(VK_LWIN, false, false, false));
        assert!(r.blocks(VK_ESCAPE, false, true, false), "Ctrl+Esc");
        assert!(r.blocks(VK_ESCAPE, false, true, true), "Task Manager");
        assert!(!r.blocks(VK_ESCAPE, false, false, false), "Esc di dialog");
        assert!(!r.blocks(VK_TAB, false, false, false), "Tab biasa");
        assert!(!r.blocks(0x42, false, true, true), "Ctrl+Shift+B (BAASI)");
    }

    #[test]
    fn function_keys_follow_config() {
        let r = strict();
        assert!(r.blocks(VK_F1, false, false, false));
        assert!(!r.blocks(VK_F1 + 4, false, false, false), "F5 boleh");
        assert!(r.blocks(VK_F12, false, false, false));
    }

    #[test]
    fn bits_roundtrip() {
        let r = strict();
        assert_eq!(KeyRules::from_bits(r.to_bits()), r);
        assert_eq!(
            KeyRules::from_bits(KeyRules::default().to_bits()),
            KeyRules::default()
        );
    }
}
