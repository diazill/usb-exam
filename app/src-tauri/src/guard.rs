//! Pengunci dan pemantau selama ujian (Tahap 2: FR-LCK-01..07, 11).
//!
//! - Dipasang **setelah** password masuk benar (prinsip: gagal sebelum ujian
//!   tidak mengunci apa pun).
//! - Hanya memakai pengunci yang otomatis hilang saat proses berhenti:
//!   hook keyboard, jendela selalu di atas, larangan tangkap layar.
//! - Pemantau memeriksa ulang setiap 2 detik. Jika ada pelanggaran, halaman
//!   ujian disembunyikan dan layar kunci tampil sampai masalahnya selesai.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use baasi_code::Challenge;
use lockdown::display::{self, DisplayVerdict};
use lockdown::keyboard::{self, KeyRules};
use lockdown::processes::{self, Rules};
use lockdown::{environment, processes::Found};
use seb_config::SebConfig;
use tauri::{AppHandle, Emitter, Manager};

use crate::browser::{self, LaunchOptions, UI, WINDOW};
use crate::commands::AppState;
use crate::session::{ActiveExam, Block, Phase, Session};

const INTERVAL: Duration = Duration::from_secs(2);
/// Setelah sekian kode BAASI salah, kode laptop diganti.
const MAX_WRONG_CODES: u32 = 5;

static MONITOR_STARTED: AtomicBool = AtomicBool::new(false);

/// Aturan pemeriksaan untuk satu ujian.
pub struct Checker {
    rules: Rules,
    settings: SebConfig,
    /// Dicek sekali saja: perangkat tidak berubah selama ujian.
    vm: Option<&'static str>,
    /// `--demo-baasi`: layar dianggap tidak pasti sampai BAASI memberi kode buka.
    demo_baasi: bool,
}

/// Hasil satu pemeriksaan.
pub struct Outcome {
    pub block: Option<Block>,
    pub prohibited_pids: Vec<u32>,
}

impl Checker {
    pub fn new(settings: &SebConfig, demo_baasi: bool) -> Self {
        let rules = Rules::new(
            settings
                .prohibited_processes
                .iter()
                .map(|p| p.executable.as_str()),
        );
        tracing::info!(aplikasi_terlarang = rules.len(), "aturan pemeriksaan");
        Self {
            rules,
            settings: settings.clone(),
            vm: environment::virtual_machine(),
            demo_baasi,
        }
    }

