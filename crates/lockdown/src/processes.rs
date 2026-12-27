//! Aplikasi terlarang (FR-LCK-04, FR-LCK-11).
//!
//! Sumber daftar: `prohibitedProcesses` di config **ditambah** daftar bawaan
//! aplikasi remote/layar virtual di bawah. Daftar bawaan selalu berlaku, karena
//! aplikasi ini adalah cara utama joki jarak jauh, dan config lama tidak memuat
//! semuanya (mis. AnyDesk dan UltraViewer).
//!
//! Aplikasi dikenali dari nama file **dan** dari identitas di dalam filenya,
//! supaya mengganti nama `AnyDesk.exe` tidak cukup untuk lolos.

use seb_config::ProhibitedProcess;

/// Aplikasi remote / berbagi layar / layar virtual yang selalu dilarang.
pub const BUILTIN_REMOTE_TOOLS: &[&str] = &[
    "AnyDesk.exe",
    "RustDesk.exe",
    "UltraViewer_Desktop.exe",
    "UltraViewer_Service.exe",
    "TeamViewer.exe",
    "TeamViewer_Service.exe",
    "parsecd.exe",
    "remoting_host.exe",
    "Supremo.exe",
    "SupremoService.exe",
    "ScreenConnect.ClientService.exe",
    "ScreenConnect.WindowsClient.exe",
    "LogMeIn.exe",
    "SRServer.exe",
    "SRManager.exe",
    "tvnserver.exe",
    "winvnc.exe",
    "vncserver.exe",
    "AweSun.exe",
    "ToDesk.exe",
    "rserver3.exe",
    "spacedeskService.exe",
    "spacedeskConsole.exe",
    "AA_v3.exe",
];

/// Nama produk aplikasi remote, dicocokkan dengan awal `ProductName` atau
/// `FileDescription` di dalam file. Menangkap aplikasi yang nama filenya
/// diganti. AnyDesk, misalnya, tidak mengisi `OriginalFilename`.
///
/// Ditulis seperti hasil `words`: huruf kecil, tanda baca menjadi spasi.
const BUILTIN_REMOTE_PRODUCTS: &[(&str, &str)] = &[
    ("anydesk", "AnyDesk"),
    ("rustdesk", "RustDesk"),
    ("ultraviewer", "UltraViewer"),
    ("teamviewer", "TeamViewer"),
    ("parsec", "Parsec"),
    ("chrome remote desktop", "Chrome Remote Desktop"),
    ("supremo", "Supremo"),
    ("screenconnect", "ScreenConnect"),
    ("splashtop streamer", "Splashtop Streamer"),
    ("tightvnc", "TightVNC"),
    ("ultravnc", "UltraVNC"),
    ("tigervnc", "TigerVNC"),
    ("realvnc", "RealVNC"),
    ("vnc server", "VNC Server"),
    ("awesun", "AweSun"),
    ("todesk", "ToDesk"),
    ("radmin server", "Radmin Server"),
    ("spacedesk", "spacedesk"),
    ("ammyy admin", "Ammyy Admin"),
];

/// Identitas yang tertanam di file program. Tidak berubah saat file diganti
/// nama. Kosong jika file tidak memuatnya atau tidak bisa dibaca.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Identity {
    /// `OriginalFilename`
    pub original_name: String,
    /// `ProductName`
    pub product: String,
    /// `FileDescription`
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningProcess {
    pub pid: u32,
    pub name: String,
    pub identity: Identity,
}

/// Satu aplikasi terlarang yang sedang berjalan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Nama seperti di daftar, mis. `AnyDesk.exe`. Jika nama filenya diganti,
    /// nama file itu disertakan: `AnyDesk (nama file: tugas.exe)`.
    pub name: String,
    pub pids: Vec<u32>,
}

fn key(name: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    lower
        .strip_suffix(".exe")
        .map(str::to_owned)
        .unwrap_or(lower)
}

/// Huruf kecil, dengan tanda baca dan simbol (mis. `®`) menjadi satu spasi.
fn words(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

fn remote_product(id: &Identity) -> Option<&'static str> {
    [&id.product, &id.description].into_iter().find_map(|text| {
        let text = words(text);
        BUILTIN_REMOTE_PRODUCTS
            .iter()
            .find(|(marker, _)| {
                text.strip_prefix(marker)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
            })
            .map(|(_, label)| *label)
    })
}

