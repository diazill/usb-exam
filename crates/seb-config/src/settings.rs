//! Pengaturan SEB yang dipakai USB Exam (PRD Lampiran A).
//!
//! Aturan nilai bawaan: jika sebuah kunci **tidak ada** di config, dipakai nilai
//! yang **paling aman** (mengunci), bukan nilai bawaan SEB. Config yang dibuat
//! dengan SEB Config Tool selalu menuliskan semua kunci, jadi aturan ini hanya
//! berlaku untuk config yang tidak lengkap.

use plist::{Dictionary, Value};

use crate::SebError;

/// Sistem operasi pada entri `prohibitedProcesses` (`os`).
const OS_WINDOWS: i64 = 1;

/// Satu aturan filter alamat (`URLFilterRules`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlFilterRule {
    pub active: bool,
    /// `true` = ekspresi regex, `false` = wildcard SEB.
    pub regex: bool,
    pub expression: String,
    pub action: UrlFilterAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlFilterAction {
    Block,
    Allow,
}

/// Aplikasi Windows yang dilarang berjalan selama ujian.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProhibitedProcess {
    /// Nama file, mis. `AnyDesk.exe`.
    pub executable: String,
    /// Nama asli di metadata file (bisa kosong).
    pub original_name: String,
    pub description: String,
}

/// Tombol yang boleh dipakai. `true` = diizinkan, `false` = diblokir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyPolicy {
    pub alt_tab: bool,
    pub alt_f4: bool,
    pub alt_esc: bool,
    pub ctrl_esc: bool,
    pub esc: bool,
    pub start_menu: bool,
    pub print_screen: bool,
    pub right_mouse: bool,
    /// F1 sampai F12.
    pub function_keys: [bool; 12],
}

/// Menu Ctrl+Alt+Del. `true` = diizinkan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecureAttentionPolicy {
    pub task_manager: bool,
    pub lock_computer: bool,
    pub log_off: bool,
    pub change_password: bool,
    pub switch_user: bool,
    pub shut_down: bool,
}

/// Pengaturan browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserPolicy {
    pub allow_downloads: bool,
    pub allow_print: bool,
    pub allow_developer_console: bool,
    pub enable_zoom_page: bool,
    pub enable_zoom_text: bool,
    pub show_reload_button: bool,
    pub show_back_to_start_button: bool,
    pub show_time: bool,
    pub clear_cookies_on_start: bool,
    pub clear_cookies_on_end: bool,
    pub remove_browser_profile: bool,
    /// User agent khusus Windows (kosong = bawaan WebView2).
    pub custom_user_agent: Option<String>,
}

/// Aturan layar (monitor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayPolicy {
    /// Jumlah layar maksimal (`allowedDisplaysMaxNumber`).
    pub max: u32,
    /// Layar harus layar bawaan laptop (`allowedDisplayBuiltinEnforce`).
    pub builtin_enforce: bool,
    /// Aturan layar bawaan tidak berlaku untuk PC desktop (`allowedDisplayBuiltinExceptDesktop`).
    pub builtin_except_desktop: bool,
    /// Jika layar tidak bisa diperiksa, ujian tetap boleh (`allowedDisplaysIgnoreFailure`).
    pub ignore_failure: bool,
}

/// Semua pengaturan yang dipakai USB Exam.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SebConfig {
    pub start_url: String,

    pub url_filter_enabled: bool,
    pub url_filter_rules: Vec<UrlFilterRule>,

    pub allow_quit: bool,
    /// SHA-256 hex huruf kecil. `None` jika tidak ada password keluar.
    pub hashed_quit_password: Option<String>,
    pub quit_url: Option<String>,
    pub quit_url_confirm: bool,

    pub keys: KeyPolicy,
    pub secure_attention: SecureAttentionPolicy,
    pub browser: BrowserPolicy,

    /// `false` = jendela ujian tidak boleh terekam screenshot/rekam layar.
    pub allow_screen_capture: bool,
    pub monitor_processes: bool,
    /// Hanya entri Windows yang aktif.
    pub prohibited_processes: Vec<ProhibitedProcess>,
    pub displays: DisplayPolicy,
    pub allow_virtual_machine: bool,
    pub private_clipboard: bool,
    pub create_new_desktop: bool,
    /// Tombol Wi-Fi di bilah alat (`allowWlan`).
    pub allow_wlan: bool,

    pub send_browser_exam_key: bool,
}

