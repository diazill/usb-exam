//! Aplikasi terlarang (FR-LCK-04, FR-LCK-11).
//!
//! Sumber daftar: `prohibitedProcesses` di config **ditambah** daftar bawaan
//! aplikasi remote/layar virtual di bawah. Daftar bawaan selalu berlaku, karena
//! aplikasi ini adalah cara utama joki jarak jauh, dan config lama tidak memuat
//! semuanya (mis. AnyDesk dan UltraViewer).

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningProcess {
    pub pid: u32,
    pub name: String,
}

/// Satu aplikasi terlarang yang sedang berjalan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Nama file seperti di daftar, mis. `AnyDesk.exe`.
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

/// Daftar larangan gabungan (config + bawaan), tanpa duplikat.
#[derive(Debug, Clone)]
pub struct Rules {
    entries: Vec<(String, String)>, // (kunci huruf kecil tanpa .exe, nama tampilan)
}

impl Rules {
    pub fn new<'a>(from_config: impl IntoIterator<Item = &'a str>) -> Self {
        let mut entries: Vec<(String, String)> = Vec::new();
        for name in from_config
            .into_iter()
            .chain(BUILTIN_REMOTE_TOOLS.iter().copied())
        {
            let k = key(name);
            if !k.is_empty() && !entries.iter().any(|(e, _)| *e == k) {
                entries.push((k, name.trim().to_owned()));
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

    pub fn find(&self, running: &[RunningProcess]) -> Vec<Found> {
        let mut found: Vec<Found> = Vec::new();
        for p in running {
            let k = key(&p.name);
            let Some((_, display)) = self.entries.iter().find(|(e, _)| *e == k) else {
                continue;
            };
            match found.iter_mut().find(|f| f.name == *display) {
                Some(f) => f.pids.push(p.pid),
                None => found.push(Found {
                    name: display.clone(),
                    pids: vec![p.pid],
                }),
            }
        }
        found.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        });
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
    use super::RunningProcess;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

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
            });
            ok = unsafe { Process32NextW(snap, &mut e) }.is_ok();
        }
        unsafe {
            let _ = CloseHandle(snap);
        }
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
        }
    }

    #[test]
    fn finds_config_and_builtin_case_insensitive() {
        let rules = Rules::new(["Zoom.exe", "teamviewer.exe"]);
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
        let rules = Rules::new(["AnyDesk", "anydesk.exe", " "]);
        assert_eq!(rules.len(), BUILTIN_REMOTE_TOOLS.len());
        assert!(rules.find(&[p(1, "usb-exam.exe")]).is_empty());
    }
}
