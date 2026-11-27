//! `texture.image` : image PNG, JPEG ou WebP lue depuis un fichier.
//!
//! Le chemin se lit depuis le dossier du fichier projet quand il est relatif. Le fichier est
//! surveillé : s'il change (date ou taille), l'image est rechargée à chaud. En cas d'échec
//! du rechargement (fichier en cours d'écriture...), l'image précédente reste affichée,
//! l'erreur est portée par le nœud et un nouveau changement du fichier relance la lecture.

use std::path::PathBuf;
use std::time::{Instant, SystemTime};

use crate::fichiers::{Ajustement, WGSL_AJUSTEMENT, resoudre_chemin};
use crate::{Contexte, Operateur, Params, Resultat, entete, Uniformes, operateur};

/// Intervalle entre deux contrôles de la date du fichier.
const CONTROLE: std::time::Duration = std::time::Duration::from_millis(500);

const FRAGMENT: &str = r#"
// u.p = (échelle x, échelle y, 0, 0)
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let c = uv_source(in.uv, u.p.xy);
    if (!dans_source(c)) {
        return vec4<f32>(0.0);
    }
    return textureSampleLevel(image, smp, c, 0.0);
}
"#;

struct Chargee {
    /// Gardée avec sa vue (la vue seule suffit à la lecture, la texture la porte).
    _texture: wgpu::Texture,
    vue: wgpu::TextureView,
    largeur: u32,
    hauteur: u32,
}

#[derive(Default)]
struct Image {
    chemin: Option<PathBuf>,
    /// Date et taille du fichier lors de la dernière tentative de lecture.
    vu: Option<(SystemTime, u64)>,
    dernier_controle: Option<Instant>,
    chargee: Option<Chargee>,
    /// Erreur de la dernière lecture (l'image précédente reste utilisée).
    echec: Option<String>,
    /// Ce qui a été dessiné en dernier : rien à refaire tant que ça ne change pas.
    dessine: Option<Dessin>,
}

#[derive(PartialEq)]
struct Dessin {
    sortie: wgpu::Texture,
    echelle: [u32; 2],
}

fn empreinte(chemin: &std::path::Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(chemin).ok()?;
    Some((m.modified().ok()?, m.len()))
}

impl Image {
    fn charger(&mut self, ctx: &Contexte<'_>, chemin: &std::path::Path) -> Result<(), String> {
        let img = image::open(chemin).map_err(|e| format!("lecture de {} : {e}", chemin.display()))?.to_rgba8();
        let (l, h) = img.dimensions();
        let max = ctx.device.limits().max_texture_dimension_2d;
        if l > max || h > max {
            return Err(format!("image trop grande ({l}x{h}, maximum {max}x{max})"));
        }
        let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("projekt.image"),
            size: wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Valeurs telles quelles, sans conversion sRGB (comme tout le moteur).
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        ctx.queue.write_texture(
            texture.as_image_copy(),
            img.as_raw(),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * l), rows_per_image: Some(h) },
            wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
        );
        let vue = texture.create_view(&Default::default());
        self.chargee = Some(Chargee { _texture: texture, vue, largeur: l, hauteur: h });
        Ok(())
    }
}

