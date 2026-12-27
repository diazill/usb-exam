// Tanpa jendela konsol di build rilis Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod admin;
mod baasi;
mod browser;
mod check;
mod clock;
mod commands;
mod guard;
mod session;
mod unfinished;
mod update;

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{Manager, RunEvent, WindowEvent};

use browser::LaunchOptions;
use commands::AppState;
use session::{Phase, Session};

/// Opsi pengembangan (`--windowed`, `USB_EXAM_WEBVIEW_ARGS`) hanya berlaku di
/// build debug. Di build rilis opsi ini bisa dipakai untuk melewati pengunci.
const DEV: bool = cfg!(debug_assertions);

/// Argumen baris perintah.
/// - `<file.seb>`   : dikirim Windows saat file .seb diklik (asosiasi file)
/// - `--windowed`   : jendela biasa, untuk pengembangan (hanya build debug)
/// - `--demo-baasi` : layar "Bawa laptop ke BAASI" dipaksa muncul (latihan;
///   bisa juga dipilih di layar awal)
struct Args {
    config: Option<PathBuf>,
    windowed: bool,
    demo_baasi: bool,
}

fn parse_args(args: impl IntoIterator<Item = OsString>, dev: bool) -> Args {
    let mut config = None;
    let mut windowed = false;
    let mut demo_baasi = false;
    for a in args {
        match a.to_str() {
            Some("--windowed") if dev => windowed = true,
            Some("--demo-baasi") => demo_baasi = true,
            Some(s) if s.starts_with("--") => tracing::warn!(arg = s, "argumen tidak dikenal"),
            _ if config.is_none() => config = Some(PathBuf::from(a)),
            _ => {}
        }
    }
    Args {
        config,
        windowed,
        demo_baasi,
    }
}

/// WebView2 membaca sendiri variabel `WEBVIEW2_*` (mis. argumen browser tambahan
/// yang membuka akses debug). Dihapus sebelum webview dibuat.
fn is_webview2_var(name: &OsString) -> bool {
    name.to_string_lossy()
        .to_ascii_uppercase()
        .starts_with("WEBVIEW2_")
}

fn clear_webview2_env() {
    let names: Vec<OsString> = std::env::vars_os()
        .map(|(name, _)| name)
        .filter(is_webview2_var)
        .collect();
    for name in names {
        tracing::warn!(?name, "variabel WebView2 diabaikan");
        std::env::remove_var(name);
    }
}

/// Folder data: `%LOCALAPPDATA%\USB Exam` (folder sementara jika tidak ada).
fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("USB Exam")
}

/// Log ditulis ke file, karena build rilis tidak punya jendela konsol.
/// Satu file per jalan; file jalan sebelumnya disimpan sebagai `.old`.
/// Isi log tidak memuat password (lihat NFR-PRV-03).
fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_env("USB_EXAM_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false);

    let dir = data_dir().join("log");
    let file = std::fs::create_dir_all(&dir).ok().and_then(|()| {
        let path = dir.join("usb-exam.log");
        let _ = std::fs::rename(&path, dir.join("usb-exam.old.log"));
        std::fs::File::create(path).ok()
    });
    match file {
        Some(f) => builder.with_ansi(false).with_writer(Mutex::new(f)).init(),
        None => builder.init(),
    }
}

