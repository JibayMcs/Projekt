//! Mesure du vrai temps GPU par image et par nœud (requêtes de temps wgpu).
//!
//! Chaque image évaluée pose un marqueur de temps avant le premier nœud puis après chaque nœud
//! recalculé ; la durée GPU d'un nœud est l'écart entre ses deux marqueurs. Les marqueurs
//! passent par `write_timestamp` de l'encodeur (`TIMESTAMP_QUERY_INSIDE_ENCODERS`) ou, à
//! défaut, par une passe de calcul vide qui écrit son début (`TIMESTAMP_QUERY` seule). Sans
//! aucune des deux, la mesure est simplement absente (voir [`MesureGpu::disponible`]).
//!
//! La lecture ne bloque jamais : les résultats d'une image sont copiés dans un des tampons d'un
//! anneau, puis relus quand le GPU a fini (au moins une ou deux images plus tard). Le thread
//! d'interface ne fait que `poll` sans attente.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use projekt_graph::NodeId;

/// Nombre de tampons de relecture en vol : l'image lue a au plus ce retard.
const ANNEAU: usize = 3;
/// Marqueurs maximum par image (un de départ, un par nœud recalculé).
const MARQUEURS_MAX: u32 = 512;

/// Fonctionnalités wgpu à demander à la création du périphérique, parmi celles de l'adaptateur.
pub fn fonctionnalites_mesure(disponibles: wgpu::Features) -> wgpu::Features {
    (wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS) & disponibles
}

/// Mesures lues pour une image.
#[derive(Debug, Clone, Default)]
pub struct MesuresImage {
    /// Temps GPU des nœuds recalculés pendant cette image.
    pub noeuds: BTreeMap<NodeId, Duration>,
    /// Temps GPU de l'image entière (du premier au dernier marqueur). Nul quand aucun nœud n'a
    /// été recalculé : il ne faut alors pas le prendre pour le coût de l'image.
    pub total: Duration,
    /// Vrai pour la mesure de la réduction des aperçus (encodeur à part, `total` seul est rempli).
    pub apercus: bool,
}

struct Tampon {
    lecture: wgpu::Buffer,
    /// Nœuds mesurés par cette image (dans l'ordre des marqueurs), ou `None` si libre.
    noeuds: Option<Vec<NodeId>>,
    /// Vrai si cette image mesure la réduction des aperçus (un seul intervalle, sans nœud).
    apercus: bool,
    pret: Arc<AtomicBool>,
    /// Vrai si `map_async` a échoué : le tampon est alors libéré à la prochaine relecture.
    echec: Arc<AtomicBool>,
}

/// Image en cours d'encodage.
pub struct ImageMesuree {
    tampon: usize,
    noeuds: Vec<NodeId>,
    apercus: bool,
}

impl ImageMesuree {
    /// Nombre de marqueurs posés : un de départ, un par nœud ou un seul de fin pour les aperçus.
    fn marqueurs(&self) -> usize {
        marqueurs(self.noeuds.len(), self.apercus)
    }
}

fn marqueurs(noeuds: usize, apercus: bool) -> usize {
    if apercus { 2 } else { noeuds + 1 }
}

pub struct MesureGpu {
    ensemble: wgpu::QuerySet,
    resolution: wgpu::Buffer,
    tampons: Vec<Tampon>,
    periode_ns: f32,
    dans_encodeur: bool,
    prochain: usize,
    /// Relectures échouées depuis la création (chaque échec libère son tampon).
    echecs: u32,
}

/// Libellé du mode de repli : chaque marqueur est alors une passe de calcul vide.
pub const MODE_PASSE: &str = "requêtes de passe";
/// Libellé du mode où les marqueurs sont écrits dans l'encodeur.
pub const MODE_ENCODEUR: &str = "requêtes dans l'encodeur";

