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
    /// Temps GPU de l'image entière (du premier au dernier marqueur).
    pub total: Duration,
}

struct Tampon {
    lecture: wgpu::Buffer,
    /// Nœuds mesurés par cette image (dans l'ordre des marqueurs), ou `None` si libre.
    noeuds: Option<Vec<NodeId>>,
    pret: Arc<AtomicBool>,
    /// Vrai si `map_async` a échoué : le tampon est alors libéré à la prochaine relecture.
    echec: Arc<AtomicBool>,
}

/// Image en cours d'encodage.
pub struct ImageMesuree {
    tampon: usize,
    noeuds: Vec<NodeId>,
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
        let tampon = (0..ANNEAU).map(|i| (self.prochain + i) % ANNEAU).find(|&i| self.tampons[i].noeuds.is_none())?;
        self.prochain = (tampon + 1) % ANNEAU;
        self.marquer(encodeur, 0);
        Some(ImageMesuree { tampon, noeuds: Vec::new() })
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
        let n = image.noeuds.len() as u32 + 1;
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
        let n = image.noeuds.len() as u64 + 1;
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

    /// Relit sans attendre les images dont le GPU a fini : renvoie la plus récente, s'il y en a.
    pub fn relever(&mut self, device: &wgpu::Device) -> Option<MesuresImage> {
        let _ = device.poll(wgpu::PollType::Poll);
        let mut dernier: Option<(u64, MesuresImage)> = None;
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
            let n = noeuds.len() + 1;
            let temps: Vec<u64> = {
                match t.lecture.slice(0..(n * wgpu::QUERY_SIZE as usize) as u64).get_mapped_range() {
                    Ok(vue) => vue.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().expect("8 octets"))).collect(),
                    Err(_) => Vec::new(),
                }
            };
            t.lecture.unmap();
            t.pret.store(false, Ordering::Release);
            if temps.len() < n {
                continue;
            }
            let en_duree = |a: u64, b: u64| {
                Duration::from_nanos((b.saturating_sub(a) as f64 * f64::from(self.periode_ns)) as u64)
            };
            let mut m = MesuresImage::default();
            for (i, id) in noeuds.iter().enumerate() {
                m.noeuds.insert(*id, en_duree(temps[i], temps[i + 1]));
            }
            m.total = en_duree(temps[0], temps[n - 1]);
            let fin = temps[n - 1];
            if dernier.as_ref().is_none_or(|(f, _)| fin >= *f) {
                dernier = Some((fin, m));
            }
        }
        dernier.map(|(_, m)| m)
    }
}
