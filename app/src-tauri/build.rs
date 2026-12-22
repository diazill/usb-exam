use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    // Waktu build dipakai untuk mendeteksi jam laptop yang mundur (clock.rs):
    // jika jam laptop lebih awal dari waktu build, pasti salah.
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    println!("cargo:rustc-env=USB_EXAM_BUILD_UNIX_TIME={now}");

    tauri_build::build()
}