/// Pembaca kunci plist dengan nilai bawaan.
struct Reader<'a>(&'a Dictionary);

impl<'a> Reader<'a> {
    fn bool_or(&self, key: &str, default: bool) -> bool {
        self.0
            .get(key)
            .and_then(Value::as_boolean)
            .unwrap_or(default)
    }

    fn int_or(&self, key: &str, default: i64) -> i64 {
        match self.0.get(key) {
            Some(Value::Integer(i)) => i.as_signed().unwrap_or(default),
            Some(Value::Real(r)) => *r as i64,
            _ => default,
        }
    }

    fn string(&self, key: &str) -> Option<String> {
        self.0
            .get(key)
            .and_then(Value::as_string)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    }

    fn array(&self, key: &str) -> &'a [Value] {
        self.0
            .get(key)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}

impl SebConfig {
    /// Membaca pengaturan dari XML plist yang sudah dibuka.
    pub fn from_plist_xml(xml: &[u8]) -> Result<(Self, Dictionary), SebError> {
        let value = Value::from_reader_xml(xml).map_err(SebError::InvalidPlist)?;
        let dict = value
            .into_dictionary()
            .ok_or_else(|| SebError::InvalidSetting("akar config bukan dictionary".into()))?;
        let config = Self::from_dictionary(&dict)?;
        Ok((config, dict))
    }

    pub fn from_dictionary(dict: &Dictionary) -> Result<Self, SebError> {
        let r = Reader(dict);

        let start_url = r
            .string("startURL")
            .ok_or_else(|| SebError::InvalidSetting("startURL kosong".into()))?;
        if !start_url.starts_with("https://") {
            return Err(SebError::InvalidSetting(
                "startURL harus memakai https://".into(),
            ));
        }

        let url_filter_rules = r
            .array("URLFilterRules")
            .iter()
            .filter_map(Value::as_dictionary)
            .filter_map(|d| {
                let rr = Reader(d);
                let expression = rr.string("expression")?;
                Some(UrlFilterRule {
                    active: rr.bool_or("active", true),
                    regex: rr.bool_or("regex", false),
                    expression,
                    action: if rr.int_or("action", 0) == 1 {
                        UrlFilterAction::Allow
                    } else {
                        UrlFilterAction::Block
                    },
                })
            })
            .collect();

        let prohibited_processes = r
            .array("prohibitedProcesses")
            .iter()
            .filter_map(Value::as_dictionary)
            .filter_map(|d| {
                let pr = Reader(d);
                if !pr.bool_or("active", true) || pr.int_or("os", OS_WINDOWS) != OS_WINDOWS {
                    return None;
                }
                Some(ProhibitedProcess {
                    executable: pr.string("executable")?,
                    original_name: pr.string("originalName").unwrap_or_default(),
                    description: pr.string("description").unwrap_or_default(),
                })
            })
            .collect();

        let mut function_keys = [false; 12];
        for (i, slot) in function_keys.iter_mut().enumerate() {
            *slot = r.bool_or(&format!("enableF{}", i + 1), false);
        }

        let hashed_quit_password = r
            .string("hashedQuitPassword")
            .map(|s| s.to_ascii_lowercase());
        if let Some(h) = &hashed_quit_password {
            if h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(SebError::InvalidSetting(
                    "hashedQuitPassword bukan SHA-256".into(),
                ));
            }
        }

