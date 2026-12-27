//! Sandi BAASI (versi sederhana, sementara).
//!
//! Untuk satu keadaan saja: layar laptop tidak bisa diperiksa otomatis.
//! Petugas BAASI memeriksa laptopnya, lalu mengetik sandi BAASI supaya ujian lanjut.
//!
//! Yang disimpan di aplikasi hanya **hash** sandi (PBKDF2-SHA256, 600.000 putaran,
//! garam acak), bukan sandinya. Hash ini tetap bisa diambil dari file `.exe`, jadi
//! keamanannya bergantung pada sandi yang sulit ditebak.
//!
//! Mengganti sandi: hitung hash baru (lihat docs/KEAMANAN.md), ganti dua konstanta
//! di bawah, lalu build ulang.
//!
//! Rencana berikutnya (setelah aplikasi stabil): kode buka per laptop dari crate
//! `baasi-code`, supaya sandi tidak perlu diketik di depan mahasiswa.

use pbkdf2::pbkdf2_hmac;
use sha2::Sha256;

const ITERATIONS: u32 = 600_000;
const SALT_HEX: &str = "56c35bc4b5f4b17eec4b57ffa922e0eb";
const HASH_HEX: &str = "4d7759ee64c9c0108ab5768cab992734d7f5f62624592bb57533c3ddb8ba1bf2";

pub(crate) fn matches(password: &str, salt_hex: &str, hash_hex: &str) -> bool {
    let (Ok(salt), Ok(expected)) = (hex::decode(salt_hex), hex::decode(hash_hex)) else {
        return false;
    };
    let mut got = [0u8; 32];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, ITERATIONS, &mut got);
    got.len() == expected.len()
        && got
            .iter()
            .zip(&expected)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// Mencocokkan sandi BAASI. Lambat (sekitar setengah detik) dengan sengaja,
/// supaya tebak-tebakan otomatis tidak praktis.
pub fn verify(password: &str) -> bool {
    !password.is_empty() && matches(password, SALT_HEX, HASH_HEX)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Contoh saja; bukan sandi BAASI yang dipakai.
    const SALT: &str = "000102030405060708090a0b0c0d0e0f";
    const HASH: &str = "461c6fab9e085ead13c7fefef91fe7eef9f7f888a9ee8c9bf789a43e214a8ad1";

    #[test]
    fn checks_password() {
        assert!(matches("contoh-sandi", SALT, HASH));
        assert!(!matches("Contoh-sandi", SALT, HASH));
        assert!(!matches("", SALT, HASH));
        assert!(!matches("contoh-sandi", "zz", HASH));
    }

    #[test]
    fn real_hash_is_well_formed() {
        assert_eq!(hex::decode(SALT_HEX).unwrap().len(), 16);
        assert_eq!(hex::decode(HASH_HEX).unwrap().len(), 32);
        assert!(!verify(""));
    }
}