impl Operateur for Image {
    // Le fichier est surveillé : le nœud est réévalué à chaque image (le contrôle est
    // espacé, et le résultat « inchangé » évite de recalculer les nœuds en aval).
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let sortie = ctx.texture_sortie()?;
        let fichier = ctx.params.texte("fichier");
        if fichier.trim().is_empty() {
            self.chemin = None;
            self.chargee = None;
            self.echec = None;
            ctx.effacer(&sortie.vue, [0.0; 4]);
            self.dessine = None;
            return Ok(Resultat::Image);
        }
        let chemin = resoudre_chemin(&fichier, ctx.dossier_projet);
        let maintenant = Instant::now();
        let a_controler = self.chemin.as_ref() != Some(&chemin)
            || self.dernier_controle.is_none_or(|t| maintenant.duration_since(t) >= CONTROLE);
        let mut recharge = false;
        if a_controler {
            self.dernier_controle = Some(maintenant);
            let nouveau = empreinte(&chemin);
            let autre_fichier = self.chemin.as_ref() != Some(&chemin);
            if autre_fichier || nouveau != self.vu {
                if autre_fichier {
                    self.chargee = None; // on ne garde pas l'image d'un autre fichier
                }
                self.chemin = Some(chemin.clone());
                self.vu = nouveau;
                match self.charger(ctx, &chemin) {
                    Ok(()) => {
                        self.echec = None;
                        recharge = true;
                    }
                    Err(e) => self.echec = Some(e),
                }
            }
        }
        let Some(c) = &self.chargee else {
            // Jamais lue : l'erreur est portée par le nœud, sortie transparente.
            return Err(self.echec.clone().unwrap_or_else(|| "image illisible".into()));
        };
        let ajustement = Ajustement::depuis_entier(ctx.params.entier("ajustement"));
        let echelle = ajustement.echelle((c.largeur, c.hauteur), (sortie.largeur, sortie.hauteur));
        let cle = [echelle[0].to_bits(), echelle[1].to_bits()];
        let courant = Dessin { sortie: sortie.texture.clone(), echelle: cle };
        if !recharge && self.dessine.as_ref().is_some_and(|d| d.sortie == courant.sortie && d.echelle == cle) {
            return match &self.echec {
                Some(e) => Err(e.clone()),
                None => Ok(Resultat::Inchange),
            };
        }
        let pipeline = ctx.pipeline("texture.image", &["image"], || format!("{}{}{}", entete(&["image"]), WGSL_AJUSTEMENT, FRAGMENT))?;
        let u = Uniformes::p([echelle[0], echelle[1], 0.0, 0.0]);
        ctx.dessiner(&pipeline, &sortie.vue, &u, &[&c.vue]);
        self.dessine = Some(courant);
        match &self.echec {
            // Le rechargement a échoué : l'image précédente est montrée, avec l'erreur.
            Some(e) => Err(e.clone()),
            None => Ok(Resultat::Image),
        }
    }

    fn info(&self) -> Option<String> {
        let c = self.chargee.as_ref()?;
        Some(format!("{}x{}", c.largeur, c.hauteur))
    }
}

