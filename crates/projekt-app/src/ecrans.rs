//! Détection des écrans pour les fenêtres de sortie.
//!
//! egui ne liste pas les moniteurs. L'indice d'un écran sert à `ViewportBuilder::monitor` et
//! `ViewportCommand::SetMonitor`, qui prennent le n-ième de `available_monitors()` de winit :
//! - sous Windows, on énumère les vrais écrans avec `EnumDisplayMonitors` (l'API que winit
//!   interroge, dans le même ordre) ;
//! - sous Linux, on lit `xrandr --listmonitors` (même source que winit sous X11) ;
//! - ailleurs, ou si rien n'est trouvé, un écran principal générique.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ecran {
    pub nom: String,
    pub largeur: u32,
    pub hauteur: u32,
    /// Position du coin haut gauche dans le bureau virtuel.
    pub x: i32,
    pub y: i32,
    pub principal: bool,
}

impl Ecran {
    pub fn libelle(&self) -> String {
        let principal = if self.principal { ", principal" } else { "" };
        if self.largeur > 0 {
            format!("{} ({}x{}{principal})", self.nom, self.largeur, self.hauteur)
        } else {
            self.nom.clone()
        }
    }
}

pub fn detecter() -> Vec<Ecran> {
    #[cfg(windows)]
    {
        let liste = windows::enumerer();
        if !liste.is_empty() {
            return liste;
        }
    }
    #[cfg(target_os = "linux")]
    if let Ok(sortie) = std::process::Command::new("xrandr").arg("--listmonitors").output()
        && sortie.status.success()
    {
        let liste = analyser_xrandr(&String::from_utf8_lossy(&sortie.stdout));
        if !liste.is_empty() {
            return liste;
        }
    }
    vec![Ecran { nom: "Écran principal".into(), largeur: 0, hauteur: 0, x: 0, y: 0, principal: true }]
}

/// Lignes du type ` 0: +*HDMI-1 1920/527x1080/296+0+0  HDMI-1` (`*` : écran principal).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn analyser_xrandr(texte: &str) -> Vec<Ecran> {
    texte
        .lines()
        .filter_map(|l| {
            let (_, reste) = l.split_once(':')?;
            let mut mots = reste.split_whitespace();
            let drapeaux = mots.next()?; // +*NOM
            let geometrie = mots.next()?;
            let nom = mots.next().map(str::to_string).unwrap_or_default();
            let (l_, h_) = geometrie.split_once('x')?;
            let largeur = l_.split('/').next()?.parse().ok()?;
            let mut morceaux = h_.split('+');
            let hauteur = morceaux.next()?.split('/').next()?.parse().ok()?;
            let x = morceaux.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            let y = morceaux.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            Some(Ecran { nom, largeur, hauteur, x, y, principal: drapeaux.contains('*') })
        })
        .collect()
}

/// Écran décrit par `GetMonitorInfoW` : nom de périphérique (UTF-16 terminé par 0, ex.
/// `\\.\DISPLAY1`), rectangle (gauche, haut, droite, bas) et drapeaux (1 : principal).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn ecran_depuis_info(index: usize, peripherique: &[u16], rect: [i32; 4], drapeaux: u32) -> Ecran {
    let fin = peripherique.iter().position(|c| *c == 0).unwrap_or(peripherique.len());
    let brut = String::from_utf16_lossy(&peripherique[..fin]);
    let court = brut.trim_start_matches(r"\\.\").to_string();
    let nom = if court.is_empty() { format!("Écran {}", index + 1) } else { format!("{} : {court}", index + 1) };
    let [gauche, haut, droite, bas] = rect;
    Ecran {
        nom,
        largeur: (droite - gauche).max(0) as u32,
        hauteur: (bas - haut).max(0) as u32,
        x: gauche,
        y: haut,
        principal: drapeaux & 1 != 0,
    }
}

#[cfg(windows)]
mod windows {
    //! `EnumDisplayMonitors` et `GetMonitorInfoW` (user32), déclarées à la main : pas de
    //! dépendance de plus pour deux fonctions.

    use std::ffi::c_void;

    use super::{Ecran, ecran_depuis_info};

    type Hmonitor = *mut c_void;
    type Hdc = *mut c_void;
    type Lparam = isize;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MonitorInfoExW {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
        sz_device: [u16; 32],
    }

    type Rappel = unsafe extern "system" fn(Hmonitor, Hdc, *mut Rect, Lparam) -> i32;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumDisplayMonitors(hdc: Hdc, clip: *const Rect, rappel: Option<Rappel>, donnees: Lparam) -> i32;
        fn GetMonitorInfoW(moniteur: Hmonitor, info: *mut MonitorInfoExW) -> i32;
    }

    unsafe extern "system" fn rappel(moniteur: Hmonitor, _hdc: Hdc, _rect: *mut Rect, donnees: Lparam) -> i32 {
        // SAFETY : `donnees` est le `&mut Vec<Ecran>` passé par `enumerer`, vivant pendant l'appel.
        let liste = unsafe { &mut *(donnees as *mut Vec<Ecran>) };
        let mut info = MonitorInfoExW {
            cb_size: size_of::<MonitorInfoExW>() as u32,
            rc_monitor: Rect::default(),
            rc_work: Rect::default(),
            dw_flags: 0,
            sz_device: [0; 32],
        };
        // SAFETY : `info` est une MONITORINFOEXW valide dont `cbSize` est renseigné.
        if unsafe { GetMonitorInfoW(moniteur, &mut info) } != 0 {
            let r = info.rc_monitor;
            let _ = info.rc_work;
            liste.push(ecran_depuis_info(liste.len(), &info.sz_device, [r.left, r.top, r.right, r.bottom], info.dw_flags));
        }
        1 // continuer l'énumération
    }

    /// Écrans dans l'ordre de `EnumDisplayMonitors`, celui de winit.
    pub fn enumerer() -> Vec<Ecran> {
        let mut liste: Vec<Ecran> = Vec::new();
        // SAFETY : rappel synchrone ; `liste` vit jusqu'au retour d'EnumDisplayMonitors.
        unsafe {
            EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(rappel), &mut liste as *mut Vec<Ecran> as Lparam);
        }
        liste
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xrandr_est_analyse() {
        let t = "Monitors: 2\n 0: +*DP-1 2560/597x1440/336+0+0  DP-1\n 1: +HDMI-1 1920/527x1080/296+2560+0  HDMI-1\n";
        let e = analyser_xrandr(t);
        assert_eq!(e.len(), 2);
        assert_eq!(e[1], Ecran { nom: "HDMI-1".into(), largeur: 1920, hauteur: 1080, x: 2560, y: 0, principal: false });
        assert!(e[0].principal);
    }

    #[test]
    fn un_ecran_windows_est_decrit_depuis_son_info() {
        let nom: Vec<u16> = r"\\.\DISPLAY2".encode_utf16().chain([0, 0, 0]).collect();
        let e = ecran_depuis_info(1, &nom, [1920, 0, 1920 + 2560, 1440], 0);
        assert_eq!(e, Ecran { nom: "2 : DISPLAY2".into(), largeur: 2560, hauteur: 1440, x: 1920, y: 0, principal: false });
        assert_eq!(e.libelle(), "2 : DISPLAY2 (2560x1440)");
        let p = ecran_depuis_info(0, &[0; 32], [0, 0, 1920, 1080], 1);
        assert!(p.principal && p.nom == "Écran 1");
    }
}
