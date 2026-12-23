//! Wi-Fi dari dalam aplikasi (`allowWlan`).
//!
//! Selama ujian taskbar tertutup dan tombol Windows diblokir, jadi mahasiswa
//! tidak bisa membuka menu Wi-Fi Windows. Modul ini memakai Native Wi-Fi API
//! untuk menampilkan jaringan dan menyambung tanpa keluar dari USB Exam.
//!
//! Jaringan "enterprise" (login dengan nama pengguna) hanya bisa dipakai jika
//! sudah pernah disambungkan lewat Windows sebelum ujian (profilnya tersimpan).

/// Jenis keamanan jaringan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    Open,
    WpaPersonal,
    Wpa2Personal,
    Wpa3Personal,
    /// WPA/WPA2/WPA3-Enterprise (802.1X) atau jenis lain yang tidak didukung.
    Enterprise,
}

impl Security {
    pub fn needs_password(self) -> bool {
        matches!(
            self,
            Self::WpaPersonal | Self::Wpa2Personal | Self::Wpa3Personal
        )
    }
}

/// Satu jaringan di sekitar laptop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    pub ssid: String,
    /// 0–100.
    pub signal: u32,
    pub security: Security,
    pub connected: bool,
    /// Windows sudah menyimpan profil (pernah tersambung).
    pub profile: Option<String>,
}

/// Menggabungkan entri dengan SSID sama (Windows bisa melaporkan satu jaringan
/// beberapa kali), membuang jaringan tersembunyi, lalu mengurutkan:
/// tersambung dulu, lalu sinyal terkuat.
pub fn tidy(mut list: Vec<Network>) -> Vec<Network> {
    list.retain(|n| !n.ssid.trim().is_empty());
    let mut out: Vec<Network> = Vec::new();
    for n in list {
        match out.iter_mut().find(|o| o.ssid == n.ssid) {
            Some(o) => {
                o.signal = o.signal.max(n.signal);
                o.connected |= n.connected;
                if o.profile.is_none() {
                    o.profile = n.profile;
                }
            }
            None => out.push(n),
        }
    }
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then(b.signal.cmp(&a.signal)));
    out
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Profil Wi-Fi Windows (XML) untuk jaringan baru.
pub fn profile_xml(
    ssid: &str,
    security: Security,
    password: Option<&str>,
) -> Result<String, String> {
    let (auth, enc) =
        match security {
            Security::Open => ("open", "none"),
            Security::WpaPersonal => ("WPAPSK", "TKIP"),
            Security::Wpa2Personal => ("WPA2PSK", "AES"),
            Security::Wpa3Personal => ("WPA3SAE", "AES"),
            Security::Enterprise => return Err(
                "Jaringan ini butuh login khusus. Sambungkan sekali lewat Windows sebelum ujian, \
                        lalu pilih lagi di sini."
                    .into(),
            ),
        };
    let key = if security.needs_password() {
        let pw = password.unwrap_or("");
        let len = pw.chars().count();
        if !(8..=63).contains(&len) {
            return Err("Password Wi-Fi harus 8–63 karakter.".into());
        }
        format!(
            "<sharedKey><keyType>passPhrase</keyType><protected>false</protected>\
             <keyMaterial>{}</keyMaterial></sharedKey>",
            xml_escape(pw)
        )
    } else {
        String::new()
    };
    let hex: String = ssid.bytes().map(|b| format!("{b:02X}")).collect();
    let name = xml_escape(ssid);
    Ok(format!(
        "<?xml version=\"1.0\"?>\
<WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\">\
<name>{name}</name>\
<SSIDConfig><SSID><hex>{hex}</hex><name>{name}</name></SSID></SSIDConfig>\
<connectionType>ESS</connectionType><connectionMode>auto</connectionMode>\
<MSM><security><authEncryption><authentication>{auth}</authentication>\
<encryption>{enc}</encryption><useOneX>false</useOneX></authEncryption>{key}</security></MSM>\
</WLANProfile>"
    ))
}

#[cfg(windows)]
pub use sys::{connect, networks};

