//! Kode izin BAASI.
//!
//! Untuk keadaan yang harus diperiksa langsung oleh BAASI (mis. layar laptop
//! tidak bisa diperiksa otomatis), USB Exam menampilkan **kode laptop** acak.
//! BAASI memasukkan kode itu beserta rahasia BAASI ke alat BAASI, lalu alat
//! menghasilkan **kode buka** 6 angka yang hanya berlaku untuk kode laptop itu.
//!
//! ```text
//! rahasia BAASI ──PBKDF2(tag ujian)──► kunci ujian (disimpan di config .seb)
//! kunci ujian + kode laptop ──HMAC──► kode buka (6 angka)
//! ```
//!
//! - Rahasia BAASI **tidak pernah** ada di aplikasi maupun di config.
//! - Config hanya berisi kunci turunan untuk satu ujian (`tag` berbeda tiap ujian),
//!   dan config itu sendiri terkunci dengan password masuk.
//! - Kode laptop dibuat acak setiap kali, jadi kode buka tidak bisa dipakai ulang.
//!
//! Algoritma yang sama ditulis ulang di `tools/kode-baasi.html` (WebCrypto).
//! Vektor uji di bawah wajib sama di kedua tempat.

use hmac::{Hmac, Mac};
use plist::{Dictionary, Value};
use sha2::Sha256;
use zeroize::Zeroizing;

/// Nama kunci di config `.seb`. SEB asli mengabaikan kunci yang tidak dikenalnya.
pub const CONFIG_KEY: &str = "usbExamBaasi";

/// Huruf yang dipakai kode: tanpa 0/O dan 1/I supaya tidak salah baca.
pub const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

pub const TAG_LEN: usize = 4;
pub const CHALLENGE_LEN: usize = 6;
pub const CODE_DIGITS: usize = 6;

const KDF_ITERATIONS: u32 = 200_000;
const KDF_SALT_PREFIX: &str = "usb-exam/baasi/v1/";
const MAC_PREFIX: &str = "usb-exam/baasi/v1|";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum BaasiError {
    #[error("Rahasia BAASI kosong.")]
    EmptySecret,
    #[error("Tag ujian harus {TAG_LEN} huruf/angka dari daftar yang diizinkan.")]
    InvalidTag,
    #[error("Kode laptop harus {TAG_LEN}+{CHALLENGE_LEN} huruf/angka, mis. \"Q7KD ABC-DEF\".")]
    InvalidRequest,
    #[error("Data BAASI di config rusak.")]
    InvalidConfig,
}

fn valid_chars(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| ALPHABET.contains(&b))
}

fn random_string(len: usize) -> String {
    let mut buf = vec![0u8; len];
    getrandom::fill(&mut buf).expect("sumber acak sistem tersedia");
    // 256 habis dibagi 32, jadi `% 32` tidak berat sebelah.
    buf.iter()
        .map(|b| ALPHABET[usize::from(*b) % ALPHABET.len()] as char)
        .collect()
}

/// Hanya huruf/angka, huruf besar. Spasi, tanda hubung, dll. dibuang.
fn normalize(input: &str) -> String {
    input
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Kunci satu ujian, turunan dari rahasia BAASI.
pub struct BaasiKey {
    tag: String,
    key: Zeroizing<[u8; 32]>,
}

impl std::fmt::Debug for BaasiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BaasiKey")
            .field("tag", &self.tag)
            .finish_non_exhaustive()
    }
}

impl BaasiKey {
    /// Menurunkan kunci ujian dari rahasia BAASI dan tag ujian.
    pub fn derive(secret: &str, tag: &str) -> Result<Self, BaasiError> {
        if secret.is_empty() {
            return Err(BaasiError::EmptySecret);
        }
        let tag = normalize(tag);
        if !valid_chars(&tag, TAG_LEN) {
            return Err(BaasiError::InvalidTag);
        }
        let mut key = Zeroizing::new([0u8; 32]);
        let salt = format!("{KDF_SALT_PREFIX}{tag}");
        pbkdf2::pbkdf2_hmac::<Sha256>(
            secret.as_bytes(),
            salt.as_bytes(),
            KDF_ITERATIONS,
            key.as_mut(),
        );
        Ok(Self { tag, key })
    }

