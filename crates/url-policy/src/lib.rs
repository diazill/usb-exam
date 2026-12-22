//! Memutuskan alamat mana yang boleh dibuka browser ujian.
//!
//! Aturan:
//! 1. Hanya `https:` (dan `about:blank`). Skema lain selalu diblokir.
//! 2. Jika filter di config **mati**: semua alamat HTTPS diizinkan (sama dengan SEB).
//! 3. Jika filter **aktif**: aturan *blokir* dicek dulu dan selalu menang;
//!    lalu aturan *izinkan*; selain itu diblokir.
//!
//! Format ekspresi wildcard (mengikuti SEB, disederhanakan):
//! `[skema://]host[:port][/path][?query]`
//! - `contoh.ac.id` cocok dengan `contoh.ac.id` **dan semua subdomainnya**.
//! - `.contoh.ac.id` (diawali titik) cocok **hanya** dengan `contoh.ac.id`.
//! - `*` cocok dengan teks apa pun, mis. `*.contoh.ac.id` atau `contoh.ac.id/kuis/*`.
//! - Path yang tidak ditulis berarti semua path.
//!
//! Ekspresi regex dicocokkan dengan alamat lengkap.

use regex::Regex;
use seb_config::{SebConfig, UrlFilterAction};
use url::Url;

/// Hasil keputusan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Block(BlockReason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockReason {
    /// Alamat tidak bisa dibaca.
    InvalidUrl,
    /// Skema selain https (http, file, javascript, data, ...).
    InsecureScheme(String),
    /// Cocok dengan aturan blokir.
    BlockedByRule,
    /// Filter aktif dan tidak ada aturan izin yang cocok.
    NotAllowed,
}

impl BlockReason {
    /// Pesan untuk pengguna (Bahasa Indonesia).
    pub fn message(&self) -> &'static str {
        match self {
            Self::InvalidUrl => "Alamat tidak valid.",
            Self::InsecureScheme(_) => "Hanya alamat aman (https) yang boleh dibuka.",
            Self::BlockedByRule | Self::NotAllowed => "Alamat ini tidak diizinkan selama ujian.",
        }
    }
}

#[derive(Debug)]
enum Matcher {
    Regex(Regex),
    Wildcard(WildcardRule),
}

#[derive(Debug)]
struct WildcardRule {
    scheme: Option<String>,
    host: HostPattern,
    port: Option<u16>,
    path: Option<Regex>,
    query: Option<Regex>,
}

#[derive(Debug)]
enum HostPattern {
    /// Host persis (ekspresi diawali titik).
    Exact(String),
    /// Host atau subdomainnya.
    WithSubdomains(String),
    /// Mengandung `*`.
    Glob(Regex),
}

#[derive(Debug)]
struct Rule {
    action: UrlFilterAction,
    matcher: Matcher,
}

/// Kesalahan saat menyusun kebijakan dari config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidRule {
    pub expression: String,
    pub reason: String,
}

impl std::fmt::Display for InvalidRule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "aturan filter tidak valid '{}': {}",
            self.expression, self.reason
        )
    }
}

impl std::error::Error for InvalidRule {}

/// Kebijakan alamat yang sudah disusun dari config.
#[derive(Debug)]
pub struct UrlPolicy {
    filter_enabled: bool,
    rules: Vec<Rule>,
}

/// Mengubah pola dengan `*` menjadi regex utuh (`^...$`).
fn glob_to_regex(pattern: &str, case_insensitive: bool) -> Result<Regex, regex::Error> {
    let body = pattern
        .split('*')
        .map(regex::escape)
        .collect::<Vec<_>>()
        .join(".*");
    let flags = if case_insensitive { "(?i)" } else { "" };
    Regex::new(&format!("{flags}^{body}$"))
}

impl WildcardRule {
    fn parse(expression: &str) -> Result<Self, String> {
        let mut rest = expression.trim();

        let scheme = match rest.find("://") {
            Some(i) => {
                let s = rest[..i].to_ascii_lowercase();
                rest = &rest[i + 3..];
                Some(s)
            }
            None => None,
        };

        let (authority, path_and_query) = match rest.find(['/', '?']) {
            Some(i) => (&rest[..i], Some(&rest[i..])),
            None => (rest, None),
        };

        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => (
                h,
                Some(
                    p.parse::<u16>()
                        .map_err(|_| "port tidak valid".to_string())?,
                ),
            ),
            _ => (authority, None),
        };
        let host = host.to_ascii_lowercase();
        if host.is_empty() {
            return Err("host kosong".into());
        }