        Ok(Self {
            start_url,
            url_filter_enabled: r.bool_or("URLFilterEnable", false),
            url_filter_rules,

            allow_quit: r.bool_or("allowQuit", true),
            hashed_quit_password,
            quit_url: r.string("quitURL"),
            quit_url_confirm: r.bool_or("quitURLConfirm", true),

            keys: KeyPolicy {
                alt_tab: r.bool_or("enableAltTab", false),
                alt_f4: r.bool_or("enableAltF4", false),
                alt_esc: r.bool_or("enableAltEsc", false),
                ctrl_esc: r.bool_or("enableCtrlEsc", false),
                esc: r.bool_or("enableEsc", false),
                start_menu: r.bool_or("enableStartMenu", false),
                print_screen: r.bool_or("enablePrintScreen", false),
                right_mouse: r.bool_or("enableRightMouse", false),
                function_keys,
            },
            secure_attention: SecureAttentionPolicy {
                task_manager: r.bool_or("insideSebEnableStartTaskManager", false),
                lock_computer: r.bool_or("insideSebEnableLockThisComputer", false),
                log_off: r.bool_or("insideSebEnableLogOff", false),
                change_password: r.bool_or("insideSebEnableChangeAPassword", false),
                switch_user: r.bool_or("insideSebEnableSwitchUser", false),
                shut_down: r.bool_or("insideSebEnableShutDown", false),
            },
            browser: BrowserPolicy {
                allow_downloads: r.bool_or("allowDownUploads", false)
                    && r.bool_or("allowDownloads", false),
                allow_print: r.bool_or("allowPrint", false),
                allow_developer_console: r.bool_or("allowDeveloperConsole", false),
                enable_zoom_page: r.bool_or("enableZoomPage", true),
                enable_zoom_text: r.bool_or("enableZoomText", true),
                show_reload_button: r.bool_or("showReloadButton", true),
                show_back_to_start_button: r.bool_or("showBackToStartButton", true),
                show_time: r.bool_or("showTime", true),
                clear_cookies_on_start: r.bool_or("examSessionClearCookiesOnStart", true),
                clear_cookies_on_end: r.bool_or("examSessionClearCookiesOnEnd", true),
                remove_browser_profile: r.bool_or("removeBrowserProfile", true),
                custom_user_agent: match r.int_or("browserUserAgentWinDesktopMode", 0) {
                    1 => r.string("browserUserAgentWinDesktopModeCustom"),
                    _ => None,
                },
            },

            allow_screen_capture: r.bool_or("allowScreenCapture", false)
                && r.bool_or("allowWindowCapture", false),
            monitor_processes: r.bool_or("monitorProcesses", true),
            prohibited_processes,
            displays: DisplayPolicy {
                max: r.int_or("allowedDisplaysMaxNumber", 1).clamp(1, 16) as u32,
                builtin_enforce: r.bool_or("allowedDisplayBuiltinEnforce", false),
                builtin_except_desktop: r.bool_or("allowedDisplayBuiltinExceptDesktop", true),
                ignore_failure: r.bool_or("allowedDisplaysIgnoreFailure", false),
            },
            allow_virtual_machine: r.bool_or("allowVirtualMachine", false),
            private_clipboard: r.bool_or("enablePrivateClipboard", true),
            create_new_desktop: r.bool_or("createNewDesktop", false),
            allow_wlan: r.bool_or("allowWlan", false),

            send_browser_exam_key: r.bool_or("sendBrowserExamKey", false),
        })
    }

    /// Mencocokkan password keluar dengan hash di config.
    /// Selalu `true` jika config tidak memasang password keluar.
    pub fn verify_quit_password(&self, password: &str) -> bool {
        match &self.hashed_quit_password {
            None => true,
            Some(expected) => {
                let got = crate::sha256_hex(password.as_bytes());
                constant_time_eq(got.as_bytes(), expected.as_bytes())
            }
        }
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
