//! Addresses of this machine a phone may reach, the most likely first. Nothing is changed, and
//! nothing is sent on the network.
//!
//! IPv4 only: tethering, hotspots and local networks all provide it, and an IPv6 link-local
//! address cannot be typed in a phone browser.

use std::net::Ipv4Addr;

use projekt_i18n::t;

/// How a phone would reach an address, from the most to the least likely to work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LinkKind {
    /// Network created by this machine (see [`super::hotspot`], or the one of Windows).
    PcHotspot,
    /// USB tethering of a phone.
    PhoneUsb,
    /// This machine is connected to the hotspot of a phone.
    PhoneHotspot,
    Wifi,
    Wired,
    /// Virtual machine, container, VPN: a phone has little chance to reach it.
    Other,
}

impl LinkKind {
    pub fn label(self) -> String {
        match self {
            Self::PcHotspot => t!("phone_link.kind.pc_hotspot"),
            Self::PhoneUsb => t!("phone_link.kind.phone_usb"),
            Self::PhoneHotspot => t!("phone_link.kind.phone_hotspot"),
            Self::Wifi => t!("phone_link.kind.wifi"),
            Self::Wired => t!("phone_link.kind.wired"),
            Self::Other => t!("phone_link.kind.other"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub ip: Ipv4Addr,
    /// Name of the interface, as the system shows it.
    pub interface: String,
    pub kind: LinkKind,
}

/// What the system says of an interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Medium {
    Wifi,
    UsbTethering,
    Wired,
    Virtual,
}

/// Every address of the active interfaces, best first. To be read again while the window is
/// open: a phone plugged in later adds one.
pub fn list() -> Vec<Address> {
    sorted(system::interfaces())
}

/// The address to show first: never a virtual one.
pub fn recommended(addresses: &[Address]) -> Option<&Address> {
    addresses.iter().find(|a| a.kind != LinkKind::Other)
}

fn sorted(interfaces: Vec<(String, Ipv4Addr, Medium)>) -> Vec<Address> {
    let mut found: Vec<Address> = interfaces
        .into_iter()
        .filter(|(_, ip, _)| !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified())
        .map(|(interface, ip, medium)| Address { ip, interface, kind: kind(ip, medium) })
        .collect();
    // Stable: the order of the system is kept within a kind.
    found.sort_by_key(|a| a.kind);
    found
}

fn kind(ip: Ipv4Addr, medium: Medium) -> LinkKind {
    match (medium, ip.octets()) {
        (Medium::UsbTethering, _) => LinkKind::PhoneUsb,
        // Shared connections of NetworkManager (10.42.x.1) and of Windows (192.168.137.1).
        (Medium::Wifi, [10, 42, _, 1] | [192, 168, 137, 1]) => LinkKind::PcHotspot,
        // Hotspots of iOS (172.20.10.0/28) and of Android up to version 10; later versions pick
        // a random network, which nothing distinguishes from another Wi-Fi.
        (Medium::Wifi, [172, 20, 10, 0..=15] | [192, 168, 43, _]) => LinkKind::PhoneHotspot,
        (Medium::Wifi, _) => LinkKind::Wifi,
        (Medium::Wired, _) => LinkKind::Wired,
        (Medium::Virtual, _) => LinkKind::Other,
    }
}

#[cfg(unix)]
mod system {
    use std::ffi::CStr;
    use std::net::Ipv4Addr;
    use std::path::Path;

    use super::Medium;

    /// Drivers of the network a phone shares by USB: Android (RNDIS, or NCM since Android 14)
    /// and iPhone. A few USB network adapters use the generic `cdc_*` drivers too.
    const TETHERING_DRIVERS: [&str; 4] = ["rndis_host", "cdc_ncm", "cdc_ether", "ipheth"];

    pub fn interfaces() -> Vec<(String, Ipv4Addr, Medium)> {
        let mut found = Vec::new();
        let mut first: *mut libc::ifaddrs = std::ptr::null_mut();
        // SAFETY: `first` receives a list released below.
        if unsafe { libc::getifaddrs(&mut first) } != 0 {
            log::warn!("phone link: interfaces not listed: {}", std::io::Error::last_os_error());
            return found;
        }
        let mut next = first;
        // SAFETY: each node is valid until `freeifaddrs` below.
        while let Some(entry) = unsafe { next.as_ref() } {
            next = entry.ifa_next;
            let running = (libc::IFF_UP | libc::IFF_RUNNING) as libc::c_uint;
            if entry.ifa_addr.is_null() || entry.ifa_flags & running != running {
                continue;
            }
            // SAFETY: the address is not null, and its family tells its real type.
            let ip = unsafe {
                if i32::from((*entry.ifa_addr).sa_family) != libc::AF_INET {
                    continue;
                }
                let address = entry.ifa_addr.cast::<libc::sockaddr_in>().read_unaligned();
                Ipv4Addr::from(u32::from_be(address.sin_addr.s_addr))
            };
            // SAFETY: a name ended by a zero, copied before the list is released.
            let name = unsafe { CStr::from_ptr(entry.ifa_name) }.to_string_lossy().into_owned();
            let medium = medium(Path::new("/sys/class/net"), &name);
            found.push((name, ip, medium));
        }
        // SAFETY: the list given by `getifaddrs`, released once.
        unsafe { libc::freeifaddrs(first) };
        found
    }

    /// Reads the kind of an interface in `/sys/class/net` (`root`, for the tests).
    pub fn medium(root: &Path, name: &str) -> Medium {
        // An alias (`eth0:1`) has the folder of its interface.
        let folder = root.join(name.split(':').next().unwrap_or(name));
        if folder.join("wireless").exists() || folder.join("phy80211").exists() {
            return Medium::Wifi;
        }
        // Bridges, tunnels and containers have no device behind them.
        if !folder.join("device").exists() {
            return Medium::Virtual;
        }
        let driver = std::fs::read_link(folder.join("device/driver")).ok();
        let driver = driver.as_deref().and_then(Path::file_name).and_then(|d| d.to_str());
        if driver.is_some_and(|d| TETHERING_DRIVERS.contains(&d)) { Medium::UsbTethering } else { Medium::Wired }
    }
}

/// Kind of a Windows adapter, from its type (`IfType`) and its description.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_medium(if_type: u32, description: &str) -> Medium {
    const ETHERNET: u32 = 6;
    const WIFI: u32 = 71;
    let has = |words: &[&str]| words.iter().any(|w| description.contains(w));
    if has(&["Remote NDIS", "UsbNcm", "Apple Mobile Device"]) {
        Medium::UsbTethering
    } else if if_type == WIFI || has(&["Wi-Fi Direct"]) {
        Medium::Wifi
    } else if if_type == ETHERNET && !has(&["Hyper-V", "VMware", "VirtualBox", "TAP-", "Virtual", "WireGuard", "Bluetooth"]) {
        Medium::Wired
    } else {
        Medium::Virtual
    }
}

#[cfg(windows)]
mod system {
    use std::net::Ipv4Addr;

