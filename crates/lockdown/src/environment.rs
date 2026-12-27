//! Mesin virtual (FR-LCK-06) dan sesi remote (FR-LCK-07).
//!
//! Catatan: bit "hypervisor" di CPU **tidak** dipakai sendirian. Banyak laptop
//! Windows 11 asli menyalakan Hyper-V/VBS (Memory integrity), sehingga bit itu
//! menyala walau bukan mesin virtual. Yang dipakai: nama vendor hypervisor
//! (selain Microsoft) dan data pabrikan di BIOS.

/// Nama vendor hypervisor dari CPUID 0x40000000 yang pasti mesin virtual.
const VM_HYPERVISORS: &[(&str, &str)] = &[
    ("VMwareVMware", "VMware"),
    ("VBoxVBoxVBox", "VirtualBox"),
    ("KVMKVMKVM", "KVM/QEMU"),
    ("TCGTCGTCGTCG", "QEMU"),
    ("XenVMMXenVMM", "Xen"),
    ("prl hyperv", "Parallels"),
    ("lrpepyh  vr", "Parallels"),
    ("bhyve bhyve", "bhyve"),
    ("ACRNACRNACRN", "ACRN"),
    ("QNXQVMBSQG", "QNX"),
];

/// Kata di pabrikan/model BIOS yang menandakan mesin virtual (huruf kecil).
const VM_BIOS_WORDS: &[(&str, &str)] = &[
    ("vmware", "VMware"),
    ("virtualbox", "VirtualBox"),
    ("innotek", "VirtualBox"),
    ("qemu", "QEMU"),
    ("kvm", "KVM"),
    ("bochs", "Bochs"),
    ("hvm domu", "Xen"),
    ("parallels", "Parallels"),
    ("standard pc (", "QEMU"),
];

/// Mengembalikan nama mesin virtual jika terdeteksi.
pub fn detect_vm(
    hypervisor_vendor: Option<&str>,
    manufacturer: &str,
    product: &str,
) -> Option<&'static str> {
    if let Some(v) = hypervisor_vendor {
        let v = v.trim_matches(char::from(0)).trim();
        if let Some((_, name)) = VM_HYPERVISORS
            .iter()
            .find(|(sig, _)| v.starts_with(sig.trim()))
        {
            return Some(name);
        }
    }
    let m = manufacturer.to_ascii_lowercase();
    let p = product.to_ascii_lowercase();
    if m.contains("microsoft") && p.contains("virtual machine") {
        return Some("Hyper-V");
    }
    VM_BIOS_WORDS
        .iter()
        .find(|(w, _)| m.contains(w) || p.contains(w))
        .map(|(_, name)| *name)
}

/// RAM laptop dalam MB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub total_mb: u64,
    pub free_mb: u64,
}

#[cfg(windows)]
pub use sys::{memory, remote_session, uptime_secs, virtual_machine};

#[cfg(not(windows))]
pub fn memory() -> Option<Memory> {
    None
}

#[cfg(not(windows))]
pub fn virtual_machine() -> Option<&'static str> {
    None
}

/// Lama Windows menyala (detik).
#[cfg(not(windows))]
pub fn uptime_secs() -> u64 {
    0
}

#[cfg(not(windows))]
pub fn remote_session() -> bool {
    false
}

#[cfg(windows)]
mod sys {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    use windows::Win32::System::SystemInformation::{
        GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_REMOTESESSION, SYSTEM_METRICS_INDEX,
    };

    /// `SM_REMOTECONTROL`: sesi ini sedang dikendalikan dari jarak jauh.
    const SM_REMOTECONTROL: SYSTEM_METRICS_INDEX = SYSTEM_METRICS_INDEX(0x2001);

    // `__cpuid` aman sejak Rust 1.87, tapi masih `unsafe` di MSRV 1.82.
    #[allow(unused_unsafe)]
    fn hypervisor_vendor() -> Option<String> {
        #[cfg(target_arch = "x86_64")]
        {
            use std::arch::x86_64::__cpuid;
            let leaf1 = unsafe { __cpuid(1) };
            if leaf1.ecx & (1 << 31) == 0 {
                return None;
            }
            let r = unsafe { __cpuid(0x4000_0000) };
            let mut bytes = Vec::with_capacity(12);
            for reg in [r.ebx, r.ecx, r.edx] {
                bytes.extend_from_slice(&reg.to_le_bytes());
            }
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            None
        }
    }

    fn bios(value: PCWSTR) -> String {
        let mut buf = [0u16; 256];
        let mut len = (buf.len() * 2) as u32;
        let rc = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!(r"HARDWARE\DESCRIPTION\System\BIOS"),
                value,
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut len),
            )
        };
        if rc != ERROR_SUCCESS {
            return String::new();
        }
        let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..n])
    }

    pub fn virtual_machine() -> Option<&'static str> {
        let vendor = hypervisor_vendor();
        let manufacturer = bios(w!("SystemManufacturer"));
        let product = bios(w!("SystemProductName"));
        tracing::info!(
            hypervisor = vendor.as_deref().unwrap_or("-"),
            %manufacturer,
            %product,
            "data perangkat"
        );
        super::detect_vm(vendor.as_deref(), &manufacturer, &product)
    }

    pub fn memory() -> Option<super::Memory> {
        let mut m = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
        Some(super::Memory {
            total_mb: m.ullTotalPhys / (1024 * 1024),
            free_mb: m.ullAvailPhys / (1024 * 1024),
        })
    }

    /// Lama Windows menyala (detik).
    pub fn uptime_secs() -> u64 {
        unsafe { GetTickCount64() / 1000 }
    }

    pub fn remote_session() -> bool {
        unsafe {
            GetSystemMetrics(SM_REMOTESESSION) != 0 || GetSystemMetrics(SM_REMOTECONTROL) != 0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_laptops_are_not_vms() {
        // Windows 11 dengan VBS: hypervisor Microsoft, BIOS pabrikan asli.
        assert_eq!(detect_vm(Some("Microsoft Hv"), "LENOVO", "82KU"), None);
        assert_eq!(
            detect_vm(None, "ASUSTeK COMPUTER INC.", "VivoBook_ASUSLaptop X409FA"),
            None
        );
        assert_eq!(detect_vm(None, "Acer", "Aspire 3"), None);
        assert_eq!(detect_vm(None, "", ""), None);
    }

    #[test]
    fn vms_are_detected() {
        assert_eq!(detect_vm(Some("VMwareVMware"), "", ""), Some("VMware"));
        assert_eq!(detect_vm(Some("VBoxVBoxVBox"), "", ""), Some("VirtualBox"));
        assert_eq!(detect_vm(Some("KVMKVMKVM\0\0\0"), "", ""), Some("KVM/QEMU"));
        assert_eq!(
            detect_vm(Some("Microsoft Hv"), "innotek GmbH", "VirtualBox"),
            Some("VirtualBox")
        );
        assert_eq!(
            detect_vm(
                Some("Microsoft Hv"),
                "Microsoft Corporation",
                "Virtual Machine"
            ),
            Some("Hyper-V")
        );
        assert_eq!(
            detect_vm(
                Some("Microsoft Hv"),
                "QEMU",
                "Standard PC (Q35 + ICH9, 2009)"
            ),
            Some("QEMU")
        );
        assert_eq!(detect_vm(None, "VMware, Inc.", "VMware7,1"), Some("VMware"));
    }
}
