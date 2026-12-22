//! Jendela ujian dan dua webview-nya (ARSITEKTUR bagian 5).
//!
//! - `ui`      : UI lokal (password, bilah alat, pesan). Punya izin IPC.
//! - `content` : siakad / Google / spada. TIDAK punya izin IPC.
//!
//! Saat butuh layar penuh (password, pesan), webview `ui` diperbesar menutupi
//! jendela dan webview `content` disembunyikan.

use std::path::PathBuf;
use std::sync::Arc;

use tauri::webview::{DownloadEvent, WebviewBuilder};
use tauri::window::WindowBuilder;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Url, WebviewUrl, Window};

use crate::session::ActiveExam;

pub const WINDOW: &str = "main";
pub const UI: &str = "ui";
pub const CONTENT: &str = "content";

/// Tinggi bilah alat (logical pixel).
const TOOLBAR_HEIGHT: f64 = 44.0;

/// Opsi peluncuran untuk pengujian Tahap 1 (lihat docs/TAHAP-1.md).
#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    /// `--windowed`: jendela biasa, untuk pengembangan.
    pub windowed: bool,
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

/// Membuat jendela utama berisi webview UI.
pub fn create_window(app: &AppHandle, opts: &LaunchOptions) -> tauri::Result<Window> {
    let window = WindowBuilder::new(app, WINDOW)
        .title("USB Exam")
        .inner_size(1024.0, 720.0)
        .min_inner_size(800.0, 600.0)
        .fullscreen(!opts.windowed)
        .decorations(opts.windowed)
        .resizable(opts.windowed)
        .build()?;

    let size = window
        .inner_size()?
        .to_logical::<f64>(window.scale_factor()?);
    let ui = WebviewBuilder::new(UI, WebviewUrl::App("index.html".into()))
        .data_directory(profile_dir())
        .additional_browser_args(&browser_args(opts))
        .devtools(cfg!(debug_assertions));
    window.add_child(ui, LogicalPosition::new(0.0, 0.0), size)?;
    Ok(window)
}

/// Membuat webview konten setelah config dibuka.
pub fn create_content(
    app: &AppHandle,
    active: Arc<ActiveExam>,
    opts: &LaunchOptions,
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
    window.add_child(builder, pos, size)?;
    layout(app, false)
}

fn content_bounds(window: &Window) -> tauri::Result<(LogicalPosition<f64>, LogicalSize<f64>)> {
    let size = window
        .inner_size()?
        .to_logical::<f64>(window.scale_factor()?);
    Ok((
        LogicalPosition::new(0.0, TOOLBAR_HEIGHT),
        LogicalSize::new(size.width, (size.height - TOOLBAR_HEIGHT).max(0.0)),
    ))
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
    if let Some(content) = content {
        if overlay {
            content.hide()?;
        } else {
            let (pos, sz) = content_bounds(&window)?;
            content.set_position(pos)?;
            content.set_size(sz)?;
            content.show()?;
            content.set_focus()?;
        }
    }
    Ok(())
}