fn main() {
    init_logging();
    if !DEV {
        clear_webview2_env();
    }
    let args = parse_args(std::env::args_os().skip(1), DEV);
    let options = LaunchOptions {
        windowed: args.windowed,
        demo_baasi: args.demo_baasi,
        extra_browser_args: std::env::var("USB_EXAM_WEBVIEW_ARGS").ok().filter(|_| DEV),
        user_agent_override: std::env::var("USB_EXAM_USER_AGENT")
            .ok()
            .filter(|s| !s.trim().is_empty()),
    };
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        windowed = options.windowed,
        "USB Exam mulai"
    );

    // Profil browser TIDAK dihapus di sini: jika USB Exam sudah berjalan,
    // instance kedua ini akan dihentikan plugin single-instance, dan menghapus
    // profil sekarang akan merusak sesi ujian yang sedang berjalan.
    let session = Session::from_path(args.config);
    let start_phase = session.phase;

    let app = tauri::Builder::default()
        // Wajib untuk FR-LCK-01: bawaannya Tauri mendaftarkan raw input keyboard,
        // dan Windows lalu tidak memanggil hook keyboard milik proses ini selama
        // jendelanya sendiri aktif (Alt+Tab dan tombol Windows lolos).
        .device_event_filter(tauri::DeviceEventFilter::Always)
        // FR-CFG-05: hanya satu USB Exam berjalan. Instance kedua cukup
        // memunculkan jendela yang sudah ada.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            tracing::info!("USB Exam sudah berjalan; instance kedua diabaikan");
            if let Some(w) = app.get_window(browser::WINDOW) {
                let _ = w.set_focus();
            }
            // File .seb diklik saat USB Exam terbuka di layar awal: buka file itu.
            // Selama ujian berjalan, permintaan ini ditolak oleh `load_config`.
            let path = argv
                .iter()
                .skip(1)
                .find(|a| !a.starts_with("--"))
                .map(PathBuf::from);
            if let Some(path) = path {
                let state = app.state::<AppState>();
                if let Err(e) = commands::load_config(app, &state, path) {
                    tracing::info!(alasan = %e, "file config dari instance kedua tidak dibuka");
                }
            }
        }))
        // Dialog pilih file dipanggil dari Rust saja; webview tidak diberi izinnya.
        .plugin(tauri_plugin_dialog::init())
        // Pembaruan juga hanya dari Rust (lihat `update.rs`).
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState {
            session: Mutex::new(session),
            options: options.clone(),
            checker: std::sync::OnceLock::new(),
            updating: std::sync::atomic::AtomicBool::new(false),
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::ui_ready,
            commands::dismiss_notice,
            commands::submit_entry_password,
            commands::request_quit,
            commands::cancel_quit,
            commands::submit_quit_password,
            commands::browser_action,
            commands::submit_baasi_password,
            commands::submit_unfinished_password,
            commands::close_prohibited,
            commands::use_laptop_screen,
            commands::wifi_panel,
            commands::wifi_list,
            commands::wifi_connect,
            commands::pick_config,
            commands::back_to_start,
            commands::set_demo_baasi,
            commands::check_laptop,
            commands::keyboard_test,
            commands::keyboard_blocked,
            commands::check_update,
            commands::admin_login,
            commands::admin_set_bypass,
            commands::admin_close,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            // Di sini dipastikan hanya instance pertama yang berjalan.
            browser::wipe_profile();
            let window = browser::create_window(&handle, &options)?;

            // Config tanpa password: langsung buat webview konten.
            if start_phase == Phase::Exam {
                let state = handle.state::<AppState>();
                let active = state
                    .session
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .active
                    .clone();
                if let Some(active) = active {
                    // Gagal di sini sudah ditampilkan sebagai fase Error.
                    let _ = commands::start_exam(&handle, &state, active);
                }
            }

            let resize_handle = handle.clone();
            window.on_window_event(move |event| {
                // FR-LCK-02: jika jendela kehilangan fokus (mis. Alt+Tab lolos),
                // fokus langsung diambil kembali, tidak menunggu pemantau 2 detik.
                // Handler ini berjalan di thread utama: kunci sesi tidak diambil
                // di sini (bisa macet jika thread lain memegangnya sambil
                // menunggu thread utama). Pekerjaan dipindah ke thread lain.
                if let WindowEvent::Focused(false) = event {
                    if guard::holds_focus() {
                        let app = resize_handle.clone();
                        std::thread::spawn(move || {
                            // Fokus bisa hanya berpindah ke webview di jendela ini;
                            // `refocus` memeriksa jendela mana yang benar-benar di depan.
                            std::thread::sleep(std::time::Duration::from_millis(150));
                            let phase = {
                                let state = app.state::<AppState>();
                                let s = state.session.lock().unwrap_or_else(|e| e.into_inner());
                                s.phase
                            };
                            if phase != Phase::Finished {
                                browser::refocus(&app);
                            }
                        });
                    }
                }
                if let WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } = event {
                    let app = resize_handle.clone();
                    std::thread::spawn(move || {
                        let overlay = {
                            let state = app.state::<AppState>();
                            let s = state.session.lock().unwrap_or_else(|e| e.into_inner());
                            s.needs_overlay()
                        };
                        let _ = browser::layout(&app, overlay);
                    });
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("gagal menyiapkan aplikasi");

    app.run(|app, event| match event {
        // Jendela tidak boleh ditutup dengan tombol X / Alt+F4 selama ujian.
        RunEvent::WindowEvent {
            event: WindowEvent::CloseRequested { api, .. },
            ..
        } => {
            let state = app.state::<AppState>();
            let phase = state
                .session
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .phase;
            if matches!(phase, Phase::Exam | Phase::QuitPassword) {
                tracing::info!("upaya menutup jendela diabaikan");
                api.prevent_close();
            }
        }
        RunEvent::Exit => {
            guard::release();
            browser::wipe_profile();
            tracing::info!("USB Exam selesai");
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str], dev: bool) -> Args {
        parse_args(args.iter().map(OsString::from), dev)
    }

    #[test]
    fn windowed_only_in_dev() {
        assert!(parse(&["ujian.seb", "--windowed"], true).windowed);
        let release = parse(&["--windowed", "ujian.seb"], false);
        assert!(!release.windowed);
        assert_eq!(release.config, Some(PathBuf::from("ujian.seb")));
    }

    #[test]
    fn recognizes_webview2_vars() {
        assert!(is_webview2_var(
            &"WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS".into()
        ));
        assert!(is_webview2_var(&"webview2_user_data_folder".into()));
        assert!(!is_webview2_var(&"PATH".into()));
    }
}