        let host = if host.contains('*') {
            HostPattern::Glob(glob_to_regex(&host, true).map_err(|e| e.to_string())?)
        } else if let Some(exact) = host.strip_prefix('.') {
            HostPattern::Exact(exact.to_owned())
        } else {
            HostPattern::WithSubdomains(host)
        };

        let (path, query) = match path_and_query {
            None => (None, None),
            Some(pq) => {
                let (p, q) = match pq.split_once('?') {
                    Some((p, q)) => (p, Some(q)),
                    None => (pq, None),
                };
                let path = match p {
                    "" | "/" | "/*" => None,
                    p => Some(glob_to_regex(p, false).map_err(|e| e.to_string())?),
                };
                let query = match q {
                    None | Some("") | Some("*") => None,
                    Some(q) => Some(glob_to_regex(q, false).map_err(|e| e.to_string())?),
                };
                (path, query)
            }
        };

        Ok(Self {
            scheme,
            host,
            port,
            path,
            query,
        })
    }

    fn matches(&self, url: &Url) -> bool {
        if let Some(s) = &self.scheme {
            if s != url.scheme() {
                return false;
            }
        }
        let Some(host) = url.host_str() else {
            return false;
        };
        let host = host.to_ascii_lowercase();
        let host_ok = match &self.host {
            HostPattern::Exact(h) => host == *h,
            HostPattern::WithSubdomains(h) => {
                host == *h
                    || host
                        .strip_suffix(h.as_str())
                        .is_some_and(|p| p.ends_with('.'))
            }
            HostPattern::Glob(re) => re.is_match(&host),
        };
        if !host_ok {
            return false;
        }
        if let Some(p) = self.port {
            if url.port_or_known_default() != Some(p) {
                return false;
            }
        }
        if let Some(re) = &self.path {
            if !re.is_match(url.path()) {
                return false;
            }
        }
        if let Some(re) = &self.query {
            if !re.is_match(url.query().unwrap_or("")) {
                return false;
            }
        }
        true
    }
}

impl UrlPolicy {
    /// Menyusun kebijakan dari config. Aturan yang tidak aktif diabaikan.
    /// Aturan yang tidak valid membuat config ditolak, supaya kesalahan
    /// di config ketahuan sebelum ujian, bukan diam-diam dilewati.
    pub fn from_config(config: &SebConfig) -> Result<Self, InvalidRule> {
        let mut rules = Vec::new();
        for r in config.url_filter_rules.iter().filter(|r| r.active) {
            let invalid = |reason: String| InvalidRule {
                expression: r.expression.clone(),
                reason,
            };
            let matcher = if r.regex {
                Matcher::Regex(Regex::new(&r.expression).map_err(|e| invalid(e.to_string()))?)
            } else {
                Matcher::Wildcard(WildcardRule::parse(&r.expression).map_err(invalid)?)
            };
            rules.push(Rule {
                action: r.action,
                matcher,
            });
        }
        Ok(Self {
            filter_enabled: config.url_filter_enabled,
            rules,
        })
    }

    pub fn filter_enabled(&self) -> bool {
        self.filter_enabled
    }

    /// Keputusan untuk satu alamat navigasi.
    pub fn decide(&self, raw_url: &str) -> Decision {
        let Ok(url) = Url::parse(raw_url) else {
            return Decision::Block(BlockReason::InvalidUrl);
        };
        match url.scheme() {
            "https" => {}
            "about" if url.path() == "blank" => return Decision::Allow,
            other => return Decision::Block(BlockReason::InsecureScheme(other.to_owned())),
        }
        if !self.filter_enabled {
            return Decision::Allow;
        }

        let matches = |rule: &Rule| match &rule.matcher {
            Matcher::Regex(re) => re.is_match(url.as_str()),
            Matcher::Wildcard(w) => w.matches(&url),
        };
        if self
            .rules
            .iter()
            .any(|r| r.action == UrlFilterAction::Block && matches(r))
        {
            return Decision::Block(BlockReason::BlockedByRule);
        }
        if self
            .rules
            .iter()
            .any(|r| r.action == UrlFilterAction::Allow && matches(r))
        {
            return Decision::Allow;
        }
        Decision::Block(BlockReason::NotAllowed)
    }

