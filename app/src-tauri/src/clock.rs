//! Deteksi jam/tanggal laptop yang salah.
//!
//! Jam yang mundur membuat semua sertifikat HTTPS dianggap tidak valid,
//! sehingga siakad/spada tidak bisa dibuka. Cara mendeteksinya sederhana:
//! jika jam laptop lebih awal dari waktu aplikasi ini di-build, jam itu pasti salah.

use std::time::{SystemTime, UNIX_EPOCH};

/// Toleransi, supaya perbedaan zona waktu tidak dianggap salah.
const TOLERANCE_SECS: u64 = 24 * 60 * 60;

fn build_time() -> u64 {
    env!("USB_EXAM_BUILD_UNIX_TIME").parse().unwrap_or(0)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `true` jika jam laptop pasti mundur.
pub fn is_behind() -> bool {
    is_behind_at(now_secs(), build_time())
}

fn is_behind_at(now: u64, build: u64) -> bool {
    now + TOLERANCE_SECS < build
}

const BULAN: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];

/// Tanggal (UTC) dalam bahasa Indonesia, mis. "23 Juli 2026".
fn format_date(unix: u64) -> String {
    // Algoritma "days from civil" (Howard Hinnant), tanpa library tanggal.
    let days = (unix / 86_400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{day} {} {year}", BULAN[(month - 1) as usize])
}

/// Pesan untuk pengguna jika jam laptop salah.
pub fn warning() -> Option<String> {
    is_behind().then(|| {
        format!(
            "Tanggal laptop salah (terbaca {}). Perbaiki di Settings → Time & Language → \
             Date & time: nyalakan \"Set time automatically\", sambungkan internet, lalu klik \
             \"Sync now\".",
            format_date(now_secs())
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_known_dates() {
        assert_eq!(format_date(0), "1 Januari 1970");
        assert_eq!(format_date(1_784_764_800), "23 Juli 2026");
        assert_eq!(format_date(1_798_243_200), "26 Desember 2026");
        assert_eq!(format_date(951_782_400), "29 Februari 2000");
    }

    #[test]
    fn behind_only_when_clearly_earlier_than_build() {
        let build = 1_798_243_200;
        assert!(is_behind_at(build - 2 * TOLERANCE_SECS, build));
        assert!(!is_behind_at(build - TOLERANCE_SECS / 2, build));
        assert!(!is_behind_at(build + 1_000, build));
    }
}