/// Daftar jaringan. `Err` berisi pesan untuk pengguna.
#[cfg(not(windows))]
pub fn networks(_rescan: bool) -> Result<Vec<Network>, String> {
    Err("Wi-Fi hanya tersedia di Windows.".into())
}

/// Menyambung ke jaringan. `password` hanya dipakai jika jaringan butuh password
/// dan belum ada profil, atau untuk mengganti password yang tersimpan.
#[cfg(not(windows))]
pub fn connect(_ssid: &str, _password: Option<&str>) -> Result<(), String> {
    Err("Wi-Fi hanya tersedia di Windows.".into())
}

#[cfg(windows)]
mod sys {
    use super::{profile_xml, tidy, Network, Security};
    use windows::core::{GUID, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
    use windows::Win32::NetworkManagement::WiFi::*;

    /// Handle Native Wi-Fi yang otomatis ditutup.
    struct Client(HANDLE);

    impl Client {
        fn open() -> Result<Self, String> {
            let mut version = 0u32;
            let mut h = HANDLE::default();
            let rc = unsafe { WlanOpenHandle(2, None, &mut version, &mut h) };
            if rc != ERROR_SUCCESS.0 {
                tracing::warn!(rc, "WlanOpenHandle gagal");
                return Err("Layanan Wi-Fi Windows tidak tersedia di laptop ini.".into());
            }
            Ok(Self(h))
        }

        fn interface(&self) -> Result<GUID, String> {
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            let rc = unsafe { WlanEnumInterfaces(self.0, None, &mut list) };
            if rc != ERROR_SUCCESS.0 || list.is_null() {
                return Err("Kartu Wi-Fi tidak ditemukan.".into());
            }
            let guid = unsafe {
                let l = &*list;
                let first = (l.dwNumberOfItems > 0).then(|| l.InterfaceInfo[0].InterfaceGuid);
                WlanFreeMemory(list.cast());
                first
            };
            guid.ok_or_else(|| "Kartu Wi-Fi tidak ditemukan atau dimatikan.".into())
        }
    }

    impl Drop for Client {
        fn drop(&mut self) {
            unsafe {
                WlanCloseHandle(self.0, None);
            }
        }
    }

    fn security(n: &WLAN_AVAILABLE_NETWORK) -> Security {
        if !n.bSecurityEnabled.as_bool() {
            return Security::Open;
        }
        match n.dot11DefaultAuthAlgorithm {
            DOT11_AUTH_ALGO_RSNA_PSK => Security::Wpa2Personal,
            DOT11_AUTH_ALGO_WPA3_SAE => Security::Wpa3Personal,
            DOT11_AUTH_ALGO_WPA_PSK => Security::WpaPersonal,
            _ => Security::Enterprise,
        }
    }

    fn wide(buf: &[u16]) -> String {
        let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..n])
    }

    fn list(client: &Client, guid: &GUID) -> Result<Vec<Network>, String> {
        let mut raw: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
        let rc = unsafe { WlanGetAvailableNetworkList(client.0, guid, 0, None, &mut raw) };
        if rc != ERROR_SUCCESS.0 || raw.is_null() {
            tracing::warn!(rc, "daftar Wi-Fi gagal dibaca");
            return Err("Daftar Wi-Fi tidak bisa dibaca. Pastikan Wi-Fi laptop menyala.".into());
        }
        let mut out = Vec::new();
        unsafe {
            let count = (*raw).dwNumberOfItems as usize;
            let first = std::ptr::addr_of!((*raw).Network).cast::<WLAN_AVAILABLE_NETWORK>();
            for i in 0..count {
                let n = &*first.add(i);
                let len = (n.dot11Ssid.uSSIDLength as usize).min(32);
                let profile = wide(&n.strProfileName);
                out.push(Network {
                    ssid: String::from_utf8_lossy(&n.dot11Ssid.ucSSID[..len]).into_owned(),
                    signal: n.wlanSignalQuality.min(100),
                    security: security(n),
                    connected: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                    profile: (n.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0
                        && !profile.is_empty())
                    .then_some(profile),
                });
            }
            WlanFreeMemory(raw.cast());
        }
        Ok(tidy(out))
    }

    pub fn networks(rescan: bool) -> Result<Vec<Network>, String> {
        let client = Client::open()?;
        let guid = client.interface()?;
        if rescan {
            // Pemindaian berjalan di latar; hasilnya muncul di permintaan berikutnya.
            unsafe {
                WlanScan(client.0, &guid, None, None, None);
            }
        }
        list(&client, &guid)
    }

    pub fn connect(ssid: &str, password: Option<&str>) -> Result<(), String> {
        let client = Client::open()?;
        let guid = client.interface()?;
        let net = list(&client, &guid)?
            .into_iter()
            .find(|n| n.ssid == ssid)
            .ok_or("Jaringan tidak ditemukan lagi. Muat ulang daftar.")?;

        let password = password.filter(|p| !p.is_empty());
        let profile = match (&net.profile, password) {
            // Profil lama dipakai, kecuali pengguna mengetik password baru.
            (Some(p), None) => p.clone(),
            _ => {
                if net.security.needs_password() && password.is_none() {
                    return Err("PASSWORD".into());
                }
                let xml = profile_xml(&net.ssid, net.security, password)?;
                let mut reason = 0u32;
                let rc = unsafe {
                    WlanSetProfile(
                        client.0,
                        &guid,
                        0,
                        &HSTRING::from(xml),
                        PCWSTR::null(),
                        true,
                        None,
                        &mut reason,
                    )
                };
                if rc != ERROR_SUCCESS.0 {
                    tracing::warn!(rc, reason, "profil Wi-Fi ditolak");
                    return Err("Pengaturan Wi-Fi ditolak Windows. Periksa password.".into());
                }
                net.ssid.clone()
            }
        };

        let name = HSTRING::from(profile.as_str());
        let params = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: PCWSTR(name.as_ptr()),
            pDot11Ssid: std::ptr::null_mut(),
            pDesiredBssidList: std::ptr::null_mut(),
            dot11BssType: dot11_BSS_type_infrastructure,
            dwFlags: 0,
        };
        let rc = unsafe { WlanConnect(client.0, &guid, &params, None) };
        if rc != ERROR_SUCCESS.0 {
            tracing::warn!(rc, "WlanConnect gagal");
            return Err("Gagal menyambung. Coba lagi.".into());
        }
        tracing::info!(ssid = %net.ssid, "menyambung Wi-Fi");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(ssid: &str, signal: u32, connected: bool, profile: Option<&str>) -> Network {
        Network {
            ssid: ssid.into(),
            signal,
            security: Security::Wpa2Personal,
            connected,
            profile: profile.map(Into::into),
        }
    }

    #[test]
    fn tidy_merges_and_sorts() {
        let out = tidy(vec![
            n("Kampus", 40, false, None),
            n("", 99, false, None),
            n("Rumah", 90, false, None),
            n("Kampus", 70, true, Some("Kampus")),
            n("Lab", 60, false, None),
        ]);
        let names: Vec<_> = out.iter().map(|x| x.ssid.as_str()).collect();
        assert_eq!(names, ["Kampus", "Rumah", "Lab"]);
        assert_eq!(out[0].signal, 70);
        assert!(out[0].connected);
        assert_eq!(out[0].profile.as_deref(), Some("Kampus"));
    }

    #[test]
    fn profile_escapes_and_checks_password() {
        let xml = profile_xml("Lab <A&B>", Security::Wpa2Personal, Some("rahasia\"123")).unwrap();
        assert!(xml.contains("<name>Lab &lt;A&amp;B&gt;</name>"));
        assert!(xml.contains("<hex>4C6162203C4126423E</hex>"));
        assert!(xml.contains("<authentication>WPA2PSK</authentication>"));
        assert!(xml.contains("<keyMaterial>rahasia&quot;123</keyMaterial>"));
        assert!(profile_xml("Lab", Security::Wpa2Personal, Some("pendek")).is_err());
        assert!(profile_xml("Lab", Security::Wpa2Personal, None).is_err());
        assert!(profile_xml("Lab", Security::Enterprise, Some("apa saja")).is_err());
        let open = profile_xml("Tamu", Security::Open, None).unwrap();
        assert!(open.contains("<authentication>open</authentication>"));
        assert!(!open.contains("sharedKey"));
    }
}
