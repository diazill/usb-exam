//! Perintah yang boleh dipanggil UI lokal.
//!
//! Lapisan keamanan ganda (ARSITEKTUR 5.2):
//! 1. Capability `ui-lokal` hanya diberikan ke webview `ui`.
//! 2. Setiap perintah juga mengecek label webview pemanggil.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, State, Url, Webview};
use tauri_plugin_dialog::DialogExt;

use crate::admin::{self, Bypass};
use crate::browser::{self, LaunchOptions, CONTENT, UI, WIFI, WINDOW};
use crate::check::{CheckItem, Rule};
use crate::guard::{self, Checker};
use crate::session::{ActiveExam, Block, Phase, Session, UiState};
use crate::unfinished;
use crate::update::{self, UpdateStatus};

pub struct AppState {
    pub session: Mutex<Session>,
    pub options: LaunchOptions,
    /// Diisi saat ujian dimulai (setelah password masuk benar).
    pub checker: OnceLock<Arc<Checker>>,
    /// Pembaruan sedang dipasang: file ujian tidak boleh dibuka.
    pub updating: AtomicBool,
}

/// Memasang pengunci lalu membuka halaman ujian.
/// Jika browser gagal dibuka, fase menjadi Error dan pengunci kembali seperti di
/// layar awal ("Keluar" bisa dipakai tanpa password).
pub fn start_exam(
    app: &AppHandle,
    state: &AppState,
    active: Arc<ActiveExam>,
) -> Result<(), String> {
    let (demo, bypass) = {
        let mut s = lock(state);
        s.guard.unfinished = unfinished::begin();
        if let Some(previous) = &s.guard.unfinished {
            tracing::warn!(?previous, "ujian sebelumnya tidak ditutup dengan benar");
        }
        (
            state.options.demo_baasi || s.demo_baasi,
            s.admin.bypass.clone(),
        )
    };
    let checker = guard::engage(app, &active, &state.options, demo, bypass);
    let _ = state.checker.set(checker);
    let overlay = lock(state).needs_overlay();
    if let Err(e) = browser::create_content(app, active, &state.options, overlay) {
        tracing::error!(error = %e, "gagal membuat webview konten");
        guard::engage_start(app, &state.options);
        let msg = "Browser ujian gagal dibuka. Hubungi tim IT.".to_string();
        let ui = {
            let mut s = lock(state);
            s.phase = Phase::Error;
            s.message = Some(msg.clone());
            s.block = None;
            // Ujian ini tidak pernah berjalan. Catatan ujian sebelumnya tetap ada.
            if s.guard.unfinished.is_none() {
                unfinished::clear();
            }
            s.ui_state()
        };
        let _ = browser::layout(app, true);
        let _ = app.emit_to(UI, "state", ui);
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

/// Untuk perintah Wi-Fi: UI lokal atau panel Wi-Fi.
fn only_ui_or_wifi(webview: &Webview) -> Result<(), String> {
    if webview.label() == WIFI {
        Ok(())
    } else {
        only_ui(webview)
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
    let (overlay, before_exam) = {
        let s = lock(&state);
        (s.needs_overlay(), s.before_exam())
    };
    browser::show_window(&app, overlay).map_err(|e| e.to_string())?;
    // Config tanpa password: pengunci ujian sudah terpasang, jangan ditimpa.
    if before_exam {
        guard::engage_start(&app, &state.options);
    }
    Ok(())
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
            let _ = browser::close_wifi_panel(&app, true);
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
            // Tanpa password keluar, siapa pun bisa keluar: catatan ujian
            // sebelumnya tidak boleh hilang tanpa pengawas.
            if s.guard.unfinished.is_none() || s.has_quit_password() {
                unfinished::clear();
            }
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
    // Kunci sesi dilepas sebelum webview diatur (lihat `guard::check_now`).
    let (overlay, ui) = {
        let s = lock(state);
        (s.needs_overlay(), s.ui_state())
    };
    let _ = browser::layout(app, overlay);
    ui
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

/// Password pengawas setelah ujian sebelumnya tidak ditutup dengan benar:
/// password keluar, atau password admin jika config tidak punya password keluar.
#[tauri::command]
pub async fn submit_unfinished_password(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
    password: String,
) -> Result<UiState, String> {
    only_ui(&webview)?;
    let active = {
        let s = lock(&state);
        guard::unfinished_allowed(&s)?;
        s.active.clone().filter(|_| s.has_quit_password())
    };
    let ok = match active {
        Some(a) => a.exam.settings.verify_quit_password(&password),
        // Hash password admin sengaja lambat: di luar thread utama.
        None => tauri::async_runtime::spawn_blocking(move || admin::verify(&password))
            .await
            .unwrap_or(false),
    };
    let result = guard::unfinished_result(&mut lock(&state), ok);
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

/// Membuka/menutup panel Wi-Fi di sisi kanan (halaman ujian tetap terlihat).
///
/// Harus `async`: perintah biasa berjalan di thread utama, dan membuat webview
/// dari sana membuat seluruh aplikasi macet di Windows (tombol Keluar ikut mati).
#[tauri::command]
pub async fn wifi_panel(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
    open: bool,
) -> Result<UiState, String> {
    only_ui_or_wifi(&webview)?;
    if open {
        wifi_allowed(&state)?;
    }
    let ui = {
        let mut s = lock(&state);
        s.wifi_open = open && s.block.is_none();
        s.ui_state()
    };
    let overlay = lock(&state).needs_overlay();
    browser::wifi_panel(&app, ui.wifi_open, &state.options, overlay).map_err(|e| e.to_string())?;
    push_state(&app, &lock(&state));
    Ok(ui)
}

#[tauri::command]
pub async fn wifi_list(
    webview: Webview,
    state: State<'_, AppState>,
    rescan: bool,
) -> Result<Vec<WifiItem>, String> {
    only_ui_or_wifi(&webview)?;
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
    only_ui_or_wifi(&webview)?;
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

fn ensure_before_exam(state: &AppState) -> Result<(), String> {
    if lock(state).before_exam() {
        Ok(())
    } else {
        Err("Ujian sudah dimulai.".into())
    }
}

/// Membuka file config (dari tombol "Pilih file ujian" atau file yang diklik
/// saat USB Exam sudah terbuka). Hanya sebelum ujian dimulai.
pub fn load_config(app: &AppHandle, state: &AppState, path: PathBuf) -> Result<UiState, String> {
    let active = {
        let mut s = lock(state);
        if !s.before_exam() {
            return Err("Ujian sudah dimulai.".into());
        }
        if state.updating.load(Ordering::SeqCst) {
            return Err("USB Exam sedang diperbarui. Tunggu sampai terbuka lagi.".into());
        }
        tracing::info!("file config dipilih");
        s.replace_config(Some(path));
        if s.phase == Phase::Exam {
            s.active.clone()
        } else {
            None
        }
    };
    if let Some(active) = active {
        start_exam(app, state, active)?;
    }
    let (overlay, ui) = {
        let s = lock(state);
        (s.needs_overlay(), s.ui_state())
    };
    let _ = browser::layout(app, overlay);
    let _ = app.emit_to(UI, "state", ui.clone());
    Ok(ui)
}

/// Tombol "Pilih file ujian (.seb)".
#[tauri::command]
pub async fn pick_config(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
) -> Result<UiState, String> {
    only_ui(&webview)?;
    ensure_before_exam(&state)?;
    let mut dialog = app
        .dialog()
        .file()
        .set_title("Pilih file ujian")
        .add_filter("File SEB (*.seb)", &["seb"])
        // Isi file tetap diperiksa; pilihan ini untuk file yang ekstensinya berubah
        // (mis. "ujian.seb.txt" setelah diunduh).
        .add_filter("Semua file (*.*)", &["*"]);
    if let Some(window) = app.get_window(WINDOW) {
        dialog = dialog.set_parent(&window);
    }
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_file())
        .await
        .map_err(|e| e.to_string())?;
    let Some(picked) = picked else {
        return Ok(lock(&state).ui_state());
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    load_config(&app, &state, path)
}

/// Kembali ke layar awal (dari layar password masuk atau pesan error).
#[tauri::command]
pub fn back_to_start(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
) -> Result<UiState, String> {
    only_ui(&webview)?;
    let mut s = lock(&state);
    if matches!(s.phase, Phase::EntryPassword | Phase::Error) {
        s.replace_config(None);
        let _ = browser::layout(&app, s.needs_overlay());
    }
    Ok(s.ui_state())
}

/// Pilihan "Latihan layar BAASI" di layar awal.
#[tauri::command]
pub fn set_demo_baasi(
    webview: Webview,
    state: State<'_, AppState>,
    on: bool,
) -> Result<UiState, String> {
    only_ui(&webview)?;
    let mut s = lock(&state);
    if !s.before_exam() {
        return Err("Ujian sudah dimulai.".into());
    }
    s.demo_baasi = on;
    Ok(s.ui_state())
}

/// Layar "Cek laptop".
#[tauri::command]
pub async fn check_laptop(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
) -> Result<Vec<CheckItem>, String> {
    only_ui(&webview)?;
    ensure_before_exam(&state)?;
    // Anti tangkap layar dicoba di jendela ini, lalu dilepas lagi.
    let capture = match guard::window_handle(&app) {
        Some(hwnd) => {
            let r = lockdown::capture::protect(hwnd);
            lockdown::capture::release(hwnd);
            r
        }
        None => Err("jendela belum siap".into()),
    };
    let webview_version = tauri::webview_version().map_err(|e| e.to_string());
    let report =
        tauri::async_runtime::spawn_blocking(move || crate::check::run(capture, webview_version))
            .await
            .map_err(|e| e.to_string())?;
    let mut s = lock(&state);
    let items = s.admin.bypass.mark(&report);
    s.admin.report = Some(Arc::new(report));
    Ok(items)
}

/// Mengunci lagi layar awal setelah pembaruan gagal dipasang.
pub fn relock_start(app: &AppHandle, state: &AppState) {
    guard::engage_start(app, &state.options);
}

/// Memeriksa versi baru dan memasangnya (hanya di layar awal).
/// `retry`: pengguna menekan "Cek ulang".
#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
    retry: bool,
) -> Result<UpdateStatus, String> {
    only_ui(&webview)?;
    ensure_start_screen(&lock(&state))?;
    Ok(update::run(&app, &state, retry).await)
}

/// Pembaruan dan panel admin hanya ada di layar awal.
fn ensure_start_screen(s: &Session) -> Result<(), String> {
    if matches!(s.phase, Phase::NoConfig | Phase::Error) {
        Ok(())
    } else {
        Err("Hanya bisa di layar awal.".into())
    }
}

/// Membuka panel admin. Mengembalikan hasil cek laptop terakhir.
#[tauri::command]
pub async fn admin_login(
    webview: Webview,
    state: State<'_, AppState>,
    password: String,
) -> Result<Vec<CheckItem>, String> {
    only_ui(&webview)?;
    {
        let s = lock(&state);
        ensure_start_screen(&s)?;
        s.admin.login_allowed()?;
        if s.admin.report.is_none() {
            return Err("Cek laptop belum selesai. Tunggu sebentar.".into());
        }
    }
    // PBKDF2 sengaja lambat: dijalankan di luar thread utama.
    let ok = tauri::async_runtime::spawn_blocking(move || admin::verify(&password))
        .await
        .unwrap_or(false);
    let result = {
        let mut s = lock(&state);
        ensure_start_screen(&s)?;
        s.admin.login_result(ok).map(|()| marked_items(&s))
    };
    if result.is_err() {
        tokio_sleep(Duration::from_millis(1000)).await;
    }
    result
}

fn marked_items(s: &Session) -> Vec<CheckItem> {
    s.admin
        .report
        .as_ref()
        .map(|r| s.admin.bypass.mark(r))
        .unwrap_or_default()
}

/// Menyimpan pemeriksaan yang dilewati (menggantikan izin sebelumnya).
#[tauri::command]
pub fn admin_set_bypass(
    webview: Webview,
    state: State<'_, AppState>,
    rules: Vec<Rule>,
) -> Result<Vec<CheckItem>, String> {
    only_ui(&webview)?;
    let mut s = lock(&state);
    ensure_start_screen(&s)?;
    if !s.admin.open {
        tracing::warn!("izin admin diminta tanpa password");
        return Err("Masukkan password admin dulu.".into());
    }
    let report = s.admin.report.clone().ok_or("Cek laptop belum selesai.")?;
    s.admin.bypass = Bypass::new(&rules, &report);
    s.admin.open = false;
    tracing::warn!(izin = ?s.admin.bypass, "izin admin disimpan");
    Ok(marked_items(&s))
}

#[tauri::command]
pub fn admin_close(webview: Webview, state: State<'_, AppState>) -> Result<(), String> {
    only_ui(&webview)?;
    lock(&state).admin.open = false;
    Ok(())
}

/// Hasil tes keyboard.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyTest {
    blocked: u32,
    alt_tab_seen: u32,
    keys_seen: u32,
}

fn key_test_now() -> KeyTest {
    KeyTest {
        blocked: lockdown::keyboard::blocked_count(),
        alt_tab_seen: lockdown::keyboard::alt_tab_seen(),
        keys_seen: lockdown::keyboard::keys_seen(),
    }
}

/// Lama tes keyboard di layar "Cek laptop".
const KEY_TEST: Duration = Duration::from_secs(15);
static KEY_TEST_RUNNING: AtomicBool = AtomicBool::new(false);

/// Tes keyboard: menghitung tombol yang ditahan selama 15 detik.
/// Mengembalikan jumlah tombol yang berhasil ditahan.
#[tauri::command]
pub async fn keyboard_test(
    webview: Webview,
    state: State<'_, AppState>,
) -> Result<KeyTest, String> {
    only_ui(&webview)?;
    ensure_before_exam(&state)?;
    if KEY_TEST_RUNNING.swap(true, Ordering::SeqCst) {
        return Err("Tes keyboard sedang berjalan.".into());
    }
    lockdown::keyboard::reset_blocked_count();
    lockdown::keyboard::enable(lockdown::keyboard::start_rules());
    tracing::info!("tes keyboard mulai");
    for _ in 0..KEY_TEST.as_secs() {
        tokio_sleep(Duration::from_secs(1)).await;
        lockdown::keyboard::refresh();
    }
    // Di luar mode `--windowed` tombol tetap dikunci setelah tes.
    if !guard::holds_focus() && lock(&state).before_exam() {
        lockdown::keyboard::disable();
    }
    KEY_TEST_RUNNING.store(false, Ordering::SeqCst);
    let result = key_test_now();
    tracing::info!(
        ditahan = result.blocked,
        alt_tab_terlihat = result.alt_tab_seen,
        semua_tombol = result.keys_seen,
        hook = lockdown::keyboard::hooked(),
        "tes keyboard selesai"
    );
    Ok(result)
}

/// Jumlah tombol yang ditahan selama tes keyboard (dibaca berkala oleh UI).
#[tauri::command]
pub fn keyboard_blocked(webview: Webview) -> Result<KeyTest, String> {
    only_ui(&webview)?;
    Ok(key_test_now())
}

/// Tidur tanpa memblokir thread (perintah async Tauri berjalan di runtime tokio).
async fn tokio_sleep(d: Duration) {
    tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d))
        .await
        .ok();
}
