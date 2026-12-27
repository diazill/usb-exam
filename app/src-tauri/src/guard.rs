//! Pengunci dan pemantau selama ujian (Tahap 2: FR-LCK-01..07, 11).
//!
//! - Tombol dan fokus dikunci sejak layar awal tampil (`engage_start`). Sebelum
//!   ujian, tombol "Keluar" selalu bisa dipakai tanpa password.
//! - Setelah password masuk benar, aturan dari config yang berlaku (`engage`).
//! - Hanya memakai pengunci yang otomatis hilang saat proses berhenti:
//!   hook keyboard, jendela selalu di atas, larangan tangkap layar.
//! - Pemantau memeriksa ulang setiap 2 detik. Jika ada pelanggaran, halaman
//!   ujian disembunyikan dan layar kunci tampil sampai masalahnya selesai.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use lockdown::capture;
use lockdown::display::{self, DisplayVerdict};
use lockdown::keyboard::{self, KeyRules};
use lockdown::processes::{self, Rules};
use lockdown::{environment, processes::Found};
use seb_config::SebConfig;
use tauri::{AppHandle, Emitter, Manager};

use crate::admin::Bypass;
use crate::browser::{self, LaunchOptions, UI, WINDOW};
use crate::commands::AppState;
use crate::session::{ActiveExam, Block, Phase, Session};
use crate::unfinished;

const INTERVAL: Duration = Duration::from_secs(2);
/// Setelah sekian sandi di layar kunci salah, ada jeda (lihat `LOCKOUT`).
const MAX_WRONG_CODES: u32 = 5;

static MONITOR_STARTED: AtomicBool = AtomicBool::new(false);
/// Jendela harus tetap di depan (tidak pernah menyala di mode `--windowed`).
static HOLD_FOCUS: AtomicBool = AtomicBool::new(false);

/// Aturan pemeriksaan untuk satu ujian.
pub struct Checker {
    rules: Rules,
    settings: SebConfig,
    /// Dicek sekali saja: perangkat tidak berubah selama ujian.
    vm: Option<&'static str>,
    /// Tombol harus terkunci (tidak di mode `--windowed`).
    lock_keys: bool,
    /// Jendela yang tidak boleh ditangkap layar. `None`: config mengizinkan.
    protect: Option<isize>,
    /// Latihan BAASI: layar dianggap tidak pasti sampai sandi BAASI diketik.
    demo_baasi: bool,
    /// Pemeriksaan yang dilewati atas izin admin.
    bypass: Bypass,
}

/// Hasil satu pemeriksaan.
pub struct Outcome {
    pub block: Option<Block>,
    pub prohibited_pids: Vec<u32>,
}

impl Checker {
    pub fn new(
        settings: &SebConfig,
        lock_keys: bool,
        protect: Option<isize>,
        demo_baasi: bool,
        bypass: Bypass,
    ) -> Self {
        let rules = Rules::new(&settings.prohibited_processes);
        tracing::info!(aplikasi_terlarang = rules.len(), "aturan pemeriksaan");
        Self {
            rules,
            settings: settings.clone(),
            vm: environment::virtual_machine(),
            lock_keys,
            protect,
            demo_baasi,
            bypass,
        }
    }

    pub fn evaluate(&self, display_approved: bool) -> Outcome {
        let none = |block| Outcome {
            block: Some(block),
            prohibited_pids: Vec::new(),
        };
        if environment::remote_session() && !self.bypass.remote_session {
            return none(Block::RemoteSession);
        }
        let vm_allowed = self.settings.allow_virtual_machine || self.bypass.virtual_machine;
        if let Some(name) = self.vm.filter(|_| !vm_allowed) {
            return none(Block::VirtualMachine { name: name.into() });
        }
        // Pemantau memasang ulang hook setiap 2 detik, jadi kunci ini bisa lepas sendiri.
        if self.lock_keys && !self.bypass.keyboard && !keyboard::hooked() {
            return none(Block::KeyboardUnlocked);
        }
        if let Some(hwnd) = self.protect {
            // Dipasang lagi jika lepas. Tetap dicoba walau kegagalannya diizinkan admin.
            if let Err(error) = capture::protect(hwnd) {
                if !self.bypass.capture {
                    tracing::debug!(error, "anti tangkap layar gagal");
                    return none(Block::CaptureUnprotected);
                }
            }
        }
        let mut running = processes::running();
        running.retain(|p| !self.bypass.allows_app(&p.name));
        let found: Vec<Found> = self.rules.find(&running);
        if !found.is_empty() {
            return Outcome {
                prohibited_pids: found.iter().flat_map(|f| f.pids.iter().copied()).collect(),
                block: Some(Block::Processes {
                    names: found.into_iter().map(|f| f.name).collect(),
                }),
            };
        }
        let policy = &self.settings.displays;
        let snapshot = display::probe();
        let block = match display::classify(&snapshot, policy) {
            // Mode demo: laptop normal diperlakukan seperti laptop bermasalah.
            DisplayVerdict::Ok | DisplayVerdict::Uncertain
                if self.demo_baasi && !display_approved =>
            {
                Some(Block::DisplayUncertain { demo: true })
            }
            DisplayVerdict::Ok => None,
            verdict if self.bypass.allows_display(verdict) => None,
            DisplayVerdict::TooMany { count, max } => Some(Block::TooManyDisplays { count, max }),
            DisplayVerdict::ExternalOnly => Some(Block::ExternalDisplay),
            DisplayVerdict::Uncertain if policy.ignore_failure || display_approved => None,
            DisplayVerdict::Uncertain => {
                tracing::debug!(?snapshot, "layar tidak pasti");
                Some(Block::DisplayUncertain { demo: false })
            }
        };
        Outcome {
            block,
            prohibited_pids: Vec::new(),
        }
    }
}

