//! Jendela ujian dan dua webview-nya (ARSITEKTUR bagian 5).
//!
//! - `ui`      : UI lokal (password, bilah alat, pesan). Punya izin IPC.
//! - `content` : siakad / Google / spada. TIDAK punya izin IPC.
//!
//! Saat butuh layar penuh (password, pesan), webview `ui` diperbesar menutupi
//! jendela dan webview `content` disembunyikan.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tauri::webview::{Color, DownloadEvent, WebviewBuilder};
use tauri::window::WindowBuilder;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Url, WebviewUrl, Window};

use crate::session::ActiveExam;

pub const WINDOW: &str = "main";
pub const UI: &str = "ui";
pub const CONTENT: &str = "content";
/// Panel Wi-Fi di sisi kanan (dibuat saat dibuka, ditutup saat selesai).
pub const WIFI: &str = "wifi";

/// Lebar panel Wi-Fi (logical pixel).
const WIFI_PANEL_WIDTH: f64 = 340.0;

/// Panel Wi-Fi sedang dipakai. Tidak memakai `get_webview(WIFI)`, karena
/// penutupan webview baru selesai sesaat kemudian.
static WIFI_PANEL_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn wifi_panel_open() -> bool {
    WIFI_PANEL_OPEN.load(std::sync::atomic::Ordering::SeqCst)
}

/// Tinggi bilah alat (logical pixel).
const TOOLBAR_HEIGHT: f64 = 44.0;

/// Opsi peluncuran untuk pengujian Tahap 1 (lihat docs/TAHAP-1.md).
#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    /// `--windowed`: jendela biasa, untuk pengembangan.
    pub windowed: bool,
    /// `--demo-baasi`: memaksa layar "Bawa laptop ke BAASI" untuk latihan
    /// (sama dengan pilihan "Latihan layar BAASI" di layar awal).
    pub demo_baasi: bool,
    /// `USB_EXAM_WEBVIEW_ARGS`: argumen tambahan WebView2 untuk eksperimen hemat RAM.
    pub extra_browser_args: Option<String>,
    /// `USB_EXAM_USER_AGENT`: user agent pengganti, untuk tes login Google (T1).
    pub user_agent_override: Option<String>,
}

/// Argumen bawaan Tauri untuk WebView2. Harus disertakan jika kita menambah
/// argumen sendiri, karena `additional_browser_args` menggantikan bawaan.
const TAURI_DEFAULT_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

/// Folder profil browser sementara. Satu folder untuk kedua webview, supaya
/// WebView2 tidak menjalankan dua set proses browser (hemat RAM).
pub fn profile_dir() -> PathBuf {
    std::env::temp_dir().join("usb-exam-profile")
}

/// Menghapus profil browser lama (cookie, cache). Gagal diabaikan:
/// file bisa masih terkunci proses WebView2 yang belum selesai.
pub fn wipe_profile() {
    let dir = profile_dir();
    if dir.exists() {
        if let Err(e) = std::fs::remove_dir_all(&dir) {
            tracing::warn!(error = %e, "profil browser lama belum bisa dihapus");
        }
    }
}

fn browser_args(opts: &LaunchOptions) -> String {
    match &opts.extra_browser_args {
        Some(extra) if !extra.trim().is_empty() => format!("{TAURI_DEFAULT_ARGS} {}", extra.trim()),
        _ => TAURI_DEFAULT_ARGS.to_owned(),
    }
}

/// Skrip yang disuntikkan ke setiap halaman konten.
fn content_script(right_mouse: bool) -> String {
    let mut s = String::from(
        r#"(function () {
  // FR-BRW-02: semua jendela/tab baru dibuka di jendela yang sama.
  window.open = function (url) {
    if (url) { window.location.href = new URL(url, window.location.href).href; }
    return window;
  };
  function sameWindow(el) {
    if (el && el.target && el.target !== '_self') { el.target = '_self'; }
  }
  document.addEventListener('click', function (e) {
    var a = e.target && e.target.closest ? e.target.closest('a[target]') : null;
    sameWindow(a);
  }, true);
  document.addEventListener('submit', function (e) { sameWindow(e.target); }, true);
"#,
    );
    if !right_mouse {
        s.push_str("  document.addEventListener('contextmenu', function (e) { e.preventDefault(); }, true);\n");
    }
    s.push_str("})();\n");
    s
}

/// Warna latar, sama dengan `--bg` di ui.css.
const BACKGROUND: Color = Color(244, 246, 249, 255);

/// Batas waktu menunggu UI siap sebelum jendela tetap ditampilkan.
const SHOW_FALLBACK: Duration = Duration::from_secs(15);

