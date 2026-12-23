//! Pemeriksaan layar (FR-LCK-05).
//!
//! Jumlah layar dihitung dari **jalur tampilan aktif** Windows (`QueryDisplayConfig`),
//! bukan dari daftar monitor biasa. Dengan cara ini layar kembar (mode
//! "Duplicate": proyektor/monitor yang menampilkan gambar sama) tetap terhitung
//! sebagai 2 layar.
//!
//! Hasilnya dibagi tiga: jelas boleh, jelas melanggar, atau **tidak pasti**
//! (mis. driver grafis tidak melaporkan jenis layar). Keadaan tidak pasti
//! diputuskan oleh BAASI lewat kode buka (lihat crate `baasi-code`).

use seb_config::DisplayPolicy;

/// Jenis sambungan satu layar aktif.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputKind {
    /// Layar bawaan laptop.
    Internal,
    /// HDMI, VGA, DisplayPort luar, Miracast, layar virtual, dll.
    External,
    /// Driver tidak melaporkan jenisnya (mis. "Microsoft Basic Display Adapter").
    Unknown,
}

/// Data mentah dari Windows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisplaySnapshot {
    /// Satu entri per layar fisik aktif. `None` = pertanyaan ke Windows gagal.
    pub outputs: Option<Vec<OutputKind>>,
    /// Jumlah monitor menurut cara lama (`SM_CMONITORS`), sebagai pembanding.
    pub monitors: Option<u32>,
    /// `Some(true)` = PC desktop (tanpa baterai), `Some(false)` = laptop.
    pub desktop_pc: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayVerdict {
    Ok,
    /// Jelas ada layar lebih dari batas.
    TooMany {
        count: u32,
        max: u32,
    },
    /// Laptop memakai monitor luar saja (layar laptop tertutup/mati).
    ExternalOnly,
    /// Tidak bisa dipastikan. Perlu pemeriksaan BAASI.
    Uncertain,
}

pub fn classify(s: &DisplaySnapshot, p: &DisplayPolicy) -> DisplayVerdict {
    let outputs = s.outputs.as_deref().filter(|o| !o.is_empty());
    let count = outputs
        .map_or(0, |o| o.len() as u32)
        .max(s.monitors.unwrap_or(0));
    if count > p.max {
        return DisplayVerdict::TooMany { count, max: p.max };
    }

    let Some(outputs) = outputs else {
        // Jalur tampilan tidak terbaca. Jumlah monitor cara lama hanya cukup
        // jika config tidak mewajibkan layar bawaan.
        return match s.monitors {
            Some(n) if n >= 1 && !p.builtin_enforce => DisplayVerdict::Ok,
            _ => DisplayVerdict::Uncertain,
        };
    };

    if !p.builtin_enforce {
        return DisplayVerdict::Ok;
    }
    if p.builtin_except_desktop && s.desktop_pc == Some(true) {
        return DisplayVerdict::Ok;
    }
    if outputs.contains(&OutputKind::Internal) {
        return DisplayVerdict::Ok;
    }
    if s.desktop_pc == Some(false) && outputs.iter().all(|o| *o == OutputKind::External) {
        return DisplayVerdict::ExternalOnly;
    }
    DisplayVerdict::Uncertain
}

#[cfg(windows)]
pub use sys::{probe, use_internal_only};

#[cfg(not(windows))]
pub fn probe() -> DisplaySnapshot {
    DisplaySnapshot::default()
}

#[cfg(not(windows))]
pub fn use_internal_only() -> bool {
    false
}