fn with_session<R>(app: &AppHandle, f: impl FnOnce(&mut Session) -> R) -> R {
    let state = app.state::<AppState>();
    let mut s = state.session.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut s)
}

/// Menyimpan hasil pemeriksaan ke sesi. Mengembalikan `true` jika layar kunci berubah.
pub fn apply(s: &mut Session, outcome: Outcome) -> bool {
    s.guard.prohibited_pids = outcome.prohibited_pids;
    // Masalah lain dibereskan dulu; pengawas terakhir.
    let block = outcome.block.or_else(|| {
        let p = s.guard.unfinished.as_ref()?;
        Some(Block::Unfinished {
            started: p.started,
            reopened: p.reopened,
            restarted: p.restarted,
            admin: !s.has_quit_password(),
        })
    });
    if block == s.block {
        return false;
    }
    match &block {
        Some(b) => tracing::warn!(?b, "ujian dikunci"),
        None => tracing::info!("layar kunci dibuka: masalah sudah selesai"),
    }
    s.block = block;
    true
}

/// Memeriksa sekarang dan memperbarui tampilan bila perlu.
///
/// Pemeriksaan berjalan tanpa memegang kunci sesi: membaca identitas aplikasi
/// yang baru dibuka bisa lambat di HDD, dan thread utama memakai kunci itu.
/// Kunci sesi juga dilepas sebelum webview diatur: mengatur webview dari thread ini
/// menunggu thread utama, dan thread utama bisa sedang menunggu kunci sesi.
pub fn check_now(app: &AppHandle, checker: &Checker) {
    let in_exam = |s: &Session| matches!(s.phase, Phase::Exam | Phase::QuitPassword);
    let Some(approved) = with_session(app, |s| in_exam(s).then_some(s.guard.display_approved))
    else {
        return;
    };
    let outcome = checker.evaluate(approved);
    let changed = with_session(app, |s| {
        // Keadaan berubah selama pemeriksaan (ujian selesai, atau BAASI baru saja
        // menyetujui layar): hasilnya sudah basi, tunggu pemeriksaan berikutnya.
        if !in_exam(s) || s.guard.display_approved != approved {
            return None;
        }
        if !apply(s, outcome) {
            return None;
        }
        // Layar kunci menggantikan panel Wi-Fi.
        let close_wifi = s.block.is_some() && std::mem::take(&mut s.wifi_open);
        Some((close_wifi, s.needs_overlay(), s.ui_state()))
    });
    if let Some((close_wifi, overlay, ui)) = changed {
        if close_wifi {
            let _ = browser::close_wifi_panel(app, overlay);
        }
        let _ = browser::layout(app, overlay);
        let _ = app.emit_to(UI, "state", ui);
    }
}

/// Tombol dan jendela dikunci sebelum ujian (layar awal, password masuk, error).
///
/// Dipanggil setelah UI lokal terbukti tampil, supaya laptop tidak terkunci
/// di jendela kosong tanpa tombol "Keluar".
pub fn engage_start(app: &AppHandle, opts: &LaunchOptions) {
    if opts.windowed {
        return;
    }
    keyboard::enable(keyboard::start_rules());
    hold_window(app);
    start_monitor(app);
    tracing::info!("tombol dan jendela dikunci (sebelum ujian)");
}

/// Nomor jendela utama (HWND) untuk dipanggil langsung ke Windows.
pub fn window_handle(app: &AppHandle) -> Option<isize> {
    let window = app.get_window(WINDOW)?;
    window.hwnd().ok().map(|h| h.0 as isize)
}

fn hold_window(app: &AppHandle) {
    if let Some(window) = app.get_window(WINDOW) {
        let _ = window.set_always_on_top(true);
    }
    HOLD_FOCUS.store(true, Ordering::SeqCst);
}

/// Fokus harus diambil kembali jika jendela lepas dari depan.
pub fn holds_focus() -> bool {
    HOLD_FOCUS.load(Ordering::SeqCst)
}