    /// Kunci untuk ujian baru dengan tag acak.
    pub fn generate(secret: &str) -> Result<Self, BaasiError> {
        Self::derive(secret, &random_string(TAG_LEN))
    }

    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// Entri untuk disimpan di config: `{ tag, key }`.
    pub fn to_plist(&self) -> Value {
        let mut d = Dictionary::new();
        d.insert("tag".into(), Value::String(self.tag.clone()));
        d.insert("key".into(), Value::String(hex::encode(*self.key)));
        Value::Dictionary(d)
    }

    /// Membaca kunci dari config. `Ok(None)` jika config belum disiapkan untuk BAASI.
    pub fn from_config(raw: &Dictionary) -> Result<Option<Self>, BaasiError> {
        let Some(entry) = raw.get(CONFIG_KEY) else {
            return Ok(None);
        };
        let d = entry.as_dictionary().ok_or(BaasiError::InvalidConfig)?;
        let tag = d
            .get("tag")
            .and_then(Value::as_string)
            .ok_or(BaasiError::InvalidConfig)?;
        if !valid_chars(tag, TAG_LEN) {
            return Err(BaasiError::InvalidConfig);
        }
        let key_hex = d
            .get("key")
            .and_then(Value::as_string)
            .ok_or(BaasiError::InvalidConfig)?;
        let mut key = Zeroizing::new([0u8; 32]);
        hex::decode_to_slice(key_hex, key.as_mut()).map_err(|_| BaasiError::InvalidConfig)?;
        Ok(Some(Self {
            tag: tag.to_owned(),
            key,
        }))
    }

    /// Kode buka 6 angka untuk satu kode laptop.
    pub fn unlock_code(&self, challenge: &Challenge) -> String {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(self.key.as_ref())
            .expect("HMAC menerima kunci sepanjang apa pun");
        mac.update(MAC_PREFIX.as_bytes());
        mac.update(self.tag.as_bytes());
        mac.update(b"|");
        mac.update(challenge.0.as_bytes());
        let out = mac.finalize().into_bytes();
        let n = u32::from_be_bytes([out[0], out[1], out[2], out[3]]) % 1_000_000;
        format!("{n:06}")
    }

    /// Mencocokkan kode buka yang diketik BAASI (spasi diabaikan).
    pub fn verify(&self, challenge: &Challenge, input: &str) -> bool {
        let typed: String = input.chars().filter(char::is_ascii_digit).collect();
        let expected = self.unlock_code(challenge);
        typed.len() == CODE_DIGITS
            && typed
                .bytes()
                .zip(expected.bytes())
                .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                == 0
    }
}

/// Kode laptop acak (bagian yang berubah setiap kali).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Challenge(String);

impl Challenge {
    pub fn random() -> Self {
        Self(random_string(CHALLENGE_LEN))
    }

    pub fn parse(s: &str) -> Result<Self, BaasiError> {
        let s = normalize(s);
        if valid_chars(&s, CHALLENGE_LEN) {
            Ok(Self(s))
        } else {
            Err(BaasiError::InvalidRequest)
        }
    }

    /// Bentuk tampilan, mis. `ABC-DEF`.
    pub fn display(&self) -> String {
        format!("{}-{}", &self.0[..3], &self.0[3..])
    }
}

/// Kode lengkap yang ditampilkan di layar mahasiswa, mis. `Q7KD ABC-DEF`.
pub fn laptop_code(tag: &str, challenge: &Challenge) -> String {
    format!("{tag} {}", challenge.display())
}

/// Memecah kode laptop yang diketik BAASI menjadi tag dan tantangan.
pub fn parse_laptop_code(input: &str) -> Result<(String, Challenge), BaasiError> {
    let s = normalize(input);
    if !valid_chars(&s, TAG_LEN + CHALLENGE_LEN) {
        return Err(BaasiError::InvalidRequest);
    }
    let (tag, rest) = s.split_at(TAG_LEN);
    Ok((tag.to_owned(), Challenge(rest.to_owned())))
}

