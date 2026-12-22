//! Keadaan sesi ujian (ARSITEKTUR bagian 3).
//!
//! Tahap 1 belum memasang pengunci Windows, jadi keadaan `CekAwal` dan
//! `Mengunci` belum ada. Keduanya ditambahkan di Tahap 2–3.

use std::path::PathBuf;
use std::sync::Arc;

use seb_config::{ExamConfig, Sealed, SebError};
use serde::Serialize;
use url_policy::UrlPolicy;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Aplikasi dibuka tanpa file `.seb`.
    NoConfig,
    /// Menunggu password masuk.
    EntryPassword,
    /// Ujian berjalan (webview konten tampil).
    Exam,
    /// Menunggu password keluar.
    QuitPassword,
    /// Config tidak bisa dipakai. Tidak ada yang dikunci.
    Error,
    /// Keluar sudah disetujui; aplikasi sedang menutup.
    Finished,
}

/// Data untuk UI lokal.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiState {
    pub phase: Phase,
    pub message: Option<String>,
    pub can_quit: bool,
    pub show_reload: bool,
    pub show_home: bool,
    pub show_time: bool,
    pub version: &'static str,
    /// Peringatan jam laptop salah (ditampilkan di layar password).
    pub clock_warning: Option<String>,
    /// Pemberitahuan layar penuh selama ujian (mis. sertifikat tidak valid).
    pub notice: Option<Notice>,
}

/// Pemberitahuan yang menutupi halaman ujian sampai pengguna menekan "Coba lagi".
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub title: String,
    pub message: String,
}

impl Notice {
    /// Sertifikat HTTPS ditolak. Tidak ada pilihan untuk melewatinya (NFR-SEC-05).
    pub fn certificate_error(host: &str) -> Self {
        let message = match crate::clock::warning() {
            Some(clock) => clock,
            None => format!(
                "Koneksi ke {host} tidak aman (sertifikat tidak valid), jadi halaman tidak dibuka. \
                 Laporkan ke pengawas atau tim IT."
            ),
        };
        Self {
            title: "Koneksi tidak aman".into(),
            message,
        }
    }
}

/// Config yang sudah dibuka dan siap dipakai browser.
pub struct ActiveExam {
    pub exam: ExamConfig,
    pub policy: Arc<UrlPolicy>,
}

pub struct Session {
    pub phase: Phase,
    pub message: Option<String>,
    sealed: Option<Sealed>,
    pub active: Option<Arc<ActiveExam>>,
    pub wrong_attempts: u32,
    pub notice: Option<Notice>,
}

impl Session {
    /// Membaca file `.seb` dari argumen. Password belum diminta.
    pub fn from_path(path: Option<PathBuf>) -> Self {
        let mut s = Self {
            phase: Phase::NoConfig,
            message: None,
            sealed: None,
            active: None,
            wrong_attempts: 0,
            notice: None,
        };
        let Some(path) = path else { return s };

        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                tracing::warn!(error = %e, "tidak bisa membaca file config");
                return s.fail("File config tidak bisa dibaca.".into());
            }
        };
        match Sealed::parse(&bytes) {
            Ok(sealed) if sealed.envelope().needs_password() => {
                s.sealed = Some(sealed);
                s.phase = Phase::EntryPassword;
                s
            }
            Ok(sealed) => {
                s.sealed = Some(sealed);
                // Config tanpa password langsung dibuka.
                match s.unlock(None) {
                    Ok(()) | Err(_) => s,
                }
            }
            Err(e) => s.fail(e.to_string()),
        }
    }

    fn fail(mut self, message: String) -> Self {
        self.phase = Phase::Error;
        self.message = Some(message);
        self
    }

    /// Membuka config dengan password masuk.
    /// Mengembalikan `Err(pesan)` untuk ditampilkan ke pengguna.
    pub fn unlock(&mut self, password: Option<&str>) -> Result<(), String> {
        let sealed = self
            .sealed
            .as_ref()
            .ok_or("Tidak ada config yang dibuka.")?;
        let exam = match ExamConfig::open(sealed, password) {
            Ok(e) => e,
            Err(SebError::WrongPassword) => {
                self.wrong_attempts += 1;
                tracing::info!(attempts = self.wrong_attempts, "password masuk salah");
                return Err(SebError::WrongPassword.to_string());
            }
            Err(e) => {
                tracing::warn!(error = %e, "config tidak bisa dibuka");
                self.phase = Phase::Error;
                self.message = Some(e.to_string());
                return Err(e.to_string());
            }
        };
        let policy = match UrlPolicy::from_config(&exam.settings) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!(error = %e, "filter alamat di config tidak valid");
                let msg = "Filter alamat di config tidak valid. Hubungi tim IT.".to_string();
                self.phase = Phase::Error;
                self.message = Some(msg.clone());
                return Err(msg);
            }
        };
        if !policy.filter_enabled() {
            tracing::warn!("filter alamat di config MATI: semua alamat https diizinkan");
        }
        tracing::info!(
            prohibited = exam.settings.prohibited_processes.len(),
            "config dibuka"
        );
        self.sealed = None; // data terenkripsi tidak diperlukan lagi
        self.wrong_attempts = 0;
        self.active = Some(Arc::new(ActiveExam {
            exam,
            policy: Arc::new(policy),
        }));
        self.phase = Phase::Exam;
        self.message = None;
        Ok(())
    }

    pub fn ui_state(&self) -> UiState {
        let settings = self.active.as_ref().map(|a| &a.exam.settings);
        UiState {
            phase: self.phase,
            message: self.message.clone(),
            can_quit: match self.phase {
                // Sebelum ujian dimulai, keluar selalu boleh (tidak ada yang dikunci).
                Phase::NoConfig | Phase::EntryPassword | Phase::Error => true,
                _ => settings.is_some_and(|s| s.allow_quit),
            },
            show_reload: settings.is_some_and(|s| s.browser.show_reload_button),
            show_home: settings.is_some_and(|s| s.browser.show_back_to_start_button),
            show_time: settings.is_none_or(|s| s.browser.show_time),
            version: env!("CARGO_PKG_VERSION"),
            clock_warning: crate::clock::warning(),
            notice: self.notice.clone(),
        }
    }

    /// Apakah webview UI harus menutupi seluruh jendela.
    pub fn needs_overlay(&self) -> bool {
        self.phase != Phase::Exam || self.notice.is_some()
    }
}
