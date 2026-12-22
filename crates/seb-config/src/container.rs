//! Lapisan luar file `.seb`: gzip → prefix 4 byte → (enkripsi) → gzip → plist XML.

use std::io::{Read, Write};

use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::{rncryptor, SebError};

/// Batas ukuran hasil dekompresi, untuk mencegah "zip bomb".
const MAX_DECOMPRESSED: u64 = 16 * 1024 * 1024;

/// Jenis bungkus file `.seb`, ditentukan oleh 4 byte prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Envelope {
    /// `plnd` — tanpa enkripsi.
    Plain,
    /// `pswd` — dienkripsi password (untuk memulai ujian).
    Password,
    /// `pwcc` — dienkripsi password, config untuk mengatur client.
    /// Password yang dipakai untuk enkripsi adalah SHA-256 hex dari password asli.
    PasswordConfigureClient,
    /// `pkhs` — dienkripsi sertifikat. Belum didukung (FR-CFG-06).
    PublicKeyHash,
}

impl Envelope {
    fn from_prefix(prefix: [u8; 4]) -> Result<Self, SebError> {
        match &prefix {
            b"plnd" => Ok(Self::Plain),
            b"pswd" => Ok(Self::Password),
            b"pwcc" => Ok(Self::PasswordConfigureClient),
            b"pkhs" => Ok(Self::PublicKeyHash),
            _ => Err(SebError::UnknownPrefix(prefix)),
        }
    }

    fn prefix(self) -> &'static [u8; 4] {
        match self {
            Self::Plain => b"plnd",
            Self::Password => b"pswd",
            Self::PasswordConfigureClient => b"pwcc",
            Self::PublicKeyHash => b"pkhs",
        }
    }

    /// Apakah membuka config jenis ini memerlukan password.
    pub fn needs_password(self) -> bool {
        matches!(self, Self::Password | Self::PasswordConfigureClient)
    }
}

/// SHA-256 hex huruf kecil, format yang dipakai SEB untuk password ter-hash.
pub fn sha256_hex(input: &[u8]) -> String {
    hex::encode(Sha256::digest(input))
}

fn gunzip(data: &[u8]) -> Result<Vec<u8>, SebError> {
    let mut out = Vec::new();
    GzDecoder::new(data)
        .take(MAX_DECOMPRESSED + 1)
        .read_to_end(&mut out)
        .map_err(|_| SebError::Corrupt)?;
    if out.len() as u64 > MAX_DECOMPRESSED {
        return Err(SebError::Corrupt);
    }
    Ok(out)
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(data).expect("menulis ke Vec tidak gagal");
    enc.finish().expect("menulis ke Vec tidak gagal")
}

fn is_gzip(data: &[u8]) -> bool {
    data.starts_with(&[0x1f, 0x8b])
}

/// Hasil membaca lapisan luar, sebelum password dimasukkan.
#[derive(Debug)]
pub struct Sealed {
    envelope: Envelope,
    payload: Vec<u8>,
}

impl Sealed {
    /// Membaca file `.seb`. Belum membutuhkan password.
    pub fn parse(file: &[u8]) -> Result<Self, SebError> {
        // Config tanpa enkripsi kadang disimpan sebagai XML biasa tanpa gzip.
        if !is_gzip(file) {
            if file.trim_ascii_start().starts_with(b"<?xml") {
                return Ok(Self {
                    envelope: Envelope::Plain,
                    payload: file.to_vec(),
                });
            }
            return Err(SebError::Corrupt);
        }
        let inner = gunzip(file)?;
        if inner.len() < 4 {
            return Err(SebError::Corrupt);
        }
        let prefix: [u8; 4] = inner[..4].try_into().unwrap();
        let envelope = Envelope::from_prefix(prefix)?;
        Ok(Self {
            envelope,
            payload: inner[4..].to_vec(),
        })
    }

    pub fn envelope(&self) -> Envelope {
        self.envelope
    }

    /// Membuka isi config menjadi XML plist.
    pub fn open(&self, password: Option<&str>) -> Result<Vec<u8>, SebError> {
        let decrypted = match self.envelope {
            Envelope::Plain => return self.unwrap_plain(),
            Envelope::PublicKeyHash => return Err(SebError::CertificateEncrypted),
            Envelope::Password => {
                let pw = password.ok_or(SebError::PasswordRequired)?;
                rncryptor::decrypt(&self.payload, pw.as_bytes())?
            }
            Envelope::PasswordConfigureClient => {
                let pw = password.ok_or(SebError::PasswordRequired)?;
                let hashed = Zeroizing::new(sha256_hex(pw.as_bytes()));
                rncryptor::decrypt(&self.payload, hashed.as_bytes())?
            }
        };
        let decrypted = Zeroizing::new(decrypted);
        if is_gzip(&decrypted) {
            gunzip(&decrypted)
        } else {
            Ok(decrypted.to_vec())
        }
    }

    fn unwrap_plain(&self) -> Result<Vec<u8>, SebError> {
        if is_gzip(&self.payload) {
            gunzip(&self.payload)
        } else {
            Ok(self.payload.clone())
        }
    }
}

/// Membuat file `.seb` dari XML plist. Dipakai untuk tes dan alat tim IT.
pub fn seal(
    plist_xml: &[u8],
    envelope: Envelope,
    password: Option<&str>,
) -> Result<Vec<u8>, SebError> {
    let inner = gzip(plist_xml);
    let body = match envelope {
        Envelope::Plain => inner,
        Envelope::PublicKeyHash => return Err(SebError::CertificateEncrypted),
        Envelope::Password => {
            let pw = password.ok_or(SebError::PasswordRequired)?;
            rncryptor::encrypt(&inner, pw.as_bytes())
        }
        Envelope::PasswordConfigureClient => {
            let pw = password.ok_or(SebError::PasswordRequired)?;
            let hashed = Zeroizing::new(sha256_hex(pw.as_bytes()));
            rncryptor::encrypt(&inner, hashed.as_bytes())
        }
    };
    let mut prefixed = Vec::with_capacity(4 + body.len());
    prefixed.extend_from_slice(envelope.prefix());
    prefixed.extend_from_slice(&body);
    Ok(gzip(&prefixed))
}
