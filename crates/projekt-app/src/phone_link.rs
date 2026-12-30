//! Receives a video from a phone, without any application to install on it.
//!
//! The user scans a QR code, the phone opens a page served by Projekt, films, and sends the
//! video back. It works without internet, and without Wi-Fi through USB tethering or a network
//! created by one of the two devices.
//!
//! - [`server`]: the web server, alive only as long as its [`server::PhoneServer`];
//! - [`storage`]: the received video, a file of ours that disappears with its guard;
//! - [`qr`]: the QR codes, as egui images;
//! - [`addresses`]: the addresses of this machine a phone may reach, best first;
//! - [`hotspot`]: the temporary Wi-Fi of this machine, never created without a click.
//!
//! Nothing runs until the owner asks for it. See `docs/dev/td/calibrage-telephone.md`.

pub mod addresses;
pub mod hotspot;
mod http;
mod page;
pub mod qr;
pub mod server;
pub mod storage;

use base64::Engine;
use projekt_i18n::t;
use ring::rand::{SecureRandom, SystemRandom};

use addresses::LinkKind;

/// `N` bytes from the random generator of the system.
fn random_bytes<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0; N];
    SystemRandom::new().fill(&mut bytes).map_err(|_| t!("phone_link.error.random"))?;
    Ok(bytes)
}

/// A random text usable in an address and in a file name, 8 bits of entropy per byte of `N`.
fn random_name<const N: usize>() -> Result<String, String> {
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random_bytes::<N>()?))
}

/// What to tell the user next to the QR code of a page reached through `kind` (`None`: no
/// address was found) on `port`.
pub fn advice(kind: Option<LinkKind>, port: u16) -> Vec<String> {
    let Some(kind) = kind else { return vec![t!("phone_link.advice.none")] };
    let mut lines = vec![match kind {
        LinkKind::PcHotspot => t!("phone_link.advice.pc_hotspot"),
        LinkKind::PhoneUsb => t!("phone_link.advice.phone_usb"),
        LinkKind::PhoneHotspot => t!("phone_link.advice.phone_hotspot"),
        LinkKind::Wifi | LinkKind::Wired | LinkKind::Other => t!("phone_link.advice.same_network"),
    }];
    // With its own hotspot or tethering, the phone keeps its usual access to the internet.
    if !matches!(kind, LinkKind::PhoneUsb | LinkKind::PhoneHotspot) {
        lines.push(t!("phone_link.advice.no_internet"));
    }
    lines.push(t!("phone_link.advice.firewall", port = port));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_names_differ_and_fit_an_address() {
        let (a, b) = (random_name::<16>().unwrap(), random_name::<16>().unwrap());
        assert_ne!(a, b);
        assert_eq!(a.len(), 22);
        assert!(a.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'));
    }

    #[test]
    fn the_advice_always_mentions_the_firewall_when_there_is_an_address() {
        assert_eq!(advice(None, 1).len(), 1);
        assert_eq!(advice(Some(LinkKind::PhoneUsb), 47820).len(), 2);
        let wifi = advice(Some(LinkKind::Wifi), 47820);
        assert_eq!(wifi.len(), 3);
        assert!(wifi[2].contains("47820"));
    }
}