    pub fn is_allowed(&self, raw_url: &str) -> bool {
        self.decide(raw_url) == Decision::Allow
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seb_config::UrlFilterRule;

    fn policy(enabled: bool, rules: &[(&str, bool, UrlFilterAction)]) -> UrlPolicy {
        let xml = br#"<?xml version="1.0"?><plist version="1.0"><dict>
            <key>startURL</key><string>https://siakad.contoh.ac.id</string></dict></plist>"#;
        let (mut cfg, _) = SebConfig::from_plist_xml(xml).unwrap();
        cfg.url_filter_enabled = enabled;
        cfg.url_filter_rules = rules
            .iter()
            .map(|(e, regex, action)| UrlFilterRule {
                active: true,
                regex: *regex,
                expression: (*e).into(),
                action: *action,
            })
            .collect();
        UrlPolicy::from_config(&cfg).unwrap()
    }

    use UrlFilterAction::{Allow as A, Block as B};

    #[test]
    fn only_https_even_when_filter_disabled() {
        let p = policy(false, &[]);
        assert!(p.is_allowed("https://apa.saja.com/x"));
        assert!(p.is_allowed("about:blank"));
        for bad in [
            "http://siakad.contoh.ac.id",
            "file:///C:/a.txt",
            "javascript:alert(1)",
            "data:text/html,x",
            "bukan url",
        ] {
            assert!(!p.is_allowed(bad), "{bad} seharusnya diblokir");
        }
    }

    #[test]
    fn campus_allowlist_table() {
        let p = policy(
            true,
            &[
                ("siakad.contoh.ac.id", false, A),
                ("spada.contoh.ac.id", false, A),
                (".accounts.google.com", false, A),
                ("*.gstatic.com", false, A),
                ("spada.contoh.ac.id/admin*", false, B),
            ],
        );
        let cases = [
            ("https://siakad.contoh.ac.id/", true),
            ("https://siakad.contoh.ac.id/cbt/jadwal?id=5", true),
            ("https://www.siakad.contoh.ac.id/", true), // subdomain
            ("https://siakad.contoh.ac.id.jahat.com/", false), // bukan subdomain
            ("https://jahatsiakad.contoh.ac.id/", false), // bukan subdomain
            ("https://spada.contoh.ac.id/mod/quiz/view.php?id=9", true),
            ("https://spada.contoh.ac.id/admin/settings.php", false), // blokir menang
            ("https://accounts.google.com/signin", true),
            ("https://foo.accounts.google.com/", false), // titik = persis
            ("https://fonts.gstatic.com/s/x.woff2", true),
            ("https://www.youtube.com/", false),
            ("https://chat.openai.com/", false),
        ];
        for (url, expected) in cases {
            assert_eq!(p.is_allowed(url), expected, "{url}");
        }
    }

    #[test]
    fn host_match_is_case_insensitive() {
        let p = policy(true, &[("Siakad.Contoh.AC.id", false, A)]);
        assert!(p.is_allowed("https://SIAKAD.contoh.ac.id/"));
    }

    #[test]
    fn scheme_and_port_in_expression() {
        let p = policy(true, &[("https://ujian.contoh.ac.id:8443", false, A)]);
        assert!(p.is_allowed("https://ujian.contoh.ac.id:8443/x"));
        assert!(!p.is_allowed("https://ujian.contoh.ac.id/x"));
    }

    #[test]
    fn regex_rules() {
        let p = policy(
            true,
            &[(r"^https://spada\.contoh\.ac\.id/mod/quiz/.*$", true, A)],
        );
        assert!(p.is_allowed("https://spada.contoh.ac.id/mod/quiz/attempt.php?a=1"));
        assert!(!p.is_allowed("https://spada.contoh.ac.id/my/"));
    }

    #[test]
    fn invalid_rule_rejects_config() {
        let xml = br#"<?xml version="1.0"?><plist version="1.0"><dict>
            <key>startURL</key><string>https://a.ac.id</string></dict></plist>"#;
        let (mut cfg, _) = SebConfig::from_plist_xml(xml).unwrap();
        cfg.url_filter_enabled = true;
        cfg.url_filter_rules = vec![UrlFilterRule {
            active: true,
            regex: true,
            expression: "([".into(),
            action: A,
        }];
        assert!(UrlPolicy::from_config(&cfg).is_err());
    }

    #[test]
    fn inactive_rules_are_ignored() {
        let xml = br#"<?xml version="1.0"?><plist version="1.0"><dict>
            <key>startURL</key><string>https://a.ac.id</string></dict></plist>"#;
        let (mut cfg, _) = SebConfig::from_plist_xml(xml).unwrap();
        cfg.url_filter_enabled = true;
        cfg.url_filter_rules = vec![UrlFilterRule {
            active: false,
            regex: true,
            expression: "([".into(),
            action: A,
        }];
        let p = UrlPolicy::from_config(&cfg).unwrap();
        assert!(!p.is_allowed("https://a.ac.id/"));
    }
}
