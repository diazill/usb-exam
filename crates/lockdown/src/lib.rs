//! Pengunci Windows untuk USB Exam (ARSITEKTUR 2.4).
//!
//! Setiap modul memisahkan **keputusan** (fungsi murni, dites di Linux) dari
//! **pemanggilan Windows** (`#[cfg(windows)]`). Di sistem lain fungsi Windows
//! diganti versi kosong supaya crate tetap bisa dikompilasi dan dites.
//!
//! Tahap 2 hanya memakai hal yang otomatis hilang saat proses berhenti
//! (hook keyboard, jendela di atas, larangan tangkap layar). Perubahan yang
//! bertahan setelah proses mati (registry, taskbar) menunggu jurnal pemulihan
//! di Tahap 3.

pub mod capture;
pub mod display;
pub mod environment;
pub mod focus;
pub mod keyboard;
pub mod processes;
pub mod wifi;
