//! Panel admin di layar awal: melewati cek laptop yang tidak lolos.
//!
//! Untuk laptop yang tidak lolos cek, tapi staf memutuskan boleh ikut ujian.
//! - Hanya bisa dibuka sebelum ujian, dengan password admin. Aplikasi hanya
//!   menyimpan hash-nya (cara yang sama dengan sandi BAASI, lihat `baasi.rs`).
//! - Izin hanya berlaku untuk keadaan yang dilihat admin saat itu: aplikasi lain
//!   atau layar tambahan yang muncul kemudian tetap dikunci.
//! - Izin hilang saat aplikasi ditutup, dan setiap pemakaian dicatat di log.

use std::sync::Arc;
use std::time::{Duration, Instant};

use lockdown::display::DisplayVerdict;

use crate::check::{CheckItem, Report, Rule, Status};

const SALT_HEX: &str = "746718ecde365e0281b7fc8ffc8f49a7";
const HASH_HEX: &str = "1a5a2f8fef237c50555a34c352389f26b3c102ca58884c577a95e07de8d1fd0f";

const MAX_WRONG: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(60);

/// Mencocokkan password admin. Sengaja lambat (lihat `baasi::verify`).
pub fn verify(password: &str) -> bool {
    !password.is_empty() && crate::baasi::matches(password, SALT_HEX, HASH_HEX)
}

/// Pemeriksaan yang dilewati atas izin admin.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bypass {
    pub keyboard: bool,
    pub capture: bool,
    pub virtual_machine: bool,
    pub remote_session: bool,
    display: Option<DisplayVerdict>,
    /// Nama file aplikasi (huruf kecil).
    apps: Vec<String>,
}

impl Bypass {
    /// Izin untuk `rules`, sebatas masalah yang ada di `report`.
    pub fn new(rules: &[Rule], report: &Report) -> Self {
        let failing = |rule: Rule| {
            rules.contains(&rule)
                && report
                    .items
                    .iter()
                    .any(|i| i.rule == Some(rule) && i.status != Status::Ok)
        };
        Self {
            keyboard: failing(Rule::Keyboard),
            capture: failing(Rule::Capture),
            virtual_machine: failing(Rule::VirtualMachine),
            remote_session: failing(Rule::RemoteSession),
            display: failing(Rule::Display).then_some(report.display),
            apps: if failing(Rule::Apps) {
                report.apps.clone()
            } else {
                Vec::new()
            },
        }
    }

    pub fn allows_display(&self, now: DisplayVerdict) -> bool {
        match (self.display, now) {
            (
                Some(DisplayVerdict::TooMany { count: seen, .. }),
                DisplayVerdict::TooMany { count, .. },
            ) => count <= seen,
            (Some(seen), now) => seen == now,
            (None, _) => false,
        }
    }

    pub fn allows_app(&self, file: &str) -> bool {
        self.apps.contains(&file.to_lowercase())
    }

    fn covers(&self, rule: Rule, report: &Report) -> bool {
        match rule {
            Rule::Keyboard => self.keyboard,
            Rule::Capture => self.capture,
            Rule::VirtualMachine => self.virtual_machine,
            Rule::RemoteSession => self.remote_session,
            Rule::Display => self.allows_display(report.display),
            Rule::Apps => !report.apps.is_empty() && report.apps.iter().all(|a| self.allows_app(a)),
        }
    }

    /// Hasil cek untuk UI, dengan tanda "dilewati admin".
    pub fn mark(&self, report: &Report) -> Vec<CheckItem> {
        let mut items = report.items.clone();
        for i in &mut items {
            i.bypassed =
                i.status != Status::Ok && i.rule.is_some_and(|rule| self.covers(rule, report));
        }
        items
    }
}

/// Keadaan panel admin selama aplikasi terbuka.
#[derive(Default)]
pub struct AdminState {
    /// Password admin sudah benar dan panel sedang terbuka.
    pub open: bool,
    pub bypass: Bypass,
    /// Hasil cek laptop terakhir.
    pub report: Option<Arc<Report>>,
    pub wrong: u32,
    pub locked_until: Option<Instant>,
}

impl AdminState {
    pub fn login_allowed(&self) -> Result<(), String> {
        match self.locked_until {
            Some(until) if Instant::now() < until => Err(format!(
                "Terlalu sering salah. Coba lagi dalam {} detik.",
                (until - Instant::now()).as_secs() + 1
            )),
            _ => Ok(()),
        }
    }

