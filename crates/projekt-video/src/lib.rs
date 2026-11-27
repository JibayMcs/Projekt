//! Décodage vidéo de Projekt : pour l'instant sans dépendance.

/// Nombre de flux vidéo décodés simultanément (aucun pour l'instant).
pub const DECODED_STREAMS: usize = 0;

#[cfg(test)]
mod tests {
    #[test]
    fn aucun_flux_decode_au_depart() {
        assert_eq!(super::DECODED_STREAMS, 0);
    }
}
