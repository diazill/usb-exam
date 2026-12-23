//! Perintah yang boleh dipanggil UI lokal.
//!
//! Lapisan keamanan ganda (ARSITEKTUR 5.2):
//! 1. Capability `ui-lokal` hanya diberikan ke webview `ui`.
//! 2. Setiap perintah juga mengecek label webview pemanggil.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, State, Url, Webview};

use crate::browser::{self, LaunchOptions, CONTENT, UI, WINDOW};
use crate::guard::{self, Checker};
use crate::session::{ActiveExam, Block, Phase, Session, UiState};

pub struct AppState {
    pub session: Mutex<Session>,
    pub options: LaunchOptions,
    /// Diisi saat ujian dimulai (setelah password masuk benar).
    pub checker: OnceLock<Arc<Checker>>,
}

/// Memasang pengunci lalu membuka halaman ujian.
/// Jika browser gagal dibuka, pengunci dilepas lagi dan fase menjadi Error.
pub fn start_exam(
    app: &AppHandle,
    state: &AppState,
    active: Arc<ActiveExam>,
) -> Result<(), String> {
    let checker = guard::engage(app, &active, &state.options);
    let _ = state.checker.set(checker);
    let overlay = lock(state).needs_overlay();
    if let Err(e) = browser::create_content(app, active, &state.options, overlay) {
        tracing::error!(error = %e, "gagal membuat webview konten");
        guard::release();
        if let Some(w) = app.get_window(WINDOW) {
            let _ = w.set_always_on_top(false);
        }
        let msg = "Browser ujian gagal dibuka. Hubungi tim IT.".to_string();
        let mut s = lock(state);
        s.phase = Phase::Error;
        s.message = Some(msg.clone());
        s.block = None;
        let _ = browser::layout(app, true);
        push_state(app, &s);
        return Err(msg);
    }
    Ok(())
}

fn only_ui(webview: &Webview) -> Result<(), String> {
    if webview.label() == UI {
        Ok(())
    } else {
        tracing::warn!(
            label = webview.label(),
            "perintah dipanggil dari webview yang tidak diizinkan"
        );
        Err("Tidak diizinkan.".into())
    }
}

fn lock(state: &AppState) -> std::sync::MutexGuard<'_, Session> {
    // Mutex "poisoned" hanya terjadi setelah panic; data tetap dipakai.
    state.session.lock().unwrap_or_else(|e| e.into_inner())
}

fn push_state(app: &AppHandle, s: &Session) {
    let _ = app.emit_to(UI, "state", s.ui_state());
}

#[tauri::command]
pub fn get_state(webview: Webview, state: State<'_, AppState>) -> Result<UiState, String> {
    only_ui(&webview)?;
    Ok(lock(&state).ui_state())
}

/// UI lokal sudah tampil: jendela boleh ditampilkan (lihat `browser::create_window`).
#[tauri::command]
pub fn ui_ready(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
) -> Result<(), String> {
    only_ui(&webview)?;
    let overlay = lock(&state).needs_overlay();
    browser::show_window(&app, overlay).map_err(|e| e.to_string())
}

/// Menutup pemberitahuan (mis. sertifikat tidak valid) dan memuat ulang halaman.
#[tauri::command]
pub fn dismiss_notice(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
) -> Result<UiState, String> {
    only_ui(&webview)?;
    let mut s = lock(&state);
    if s.notice.take().is_some() && s.phase == Phase::Exam {
        browser::layout(&app, false).map_err(|e| e.to_string())?;
        if let Some(content) = app.get_webview(CONTENT) {
            let _ = content.eval("window.location.reload()");
        }
    }
    Ok(s.ui_state())
}

#[tauri::command]
pub async fn submit_entry_password(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
    password: String,
) -> Result<UiState, String> {
    only_ui(&webview)?;
    let result = {
        let mut s = lock(&state);
        if s.phase != Phase::EntryPassword {
            return Err("Tidak sedang menunggu password masuk.".into());
        }
        s.unlock(Some(&password)).map(|()| s.active.clone())
    };
    drop(password);

    match result {
        Ok(Some(active)) => {
            start_exam(&app, &state, active)?;
            let s = lock(&state);
            Ok(s.ui_state())
        }
        Ok(None) => Err("Config tidak bisa dibuka.".into()),
        Err(msg) => {
            // Jeda kecil memperlambat tebak-tebakan password.
            let attempts = lock(&state).wrong_attempts;
            tokio_sleep(Duration::from_millis(400 * u64::from(attempts.min(10)))).await;
            let s = lock(&state);
            push_state(&app, &s);
            Err(msg)
        }
    }
}