#[derive(Debug, Clone)]
struct Entry {
    /// Nama file, huruf kecil tanpa `.exe`.
    key: String,
    /// `originalName` dari config (bentuk sama dengan `key`), bisa kosong.
    original: String,
    display: String,
}

/// Daftar larangan gabungan (config + bawaan), tanpa duplikat.
#[derive(Debug, Clone)]
pub struct Rules {
    entries: Vec<Entry>,
}

impl Rules {
    pub fn new(from_config: &[ProhibitedProcess]) -> Self {
        let mut entries: Vec<Entry> = Vec::new();
        let config = from_config
            .iter()
            .map(|p| (p.executable.as_str(), p.original_name.as_str()));
        for (name, original) in config.chain(BUILTIN_REMOTE_TOOLS.iter().map(|n| (*n, ""))) {
            let entry = Entry {
                key: key(name),
                original: key(original),
                display: name.trim().to_owned(),
            };
            let duplicate = entries.iter().any(|e| {
                e.key == entry.key && (entry.original.is_empty() || e.original == entry.original)
            });
            if !entry.key.is_empty() && !duplicate {
                entries.push(entry);
            }
        }
        Self { entries }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Nama tampilan jika proses ini terlarang.
    fn matches(&self, p: &RunningProcess) -> Option<String> {
        let file = key(&p.name);
        if let Some(e) = self.entries.iter().find(|e| e.key == file) {
            return Some(e.display.clone());
        }
        // Nama filenya tidak ada di daftar: periksa identitas di dalam file.
        let original = key(&p.identity.original_name);
        let label = self
            .entries
            .iter()
            .find(|e| !original.is_empty() && (e.key == original || e.original == original))
            .map(|e| e.display.as_str())
            .or_else(|| remote_product(&p.identity))?;
        Some(format!("{label} (nama file: {})", p.name))
    }

    pub fn find(&self, running: &[RunningProcess]) -> Vec<Found> {
        let mut found: Vec<Found> = Vec::new();
        for p in running {
            let Some(name) = self.matches(p) else {
                continue;
            };
            match found.iter_mut().find(|f| f.name == name) {
                Some(f) => f.pids.push(p.pid),
                None => found.push(Found {
                    name,
                    pids: vec![p.pid],
                }),
            }
        }
        found.sort_by_key(|f| f.name.to_ascii_lowercase());
        found
    }
}

#[cfg(windows)]
pub use sys::{running, terminate};

#[cfg(not(windows))]
pub fn running() -> Vec<RunningProcess> {
    Vec::new()
}

/// Mencoba menutup proses. Mengembalikan jumlah yang gagal ditutup.
#[cfg(not(windows))]
pub fn terminate(pids: &[u32]) -> usize {
    pids.len()
}

#[cfg(windows)]
mod sys {
    use super::{Identity, RunningProcess};
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::Mutex;
    use windows::core::{w, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    };

    /// Identitas per proses (pid + nama), supaya file di disk hanya dibaca
    /// sekali, bukan setiap 2 detik.
    static CACHE: Mutex<Option<HashMap<(u32, String), Identity>>> = Mutex::new(None);

    /// Lokasi file program. `None` jika Windows menolak (proses sistem).
    fn image_path(pid: u32) -> Option<HSTRING> {
        let mut buf = vec![0u16; 32_768];
        let mut len = buf.len() as u32;
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let r = QueryFullProcessImageNameW(
                h,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(h);
            r.ok()?;
        }
        Some(HSTRING::from_wide(&buf[..len as usize]))
    }

    /// Membaca satu nilai dari data versi. Penunjuk hasil berada di dalam `data`.
    fn query(data: &[u8], path: PCWSTR) -> Option<(*const c_void, usize)> {
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let ok = unsafe { VerQueryValueW(data.as_ptr().cast(), path, &mut ptr, &mut len) };
        (ok.as_bool() && !ptr.is_null() && len > 0).then_some((ptr.cast_const(), len as usize))
    }

