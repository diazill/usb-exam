//! Pembaruan otomatis dari GitHub Releases (FR-INS-05).
//!
//! - Hanya di layar awal, tidak pernah setelah file ujian dibuka.
//! - File pembaruan harus ditandatangani dengan kunci kampus; kunci publiknya ada
//!   di `tauri.conf.json`. Tanpa tanda tangan yang cocok, pembaruan ditolak.
//! - Gagal (tidak ada internet, dsb.) tidak menghalangi ujian.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

use crate::browser::UI;
use crate::commands::{self, AppState};
use crate::session::Phase;

const CHECK_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);

static RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum UpdateStatus {
    /// Build pengembangan: tidak memperbarui diri.
    Disabled,
    /// Pemeriksaan lain masih berjalan.
    Busy,
    Current,
    Downloading {
        version: String,
        percent: Option<u64>,
    },
    Installing {
        version: String,
    },
    /// Terunduh, tapi file ujian sudah dibuka: dipasang lain kali.
    Postponed {
        version: String,
    },
    /// Versi ini sudah pernah dicoba dan tidak terpasang.
    Stuck {
        version: String,
    },
    Failed,
}

/// Catatan versi yang terakhir dicoba, supaya pemasangan yang gagal tidak
/// diulang terus setiap aplikasi dibuka.
fn attempt_file() -> PathBuf {
    crate::data_dir().join("update-dicoba.txt")
}

/// Memeriksa, mengunduh, lalu memasang versi baru. Jika berhasil, aplikasi
/// ditutup oleh installer dan dibuka lagi, jadi fungsi ini tidak kembali.
pub async fn run(app: &AppHandle, state: &AppState, retry: bool) -> UpdateStatus {
    if crate::DEV {
        return UpdateStatus::Disabled;
    }
    if RUNNING.swap(true, Ordering::SeqCst) {
        return UpdateStatus::Busy;
    }
    let result = check_and_install(app, state, retry).await;
    RUNNING.store(false, Ordering::SeqCst);
    result.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "pembaruan gagal");
        UpdateStatus::Failed
    })
}

async fn check_and_install(
    app: &AppHandle,
    state: &AppState,
    retry: bool,
) -> Result<UpdateStatus, tauri_plugin_updater::Error> {
    let updater = app
        .updater_builder()
        .timeout(CHECK_TIMEOUT)
        .on_before_exit(crate::guard::release)
        .build()?;
    let Some(mut update) = updater.check().await? else {
        tracing::info!("aplikasi sudah versi terbaru");
        return Ok(UpdateStatus::Current);
    };
    let version = update.version.clone();
    tracing::info!(%version, "versi baru tersedia");
    let tried = std::fs::read_to_string(attempt_file()).unwrap_or_default();
    if !retry && tried.trim() == version {
        tracing::warn!(%version, "versi ini sudah dicoba dan tidak terpasang");
        return Ok(UpdateStatus::Stuck { version });
    }

    update.timeout = Some(DOWNLOAD_TIMEOUT);
    let mut received = 0u64;
    let mut shown = None;
    // Tanda tangan diperiksa di sini; file yang tidak cocok menjadi error.
    let bytes = update
        .download(
            |chunk, total| {
                received += chunk as u64;
                let percent = total.filter(|t| *t > 0).map(|t| received * 100 / t);
                if shown != Some(percent) {
                    shown = Some(percent);
                    let version = version.clone();
                    let _ =
                        app.emit_to(UI, "update", UpdateStatus::Downloading { version, percent });
                }
            },
            || {},
        )
        .await?;

    // Sejak ini file ujian tidak bisa dibuka (lihat `commands::load_config`).
    if !reserve(state) {
        tracing::info!(%version, "file ujian sudah dibuka; pembaruan ditunda");
        return Ok(UpdateStatus::Postponed { version });
    }
    let _ = app.emit_to(
        UI,
        "update",
        UpdateStatus::Installing {
            version: version.clone(),
        },
    );
    let _ = std::fs::create_dir_all(crate::data_dir());
    let _ = std::fs::write(attempt_file(), &version);
    tracing::info!(%version, "memasang pembaruan");
    let result = update.install(bytes);
    // Hanya sampai di sini jika installer tidak bisa dijalankan.
    state.updating.store(false, Ordering::SeqCst);
    commands::relock_start(app, state);
    result.map(|()| UpdateStatus::Failed)
}

fn reserve(state: &AppState) -> bool {
    let s = state.session.lock().unwrap_or_else(|e| e.into_inner());
    let ok = matches!(s.phase, Phase::NoConfig | Phase::Error);
    if ok {
        state.updating.store(true, Ordering::SeqCst);
    }
    ok
}
