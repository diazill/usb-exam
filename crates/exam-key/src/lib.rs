//! Kunci browser ujian yang dikirim ke spada (Moodle).
//!
//! - **Browser Exam Key (BEK)** = `hex(SHA-256(versi ‖ 0x00 ‖ build salt ‖ 0x00 ‖ config key))`
//!   - `build salt` disuntikkan saat build rilis (GitHub Actions secret), tidak ada di kode sumber.
//!   - BEK tetap bisa dibongkar dari file `.exe`; ini batas yang sama dengan SEB asli.
//! - **Header per request**: `X-SafeExamBrowser-RequestHash = hex(SHA-256(URL tanpa #fragment ‖ BEK))`.
//!   Moodle (quizaccess_seb) menghitung hal yang sama untuk setiap kunci di
//!   "Allowed browser exam keys" dan membandingkannya.

use sha2::{Digest, Sha256};

/// Nama header yang dibaca Moodle.
pub const REQUEST_HASH_HEADER: &str = "X-SafeExamBrowser-RequestHash";

/// Browser Exam Key (64 karakter hex huruf kecil).
#[derive(Clone, PartialEq, Eq)]
pub struct BrowserExamKey(String);

impl BrowserExamKey {
    /// Menghitung BEK.
    ///
    /// `config_key` boleh kosong selama Config Key (FR-INT-04) belum dibuat;
    /// BEK lalu hanya bergantung pada versi aplikasi dan build salt.
    pub fn derive(app_version: &str, build_salt: &[u8], config_key: &str) -> Self {
        let mut h = Sha256::new();
        h.update(app_version.as_bytes());
        h.update([0]);
        h.update(build_salt);
        h.update([0]);
        h.update(config_key.as_bytes());
        Self(hex::encode(h.finalize()))
    }

    /// Nilai yang ditempel admin di pengaturan kuis Moodle.
    pub fn as_hex(&self) -> &str {
        &self.0
    }

    /// Nilai header `X-SafeExamBrowser-RequestHash` untuk satu alamat.
    pub fn request_hash(&self, url: &str) -> String {
        let without_fragment = url.split_once('#').map_or(url, |(u, _)| u);
        let mut h = Sha256::new();
        h.update(without_fragment.as_bytes());
        h.update(self.0.as_bytes());
        hex::encode(h.finalize())
    }
}

impl std::fmt::Debug for BrowserExamKey {
    /// Tidak menampilkan kunci lengkap di log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "BrowserExamKey({}…)", &self.0[..8])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derive_is_deterministic_and_input_sensitive() {
        let a = BrowserExamKey::derive("0.1.0", b"salt", "");
        assert_eq!(a, BrowserExamKey::derive("0.1.0", b"salt", ""));
        assert_ne!(a, BrowserExamKey::derive("0.1.1", b"salt", ""));
        assert_ne!(a, BrowserExamKey::derive("0.1.0", b"lain", ""));
        assert_ne!(a, BrowserExamKey::derive("0.1.0", b"salt", "abc"));
        assert_eq!(a.as_hex().len(), 64);
    }

    #[test]
    fn separator_prevents_ambiguity() {
        // "0.1" + "0salt" tidak boleh sama dengan "0.10" + "salt".
        assert_ne!(
            BrowserExamKey::derive("0.1", b"0salt", ""),
            BrowserExamKey::derive("0.10", b"salt", "")
        );
    }

    #[test]
    fn request_hash_matches_moodle_formula() {
        // Moodle: hash('sha256', $url . $browserexamkey)
        let bek = BrowserExamKey("a".repeat(64));
        let url = "https://spada.contoh.ac.id/mod/quiz/view.php?id=9";
        let expected = hex::encode(Sha256::digest(format!("{url}{}", "a".repeat(64))));
        assert_eq!(bek.request_hash(url), expected);
    }

    #[test]
    fn fragment_is_ignored() {
        let bek = BrowserExamKey::derive("0.1.0", b"s", "");
        assert_eq!(
            bek.request_hash("https://x.ac.id/a?b=1#bagian"),
            bek.request_hash("https://x.ac.id/a?b=1")
        );
    }

    #[test]
    fn debug_does_not_leak_full_key() {
        let bek = BrowserExamKey::derive("0.1.0", b"s", "");
        assert!(!format!("{bek:?}").contains(bek.as_hex()));
    }
}