/// Membuat jendela utama berisi webview UI.
///
/// Jendela dibuat **tersembunyi** dan baru ditampilkan saat UI lokal siap
/// (perintah `ui_ready`). Di laptop lambat (RAM 2 GB + HDD) WebView2 butuh
/// beberapa detik untuk menyala; tanpa ini pengguna melihat kotak putih kosong.
pub fn create_window(app: &AppHandle, opts: &LaunchOptions) -> tauri::Result<Window> {
    let window = WindowBuilder::new(app, WINDOW)
        .title("USB Exam")
        .inner_size(1024.0, 720.0)
        .min_inner_size(800.0, 600.0)
        .fullscreen(!opts.windowed)
        .decorations(opts.windowed)
        .resizable(opts.windowed)
        .background_color(BACKGROUND)
        .visible(false)
        .build()?;

    let size = window
        .inner_size()?
        .to_logical::<f64>(window.scale_factor()?);
    let ui = WebviewBuilder::new(UI, WebviewUrl::App("index.html".into()))
        .data_directory(profile_dir())
        .additional_browser_args(&browser_args(opts))
        .background_color(BACKGROUND)
        .devtools(cfg!(debug_assertions));
    window.add_child(ui, LogicalPosition::new(0.0, 0.0), size)?;

    // Cadangan: jika UI tidak pernah memberi kabar, jendela tetap muncul.
    let fallback = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SHOW_FALLBACK);
        if let Some(w) = fallback.get_window(WINDOW) {
            if !w.is_visible().unwrap_or(true) {
                tracing::warn!(
                    "UI belum siap setelah {SHOW_FALLBACK:?}; jendela tetap ditampilkan"
                );
                let _ = w.show();
            }
        }
    });
    Ok(window)
}

/// Jendela ujian sedang dianggap lepas dari depan (untuk log, supaya tidak
/// menulis baris yang sama setiap 2 detik).
static FOCUS_LOST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Mengambil kembali fokus jika jendela ujian tidak lagi di depan
/// (mis. Alt+Tab lolos). Tidak melakukan apa-apa jika jendela masih di depan,
/// supaya ketikan di halaman ujian tidak terganggu.
///
/// Jangan dipanggil saat kunci sesi sedang dipegang. Tidak memakai
/// `Window::set_focus` (lihat `lockdown::focus`).
pub fn refocus(app: &AppHandle) {
    use std::sync::atomic::Ordering;
    let Some(window) = app.get_window(WINDOW) else {
        return;
    };
    #[cfg(windows)]
    let ours = window.hwnd().map(|h| h.0 as isize).unwrap_or(0);
    #[cfg(not(windows))]
    let ours = 0isize;
    if ours == 0 || lockdown::focus::is_foreground(ours) {
        if FOCUS_LOST.swap(false, Ordering::SeqCst) {
            tracing::info!("jendela ujian kembali di depan");
        }
        return;
    }
    if !FOCUS_LOST.swap(true, Ordering::SeqCst) {
        tracing::info!("jendela ujian tidak di depan; fokus diambil kembali");
    }
    let overlay = {
        let state = app.state::<crate::commands::AppState>();
        let s = state.session.lock().unwrap_or_else(|e| e.into_inner());
        s.needs_overlay()
    };
    let app2 = app.clone();
    // Dijalankan di thread jendela (thread utama).
    let _ = app.run_on_main_thread(move || {
        if !lockdown::focus::bring_to_front(ours) {
            tracing::debug!("Windows menolak membawa jendela ujian ke depan");
            return;
        }
        // Ketikan kembali ke webview yang sedang dipakai.
        let target = if overlay {
            app2.get_webview(UI)
        } else if wifi_panel_open() {
            app2.get_webview(WIFI)
        } else {
            app2.get_webview(CONTENT)
        };
        if let Some(w) = target {
            let _ = w.set_focus();
        }
    });
}

/// Menampilkan jendela setelah UI siap, dengan ukuran webview yang benar.
pub fn show_window(app: &AppHandle, overlay: bool) -> tauri::Result<()> {
    let Some(window) = app.get_window(WINDOW) else {
        return Ok(());
    };
    layout(app, overlay)?;
    if !window.is_visible()? {
        window.show()?;
        window.set_focus()?;
        // Ukuran layar penuh baru pasti setelah jendela tampil.
        layout(app, overlay)?;
    }
    Ok(())
}

