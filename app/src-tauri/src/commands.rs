//! Perintah yang boleh dipanggil UI lokal.
//!
//! Lapisan keamanan ganda (ARSITEKTUR 5.2):
//! 1. Capability `ui-lokal` hanya diberikan ke webview `ui`.
//! 2. Setiap perintah juga mengecek label webview pemanggil.

use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, State, Url, Webview};

use crate::browser::{self, LaunchOptions, CONTENT, UI};
use crate::session::{Phase, Session, UiState};

pub struct AppState {
    pub session: Mutex<Session>,
    pub options: LaunchOptions,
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
            if let Err(e) = browser::create_content(&app, active, &state.options) {
                tracing::error!(error = %e, "gagal membuat webview konten");
                let msg = "Browser ujian gagal dibuka. Hubungi tim IT.".to_string();
                let mut s = lock(&state);
                s.phase = Phase::Error;
                s.message = Some(msg.clone());
                let _ = browser::layout(&app, true);
                push_state(&app, &s);
                return Err(msg);
            }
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

/// Tidur tanpa memblokir thread (perintah async Tauri berjalan di runtime tokio).
async fn tokio_sleep(d: Duration) {
    tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d))
        .await
        .ok();
}
