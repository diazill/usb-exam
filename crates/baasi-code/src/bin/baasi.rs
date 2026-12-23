//! Alat BAASI.
//!
//! ```text
//! baasi pasang <asal.seb> <hasil.seb>   menambahkan kunci BAASI ke config ujian
//! baasi kode <kode laptop>              membuat kode buka (pengganti tools/kode-baasi.html)
//! ```
//!
//! Password masuk config dibaca dari `SEB_PASSWORD`, rahasia BAASI dari
//! `BAASI_RAHASIA`. Jika tidak ada, keduanya ditanyakan lewat keyboard.

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use baasi_code::{add_to_plist_xml, parse_laptop_code, BaasiKey};
use seb_config::{seal, ExamConfig, Sealed};
use zeroize::Zeroizing;

fn ask(env: &str, prompt: &str) -> io::Result<Zeroizing<String>> {
    if let Ok(v) = std::env::var(env) {
        return Ok(Zeroizing::new(v));
    }
    eprint!("{prompt}: ");
    io::stderr().flush()?;
    let mut line = Zeroizing::new(String::new());
    io::stdin().lock().read_line(&mut line)?;
    Ok(Zeroizing::new(
        line.trim_end_matches(['\r', '\n']).to_owned(),
    ))
}

fn usage() -> ExitCode {
    eprintln!("Pemakaian:");
    eprintln!("  baasi pasang <asal.seb> <hasil.seb>");
    eprintln!("  baasi kode <kode laptop>");
    ExitCode::from(2)
}

fn pasang(src: &str, dst: &str) -> Result<(), String> {
    let bytes = std::fs::read(src).map_err(|e| format!("Tidak bisa membaca {src}: {e}"))?;
    let sealed = Sealed::parse(&bytes).map_err(|e| e.to_string())?;
    let envelope = sealed.envelope();
    let password = if envelope.needs_password() {
        Some(ask("SEB_PASSWORD", "Password masuk config").map_err(|e| e.to_string())?)
    } else {
        None
    };
    let pw = password.as_ref().map(|p| p.as_str());

    // Dicek dulu bahwa config valid untuk USB Exam.
    let xml = Zeroizing::new(sealed.open(pw).map_err(|e| e.to_string())?);
    ExamConfig::open(&sealed, pw).map_err(|e| e.to_string())?;

    let secret = ask("BAASI_RAHASIA", "Rahasia BAASI").map_err(|e| e.to_string())?;
    if std::env::var("BAASI_RAHASIA").is_err() {
        let again = ask("", "Ulangi rahasia BAASI").map_err(|e| e.to_string())?;
        if *again != *secret {
            return Err("Rahasia BAASI tidak sama.".into());
        }
    }
    let key = BaasiKey::generate(&secret).map_err(|e| e.to_string())?;
    let new_xml = Zeroizing::new(add_to_plist_xml(&xml, &key).map_err(|e| e.to_string())?);
    let out = seal(&new_xml, envelope, pw).map_err(|e| e.to_string())?;

    // Pastikan hasilnya bisa dibuka lagi sebelum ditulis.
    let check = ExamConfig::from_bytes(&out, pw).map_err(|e| e.to_string())?;
    let back = BaasiKey::from_config(&check.raw)
        .map_err(|e| e.to_string())?
        .ok_or("Kunci BAASI tidak tersimpan.")?;
    if back.tag() != key.tag() {
        return Err("Kunci BAASI tidak tersimpan dengan benar.".into());
    }
    std::fs::write(dst, out).map_err(|e| format!("Tidak bisa menulis {dst}: {e}"))?;
    println!("Selesai: {dst}");
    println!("Tag ujian: {}", key.tag());
    Ok(())
}

fn kode(laptop: &str) -> Result<(), String> {
    let (tag, challenge) = parse_laptop_code(laptop).map_err(|e| e.to_string())?;
    let secret = ask("BAASI_RAHASIA", "Rahasia BAASI").map_err(|e| e.to_string())?;
    let key = BaasiKey::derive(&secret, &tag).map_err(|e| e.to_string())?;
    let code = key.unlock_code(&challenge);
    println!("Kode buka: {} {}", &code[..3], &code[3..]);
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["pasang", src, dst] => pasang(src, dst),
        ["kode", rest @ ..] if !rest.is_empty() => kode(&rest.join(" ")),
        _ => return usage(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Gagal: {e}");
            ExitCode::FAILURE
        }
    }
}
