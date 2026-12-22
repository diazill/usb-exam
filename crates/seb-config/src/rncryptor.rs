//! RNCryptor format v3 (dipakai SEB untuk config terenkripsi password).
//!
//! ```text
//! versi(1)=3 | opsi(1)=1 | encSalt(8) | hmacSalt(8) | IV(16) | ciphertext | HMAC-SHA256(32)
//! ```
//! Kunci: PBKDF2-HMAC-SHA1, 10.000 iterasi, 32 byte. Sandi: AES-256-CBC + PKCS7.
//! HMAC menutupi seluruh data kecuali 32 byte HMAC itu sendiri.

use aes::Aes256;
use cbc::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use hmac::{Hmac, Mac};
use sha1::Sha1;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::SebError;

const VERSION: u8 = 3;
const OPTIONS_PASSWORD: u8 = 1;
const SALT_LEN: usize = 8;
const IV_LEN: usize = 16;
const HMAC_LEN: usize = 32;
const HEADER_LEN: usize = 2 + SALT_LEN + SALT_LEN + IV_LEN;
const ITERATIONS: u32 = 10_000;

fn derive_key(password: &[u8], salt: &[u8]) -> Zeroizing<[u8; 32]> {
    let mut key = Zeroizing::new([0u8; 32]);
    pbkdf2::pbkdf2_hmac::<Sha1>(password, salt, ITERATIONS, key.as_mut());
    key
}

/// Membuka data RNCryptor v3. HMAC dicek sebelum dekripsi, sehingga password
/// salah terdeteksi tanpa mencoba mendekripsi.
pub fn decrypt(data: &[u8], password: &[u8]) -> Result<Vec<u8>, SebError> {
    if data.len() < HEADER_LEN + HMAC_LEN + 16 {
        return Err(SebError::Corrupt);
    }
    if data[0] != VERSION {
        return Err(SebError::UnsupportedCipherVersion(data[0]));
    }
    if data[1] != OPTIONS_PASSWORD {
        return Err(SebError::Corrupt);
    }

    let enc_salt = &data[2..2 + SALT_LEN];
    let hmac_salt = &data[2 + SALT_LEN..2 + 2 * SALT_LEN];
    let iv = &data[2 + 2 * SALT_LEN..HEADER_LEN];
    let (signed, tag) = data.split_at(data.len() - HMAC_LEN);
    let ciphertext = &signed[HEADER_LEN..];

    let hmac_key = derive_key(password, hmac_salt);
    let mut mac =
        <Hmac<Sha256> as Mac>::new_from_slice(hmac_key.as_ref()).expect("panjang kunci HMAC bebas");
    mac.update(signed);
    mac.verify_slice(tag).map_err(|_| SebError::WrongPassword)?;

    let enc_key = derive_key(password, enc_salt);
    cbc::Decryptor::<Aes256>::new(enc_key.as_ref().into(), iv.into())
        .decrypt_padded_vec_mut::<Pkcs7>(ciphertext)
        .map_err(|_| SebError::Corrupt)
}

/// Membuat data RNCryptor v3 dengan salt & IV acak.
pub fn encrypt(plaintext: &[u8], password: &[u8]) -> Vec<u8> {
    let mut random = [0u8; 2 * SALT_LEN + IV_LEN];
    getrandom::fill(&mut random).expect("sumber acak sistem tersedia");
    encrypt_with(
        plaintext,
        password,
        random[..SALT_LEN].try_into().unwrap(),
        random[SALT_LEN..2 * SALT_LEN].try_into().unwrap(),
        random[2 * SALT_LEN..].try_into().unwrap(),
    )
}

/// Versi deterministik dari [`encrypt`], untuk tes.
pub fn encrypt_with(
    plaintext: &[u8],
    password: &[u8],
    enc_salt: [u8; SALT_LEN],
    hmac_salt: [u8; SALT_LEN],
    iv: [u8; IV_LEN],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER_LEN + plaintext.len() + 16 + HMAC_LEN);
    out.extend_from_slice(&[VERSION, OPTIONS_PASSWORD]);
    out.extend_from_slice(&enc_salt);
    out.extend_from_slice(&hmac_salt);
    out.extend_from_slice(&iv);

    let enc_key = derive_key(password, &enc_salt);
    let ciphertext = cbc::Encryptor::<Aes256>::new(enc_key.as_ref().into(), (&iv).into())
        .encrypt_padded_vec_mut::<Pkcs7>(plaintext);
    out.extend_from_slice(&ciphertext);

    let hmac_key = derive_key(password, &hmac_salt);
    let mut mac =
        <Hmac<Sha256> as Mac>::new_from_slice(hmac_key.as_ref()).expect("panjang kunci HMAC bebas");
    mac.update(&out);
    out.extend_from_slice(&mac.finalize().into_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let data = encrypt(b"halo ujian", b"rahasia");
        assert_eq!(decrypt(&data, b"rahasia").unwrap(), b"halo ujian");
    }

    #[test]
    fn wrong_password_detected_by_hmac() {
        let data = encrypt(b"halo ujian", b"rahasia");
        assert!(matches!(
            decrypt(&data, b"salah"),
            Err(SebError::WrongPassword)
        ));
    }

    #[test]
    fn tampered_data_rejected() {
        let mut data = encrypt(b"halo ujian", b"rahasia");
        let mid = data.len() / 2;
        data[mid] ^= 0xff;
        assert!(matches!(
            decrypt(&data, b"rahasia"),
            Err(SebError::WrongPassword)
        ));
    }

    #[test]
    fn too_short_is_corrupt() {
        assert!(matches!(
            decrypt(&[3, 1, 0, 0], b"x"),
            Err(SebError::Corrupt)
        ));
    }

    #[test]
    fn wrong_version_rejected() {
        let mut data = encrypt(b"halo ujian", b"rahasia");
        data[0] = 2;
        assert!(matches!(
            decrypt(&data, b"rahasia"),
            Err(SebError::UnsupportedCipherVersion(2))
        ));
    }
}