    pub(super) fn identity(path: &HSTRING) -> Identity {
        let size = unsafe { GetFileVersionInfoSizeW(path, None) };
        if size == 0 {
            return Identity::default();
        }
        let mut data = vec![0u8; size as usize];
        if unsafe { GetFileVersionInfoW(path, None, size, data.as_mut_ptr().cast()) }.is_err() {
            return Identity::default();
        }
        // Bahasa yang tercatat di file, lalu yang umum sebagai cadangan.
        let mut langs: Vec<(u16, u16)> = Vec::new();
        if let Some((ptr, bytes)) = query(&data, w!(r"\VarFileInfo\Translation")) {
            let ptr = ptr.cast::<[u16; 2]>();
            for i in 0..bytes / 4 {
                let [lang, codepage] = unsafe { ptr.add(i).read_unaligned() };
                langs.push((lang, codepage));
            }
        }
        langs.extend([(0x0409, 0x04B0), (0x0409, 0x04E4), (0x0000, 0x04B0)]);

        let text = |field: &str| {
            langs
                .iter()
                .find_map(|(lang, codepage)| {
                    let path =
                        HSTRING::from(format!(r"\StringFileInfo\{lang:04x}{codepage:04x}\{field}"));
                    let (ptr, chars) = query(&data, PCWSTR(path.as_ptr()))?;
                    let ptr = ptr.cast::<u16>();
                    let raw: Vec<u16> = (0..chars)
                        .map(|i| unsafe { ptr.add(i).read_unaligned() })
                        .take_while(|c| *c != 0)
                        .collect();
                    let s = String::from_utf16_lossy(&raw).trim().to_owned();
                    (!s.is_empty()).then_some(s)
                })
                .unwrap_or_default()
        };
        Identity {
            original_name: text("OriginalFilename"),
            product: text("ProductName"),
            description: text("FileDescription"),
        }
    }

    /// Mengisi identitas semua proses. Proses yang sudah berhenti dibuang dari
    /// simpanan, supaya pid yang dipakai ulang diperiksa lagi.
    fn fill_identities(list: &mut [RunningProcess]) {
        let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let mut old = guard.take().unwrap_or_default();
        let mut fresh = HashMap::with_capacity(list.len());
        for p in list {
            let id = (p.pid, p.name.clone());
            let found = old
                .remove(&id)
                .or_else(|| image_path(p.pid).map(|path| identity(&path)));
            if let Some(found) = found {
                p.identity = found.clone();
                fresh.insert(id, found);
            }
        }
        *guard = Some(fresh);
    }

    pub fn running() -> Vec<RunningProcess> {
        let mut out = Vec::new();
        let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
            tracing::warn!("daftar proses tidak bisa dibaca");
            return out;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = unsafe { Process32FirstW(snap, &mut e) }.is_ok();
        while ok {
            let n = e
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(e.szExeFile.len());
            out.push(RunningProcess {
                pid: e.th32ProcessID,
                name: String::from_utf16_lossy(&e.szExeFile[..n]),
                identity: Identity::default(),
            });
            ok = unsafe { Process32NextW(snap, &mut e) }.is_ok();
        }
        unsafe {
            let _ = CloseHandle(snap);
        }
        fill_identities(&mut out);
        out
    }

    pub fn terminate(pids: &[u32]) -> usize {
        let mut failed = 0;
        for &pid in pids {
            let done = unsafe {
                match OpenProcess(PROCESS_TERMINATE, false, pid) {
                    Ok(h) => {
                        let r = TerminateProcess(h, 1).is_ok();
                        let _ = CloseHandle(h);
                        r
                    }
                    Err(_) => false,
                }
            };
            if !done {
                failed += 1;
            }
        }
        failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, name: &str) -> RunningProcess {
        RunningProcess {
            pid,
            name: name.into(),
            identity: Identity::default(),
        }
    }

    fn with_id(name: &str, original: &str, product: &str, description: &str) -> RunningProcess {
        RunningProcess {
            identity: Identity {
                original_name: original.into(),
                product: product.into(),
                description: description.into(),
            },
            ..p(1, name)
        }
    }

    fn banned(executable: &str, original_name: &str) -> ProhibitedProcess {
        ProhibitedProcess {
            executable: executable.into(),
            original_name: original_name.into(),
            description: String::new(),
        }
    }

