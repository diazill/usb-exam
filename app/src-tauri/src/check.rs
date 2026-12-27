//! Layar "Cek laptop": memeriksa apakah laptop siap dipakai ujian.
//!
//! Berjalan otomatis di layar awal (juga tepat setelah install, karena
//! installer membuka aplikasi). Pemeriksaan ini **tidak mengunci** apa pun.
//! Aturan layar memakai aturan paling ketat (1 layar, harus layar laptop),
//! supaya masalah ketahuan sebelum hari ujian.

use lockdown::display::{self, DisplaySnapshot, DisplayVerdict, OutputKind};
use lockdown::environment::{self, Memory};
use lockdown::processes::{self, Found, Rules};
use seb_config::DisplayPolicy;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    /// Bisa ujian, tapi perlu diperhatikan.
    Warn,
    /// Ujian akan dikunci jika tidak dibereskan.
    Fail,
}

/// Pemeriksaan yang juga mengunci ujian, sehingga bisa dilewati admin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    Display,
    Keyboard,
    Capture,
    VirtualMachine,
    RemoteSession,
    Apps,
}

/// Hasil satu kali cek laptop.
#[derive(Debug, Clone)]
pub struct Report {
    pub items: Vec<CheckItem>,
    pub display: DisplayVerdict,
    /// Nama file aplikasi terlarang yang berjalan (huruf kecil).
    pub apps: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckItem {
    pub name: &'static str,
    pub status: Status,
    pub detail: String,
    /// `None`: tidak bisa dilewati admin. Hanya peringatan jika `Warn`,
    /// harus dibereskan jika `Fail` (mis. jam laptop, lihat `Session::unlock`).
    pub rule: Option<Rule>,
    /// Dilewati atas izin admin.
    pub bypassed: bool,
}

impl CheckItem {
    fn rule(mut self, rule: Rule) -> Self {
        self.rule = Some(rule);
        self
    }
}

fn item(name: &'static str, status: Status, detail: impl Into<String>) -> CheckItem {
    CheckItem {
        name,
        status,
        detail: detail.into(),
        rule: None,
        bypassed: false,
    }
}

const STRICT: DisplayPolicy = DisplayPolicy {
    max: 1,
    builtin_enforce: true,
    builtin_except_desktop: true,
    ignore_failure: false,
};

pub fn display_item(s: &DisplaySnapshot) -> CheckItem {
    const NAME: &str = "Layar";
    match display::classify(s, &STRICT) {
        DisplayVerdict::Ok => {
            let what = if s.desktop_pc == Some(true) {
                "PC desktop, 1 layar."
            } else {
                "1 layar laptop."
            };
            item(NAME, Status::Ok, what)
        }
        DisplayVerdict::TooMany { count, .. } => item(
            NAME,
            Status::Fail,
            format!("Terdeteksi {count} layar. Cabut kabel HDMI/monitor/proyektor sebelum ujian."),
        ),
        DisplayVerdict::ExternalOnly => item(
            NAME,
            Status::Fail,
            "Hanya monitor luar yang menyala. Ujian harus memakai layar laptop.",
        ),
        DisplayVerdict::Uncertain => {
            let unknown = s
                .outputs
                .as_deref()
                .is_some_and(|o| o.contains(&OutputKind::Unknown));
            let why = if unknown {
                "Jenis layar tidak dilaporkan driver grafis."
            } else {
                "Layar tidak bisa diperiksa."
            };
            item(
                NAME,
                Status::Warn,
                format!("{why} Saat ujian, laptop perlu dibawa ke BAASI. Sebaiknya pasang/perbarui driver grafis."),
            )
        }
    }
}

pub fn memory_item(m: Option<Memory>) -> CheckItem {
    const NAME: &str = "RAM";
    let Some(m) = m else {
        return item(NAME, Status::Warn, "Tidak terbaca.");
    };
    let total_gb = (m.total_mb as f64 / 1024.0 * 10.0).round() / 10.0;
    let text = format!("Total {total_gb} GB, kosong {} MB.", m.free_mb);
    if m.free_mb < 400 {
        item(
            NAME,
            Status::Warn,
            format!("{text} Tutup aplikasi lain supaya ujian tidak lambat."),
        )
    } else {
        item(NAME, Status::Ok, text)
    }
}

fn remote_apps_item(found: &[Found]) -> CheckItem {
    const NAME: &str = "Aplikasi remote";
    if found.is_empty() {
        item(NAME, Status::Ok, "Tidak ada AnyDesk, TeamViewer, dsb.")
    } else {
        let names: Vec<String> = found.iter().map(|f| f.name.clone()).collect();
        item(
            NAME,
            Status::Warn,
            format!(
                "Sedang berjalan: {}. Saat ujian aplikasi ini harus ditutup.",
                names.join(", ")
            ),
        )
    }
}

fn wifi_item() -> CheckItem {
    const NAME: &str = "Wi-Fi";
    match lockdown::wifi::networks(false) {
        Ok(list) => match list.iter().find(|n| n.connected) {
            Some(n) => item(NAME, Status::Ok, format!("Tersambung ke {}.", n.ssid)),
            None => item(
                NAME,
                Status::Warn,
                "Adaptor Wi-Fi ada, tapi belum tersambung.",
            ),
        },
        Err(e) => item(NAME, Status::Warn, format!("Tidak tersedia ({e}).")),
    }
}

/// Semua pemeriksaan. `capture`: hasil memasang anti tangkap layar ke jendela.
/// Lambat (beberapa ratus milidetik): jalankan di luar thread utama.
pub fn run(capture: Result<(), String>, webview: Result<String, String>) -> Report {
    let mut items = Vec::new();

    items.push(match webview {
        Ok(v) => item("WebView2", Status::Ok, format!("Versi {v}.")),
        Err(e) => item("WebView2", Status::Fail, format!("Tidak terbaca ({e}).")),
    });

    let snapshot = display::probe();
    items.push(display_item(&snapshot).rule(Rule::Display));

    // Hook dipasang tanpa memblokir apa pun; Windows butuh sesaat.
    lockdown::keyboard::install();
    let keyboard = if lockdown::keyboard::wait_hooked() {
        item(
            "Kunci keyboard",
            Status::Ok,
            "Siap. Tekan \"Tes keyboard\" untuk mencoba Alt+Tab dan tombol Windows.",
        )
    } else {
        item(
            "Kunci keyboard",
            Status::Fail,
            "Tidak bisa dipasang. Antivirus mungkin memblokir USB Exam.",
        )
    };
    items.push(keyboard.rule(Rule::Keyboard));

    let capture = match capture {
        Ok(()) => item(
            "Anti tangkap layar",
            Status::Ok,
            "Screenshot dan rekam layar akan hitam.",
        ),
        Err(e) => item(
            "Anti tangkap layar",
            Status::Fail,
            format!("Tidak bisa dipasang ({e})."),
        ),
    };
    items.push(capture.rule(Rule::Capture));

    let vm = match environment::virtual_machine() {
        Some(name) => item(
            "Mesin virtual",
            Status::Fail,
            format!("Berjalan di {name}. Ujian harus langsung di laptop."),
        ),
        None => item("Mesin virtual", Status::Ok, "Tidak terdeteksi."),
    };
    items.push(vm.rule(Rule::VirtualMachine));

    let remote = if environment::remote_session() {
        item(
            "Remote Desktop",
            Status::Fail,
            "Laptop sedang dikendalikan dari jauh.",
        )
    } else {
        item("Remote Desktop", Status::Ok, "Tidak terdeteksi.")
    };
    items.push(remote.rule(Rule::RemoteSession));

    let running = processes::running();
    let found = Rules::new(&[]).find(&running);
    let apps = running
        .iter()
        .filter(|p| found.iter().any(|f| f.pids.contains(&p.pid)))
        .map(|p| p.name.to_lowercase())
        .collect();
    items.push(remote_apps_item(&found).rule(Rule::Apps));
    items.push(memory_item(environment::memory()));
    items.push(wifi_item());

    items.push(match crate::clock::warning() {
        Some(w) => item("Jam laptop", Status::Fail, w),
        None => item("Jam laptop", Status::Ok, "Sesuai."),
    });
    Report {
        items,
        display: display::classify(&snapshot, &STRICT),
        apps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(outputs: &[OutputKind], desktop: bool) -> DisplaySnapshot {
        DisplaySnapshot {
            outputs: Some(outputs.to_vec()),
            monitors: Some(outputs.len() as u32),
            desktop_pc: Some(desktop),
        }
    }

    #[test]
    fn display_statuses() {
        use OutputKind::*;
        assert_eq!(display_item(&snap(&[Internal], false)).status, Status::Ok);
        assert_eq!(display_item(&snap(&[External], true)).status, Status::Ok);
        assert_eq!(
            display_item(&snap(&[Internal, External], false)).status,
            Status::Fail
        );
        assert_eq!(display_item(&snap(&[External], false)).status, Status::Fail);
        assert_eq!(display_item(&snap(&[Unknown], false)).status, Status::Warn);
        assert_eq!(
            display_item(&DisplaySnapshot::default()).status,
            Status::Warn
        );
    }

    #[test]
    fn memory_statuses() {
        let low = Memory {
            total_mb: 2048,
            free_mb: 250,
        };
        let ok = Memory {
            total_mb: 4096,
            free_mb: 1500,
        };
        assert_eq!(memory_item(Some(low)).status, Status::Warn);
        assert_eq!(memory_item(Some(ok)).status, Status::Ok);
        assert!(memory_item(Some(ok)).detail.contains("4 GB"));
        assert_eq!(memory_item(None).status, Status::Warn);
    }
}
