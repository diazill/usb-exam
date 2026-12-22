use thiserror::Error;

/// Kesalahan saat membuka file `.seb`.
///
/// Pesan (`Display`) ditulis dalam Bahasa Indonesia karena bisa ditampilkan
/// langsung ke pengawas/mahasiswa (NFR-UX-01).
#[derive(Debug, Error)]
pub enum SebError {
    #[error("File config rusak atau bukan file .seb.")]
    Corrupt,

    #[error("Jenis file config tidak dikenal.")]
    UnknownPrefix([u8; 4]),

    #[error("Config ini dikunci dengan sertifikat dan belum didukung.")]
    CertificateEncrypted,

    #[error("Config ini memerlukan password.")]
    PasswordRequired,

    #[error("Password salah.")]
    WrongPassword,

    #[error("Versi enkripsi config tidak didukung.")]
    UnsupportedCipherVersion(u8),

    #[error("Isi config tidak dapat dibaca.")]
    InvalidPlist(#[source] plist::Error),

    #[error("Pengaturan config tidak valid: {0}")]
    InvalidSetting(String),
}