impl MesureGpu {
    /// `None` si le périphérique n'a pas `TIMESTAMP_QUERY`.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        let f = device.features();
        if !f.contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let taille = u64::from(MARQUEURS_MAX) * wgpu::QUERY_SIZE as u64;
        let ensemble = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("projekt.temps"),
            ty: wgpu::QueryType::Timestamp,
            count: MARQUEURS_MAX,
        });
        let resolution = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("projekt.temps.resolution"),
            size: taille,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let tampons = (0..ANNEAU)
            .map(|_| Tampon {
                lecture: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("projekt.temps.lecture"),
                    size: taille,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                noeuds: None,
                apercus: false,
                pret: Arc::new(AtomicBool::new(false)),
                echec: Arc::new(AtomicBool::new(false)),
            })
            .collect();
        Some(Self {
            ensemble,
            resolution,
            tampons,
            periode_ns: queue.get_timestamp_period(),
            dans_encodeur: f.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS),
            prochain: 0,
            echecs: 0,
        })
    }

    /// Mode de mesure, pour l'affichage (voir [`MODE_PASSE`] : les durées incluent alors le coût
    /// des passes de marqueurs).
    pub fn mode(&self) -> &'static str {
        if self.dans_encodeur { MODE_ENCODEUR } else { MODE_PASSE }
    }

    /// Nombre de relectures échouées (la mesure continue sur les tampons libérés).
    pub fn echecs(&self) -> u32 {
        self.echecs
    }

    fn marquer(&self, encodeur: &mut wgpu::CommandEncoder, index: u32) {
        if self.dans_encodeur {
            encodeur.write_timestamp(&self.ensemble, index);
        } else {
            let _ = encodeur.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("projekt.temps.marqueur"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                    query_set: &self.ensemble,
                    beginning_of_pass_write_index: Some(index),
                    end_of_pass_write_index: None,
                }),
            });
        }
    }

    /// Commence la mesure d'une image : `None` si tous les tampons sont encore en vol (l'image
    /// n'est alors pas mesurée, sans rien bloquer).
    pub fn commencer(&mut self, encodeur: &mut wgpu::CommandEncoder) -> Option<ImageMesuree> {
        self.commencer_selon(encodeur, false)
    }

    /// Commence la mesure de la réduction des aperçus (encodeur à part) ; se termine par
    /// [`MesureGpu::fin_apercus`] puis [`MesureGpu::terminer`].
    pub fn commencer_apercus(&mut self, encodeur: &mut wgpu::CommandEncoder) -> Option<ImageMesuree> {
        self.commencer_selon(encodeur, true)
    }

    /// Pose le marqueur de fin de la réduction des aperçus.
    pub fn fin_apercus(&self, image: &ImageMesuree, encodeur: &mut wgpu::CommandEncoder) {
        self.marquer(encodeur, 1);
        debug_assert!(image.apercus);
    }

    fn commencer_selon(&mut self, encodeur: &mut wgpu::CommandEncoder, apercus: bool) -> Option<ImageMesuree> {
        let tampon = (0..ANNEAU).map(|i| (self.prochain + i) % ANNEAU).find(|&i| self.tampons[i].noeuds.is_none())?;
        self.prochain = (tampon + 1) % ANNEAU;
        self.marquer(encodeur, 0);
        Some(ImageMesuree { tampon, noeuds: Vec::new(), apercus })
    }

    /// Pose le marqueur de fin d'un nœud recalculé.
    pub fn noeud_termine(&self, image: &mut ImageMesuree, encodeur: &mut wgpu::CommandEncoder, noeud: NodeId) {
        let index = image.noeuds.len() as u32 + 1;
        if index >= MARQUEURS_MAX {
            return;
        }
        self.marquer(encodeur, index);
        image.noeuds.push(noeud);
    }

    /// Termine l'encodage : résolution des requêtes vers le tampon de relecture. À appeler
    /// avant `finish()`, puis [`MesureGpu::apres_soumission`] après `submit`.
    pub fn terminer(&mut self, image: &ImageMesuree, encodeur: &mut wgpu::CommandEncoder) {
        let n = image.marqueurs() as u32;
        encodeur.resolve_query_set(&self.ensemble, 0..n, &self.resolution, 0);
        encodeur.copy_buffer_to_buffer(
            &self.resolution,
            0,
            &self.tampons[image.tampon].lecture,
            0,
            u64::from(n) * wgpu::QUERY_SIZE as u64,
        );
    }

    /// Demande la relecture asynchrone du tampon (après la soumission de l'encodeur).
    pub fn apres_soumission(&mut self, image: ImageMesuree) {
        let t = &mut self.tampons[image.tampon];
        let n = image.marqueurs() as u64;
        t.apercus = image.apercus;
        t.noeuds = Some(image.noeuds);
        t.pret.store(false, Ordering::Release);
        t.echec.store(false, Ordering::Release);
        let (pret, echec) = (t.pret.clone(), t.echec.clone());
        t.lecture.slice(0..n * wgpu::QUERY_SIZE as u64).map_async(wgpu::MapMode::Read, move |r| {
            if r.is_ok() {
                pret.store(true, Ordering::Release);
            } else {
                echec.store(true, Ordering::Release);
            }
        });
    }

    /// Relit sans attendre les images dont le GPU a fini : renvoie la plus récente de chaque
    /// nature (nœuds, puis aperçus), s'il y en a.
    pub fn relever(&mut self, device: &wgpu::Device) -> Vec<MesuresImage> {
        let _ = device.poll(wgpu::PollType::Poll);
        let mut derniers: Vec<(u64, MesuresImage)> = Vec::new();
        for t in &mut self.tampons {
            if t.noeuds.is_some() && t.echec.swap(false, Ordering::AcqRel) {
                // Relecture échouée : le tampon n'est pas mappé, on le libère pour les images suivantes.
                t.noeuds = None;
                t.pret.store(false, Ordering::Release);
                self.echecs += 1;
                continue;
            }
            if t.noeuds.is_none() || !t.pret.load(Ordering::Acquire) {
                continue;
            }
            let noeuds = t.noeuds.take().unwrap_or_default();
            let n = marqueurs(noeuds.len(), t.apercus);
            let temps: Vec<u64> = {
                match t.lecture.slice(0..(n * wgpu::QUERY_SIZE as usize) as u64).get_mapped_range() {
                    Ok(vue) => vue.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().expect("8 octets"))).collect(),
                    Err(_) => Vec::new(),
                }
            };
            t.lecture.unmap();
            t.pret.store(false, Ordering::Release);
            if let Some(m) = interpreter(&noeuds, t.apercus, &temps, self.periode_ns) {
                garder_plus_recente(&mut derniers, temps[n - 1], m);
            }
        }
        derniers.sort_by_key(|(_, m)| m.apercus);
        derniers.into_iter().map(|(_, m)| m).collect()
    }
}