/// Menambahkan kunci BAASI ke isi config (plist XML), menggantikan yang lama.
pub fn add_to_plist_xml(xml: &[u8], key: &BaasiKey) -> Result<Vec<u8>, BaasiError> {
    let value = Value::from_reader_xml(xml).map_err(|_| BaasiError::InvalidConfig)?;
    let mut dict = value.into_dictionary().ok_or(BaasiError::InvalidConfig)?;
    dict.insert(CONFIG_KEY.into(), key.to_plist());
    let mut out = Vec::new();
    Value::Dictionary(dict)
        .to_writer_xml(&mut out)
        .map_err(|_| BaasiError::InvalidConfig)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Vektor uji bersama dengan tools/kode-baasi.html. Rahasia di sini contoh saja.
    const SECRET: &str = "contoh-rahasia";
    const TAG: &str = "Q7KD";
    const CHALLENGE: &str = "ABCDEF";
    const KEY_HEX: &str = "95d5354440ea8456fcc25b3fd45f20afb67433bf8eef01187a620f1539c956a6";
    const CODE: &str = "192641";

    #[test]
    fn known_vector() {
        let key = BaasiKey::derive(SECRET, TAG).unwrap();
        let ch = Challenge::parse(CHALLENGE).unwrap();
        assert_eq!(hex::encode(*key.key), KEY_HEX);
        assert_eq!(key.unlock_code(&ch), CODE);
    }

    #[test]
    fn verify_accepts_spaces_and_rejects_other_codes() {
        let key = BaasiKey::derive(SECRET, TAG).unwrap();
        let ch = Challenge::parse("abc-def").unwrap();
        let code = key.unlock_code(&ch);
        assert!(key.verify(&ch, &format!("{} {}", &code[..3], &code[3..])));
        let other = Challenge::parse("ABCDEG").unwrap();
        assert!(
            !key.verify(&other, &code),
            "kode tidak boleh berlaku untuk laptop lain"
        );
        assert!(!key.verify(&ch, ""));
        assert!(!key.verify(&ch, &format!("{code}0")));
    }

    #[test]
    fn different_secret_or_tag_gives_different_code() {
        let ch = Challenge::parse(CHALLENGE).unwrap();
        let a = BaasiKey::derive(SECRET, TAG).unwrap().unlock_code(&ch);
        let b = BaasiKey::derive("rahasia-lain", TAG)
            .unwrap()
            .unlock_code(&ch);
        let c = BaasiKey::derive(SECRET, "ZZZZ").unwrap().unlock_code(&ch);
        assert_ne!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn config_roundtrip() {
        let key = BaasiKey::derive(SECRET, TAG).unwrap();
        let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>startURL</key><string>https://contoh.ac.id</string></dict></plist>"#;
        let out = add_to_plist_xml(xml, &key).unwrap();
        let dict = Value::from_reader_xml(out.as_slice())
            .unwrap()
            .into_dictionary()
            .unwrap();
        assert!(dict.contains_key("startURL"));
        let back = BaasiKey::from_config(&dict).unwrap().unwrap();
        assert_eq!(back.tag(), TAG);
        assert_eq!(*back.key, *key.key);
        assert!(BaasiKey::from_config(&Dictionary::new()).unwrap().is_none());
    }

    #[test]
    fn parse_laptop_code_forms() {
        let ch = Challenge::random();
        let shown = laptop_code(TAG, &ch);
        let (tag, parsed) = parse_laptop_code(&shown.to_lowercase()).unwrap();
        assert_eq!(tag, TAG);
        assert_eq!(parsed, ch);
        assert_eq!(
            parse_laptop_code("Q7KD ABC-DE"),
            Err(BaasiError::InvalidRequest)
        );
        // 0, O, 1, I tidak dipakai.
        assert_eq!(
            parse_laptop_code("Q7K0 ABCDEF"),
            Err(BaasiError::InvalidRequest)
        );
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(
            BaasiKey::derive("", TAG).unwrap_err(),
            BaasiError::EmptySecret
        );
        assert_eq!(
            BaasiKey::derive(SECRET, "ABC").unwrap_err(),
            BaasiError::InvalidTag
        );
        let mut d = Dictionary::new();
        d.insert(CONFIG_KEY.into(), Value::String("rusak".into()));
        assert_eq!(
            BaasiKey::from_config(&d).unwrap_err(),
            BaasiError::InvalidConfig
        );
    }
}
