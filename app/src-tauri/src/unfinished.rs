//! Catatan "ujian sedang berjalan".
//!
//! Ctrl+Alt+Del sengaja tidak dimatikan, supaya laptop yang macet tetap bisa
//! ditolong. Akibatnya USB Exam bisa ditutup paksa lewat Task Manager. Itu tidak
//! dicegah, tetapi ketahuan: catatan ditulis saat ujian mulai dan dihapus saat
//! keluar dengan benar. Jika catatan masih ada saat ujian dibuka lagi, ujian
//! ditahan sampai pengawas mengetik password (lihat `Block::Unfinished`).
//!
//! Baterai habis dan laptop macet juga meninggalkan catatan, jadi ini bukan
//! bukti kecurangan.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Selisih waktu nyala Windows yang masih dianggap sama (jam disetel ulang, dsb.).
const SAME_BOOT_SECS: u64 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Marker {
    /// Waktu ujian dimulai (detik Unix).
    started: u64,
    /// Waktu Windows dinyalakan (detik Unix).
    boot: u64,
}

/// Ujian sebelumnya yang tidak ditutup dengan benar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Previous {
    /// `None`: catatan rusak (mis. listrik mati saat ditulis).
    pub started: Option<u64>,
    pub reopened: u64,
    /// Windows dinyalakan ulang di antaranya. `false` belum tentu tidak: "Shut
    /// down" dengan Fast Startup tidak menghitung ulang waktu nyala.
    pub restarted: bool,
}

fn file() -> PathBuf {
    crate::data_dir().join("ujian-berjalan.json")
}

fn now() -> Marker {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Marker {
        started: now,
        boot: now.saturating_sub(lockdown::environment::uptime_secs()),
    }
}

/// Ujian dimulai. `Some` jika ujian sebelumnya tidak ditutup dengan benar;
/// catatan lama dibiarkan sampai pengawas membukanya (`restart`).
pub fn begin() -> Option<Previous> {
    begin_at(&file(), now())
}

/// Pengawas sudah mengizinkan: mulai catatan baru untuk ujian ini.
pub fn restart() {
    write(&file(), now());
}

/// Keluar dengan benar.
pub fn clear() {
    clear_at(&file());
}

fn begin_at(path: &Path, now: Marker) -> Option<Previous> {
    match std::fs::read(path) {
        Ok(bytes) => {
            let old: Option<Marker> = serde_json::from_slice(&bytes).ok();
            Some(Previous {
                started: old.map(|m| m.started),
                reopened: now.started,
                restarted: old.is_some_and(|m| m.boot.abs_diff(now.boot) > SAME_BOOT_SECS),
            })
        }
        Err(_) => {
            write(path, now);
            None
        }
    }
}

fn write(path: &Path, marker: Marker) {
    let bytes = serde_json::to_vec(&marker).unwrap_or_default();
    let result = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(path, bytes));
    // Gagal menulis (mis. disk penuh) tidak menghalangi ujian.
    if let Err(e) = result {
        tracing::warn!(error = %e, "catatan ujian berjalan tidak bisa ditulis");
    }
}

fn clear_at(path: &Path) {
    if let Err(e) = std::fs::remove_file(path) {
        if e.kind() != std::io::ErrorKind::NotFound {
            tracing::warn!(error = %e, "catatan ujian berjalan tidak bisa dihapus");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Marker = Marker {
        started: 10_000,
        boot: 5_000,
    };

    fn path(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("usb-exam-{}-{name}.json", std::process::id()));
        clear_at(&p);
        p
    }

    #[test]
    fn clean_exit_leaves_no_trace() {
        let p = path("bersih");
        assert_eq!(begin_at(&p, START), None);
        clear_at(&p);
        assert_eq!(begin_at(&p, START), None);
        clear_at(&p);
    }

    #[test]
    fn forced_exit_is_reported_until_allowed() {
        let p = path("paksa");
        assert_eq!(begin_at(&p, START), None);
        let later = Marker {
            started: 11_500,
            boot: 5_003,
        };
        let seen = begin_at(&p, later).expect("tidak ditutup dengan benar");
        assert_eq!(
            (seen.started, seen.reopened, seen.restarted),
            (Some(10_000), 11_500, false)
        );
        // Ditutup paksa lagi sebelum pengawas datang: tetap dilaporkan.
        assert_eq!(begin_at(&p, later), Some(seen));
        clear_at(&p);
    }

    #[test]
    fn reboot_and_damaged_note() {
        let p = path("rusak");
        write(&p, START);
        let rebooted = Marker {
            started: 12_000,
            boot: 11_900,
        };
        assert!(begin_at(&p, rebooted).unwrap().restarted);
        std::fs::write(&p, b"").unwrap();
        assert_eq!(begin_at(&p, rebooted).unwrap().started, None);
        clear_at(&p);
    }
}
