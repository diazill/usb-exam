//! Alat tim IT: menampilkan ringkasan isi file `.seb`.
//!
//! ```text
//! seb-inspect ujian.seb            # password ditanyakan jika perlu
//! seb-inspect ujian.seb --raw      # tampilkan semua kunci plist
//! ```
//! Password dibaca dari variabel `SEB_PASSWORD` atau dari input (stdin).
//! Isi config tidak pernah ditulis ke disk.

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use seb_config::{ExamConfig, Sealed};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("Pemakaian: seb-inspect <file.seb> [--raw]");
        return ExitCode::from(2);
    };
    let raw = args.any(|a| a == "--raw");

    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Tidak bisa membaca {path}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let sealed = match Sealed::parse(&bytes) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    println!("Jenis bungkus : {:?}", sealed.envelope());

    let password = if sealed.envelope().needs_password() {
        match std::env::var("SEB_PASSWORD") {
            Ok(p) => Some(p),
            Err(_) => {
                eprint!("Password: ");
                io::stderr().flush().ok();
                let mut line = String::new();
                io::stdin().lock().read_line(&mut line).ok();
                Some(line.trim_end_matches(['\r', '\n']).to_owned())
            }
        }
    } else {
        None
    };

    let exam = match ExamConfig::open(&sealed, password.as_deref()) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let s = &exam.settings;

    println!("Halaman awal  : {}", s.start_url);
    println!(
        "Filter alamat : {} ({} aturan aktif)",
        if s.url_filter_enabled {
            "aktif"
        } else {
            "MATI"
        },
        s.url_filter_rules.iter().filter(|r| r.active).count()
    );
    println!(
        "Pass. keluar  : {}",
        if s.hashed_quit_password.is_some() {
            "ada"
        } else {
            "TIDAK ADA"
        }
    );
    println!(
        "Kunci ke spada: {}",
        if s.send_browser_exam_key {
            "dikirim"
        } else {
            "tidak dikirim"
        }
    );
    println!(
        "Screenshot    : {}",
        if s.allow_screen_capture {
            "diizinkan"
        } else {
            "diblokir"
        }
    );
    println!(
        "Maks. monitor : {}{}",
        s.displays.max,
        if s.displays.builtin_enforce {
            " (wajib layar bawaan)"
        } else {
            ""
        }
    );
    println!(
        "Mesin virtual : {}",
        if s.allow_virtual_machine {
            "diizinkan"
        } else {
            "ditolak"
        }
    );
    println!("Apl. terlarang: {} (Windows)", s.prohibited_processes.len());

    if raw {
        println!("\n--- semua kunci ({}) ---", exam.raw.len());
        for (k, v) in &exam.raw {
            let mut text = format!("{v:?}");
            if text.len() > 120 {
                text.truncate(120);
                text.push('…');
            }
            println!("{k} = {text}");
        }
    }
    ExitCode::SUCCESS
}