/// Membuat webview konten setelah config dibuka.
/// `overlay = true`: halaman dimuat tapi tetap tersembunyi (mis. layar kunci).
pub fn create_content(
    app: &AppHandle,
    active: Arc<ActiveExam>,
    opts: &LaunchOptions,
    overlay: bool,
) -> tauri::Result<()> {
    let window = app.get_window(WINDOW).ok_or(tauri::Error::WindowNotFound)?;
    let settings = &active.exam.settings;
    let start = Url::parse(&settings.start_url).map_err(tauri::Error::InvalidUrl)?;

    let nav_app = app.clone();
    let nav_policy = Arc::clone(&active.policy);
    let allow_downloads = settings.browser.allow_downloads;

    let mut builder = WebviewBuilder::new(CONTENT, WebviewUrl::External(start))
        .data_directory(profile_dir())
        .additional_browser_args(&browser_args(opts))
        .initialization_script(content_script(settings.keys.right_mouse))
        .devtools(settings.browser.allow_developer_console && cfg!(debug_assertions))
        .on_navigation(move |url| {
            match nav_policy.decide(url.as_str()) {
                url_policy::Decision::Allow => true,
                url_policy::Decision::Block(reason) => {
                    // Hanya domain yang dicatat (NFR-PRV-03).
                    tracing::info!(
                        host = url.host_str().unwrap_or("-"),
                        ?reason,
                        "navigasi diblokir"
                    );
                    let _ = nav_app.emit_to(UI, "blocked", reason.message());
                    false
                }
            }
        })
        .on_download(move |_webview, event| {
            if let DownloadEvent::Requested { .. } = event {
                if !allow_downloads {
                    tracing::info!("unduhan diblokir");
                    return false;
                }
            }
            true
        });

    let ua = opts
        .user_agent_override
        .clone()
        .or_else(|| settings.browser.custom_user_agent.clone());
    if let Some(ua) = ua {
        builder = builder.user_agent(&ua);
    }

    let (pos, size) = content_bounds(&window)?;
    let content = window.add_child(builder, pos, size)?;
    #[cfg(windows)]
    certificate::reject_invalid(&content, app.clone());
    #[cfg(not(windows))]
    let _ = content;
    layout(app, overlay)
}

/// Menampilkan pemberitahuan layar penuh di atas halaman ujian.
pub fn show_notice(app: &AppHandle, notice: crate::session::Notice) {
    let app = app.clone();
    // Dijalankan terpisah: fungsi ini dipanggil dari dalam event WebView2,
    // dan mengubah ukuran webview di dalam event-nya sendiri tidak aman.
    tauri::async_runtime::spawn(async move {
        let state = app.state::<crate::commands::AppState>();
        let ui_state = {
            let mut s = state.session.lock().unwrap_or_else(|e| e.into_inner());
            s.notice = Some(notice);
            s.ui_state()
        };
        let _ = layout(&app, true);
        let _ = app.emit_to(UI, "state", ui_state);
    });
}

/// Penolakan sertifikat HTTPS tidak valid (NFR-SEC-05).
///
/// Tanpa ini WebView2 menampilkan halaman error bawaan yang punya tombol
/// "Advanced → Continue to site (unsafe)". Di browser ujian pilihan itu tidak
/// boleh ada, jadi setiap error sertifikat langsung dibatalkan.
#[cfg(windows)]
mod certificate {
    use tauri::{AppHandle, Url, Webview};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_14, COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL,
    };
    use webview2_com::ServerCertificateErrorDetectedEventHandler;
    use windows_core::{Interface, PWSTR};

    use crate::session::Notice;

    pub fn reject_invalid(webview: &Webview, app: AppHandle) {
        let result = webview.with_webview(move |platform| unsafe {
            let core = match platform.controller().CoreWebView2() {
                Ok(c) => c,
                Err(e) => {
                    tracing::error!(error = %e, "CoreWebView2 tidak tersedia");
                    return;
                }
            };
            let Ok(core14) = core.cast::<ICoreWebView2_14>() else {
                // WebView2 Runtime terlalu lama (< 101). Installer memasang versi baru.
                tracing::error!("WebView2 Runtime terlalu lama: penolakan sertifikat tidak aktif");
                return;
            };
            let handler = ServerCertificateErrorDetectedEventHandler::create(Box::new(
                move |_sender, args| {
                    let Some(args) = args else { return Ok(()) };
                    args.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL)?;

                    let mut uri = PWSTR::null();
                    args.RequestUri(&mut uri)?;
                    let uri = webview2_com::take_pwstr(uri);
                    let host = Url::parse(&uri)
                        .ok()
                        .and_then(|u| u.host_str().map(str::to_owned))
                        .unwrap_or_else(|| "situs".into());
                    tracing::warn!(%host, "sertifikat tidak valid: navigasi dibatalkan");
                    super::show_notice(&app, Notice::certificate_error(&host));
                    Ok(())
                },
            ));
            let mut token = 0i64;
            if let Err(e) = core14.add_ServerCertificateErrorDetected(&handler, &mut token) {
                tracing::error!(error = %e, "gagal memasang penolakan sertifikat");
            }
        });
        if let Err(e) = result {
            tracing::error!(error = %e, "gagal mengakses WebView2");
        }
    }
}