    #[test]
    fn finds_renamed_apps() {
        let rules = Rules::new(&[banned("Zoom.exe", "ZoomLauncher.exe")]);
        // Nilai identitas AnyDesk 9.8.6, UltraViewer, dan RustDesk 1.5.5 asli.
        for (process, want) in [
            (
                with_id("tugas.exe", "", "AnyDesk", "AnyDesk"),
                "AnyDesk (nama file: tugas.exe)",
            ),
            (
                with_id("a.exe", "", "UltraViewer      ", "UltraViewer Setup   "),
                "UltraViewer (nama file: a.exe)",
            ),
            (
                with_id(
                    "b.exe",
                    "rustdesk.exe",
                    "RustDesk",
                    "RustDesk Remote Desktop",
                ),
                "RustDesk.exe (nama file: b.exe)",
            ),
            (
                with_id("c.exe", "", "", "Splashtop® Streamer"),
                "Splashtop Streamer (nama file: c.exe)",
            ),
            // Dari config: nama file asli atau `originalName`.
            (
                with_id("d.exe", "ZOOM.EXE", "", ""),
                "Zoom.exe (nama file: d.exe)",
            ),
            (
                with_id("e.exe", "zoomlauncher.exe", "", ""),
                "Zoom.exe (nama file: e.exe)",
            ),
        ] {
            let found = rules.find(std::slice::from_ref(&process));
            assert_eq!(found.len(), 1, "{process:?}");
            assert_eq!(found[0].name, want);
        }
    }

    #[test]
    fn ordinary_apps_are_not_flagged() {
        let rules = Rules::new(&[banned("Zoom.exe", "")]);
        for process in [
            with_id("x.exe", "", "", ""),
            with_id(
                "explorer.exe",
                "EXPLORER.EXE",
                "Microsoft® Windows®",
                "Windows Explorer",
            ),
            with_id(
                "msedgewebview2.exe",
                "msedgewebview2.exe",
                "Microsoft Edge WebView2",
                "",
            ),
            with_id("RvRvpnGui.exe", "", "Radmin VPN", "Radmin VPN"),
            with_id("p.exe", "", "Parsecond", "Alat untuk AnyDesk"),
        ] {
            assert!(
                rules.find(std::slice::from_ref(&process)).is_empty(),
                "{process:?}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn reads_identity_of_running_process() {
        let me = std::process::id();
        assert!(running().iter().any(|p| p.pid == me));
        let kernel = sys::identity(&windows::core::HSTRING::from(
            r"C:\Windows\System32\kernel32.dll",
        ));
        assert!(kernel.original_name.to_lowercase().starts_with("kernel32"));
        assert!(kernel.product.contains("Windows"));
        assert_eq!(
            sys::identity(&windows::core::HSTRING::from(r"C:\tidak\ada.exe")),
            Identity::default()
        );
    }

    #[test]
    fn finds_config_and_builtin_case_insensitive() {
        let rules = Rules::new(&[banned("Zoom.exe", ""), banned("teamviewer.exe", "")]);
        let running = [
            p(1, "explorer.exe"),
            p(2, "zoom.exe"),
            p(3, "ANYDESK.EXE"),
            p(4, "AnyDesk.exe"),
            p(5, "TeamViewer.exe"),
            p(6, "msedgewebview2.exe"),
        ];
        let found = rules.find(&running);
        assert_eq!(
            found,
            vec![
                Found {
                    name: "AnyDesk.exe".into(),
                    pids: vec![3, 4]
                },
                Found {
                    name: "teamviewer.exe".into(),
                    pids: vec![5]
                },
                Found {
                    name: "Zoom.exe".into(),
                    pids: vec![2]
                },
            ]
        );
    }

    #[test]
    fn no_duplicates_and_exe_optional() {
        let rules = Rules::new(&[
            banned("AnyDesk", ""),
            banned("anydesk.exe", ""),
            banned(" ", ""),
        ]);
        assert_eq!(rules.len(), BUILTIN_REMOTE_TOOLS.len());
        assert!(rules.find(&[p(1, "usb-exam.exe")]).is_empty());
    }
}