/// Convertit les marqueurs lus en durées ; `None` si la relecture est incomplète.
fn interpreter(noeuds: &[NodeId], apercus: bool, temps: &[u64], periode_ns: f32) -> Option<MesuresImage> {
    let n = marqueurs(noeuds.len(), apercus);
    if temps.len() < n {
        return None;
    }
    let en_duree = |a: u64, b: u64| Duration::from_nanos((b.saturating_sub(a) as f64 * f64::from(periode_ns)) as u64);
    let mut m = MesuresImage { apercus, ..Default::default() };
    if !apercus {
        for (i, id) in noeuds.iter().enumerate() {
            m.noeuds.insert(*id, en_duree(temps[i], temps[i + 1]));
        }
    }
    m.total = en_duree(temps[0], temps[n - 1]);
    Some(m)
}

/// Garde, pour chaque nature d'image, celle dont le dernier marqueur est le plus tardif.
fn garder_plus_recente(derniers: &mut Vec<(u64, MesuresImage)>, fin: u64, m: MesuresImage) {
    match derniers.iter_mut().find(|(_, d)| d.apercus == m.apercus) {
        Some(d) if fin >= d.0 => *d = (fin, m),
        Some(_) => {}
        None => derniers.push((fin, m)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: f32 = 1_000_000.0;

    #[test]
    fn les_durees_des_noeuds_sont_les_ecarts_entre_marqueurs() {
        let noeuds = [NodeId(4), NodeId(9)];
        let m = interpreter(&noeuds, false, &[100, 300, 700], 2.0).expect("complet");
        assert_eq!(m.noeuds[&NodeId(4)], Duration::from_nanos(400));
        assert_eq!(m.noeuds[&NodeId(9)], Duration::from_nanos(800));
        assert_eq!(m.total, Duration::from_nanos(1200));
        assert!(!m.apercus);
    }

    #[test]
    fn une_image_sans_noeud_recalcule_a_un_total_nul() {
        let m = interpreter(&[], false, &[500], 1.0).expect("un marqueur");
        assert!(m.noeuds.is_empty());
        assert_eq!(m.total, Duration::ZERO);
    }

    #[test]
    fn une_relecture_incomplete_est_ignoree() {
        assert!(interpreter(&[NodeId(1), NodeId(2)], false, &[1, 2], 1.0).is_none());
        assert!(interpreter(&[], true, &[1], 1.0).is_none());
    }

    #[test]
    fn les_apercus_ont_un_seul_intervalle_sans_noeud() {
        let m = interpreter(&[], true, &[10, 10 + 3 * MS as u64], 1.0).expect("complet");
        assert!(m.apercus && m.noeuds.is_empty());
        assert_eq!(m.total, Duration::from_millis(3));
    }

    #[test]
    fn un_compteur_qui_recule_donne_une_duree_nulle() {
        let m = interpreter(&[NodeId(1)], false, &[900, 100], 1.0).expect("complet");
        assert_eq!(m.total, Duration::ZERO);
    }

    #[test]
    fn la_plus_recente_de_chaque_nature_l_emporte() {
        let image = |ms: u64, apercus: bool| MesuresImage { total: Duration::from_millis(ms), apercus, ..Default::default() };
        let mut d = Vec::new();
        garder_plus_recente(&mut d, 50, image(1, false));
        garder_plus_recente(&mut d, 80, image(2, false));
        garder_plus_recente(&mut d, 60, image(3, false));
        garder_plus_recente(&mut d, 10, image(7, true));
        assert_eq!(d.len(), 2);
        assert_eq!(d.iter().find(|(_, m)| !m.apercus).map(|(_, m)| m.total), Some(Duration::from_millis(2)));
        assert_eq!(d.iter().find(|(_, m)| m.apercus).map(|(_, m)| m.total), Some(Duration::from_millis(7)));
    }
}