#[tauri::command]
pub fn request_quit(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
) -> Result<UiState, String> {
    only_ui(&webview)?;
    let mut s = lock(&state);
    match s.phase {
        Phase::NoConfig | Phase::EntryPassword | Phase::Error => {
            // Belum ada yang dikunci: langsung keluar.
            s.phase = Phase::Finished;
            app.exit(0);
        }
        Phase::Finished => {}
        Phase::Exam => {
            let can = s
                .active
                .as_ref()
                .is_some_and(|a| a.exam.settings.allow_quit);
            if !can {
                return Err("Keluar tidak diizinkan oleh config ujian.".into());
            }
            s.phase = Phase::QuitPassword;
            s.wifi_open = false;
            browser::layout(&app, true).map_err(|e| e.to_string())?;
        }
        Phase::QuitPassword => {}
    }
    Ok(s.ui_state())
}

#[tauri::command]
pub fn cancel_quit(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
) -> Result<UiState, String> {
    only_ui(&webview)?;
    let mut s = lock(&state);
    if s.phase == Phase::QuitPassword {
        s.phase = Phase::Exam;
        browser::layout(&app, s.needs_overlay()).map_err(|e| e.to_string())?;
    }
    Ok(s.ui_state())
}

#[tauri::command]
pub async fn submit_quit_password(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
    password: String,
) -> Result<(), String> {
    only_ui(&webview)?;
    let ok = {
        let mut s = lock(&state);
        if s.phase != Phase::QuitPassword {
            return Err("Tidak sedang menunggu password keluar.".into());
        }
        let ok = s
            .active
            .as_ref()
            .is_some_and(|a| a.exam.settings.verify_quit_password(&password));
        if ok {
            // Ditandai selesai SEBELUM keluar, supaya penutupan jendela tidak
            // dicegah oleh penjaga CloseRequested di main.rs.
            s.phase = Phase::Finished;
        }
        ok
    };
    drop(password);
    if ok {
        tracing::info!("keluar dengan password");
        app.exit(0);
        Ok(())
    } else {
        tracing::info!("password keluar salah");
        tokio_sleep(Duration::from_millis(800)).await;
        Err("Password keluar salah.".into())
    }
}

#[tauri::command]
pub fn browser_action(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
    action: String,
) -> Result<(), String> {
    only_ui(&webview)?;
    let s = lock(&state);
    if s.phase != Phase::Exam {
        return Err("Ujian belum dimulai.".into());
    }
    let content = app.get_webview(CONTENT).ok_or("Browser belum siap.")?;
    let settings = &s
        .active
        .as_ref()
        .ok_or("Config belum dibuka.")?
        .exam
        .settings;
    match action.as_str() {
        "reload" if settings.browser.show_reload_button => content.eval("window.location.reload()"),
        "back" => content.eval("window.history.back()"),
        "home" if settings.browser.show_back_to_start_button => {
            let url = Url::parse(&settings.start_url).map_err(|e| e.to_string())?;
            content.navigate(url)
        }
        _ => return Err("Aksi tidak dikenal.".into()),
    }
    .map_err(|e| e.to_string())
}

/// Memeriksa ulang setelah tombol di layar kunci, lalu mengembalikan keadaan terbaru.
fn recheck(app: &AppHandle, state: &AppState) -> UiState {
    if let Some(checker) = state.checker.get() {
        guard::check_now(app, checker);
    }
    let s = lock(state);
    let _ = browser::layout(app, s.needs_overlay());
    s.ui_state()
}

/// Sandi BAASI untuk layar yang tidak bisa diperiksa.
#[tauri::command]
pub async fn submit_baasi_password(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
    password: String,
) -> Result<UiState, String> {
    only_ui(&webview)?;
    guard::baasi_allowed(&lock(&state))?;
    // PBKDF2 sengaja lambat: dijalankan di luar thread utama.
    let ok = tauri::async_runtime::spawn_blocking(move || crate::baasi::verify(&password))
        .await
        .unwrap_or(false);
    let result = guard::baasi_result(&mut lock(&state), ok);
    match result {
        Ok(()) => Ok(recheck(&app, &state)),
        Err(msg) => {
            tokio_sleep(Duration::from_millis(1000)).await;
            push_state(&app, &lock(&state));
            Err(msg)
        }
    }
}