#[cfg(windows)]
mod sys {
    use super::{DisplaySnapshot, OutputKind};
    use windows::Win32::Devices::Display::*;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CMONITORS};

    fn kind(t: DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY) -> OutputKind {
        match t {
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
            | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
            | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED
            | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS => OutputKind::Internal,
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_OTHER => OutputKind::Unknown,
            _ => OutputKind::External,
        }
    }

    fn outputs() -> Option<Vec<OutputKind>> {
        // Jumlah jalur bisa berubah di antara dua panggilan; coba beberapa kali.
        for _ in 0..3 {
            let (mut np, mut nm) = (0u32, 0u32);
            unsafe {
                if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm)
                    != ERROR_SUCCESS
                {
                    return None;
                }
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            let rc = unsafe {
                QueryDisplayConfig(
                    QDC_ONLY_ACTIVE_PATHS,
                    &mut np,
                    paths.as_mut_ptr(),
                    &mut nm,
                    modes.as_mut_ptr(),
                    None,
                )
            };
            if rc == ERROR_SUCCESS {
                paths.truncate(np as usize);
                return Some(
                    paths
                        .iter()
                        .map(|p| kind(p.targetInfo.outputTechnology))
                        .collect(),
                );
            }
        }
        None
    }

    fn desktop_pc() -> Option<bool> {
        let mut st = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut st) }.ok()?;
        match st.BatteryFlag {
            255 => None,       // tidak diketahui
            128 => Some(true), // tidak ada baterai sistem
            _ => Some(false),
        }
    }

    pub fn probe() -> DisplaySnapshot {
        let monitors = unsafe { GetSystemMetrics(SM_CMONITORS) };
        DisplaySnapshot {
            outputs: outputs(),
            monitors: u32::try_from(monitors).ok().filter(|n| *n > 0),
            desktop_pc: desktop_pc(),
        }
    }

    /// Sama dengan Windows+P → "PC screen only".
    pub fn use_internal_only() -> bool {
        let rc = unsafe { SetDisplayConfig(None, None, SDC_TOPOLOGY_INTERNAL | SDC_APPLY) };
        if rc != 0 {
            tracing::warn!(rc, "gagal mengubah ke layar laptop saja");
        }
        rc == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use OutputKind::*;

    const STRICT: DisplayPolicy = DisplayPolicy {
        max: 1,
        builtin_enforce: true,
        builtin_except_desktop: true,
        ignore_failure: false,
    };
    const LOOSE: DisplayPolicy = DisplayPolicy {
        builtin_enforce: false,
        ..STRICT
    };

    fn snap(
        outputs: Option<&[OutputKind]>,
        monitors: Option<u32>,
        desktop: Option<bool>,
    ) -> DisplaySnapshot {
        DisplaySnapshot {
            outputs: outputs.map(<[_]>::to_vec),
            monitors,
            desktop_pc: desktop,
        }
    }

    #[test]
    fn table() {
        let laptop = Some(false);
        let cases: &[(DisplaySnapshot, DisplayPolicy, DisplayVerdict)] = &[
            // Laptop biasa.
            (
                snap(Some(&[Internal]), Some(1), laptop),
                STRICT,
                DisplayVerdict::Ok,
            ),
            // Mode Duplicate: 1 monitor menurut cara lama, tapi 2 jalur aktif.
            (
                snap(Some(&[Internal, External]), Some(1), laptop),
                STRICT,
                DisplayVerdict::TooMany { count: 2, max: 1 },
            ),
            // Mode Extend.
            (
                snap(Some(&[Internal, External]), Some(2), laptop),
                LOOSE,
                DisplayVerdict::TooMany { count: 2, max: 1 },
            ),
            // Layar laptop ditutup, hanya HDMI.
            (
                snap(Some(&[External]), Some(1), laptop),
                STRICT,
                DisplayVerdict::ExternalOnly,
            ),
            // Driver dasar: jenis tidak diketahui → BAASI.
            (
                snap(Some(&[Unknown]), Some(1), laptop),
                STRICT,
                DisplayVerdict::Uncertain,
            ),
            // Driver dasar, config tidak mewajibkan layar bawaan.
            (
                snap(Some(&[Unknown]), Some(1), laptop),
                LOOSE,
                DisplayVerdict::Ok,
            ),
            // Pertanyaan ke Windows gagal total.
            (snap(None, None, laptop), STRICT, DisplayVerdict::Uncertain),
            (snap(None, None, laptop), LOOSE, DisplayVerdict::Uncertain),
            (snap(None, Some(1), laptop), LOOSE, DisplayVerdict::Ok),
            (
                snap(None, Some(2), laptop),
                LOOSE,
                DisplayVerdict::TooMany { count: 2, max: 1 },
            ),
            // PC desktop dengan monitor luar: boleh jika ada pengecualian desktop.
            (
                snap(Some(&[External]), Some(1), Some(true)),
                STRICT,
                DisplayVerdict::Ok,
            ),
            (
                snap(Some(&[External]), Some(1), Some(true)),
                DisplayPolicy {
                    builtin_except_desktop: false,
                    ..STRICT
                },
                DisplayVerdict::Uncertain,
            ),
            // Status baterai tidak diketahui + monitor luar → BAASI.
            (
                snap(Some(&[External]), Some(1), None),
                STRICT,
                DisplayVerdict::Uncertain,
            ),
            // Batas 2 layar.
            (
                snap(Some(&[Internal, External]), Some(2), laptop),
                DisplayPolicy { max: 2, ..STRICT },
                DisplayVerdict::Ok,
            ),
        ];
        for (i, (s, p, want)) in cases.iter().enumerate() {
            assert_eq!(classify(s, p), *want, "kasus {i}: {s:?}");
        }
    }
}
