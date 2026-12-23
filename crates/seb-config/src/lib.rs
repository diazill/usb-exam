//! Membaca file konfigurasi Safe Exam Browser (`.seb`).
//!
//! Pemakaian:
//! ```no_run
//! let bytes = std::fs::read("ujian.seb").unwrap();
//! let sealed = seb_config::Sealed::parse(&bytes).unwrap();
//! let password = if sealed.envelope().needs_password() { Some("PASSWORD") } else { None };
//! let exam = seb_config::ExamConfig::open(&sealed, password).unwrap();
//! println!("{}", exam.settings.start_url);
//! ```
//!
//! Format lengkap: `docs/CONFIG-SEB.md`.

mod container;
mod error;
pub mod rncryptor;
mod settings;

pub use container::{seal, sha256_hex, Envelope, Sealed};
pub use error::SebError;
pub use plist::Dictionary;
pub use settings::{
    BrowserPolicy, DisplayPolicy, KeyPolicy, ProhibitedProcess, SebConfig, SecureAttentionPolicy,
    UrlFilterAction, UrlFilterRule,
};

/// Config ujian yang sudah dibuka.
#[derive(Debug, Clone)]
pub struct ExamConfig {
    /// Pengaturan bertipe yang dipakai aplikasi.
    pub settings: SebConfig,
    /// Seluruh isi plist asli. Disimpan di memori untuk menghitung Config Key
    /// (FR-INT-04). Tidak boleh ditulis ke disk (NFR-SEC-02).
    pub raw: Dictionary,
}

impl ExamConfig {
    pub fn open(sealed: &Sealed, password: Option<&str>) -> Result<Self, SebError> {
        let xml = zeroize::Zeroizing::new(sealed.open(password)?);
        let (settings, raw) = SebConfig::from_plist_xml(&xml)?;
        Ok(Self { settings, raw })
    }

    /// Membaca dan membuka file `.seb` sekaligus.
    pub fn from_bytes(file: &[u8], password: Option<&str>) -> Result<Self, SebError> {
        Self::open(&Sealed::parse(file)?, password)
    }
}