    pub fn login_result(&mut self, ok: bool) -> Result<(), String> {
        if ok {
            tracing::warn!("panel admin dibuka");
            self.open = true;
            self.wrong = 0;
            self.locked_until = None;
            return Ok(());
        }
        self.wrong += 1;
        tracing::info!(salah = self.wrong, "password admin salah");
        if self.wrong >= MAX_WRONG {
            self.wrong = 0;
            self.locked_until = Some(Instant::now() + LOCKOUT);
            return Err("Password salah 5 kali. Tunggu 1 menit sebelum mencoba lagi.".into());
        }
        Err("Password admin salah.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: DisplayVerdict = DisplayVerdict::TooMany { count: 2, max: 1 };

    fn report(display: DisplayVerdict, apps: &[&str]) -> Report {
        let item = |rule, bad: bool| CheckItem {
            name: "x",
            status: if bad { Status::Fail } else { Status::Ok },
            detail: String::new(),
            rule: Some(rule),
            bypassed: false,
        };
        Report {
            items: vec![
                item(Rule::Display, display != DisplayVerdict::Ok),
                item(Rule::VirtualMachine, false),
                item(Rule::RemoteSession, true),
                item(Rule::Apps, !apps.is_empty()),
            ],
            display,
            apps: apps.iter().map(|a| a.to_string()).collect(),
        }
    }

    #[test]
    fn nothing_is_allowed_by_default() {
        let b = Bypass::default();
        assert!(!b.virtual_machine && !b.remote_session);
        assert!(!b.allows_app("anydesk.exe"));
        assert!(!b.allows_display(TWO));
        assert!(b.mark(&report(TWO, &["a.exe"])).iter().all(|i| !i.bypassed));
    }

    #[test]
    fn only_what_the_admin_saw_is_allowed() {
        let r = report(TWO, &["anydesk.exe"]);
        let b = Bypass::new(&[Rule::Display, Rule::Apps, Rule::VirtualMachine], &r);
        assert!(b.allows_app("AnyDesk.exe"));
        assert!(!b.allows_app("TeamViewer.exe"));
        assert!(b.allows_display(TWO));
        assert!(!b.allows_display(DisplayVerdict::TooMany { count: 3, max: 1 }));
        assert!(!b.allows_display(DisplayVerdict::ExternalOnly));
        assert!(!b.virtual_machine, "cek yang lolos tidak perlu izin");
        assert!(!b.remote_session, "tidak dipilih admin");
        // Aplikasi baru muncul: tanda "dilewati" hilang.
        let later = b.mark(&report(TWO, &["anydesk.exe", "teamviewer.exe"]));
        assert!(later[0].bypassed && !later[3].bypassed);
    }

    #[test]
    fn keyboard_and_capture_are_allowed_separately() {
        let item = |rule| CheckItem {
            name: "x",
            status: Status::Fail,
            detail: String::new(),
            rule,
            bypassed: false,
        };
        let r = Report {
            // Terakhir: cek tanpa aturan (jam laptop), tidak pernah bisa dilewati.
            items: vec![
                item(Some(Rule::Keyboard)),
                item(Some(Rule::Capture)),
                item(None),
            ],
            display: DisplayVerdict::Ok,
            apps: Vec::new(),
        };
        let marks = |rules: &[Rule]| -> Vec<bool> {
            let items = Bypass::new(rules, &r).mark(&r);
            items.iter().map(|i| i.bypassed).collect()
        };
        assert_eq!(marks(&[Rule::Keyboard]), [true, false, false]);
        assert_eq!(marks(&[Rule::Capture]), [false, true, false]);
        assert_eq!(marks(&[]), [false, false, false]);
    }

    #[test]
    fn locks_after_five_wrong_passwords() {
        let mut a = AdminState::default();
        for _ in 0..MAX_WRONG {
            assert!(a.login_allowed().is_ok());
            assert!(a.login_result(false).is_err());
        }
        assert!(a.login_allowed().is_err());
        assert!(!a.open);
    }

    #[test]
    fn hash_is_well_formed() {
        assert_eq!(hex::decode(SALT_HEX).unwrap().len(), 16);
        assert_eq!(hex::decode(HASH_HEX).unwrap().len(), 32);
        assert!(!verify(""));
    }
}
