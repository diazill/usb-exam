//! Uji alat `baasi`: memasang kunci ke config lalu membuat kode buka.

use std::process::Command;

use baasi_code::{BaasiKey, Challenge};
use seb_config::{seal, Envelope, ExamConfig};

const FIXTURE: &str = include_str!("../../seb-config/tests/fixtures/contoh.plist");
const PASSWORD: &str = "masuk-contoh";
const SECRET: &str = "contoh-rahasia";

#[test]
fn pasang_lalu_kode() {
    let dir = std::env::temp_dir().join(format!("baasi-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("asal.seb");
    let dst = dir.join("hasil.seb");
    let sealed = seal(
        FIXTURE.as_bytes(),
        Envelope::PasswordConfigureClient,
        Some(PASSWORD),
    )
    .unwrap();
    std::fs::write(&src, sealed).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_baasi"))
        .args(["pasang", src.to_str().unwrap(), dst.to_str().unwrap()])
        .env("SEB_PASSWORD", PASSWORD)
        .env("BAASI_RAHASIA", SECRET)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Config hasil tetap terbuka dengan password yang sama dan pengaturan lama utuh.
    let exam = ExamConfig::from_bytes(&std::fs::read(&dst).unwrap(), Some(PASSWORD)).unwrap();
    let original = ExamConfig::from_bytes(&std::fs::read(&src).unwrap(), Some(PASSWORD)).unwrap();
    assert_eq!(exam.settings, original.settings);
    let key = BaasiKey::from_config(&exam.raw).unwrap().unwrap();

    // Kode buka dari alat sama dengan yang diperiksa aplikasi.
    let ch = Challenge::random();
    let laptop = baasi_code::laptop_code(key.tag(), &ch);
    let out = Command::new(env!("CARGO_BIN_EXE_baasi"))
        .args(["kode", &laptop])
        .env("BAASI_RAHASIA", SECRET)
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let code = text.trim().trim_start_matches("Kode buka:").trim();
    assert!(key.verify(&ch, code), "kode {code} ditolak");

    // Rahasia salah menghasilkan kode yang ditolak.
    let wrong = BaasiKey::derive("salah", key.tag())
        .unwrap()
        .unlock_code(&ch);
    assert!(!key.verify(&ch, &wrong));

    std::fs::remove_dir_all(&dir).ok();
}