operateur!("texture.image", Image);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn dossier(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-image-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Motif sans régularité : chaque pixel a sa couleur.
    fn motif(l: u32, h: u32) -> image::RgbaImage {
        image::RgbaImage::from_fn(l, h, |x, y| {
            image::Rgba([(x * 255 / (l - 1)) as u8, (y * 255 / (h - 1)) as u8, ((x * 7 + y * 13) % 256) as u8, 255])
        })
    }

    #[test]
    fn png_lu_au_pixel_pres() {
        let Some(mut e) = moteur() else { return };
        let d = dossier("png");
        let attendu = motif(64, 36);
        attendu.save(d.join("motif.png")).unwrap();
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "texture.image");
        param(&mut g, n, "fichier", ParamValue::Texte(d.join("motif.png").to_string_lossy().into_owned()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.erreur(n), None);
        let lu = e.read_rgba8(n).unwrap();
        assert_eq!(lu.dimensions(), (64, 36));
        for (x, y, p) in lu.enumerate_pixels() {
            assert_eq!(p, attendu.get_pixel(x, y), "pixel ({x}, {y})");
        }
        assert_eq!(e.info(n), Some("64x36"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn chemin_relatif_au_projet_et_formats() {
        let Some(mut e) = moteur() else { return };
        let d = dossier("relatif");
        std::fs::create_dir_all(d.join("media")).unwrap();
        let attendu = motif(64, 36);
        attendu.save(d.join("media/a.webp")).unwrap();
        image::DynamicImage::ImageRgba8(attendu.clone()).to_rgb8().save(d.join("media/a.jpg")).unwrap();
        e.set_dossier_projet(Some(&d));
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "texture.image");
        param(&mut g, n, "fichier", ParamValue::Texte("media/a.webp".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.erreur(n), None);
        let lu = e.read_rgba8(n).unwrap();
        assert!(lu.enumerate_pixels().all(|(x, y, p)| p == attendu.get_pixel(x, y)), "WebP sans perte");
        // JPEG : avec perte, à quelques niveaux près en moyenne.
        param(&mut g, n, "fichier", ParamValue::Texte("media/a.jpg".into()));
        e.evaluate(g.graph(), 0.1, &[n]).unwrap();
        assert_eq!(e.erreur(n), None);
        let lu = e.read_rgba8(n).unwrap();
        let ecart: u32 = lu
            .enumerate_pixels()
            .map(|(x, y, p)| (0..3).map(|i| (p.0[i] as i32 - attendu.get_pixel(x, y).0[i] as i32).unsigned_abs()).sum::<u32>())
            .sum();
        assert!(ecart / (64 * 36 * 3) < 12, "écart moyen JPEG {}", ecart / (64 * 36 * 3));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn rechargement_a_chaud() {
        let Some(mut e) = moteur() else { return };
        let d = dossier("chaud");
        let f = d.join("c.png");
        image::RgbaImage::from_pixel(64, 36, image::Rgba([255, 0, 0, 255])).save(&f).unwrap();
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "texture.image");
        param(&mut g, n, "fichier", ParamValue::Texte(f.to_string_lossy().into_owned()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.read_rgba8(n).unwrap().get_pixel(5, 5).0, [255, 0, 0, 255]);
        // Même fichier, autre contenu (taille de fichier différente) : rechargé après le délai de contrôle.
        image::RgbaImage::from_fn(64, 36, |x, _| image::Rgba([0, (x * 4) as u8, 255, 255])).save(&f).unwrap();
        std::thread::sleep(CONTROLE + std::time::Duration::from_millis(100));
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        assert_eq!(e.read_rgba8(n).unwrap().get_pixel(10, 5).0, [0, 40, 255, 255]);
        // Fichier invalide : erreur portée, dernière image conservée.
        std::fs::write(&f, b"pas une image").unwrap();
        std::thread::sleep(CONTROLE + std::time::Duration::from_millis(100));
        e.evaluate(g.graph(), 2.0, &[n]).unwrap();
        assert!(e.erreur(n).is_some());
        assert_eq!(e.read_rgba8(n).unwrap().get_pixel(10, 5).0, [0, 40, 255, 255]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn ajustements_de_l_image() {
        let Some(mut e) = moteur() else { return };
        let d = dossier("ajust");
        // Image 2:1 rouge dans la sortie 64x36 (16:9).
        image::RgbaImage::from_pixel(64, 32, image::Rgba([255, 0, 0, 255])).save(d.join("r.png")).unwrap();
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "texture.image");
        param(&mut g, n, "fichier", ParamValue::Texte(d.join("r.png").to_string_lossy().into_owned()));
        // Tout montrer : bandes transparentes en haut et en bas.
        param(&mut g, n, "ajustement", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let i = e.read_rgba8(n).unwrap();
        assert_eq!(i.get_pixel(32, 0).0[3], 0);
        assert_eq!(i.get_pixel(32, 18).0, [255, 0, 0, 255]);
        // Remplir et étirer : tout est couvert.
        for choix in [0, 2] {
            param(&mut g, n, "ajustement", ParamValue::Int(choix));
            e.evaluate(g.graph(), 0.0, &[n]).unwrap();
            let i = e.read_rgba8(n).unwrap();
            assert!(i.pixels().all(|p| p.0 == [255, 0, 0, 255]), "ajustement {choix}");
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