    pub fn evaluate(&self, display_approved: bool) -> Outcome {
        let none = |block| Outcome {
            block: Some(block),
            prohibited_pids: Vec::new(),
        };
        if environment::remote_session() {
            return none(Block::RemoteSession);
        }
        if let Some(name) = self.vm.filter(|_| !self.settings.allow_virtual_machine) {
            return none(Block::VirtualMachine { name: name.into() });
        }
        let found: Vec<Found> = self.rules.find(&processes::running());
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
                Some(Block::DisplayUncertain {
                    laptop_code: None,
                    demo: true,
                })
            }
            DisplayVerdict::Ok => None,
            DisplayVerdict::TooMany { count, max } => Some(Block::TooManyDisplays { count, max }),
            DisplayVerdict::ExternalOnly => Some(Block::ExternalDisplay),
            DisplayVerdict::Uncertain if policy.ignore_failure || display_approved => None,
            DisplayVerdict::Uncertain => {
                tracing::debug!(?snapshot, "layar tidak pasti");
                Some(Block::DisplayUncertain {
                    laptop_code: None,
                    demo: false,
                })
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
pub fn apply(s: &mut Session, active: &ActiveExam, outcome: Outcome) -> bool {
    s.guard.prohibited_pids = outcome.prohibited_pids;
    let mut block = outcome.block;
    if let Some(Block::DisplayUncertain { laptop_code, .. }) = &mut block {
        if let Some(key) = &active.baasi {
            let ch = s.guard.challenge.get_or_insert_with(Challenge::random);
            *laptop_code = Some(baasi_code::laptop_code(key.tag(), ch));
        }
    }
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
pub fn check_now(app: &AppHandle, checker: &Checker) {
    with_session(app, |s| {
        if !matches!(s.phase, Phase::Exam | Phase::QuitPassword) {
            return;
        }
        let Some(active) = s.active.clone() else {
            return;
        };
        let outcome = checker.evaluate(s.guard.display_approved);
        if apply(s, &active, outcome) {
            let _ = browser::layout(app, s.needs_overlay());
            let _ = app.emit_to(UI, "state", s.ui_state());
        }
    });
}

/// Memasang pengunci dan menjalankan pemeriksaan pertama.
/// Dipanggil sekali, tepat setelah config dibuka.
pub fn engage(app: &AppHandle, active: &Arc<ActiveExam>, opts: &LaunchOptions) -> Arc<Checker> {
    let settings = &active.exam.settings;
    if let Some(window) = app.get_window(WINDOW) {
        if let Err(e) = window.set_content_protected(!settings.allow_screen_capture) {
            tracing::error!(error = %e, "larangan tangkap layar gagal dipasang");
        }
        if !opts.windowed {
            let _ = window.set_always_on_top(true);
        }
    }
    if opts.windowed {
        tracing::warn!("mode --windowed: tombol tidak diblokir");
    } else {
        keyboard::enable(KeyRules::from_config(
            &settings.keys,
            &settings.secure_attention,
        ));
    }

    if opts.demo_baasi {
        tracing::warn!("mode --demo-baasi: layar kunci BAASI dipaksa muncul");
    }
    let checker = Arc::new(Checker::new(settings, opts.demo_baasi));
    let outcome = checker.evaluate(false);
    with_session(app, |s| apply(s, active, outcome));
    if !MONITOR_STARTED.swap(true, Ordering::SeqCst) {
        spawn_monitor(app.clone(), Arc::clone(&checker), opts.windowed);
    }
    checker
}

fn spawn_monitor(app: AppHandle, checker: Arc<Checker>, windowed: bool) {
    std::thread::Builder::new()
        .name("pemantau-ujian".into())
        .spawn(move || loop {
            std::thread::sleep(INTERVAL);
            let phase = with_session(&app, |s| s.phase);
            match phase {
                Phase::Finished => break,
                Phase::Exam | Phase::QuitPassword => {}
                _ => continue,
            }
            check_now(&app, &checker);
            // Jendela ujian harus tetap di depan (FR-LCK-02).
            if !windowed {
                if let Some(w) = app.get_window(WINDOW) {
                    if !w.is_focused().unwrap_or(true) {
                        let _ = w.set_focus();
                    }
                }
            }
        })
        .expect("thread pemantau");
}

/// Melepas pengunci saat keluar.
pub fn release() {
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

/// Memeriksa kode buka BAASI untuk layar yang tidak pasti.
pub fn verify_baasi(s: &mut Session, active: &ActiveExam, code: &str) -> Result<(), String> {
    if !s.block.as_ref().is_some_and(Block::is_display_uncertain) {
        return Err("Kode BAASI tidak diperlukan sekarang.".into());
    }
    let key = active
        .baasi
        .as_ref()
        .ok_or("Config ini belum disiapkan untuk kode BAASI.")?;
    let ch = s.guard.challenge.get_or_insert_with(Challenge::random);
    if key.verify(ch, code) {
        tracing::warn!(tag = key.tag(), "layar disetujui BAASI dengan kode buka");
        s.guard.display_approved = true;
        s.guard.challenge = None;
        s.guard.wrong_codes = 0;
        s.block = None;
        return Ok(());
    }
    s.guard.wrong_codes += 1;
    tracing::info!(salah = s.guard.wrong_codes, "kode BAASI salah");
    if s.guard.wrong_codes >= MAX_WRONG_CODES {
        // Kode laptop baru: tebakan sebelumnya tidak berguna lagi.
        s.guard.wrong_codes = 0;
        let ch = Challenge::random();
        let demo = matches!(s.block, Some(Block::DisplayUncertain { demo: true, .. }));
        s.block = Some(Block::DisplayUncertain {
            laptop_code: Some(baasi_code::laptop_code(key.tag(), &ch)),
            demo,
        });
        s.guard.challenge = Some(ch);
        return Err("Kode salah 5 kali. Kode laptop sudah diganti; buat kode buka baru.".into());
    }
    Err("Kode buka salah.".into())
}