/// Memasang pengunci ujian dan menjalankan pemeriksaan pertama.
/// Dipanggil sekali, tepat setelah config dibuka.
pub fn engage(
    app: &AppHandle,
    active: &Arc<ActiveExam>,
    opts: &LaunchOptions,
    demo_baasi: bool,
    bypass: Bypass,
) -> Arc<Checker> {
    let settings = &active.exam.settings;
    // Jendela yang tidak ditemukan (0) dianggap gagal dilindungi, bukan dilewati.
    let protect = (!settings.allow_screen_capture).then(|| window_handle(app).unwrap_or(0));
    if opts.windowed {
        tracing::warn!("mode --windowed: tombol tidak diblokir");
    } else {
        keyboard::enable(KeyRules::from_config(
            &settings.keys,
            &settings.secure_attention,
        ));
        keyboard::wait_hooked();
        hold_window(app);
    }

    if demo_baasi {
        tracing::warn!("latihan BAASI: layar kunci BAASI dipaksa muncul");
    }
    if bypass != Bypass::default() {
        tracing::warn!(?bypass, "ujian dimulai dengan izin admin");
    }
    let checker = Arc::new(Checker::new(
        settings,
        !opts.windowed,
        protect,
        demo_baasi,
        bypass,
    ));
    let outcome = checker.evaluate(false);
    with_session(app, |s| apply(s, outcome));
    start_monitor(app);
    checker
}

fn start_monitor(app: &AppHandle) {
    if MONITOR_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("pemantau-ujian".into())
        .spawn(move || loop {
            std::thread::sleep(INTERVAL);
            if with_session(&app, |s| s.phase) == Phase::Finished {
                break;
            }
            // Pemeriksaan ujian baru ada setelah config dibuka.
            let checker = app.state::<AppState>().checker.get().cloned();
            if let Some(checker) = checker {
                check_now(&app, &checker);
            }
            // Jendela ujian harus tetap di depan (FR-LCK-02).
            if holds_focus() {
                // Hook keyboard bisa dicabut Windows diam-diam; pasang ulang.
                keyboard::refresh();
                browser::refocus(&app);
            }
        })
        .expect("thread pemantau");
}

/// Melepas pengunci saat keluar.
pub fn release() {
    HOLD_FOCUS.store(false, Ordering::SeqCst);
    keyboard::disable();
}

/// Hasil tombol "Tutup aplikasi" di layar kunci.
pub fn close_prohibited(pids: &[u32]) -> usize {
    processes::terminate(pids)
}

/// Tombol "Pakai layar laptop saja" (sama dengan Windows+P → PC screen only).
pub fn use_internal_display() -> bool {
    display::use_internal_only()
}

/// Jeda setelah sandi di layar kunci salah 5 kali.
const LOCKOUT: Duration = Duration::from_secs(60);

/// Bisa menerima sandi BAASI sekarang? `Err` berisi pesan untuk pengguna.
pub fn baasi_allowed(s: &Session) -> Result<(), String> {
    if !s.block.as_ref().is_some_and(Block::is_display_uncertain) {
        return Err("Sandi BAASI tidak diperlukan sekarang.".into());
    }
    code_allowed(s)
}

/// `Err` selama jeda setelah terlalu sering salah.
fn code_allowed(s: &Session) -> Result<(), String> {
    if let Some(until) = s.guard.locked_until {
        let now = std::time::Instant::now();
        if now < until {
            let secs = (until - now).as_secs() + 1;
            return Err(format!(
                "Terlalu sering salah. Coba lagi dalam {secs} detik."
            ));
        }
    }
    Ok(())
}

/// Mencatat hasil pemeriksaan sandi BAASI (pemeriksaannya sendiri di `baasi::verify`).
pub fn baasi_result(s: &mut Session, ok: bool) -> Result<(), String> {
    if ok {
        tracing::warn!("layar disetujui BAASI dengan sandi");
        s.guard.display_approved = true;
        s.guard.wrong_codes = 0;
        s.guard.locked_until = None;
        s.block = None;
        return Ok(());
    }
    Err(code_wrong(s, "Sandi BAASI salah."))
}

/// Bisa menerima password pengawas untuk ujian yang tidak ditutup dengan benar?
pub fn unfinished_allowed(s: &Session) -> Result<(), String> {
    if !matches!(s.block, Some(Block::Unfinished { .. })) {
        return Err("Password pengawas tidak diperlukan sekarang.".into());
    }
    code_allowed(s)
}

/// Mencatat hasil pemeriksaan password pengawas.
pub fn unfinished_result(s: &mut Session, ok: bool) -> Result<(), String> {
    if !ok {
        return Err(code_wrong(s, "Password salah."));
    }
    tracing::warn!("ujian yang tidak ditutup dengan benar diizinkan lanjut");
    s.guard.unfinished = None;
    s.guard.wrong_codes = 0;
    s.guard.locked_until = None;
    unfinished::restart();
    Ok(())
}

/// Menghitung sandi salah di layar kunci. Mengembalikan pesan untuk pengguna.
fn code_wrong(s: &mut Session, message: &str) -> String {
    s.guard.wrong_codes += 1;
    tracing::info!(salah = s.guard.wrong_codes, "sandi di layar kunci salah");
    if s.guard.wrong_codes >= MAX_WRONG_CODES {
        s.guard.wrong_codes = 0;
        s.guard.locked_until = Some(std::time::Instant::now() + LOCKOUT);
        return "Sandi salah 5 kali. Tunggu 1 menit sebelum mencoba lagi.".into();
    }
    message.into()
}