    use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    use super::{Medium, windows_medium};

    /// Text ended by a zero.
    ///
    /// # Safety
    /// `text` is null or points to such a text.
    unsafe fn wide(text: *const u16) -> String {
        if text.is_null() {
            return String::new();
        }
        // SAFETY: read up to the zero, which exists.
        unsafe {
            let length = (0..).take_while(|i| *text.add(*i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
        }
    }

    pub fn interfaces() -> Vec<(String, Ipv4Addr, Medium)> {
        let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        let mut size: u32 = 16 * 1024;
        // `u64`: aligned like the structures written there.
        let mut buffer: Vec<u64> = Vec::new();
        let mut status = ERROR_BUFFER_OVERFLOW;
        // The list may grow between two calls.
        for _ in 0..4 {
            buffer = vec![0; (size as usize).div_ceil(8)];
            // SAFETY: the buffer holds at least `size` bytes.
            status = unsafe { GetAdaptersAddresses(u32::from(AF_INET), flags, std::ptr::null(), buffer.as_mut_ptr().cast(), &mut size) };
            if status != ERROR_BUFFER_OVERFLOW {
                break;
            }
        }
        let mut found = Vec::new();
        if status != NO_ERROR {
            log::warn!("phone link: interfaces not listed: error {status}");
            return found;
        }
        let mut next = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: a chained list inside `buffer`, alive until the end of the function.
        while let Some(adapter) = unsafe { next.as_ref() } {
            next = adapter.Next;
            if adapter.OperStatus != IfOperStatusUp {
                continue;
            }
            // SAFETY: texts of the same buffer.
            let (name, description) = unsafe { (wide(adapter.FriendlyName), wide(adapter.Description)) };
            let medium = windows_medium(adapter.IfType, &description);
            let mut address = adapter.FirstUnicastAddress;
            // SAFETY: as above; only IPv4 addresses were asked for, and the family is checked.
            unsafe {
                while let Some(entry) = address.as_ref() {
                    address = entry.Next;
                    let socket = entry.Address.lpSockaddr;
                    if !socket.is_null() && (*socket).sa_family == AF_INET {
                        let ip = socket.cast::<SOCKADDR_IN>().read_unaligned().sin_addr.S_un.S_addr;
                        found.push((name.clone(), Ipv4Addr::from(u32::from_be(ip)), medium));
                    }
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interface(name: &str, ip: [u8; 4], medium: Medium) -> (String, Ipv4Addr, Medium) {
        (name.into(), ip.into(), medium)
    }

    #[test]
    fn every_kind_of_link_is_offered_in_order() {
        let found = sorted(vec![
            interface("lo", [127, 0, 0, 1], Medium::Virtual),
            interface("docker0", [172, 17, 0, 1], Medium::Virtual),
            interface("enp1s0", [192, 168, 1, 20], Medium::Wired),
            interface("enp2s0", [169, 254, 3, 4], Medium::Wired),
            interface("wlp2s0", [192, 168, 1, 21], Medium::Wifi),
            interface("wlp3s0", [172, 20, 10, 2], Medium::Wifi),
            interface("enx0", [192, 168, 42, 77], Medium::UsbTethering),
            interface("wlp4s0", [10, 42, 0, 1], Medium::Wifi),
        ]);
        let kinds: Vec<_> = found.iter().map(|a| (a.interface.as_str(), a.kind)).collect();
        assert_eq!(
            kinds,
            [
                ("wlp4s0", LinkKind::PcHotspot),
                ("enx0", LinkKind::PhoneUsb),
                ("wlp3s0", LinkKind::PhoneHotspot),
                ("wlp2s0", LinkKind::Wifi),
                ("enp1s0", LinkKind::Wired),
                ("docker0", LinkKind::Other),
            ]
        );
        assert_eq!(recommended(&found).unwrap().interface, "wlp4s0");
        assert_eq!(recommended(&found[5..]), None);
        assert!(found.iter().all(|a| !a.kind.label().starts_with("phone_link")));
    }

    #[test]
    fn the_interfaces_of_this_machine_can_be_listed() {
        assert!(list().iter().all(|a| !a.ip.is_loopback() && !a.interface.is_empty()));
    }

    #[cfg(unix)]
    #[test]
    fn the_kind_of_an_interface_is_read_from_the_system() {
        use std::fs::create_dir_all;
        use std::os::unix::fs::symlink;
        let root = super::super::storage::test_folder("sysfs");
        create_dir_all(root.join("wlan0/wireless")).unwrap();
        create_dir_all(root.join("br0")).unwrap();
        for (name, driver) in [("usb0", "rndis_host"), ("eth9", "ipheth"), ("eth0", "r8169")] {
            create_dir_all(root.join(name).join("device")).unwrap();
            symlink(format!("/somewhere/{driver}"), root.join(name).join("device/driver")).unwrap();
        }
        let medium = |name| system::medium(&root, name);
        assert_eq!(medium("wlan0"), Medium::Wifi);
        assert_eq!(medium("br0"), Medium::Virtual);
        assert_eq!(medium("usb0"), Medium::UsbTethering);
        assert_eq!(medium("eth9"), Medium::UsbTethering);
        assert_eq!(medium("eth0:1"), Medium::Wired);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn windows_adapters_are_recognized() {
        assert_eq!(windows_medium(6, "Remote NDIS based Internet Sharing Device"), Medium::UsbTethering);
        assert_eq!(windows_medium(6, "Apple Mobile Device Ethernet"), Medium::UsbTethering);
        assert_eq!(windows_medium(71, "Intel(R) Wi-Fi 6 AX201 160MHz"), Medium::Wifi);
        assert_eq!(windows_medium(71, "Microsoft Wi-Fi Direct Virtual Adapter #2"), Medium::Wifi);
        assert_eq!(windows_medium(6, "Realtek PCIe GbE Family Controller"), Medium::Wired);
        assert_eq!(windows_medium(6, "Hyper-V Virtual Ethernet Adapter"), Medium::Virtual);
        assert_eq!(windows_medium(53, "WireGuard Tunnel"), Medium::Virtual);
    }
}