/// Tombol "Tutup aplikasi" di layar kunci aplikasi terlarang.
#[tauri::command]
pub async fn close_prohibited(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
) -> Result<UiState, String> {
    only_ui(&webview)?;
    let pids = {
        let s = lock(&state);
        if !matches!(s.block, Some(Block::Processes { .. })) {
            return Ok(s.ui_state());
        }
        s.guard.prohibited_pids.clone()
    };
    let failed = guard::close_prohibited(&pids);
    tracing::info!(
        total = pids.len(),
        gagal = failed,
        "menutup aplikasi terlarang"
    );
    tokio_sleep(Duration::from_millis(700)).await;
    let ui = recheck(&app, &state);
    if ui.block.is_some() && failed > 0 {
        return Err(
            "Sebagian aplikasi tidak bisa ditutup otomatis. Minta pengawas memasukkan \
             password keluar, tutup aplikasinya, lalu buka ujian lagi."
                .into(),
        );
    }
    Ok(ui)
}

/// Tombol "Pakai layar laptop saja" (Windows+P → PC screen only).
#[tauri::command]
pub async fn use_laptop_screen(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
) -> Result<UiState, String> {
    only_ui(&webview)?;
    let ok = guard::use_internal_display();
    // Windows butuh waktu untuk mengganti tampilan.
    tokio_sleep(Duration::from_millis(2000)).await;
    let ui = recheck(&app, &state);
    if !ok && ui.block.is_some() {
        return Err("Tampilan tidak bisa diubah otomatis. Cabut kabel monitor/proyektor.".into());
    }
    Ok(ui)
}

/// Satu jaringan untuk panel Wi-Fi.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiItem {
    ssid: String,
    signal: u32,
    secured: bool,
    /// Butuh password karena belum pernah tersambung.
    needs_password: bool,
    /// Enterprise tanpa profil: tidak bisa disambungkan dari sini.
    unsupported: bool,
    connected: bool,
    saved: bool,
}

fn wifi_allowed(state: &AppState) -> Result<(), String> {
    let s = lock(state);
    let allowed = s.phase == Phase::Exam
        && s.active
            .as_ref()
            .is_some_and(|a| a.exam.settings.allow_wlan);
    if allowed {
        Ok(())
    } else {
        Err("Wi-Fi tidak diizinkan oleh config ujian.".into())
    }
}

/// Membuka/menutup panel Wi-Fi (menutupi halaman ujian selama terbuka).
#[tauri::command]
pub fn wifi_panel(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
    open: bool,
) -> Result<UiState, String> {
    only_ui(&webview)?;
    if open {
        wifi_allowed(&state)?;
    }
    let mut s = lock(&state);
    s.wifi_open = open;
    browser::layout(&app, s.needs_overlay()).map_err(|e| e.to_string())?;
    Ok(s.ui_state())
}

#[tauri::command]
pub async fn wifi_list(
    webview: Webview,
    state: State<'_, AppState>,
    rescan: bool,
) -> Result<Vec<WifiItem>, String> {
    only_ui(&webview)?;
    wifi_allowed(&state)?;
    let list = tauri::async_runtime::spawn_blocking(move || lockdown::wifi::networks(rescan))
        .await
        .map_err(|e| e.to_string())??;
    Ok(list
        .into_iter()
        .map(|n| WifiItem {
            secured: n.security != lockdown::wifi::Security::Open,
            needs_password: n.profile.is_none() && n.security.needs_password(),
            unsupported: n.profile.is_none() && n.security == lockdown::wifi::Security::Enterprise,
            saved: n.profile.is_some(),
            connected: n.connected,
            signal: n.signal,
            ssid: n.ssid,
        })
        .collect())
}

#[tauri::command]
pub async fn wifi_connect(
    webview: Webview,
    state: State<'_, AppState>,
    ssid: String,
    password: Option<String>,
) -> Result<(), String> {
    only_ui(&webview)?;
    wifi_allowed(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        lockdown::wifi::connect(&ssid, password.as_deref()).map_err(|e| {
            if e == "PASSWORD" {
                "Masukkan password Wi-Fi.".to_string()
            } else {
                e
            }
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Tidur tanpa memblokir thread (perintah async Tauri berjalan di runtime tokio).
async fn tokio_sleep(d: Duration) {
    tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d))
        .await
        .ok();
}