fn content_bounds(window: &Window) -> tauri::Result<(LogicalPosition<f64>, LogicalSize<f64>)> {
    let size = window
        .inner_size()?
        .to_logical::<f64>(window.scale_factor()?);
    let panel = if wifi_panel_open() {
        WIFI_PANEL_WIDTH
    } else {
        0.0
    };
    Ok((
        LogicalPosition::new(0.0, TOOLBAR_HEIGHT),
        LogicalSize::new(
            (size.width - panel).max(0.0),
            (size.height - TOOLBAR_HEIGHT).max(0.0),
        ),
    ))
}

fn wifi_bounds(window: &Window) -> tauri::Result<(LogicalPosition<f64>, LogicalSize<f64>)> {
    let size = window
        .inner_size()?
        .to_logical::<f64>(window.scale_factor()?);
    let width = WIFI_PANEL_WIDTH.min(size.width);
    Ok((
        LogicalPosition::new(size.width - width, TOOLBAR_HEIGHT),
        LogicalSize::new(width, (size.height - TOOLBAR_HEIGHT).max(0.0)),
    ))
}

/// Membuka/menutup panel Wi-Fi. Halaman ujian dipersempit, tidak ditutup
/// (seperti ikon Wi-Fi di SEB).
pub fn wifi_panel(
    app: &AppHandle,
    open: bool,
    opts: &LaunchOptions,
    overlay: bool,
) -> tauri::Result<()> {
    if !open {
        return close_wifi_panel(app, overlay);
    }
    WIFI_PANEL_OPEN.store(true, std::sync::atomic::Ordering::SeqCst);
    if app.get_webview(WIFI).is_none() {
        let window = app.get_window(WINDOW).ok_or(tauri::Error::WindowNotFound)?;
        let (pos, size) = wifi_bounds(&window)?;
        let panel = WebviewBuilder::new(WIFI, WebviewUrl::App("wifi.html".into()))
            .data_directory(profile_dir())
            .additional_browser_args(&browser_args(opts))
            .background_color(BACKGROUND)
            .devtools(cfg!(debug_assertions));
        window.add_child(panel, pos, size)?;
    }
    layout(app, overlay)?;
    if let Some(panel) = app.get_webview(WIFI) {
        let _ = panel.set_focus();
    }
    Ok(())
}

/// Menutup panel Wi-Fi (jika terbuka) dan mengembalikan lebar halaman ujian.
/// Tidak membaca sesi, jadi aman dipanggil saat kunci sesi sedang dipegang.
pub fn close_wifi_panel(app: &AppHandle, overlay: bool) -> tauri::Result<()> {
    let was_open = WIFI_PANEL_OPEN.swap(false, std::sync::atomic::Ordering::SeqCst);
    if let Some(panel) = app.get_webview(WIFI) {
        // Disembunyikan dulu supaya langsung hilang; penutupan menyusul.
        let _ = panel.hide();
        panel.close()?;
    }
    if was_open {
        layout(app, overlay)?;
    }
    Ok(())
}

/// Mengatur ukuran kedua webview.
/// `overlay = true`: UI menutupi seluruh jendela (password, pesan).
pub fn layout(app: &AppHandle, overlay: bool) -> tauri::Result<()> {
    let Some(window) = app.get_window(WINDOW) else {
        return Ok(());
    };
    let size = window
        .inner_size()?
        .to_logical::<f64>(window.scale_factor()?);
    let content = app.get_webview(CONTENT);

    if let Some(ui) = app.get_webview(UI) {
        let ui_height = if overlay || content.is_none() {
            size.height
        } else {
            TOOLBAR_HEIGHT
        };
        ui.set_position(LogicalPosition::new(0.0, 0.0))?;
        ui.set_size(LogicalSize::new(size.width, ui_height))?;
    }
    let panel = app.get_webview(WIFI).filter(|_| wifi_panel_open());
    if let Some(panel) = &panel {
        if overlay {
            panel.hide()?;
        } else {
            let (pos, sz) = wifi_bounds(&window)?;
            panel.set_position(pos)?;
            panel.set_size(sz)?;
            panel.show()?;
        }
    }
    if let Some(content) = content {
        if overlay {
            content.hide()?;
        } else {
            let (pos, sz) = content_bounds(&window)?;
            content.set_position(pos)?;
            content.set_size(sz)?;
            content.show()?;
            // Saat panel Wi-Fi terbuka, ketikan (password Wi-Fi) ada di panel.
            if panel.is_none() {
                content.set_focus()?;
            }
        }
    }
    Ok(())
}
