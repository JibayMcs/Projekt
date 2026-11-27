//! Bibliothèque de l'application Projekt v3 : version du produit.

/// Version de Projekt, lue depuis le workspace.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_version_est_renseignee() {
        assert!(!super::version().is_empty());
    }
}
