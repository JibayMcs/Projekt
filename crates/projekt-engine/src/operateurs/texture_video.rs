//! `texture.video` : lecture d'un fichier vidéo.
//!
//! - Le décodage (NVDEC, VAAPI, D3D11VA ou logiciel, voir `HwBackend::Auto`) tourne dans un
//!   fil dédié (`projekt_video::Lecteur`) qui remplit une file d'images bornée : le fil de
//!   rendu ne décode jamais, il choisit seulement l'image à afficher.
//! - Les images arrivent en NV12 (8 bits 4:2:0) et sont téléversées en deux textures (Y en R8,
//!   UV en RG8) ; un shader les convertit en RGB (matrice et plage du flux). Les vidéos plus
//!   larges (HEVC 10 bits matériel ou logiciel, ProRes 4:2:2 / 4:4:4, H.264 4:2:2) arrivent en
//!   `Yuv16` : échantillons de 16 bits téléversés tels quels (Y en RG8, UV entrelacé en RGBA8,
//!   octets bas et haut), reconstitués et convertis dans le shader. Pas de swscale vers RGBA :
//!   c'était le goulot mesuré à l'étape 0 (docs/video-v3.md).
//! - Rotation et rapport d'aspect des pixels du conteneur sont appliqués dans le shader.
//! - Option « vecteurs de mouvement » : seconde sortie Texture « mouvement » (RG16Float).
//! - Deux modes de temps. **Libre** : une horloge propre au nœud avance quand la lecture est
//!   active. **Calé** : la position est une fonction du temps du projet (`temps * vitesse +
//!   décalage`) et le moteur attend l'image voulue : l'export hors ligne est déterministe.

#[cfg(feature = "video")]
mod lecture {
    use std::time::{Duration, Instant};

    use projekt_video::{FrameFormat, HwBackend, Lecteur, Matrice, VideoFrame};

    use crate::fichiers::{Ajustement, WGSL_AJUSTEMENT, resoudre_chemin};
    use crate::{Contexte, Operateur, Params, Resultat, TextureNoeud, Uniformes, entete, operateur};
    use projekt_graph::FormatTexture;

    /// Attente maximale de l'image voulue en mode calé.
    const ATTENTE_CALE: Duration = Duration::from_secs(10);

    /// Conversion YUV vers RGB commune : `y` en [0, 1], `cc` (U, V) centrés sur zéro, déjà à
    /// l'échelle de la plage ; `u.q.xy` = (Kr, Kb) de la matrice.
    const CONVERSION: &str = r#"
fn yuv_vers_rgb(y: f32, cc: vec2<f32>) -> vec3<f32> {
    let kr = u.q.x;
    let kb = u.q.y;
    let kg = 1.0 - kr - kb;
    let r = y + 2.0 * (1.0 - kr) * cc.y;
    let b = y + 2.0 * (1.0 - kb) * cc.x;
    let g = (y - kr * r - kb * b) / kg;
    return clamp(vec3<f32>(r, g, b), vec3<f32>(0.0), vec3<f32>(1.0));
}
// Coordonnée dans la texture source pour la coordonnée `c` de l'image affichée : rotation du
// conteneur, matrice (a, b, c, d) de `u.r` autour du centre.
fn tourner(c: vec2<f32>) -> vec2<f32> {
    let d = c - vec2<f32>(0.5);
    return vec2<f32>(u.r.x * d.x + u.r.y * d.y, u.r.z * d.x + u.r.w * d.y) + vec2<f32>(0.5);
}
"#;

    /// NV12 (8 bits, 4:2:0).
    // u.p = (échelle x, échelle y, plage complète (0 ou 1), 0) ; u.q = (Kr, Kb, 0, 0) ; u.r = rotation
    const FRAGMENT: &str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let c0 = uv_source(in.uv, u.p.xy);
    if (!dans_source(c0)) {
        return vec4<f32>(0.0);
    }
    let c = tourner(c0);
    var y = textureSampleLevel(luma, smp, c, 0.0).r;
    var cc = textureSampleLevel(chroma, smp, c, 0.0).rg - vec2<f32>(128.0 / 255.0);
    if (u.p.z < 0.5) {
        y = (y - 16.0 / 255.0) * (255.0 / 219.0);
        cc = cc * (255.0 / 224.0);
    }
    return vec4<f32>(yuv_vers_rgb(y, cc), 1.0);
}
"#;

    /// Vidéo large : échantillons de 16 bits stockés en octets (voir le module).
    // u.p = (échelle x, échelle y, plage complète, unité) ; u.q = (Kr, Kb, 0, 0) ; u.r = rotation
    const FRAGMENT_16: &str = r#"
fn brut_y(p: vec2<i32>) -> f32 {
    let t = textureLoad(luma, p, 0);
    return round(t.r * 255.0) + 256.0 * round(t.g * 255.0);
}
fn brut_uv(p: vec2<i32>) -> vec2<f32> {
    let t = textureLoad(chroma, p, 0);
    return vec2<f32>(round(t.r * 255.0) + 256.0 * round(t.g * 255.0), round(t.b * 255.0) + 256.0 * round(t.a * 255.0));
}
fn luma_bilineaire(c: vec2<f32>) -> f32 {
    let d = vec2<f32>(textureDimensions(luma));
    let p = c * d - vec2<f32>(0.5);
    let f = fract(p);
    let i = vec2<i32>(floor(p));
    let m = vec2<i32>(d) - vec2<i32>(1);
    let a = brut_y(clamp(i, vec2<i32>(0), m));
    let b = brut_y(clamp(i + vec2<i32>(1, 0), vec2<i32>(0), m));
    let e = brut_y(clamp(i + vec2<i32>(0, 1), vec2<i32>(0), m));
    let g = brut_y(clamp(i + vec2<i32>(1, 1), vec2<i32>(0), m));
    return mix(mix(a, b, f.x), mix(e, g, f.x), f.y);
}
fn chroma_bilineaire(c: vec2<f32>) -> vec2<f32> {
    let d = vec2<f32>(textureDimensions(chroma));
    let p = c * d - vec2<f32>(0.5);
    let f = fract(p);
    let i = vec2<i32>(floor(p));
    let m = vec2<i32>(d) - vec2<i32>(1);
    let a = brut_uv(clamp(i, vec2<i32>(0), m));
    let b = brut_uv(clamp(i + vec2<i32>(1, 0), vec2<i32>(0), m));
    let e = brut_uv(clamp(i + vec2<i32>(0, 1), vec2<i32>(0), m));
    let g = brut_uv(clamp(i + vec2<i32>(1, 1), vec2<i32>(0), m));
    return mix(mix(a, b, f.x), mix(e, g, f.x), f.y);
}
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let c0 = uv_source(in.uv, u.p.xy);
    if (!dans_source(c0)) {
        return vec4<f32>(0.0);
    }
    let c = clamp(tourner(c0), vec2<f32>(0.0), vec2<f32>(1.0));
    // Valeurs ramenées à l'échelle 8 bits (16 à 235 en plage limitée).
    let echelle = 256.0 / u.p.w;
    var y = luma_bilineaire(c) * echelle;
    var cc = chroma_bilineaire(c) * echelle - vec2<f32>(128.0);
    if (u.p.z < 0.5) {
        y = (y - 16.0) / 219.0;
        cc = cc / 224.0;
    } else {
        y = y / 255.0;
        cc = cc / 255.0;
    }
    return vec4<f32>(yuv_vers_rgb(y, cc), 1.0);
}
"#;

    /// Disposition des textures de l'image courante.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Disposition {
        Nv12,
        Yuv16,
    }

    struct Planes {
        luma: wgpu::Texture,
        luma_vue: wgpu::TextureView,
        chroma: wgpu::Texture,
        chroma_vue: wgpu::TextureView,
        largeur: u32,
        hauteur: u32,
        chroma_largeur: u32,
        chroma_hauteur: u32,
        disposition: Disposition,
    }

    /// Cadence mesurée : images affichées par seconde, sur des fenêtres d'une seconde.
    struct Cadence {
        debut: Instant,
        compte: u32,
        valeur: f32,
    }

    impl Cadence {
        fn nouvelle() -> Self {
            Self { debut: Instant::now(), compte: 0, valeur: 0.0 }
        }

        fn image(&mut self) {
            self.compte += 1;
            let ecoule = self.debut.elapsed().as_secs_f32();
            if ecoule >= 1.0 {
                self.valeur = self.compte as f32 / ecoule;
                self.compte = 0;
                self.debut = Instant::now();
            }
        }
    }

    #[derive(PartialEq)]
    struct Dessin {
        sortie: wgpu::Texture,
        echelle: [u32; 2],
        pts: Option<u64>,
        plan: u64,
    }

    pub struct Video {
        lecteur: Option<Lecteur>,
        /// Fichier et accélérateur du lecteur en cours.
        ouvert: Option<(std::path::PathBuf, i32, bool)>,
        plans: Option<Planes>,
        /// Numéro du jeu de textures (change quand elles sont recréées).
        plan: u64,
        /// Horloge du mode libre : secondes de vidéo écoulées, et dernier instant mesuré.
        horloge: f64,
        dernier_instant: Option<Instant>,
        /// Dernière position affichée (conservée en pause).
        derniere_position: Option<f64>,
        cadence: Cadence,
        dessine: Option<Dessin>,
        /// Plage de l'image courante (pour le shader).
        plage_complete: bool,
        /// Disposition et paramètres de conversion de l'image courante.
        unite: f32,
        matrice: Matrice,
        /// Rotation (degrés, sens inverse des aiguilles) et rapport d'aspect des pixels.
        rotation: i32,
        sar: f64,
        /// Sortie « mouvement » : texture RG16Float propre à l'opérateur.
        mouvement: Option<TextureNoeud>,
        info: Option<String>,
    }

    impl Default for Video {
        fn default() -> Self {
            Self {
                lecteur: None,
                ouvert: None,
                plans: None,
                plan: 0,
                horloge: 0.0,
                dernier_instant: None,
                derniere_position: None,
                cadence: Cadence::nouvelle(),
                dessine: None,
                plage_complete: false,
                unite: 256.0,
                matrice: Matrice::default(),
                rotation: 0,
                sar: 1.0,
                mouvement: None,
                info: None,
            }
        }
    }

    fn accelerateur(choix: i32) -> HwBackend {
        match choix {
            1 => HwBackend::Cuda,
            2 => HwBackend::D3d11va,
            3 => HwBackend::Vaapi,
            4 => HwBackend::Aucun,
            _ => HwBackend::Auto,
        }
    }

    fn nom_accelerateur(b: HwBackend) -> &'static str {
        match b {
            HwBackend::Cuda => "NVDEC (CUDA)",
            HwBackend::D3d11va => "D3D11VA",
            HwBackend::Vaapi => "VAAPI",
            HwBackend::Aucun => "logiciel",
            HwBackend::Auto => "auto",
        }
    }

    impl Video {
        fn televerser(&mut self, ctx: &Contexte<'_>, f: &VideoFrame) -> Result<(), String> {
            let (disposition, l, h) = match f.format {
                FrameFormat::Nv12 => (Disposition::Nv12, f.width, f.height),
                FrameFormat::Yuv16 => (Disposition::Yuv16, f.width, f.height),
                FrameFormat::Rgba => return Err("le décodeur n'a pas fourni du YUV".into()),
            };
            let (lc, hc) = match disposition {
                Disposition::Nv12 => (l.div_ceil(2), h.div_ceil(2)),
                Disposition::Yuv16 => (f.chroma_largeur, f.chroma_hauteur),
            };
            let identique = |p: &Planes| {
                (p.largeur, p.hauteur, p.chroma_largeur, p.chroma_hauteur, p.disposition) == (l, h, lc, hc, disposition)
            };
            if !self.plans.as_ref().is_some_and(identique) {
                let max = ctx.device.limits().max_texture_dimension_2d;
                if l > max || h > max {
                    return Err(format!("vidéo trop grande ({l}x{h}, maximum {max}x{max})"));
                }
                let creer = |largeur, hauteur, format, label| {
                    ctx.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d { width: largeur, height: hauteur, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                    })
                };
                let (fl, fc) = match disposition {
                    Disposition::Nv12 => (wgpu::TextureFormat::R8Unorm, wgpu::TextureFormat::Rg8Unorm),
                    // Octets bas et haut de chaque échantillon de 16 bits.
                    Disposition::Yuv16 => (wgpu::TextureFormat::Rg8Unorm, wgpu::TextureFormat::Rgba8Unorm),
                };
                let luma = creer(l, h, fl, "projekt.video.y");
                let chroma = creer(lc, hc, fc, "projekt.video.uv");
                self.plans = Some(Planes {
                    luma_vue: luma.create_view(&Default::default()),
                    chroma_vue: chroma.create_view(&Default::default()),
                    luma,
                    chroma,
                    largeur: l,
                    hauteur: h,
                    chroma_largeur: lc,
                    chroma_hauteur: hc,
                    disposition,
                });
                self.plan += 1;
            }
            let p = self.plans.as_ref().unwrap();
            let (octets_y, octets_uv) = match disposition {
                Disposition::Nv12 => (1u32, 2u32),
                Disposition::Yuv16 => (2, 4),
            };
            let taille_y = (l * h * octets_y) as usize;
            if f.data.len() < taille_y + (lc * hc * octets_uv) as usize {
                return Err("image vidéo incomplète".into());
            }
            let (y, uv) = f.data.split_at(taille_y);
            ctx.queue.write_texture(
                p.luma.as_image_copy(),
                y,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(l * octets_y), rows_per_image: Some(h) },
                wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
            );
            ctx.queue.write_texture(
                p.chroma.as_image_copy(),
                uv,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(lc * octets_uv), rows_per_image: Some(hc) },
                wgpu::Extent3d { width: lc, height: hc, depth_or_array_layers: 1 },
            );
            self.plage_complete = f.plage_complete;
            self.unite = f.unite;
            self.matrice = f.matrice;
            Ok(())
        }

        /// Téléverse le champ de mouvement de l'image (RG16Float, un texel par cellule).
        fn televerser_mouvement(&mut self, ctx: &Contexte<'_>, f: &VideoFrame) {
            let Some(champ) = &f.mouvement else { return };
            let (l, h) = (champ.largeur, champ.hauteur);
            if self.mouvement.as_ref().is_none_or(|t| (t.largeur, t.hauteur) != (l, h)) {
                let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("projekt.video.mouvement"),
                    size: wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rg16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let vue = texture.create_view(&Default::default());
                // Le format est indicatif : la texture est du RG16Float (voir `textures_secondaires`).
                self.mouvement = Some(TextureNoeud { texture, vue, largeur: l, hauteur: h, format: FormatTexture::Rgba16Float });
            }
            let t = self.mouvement.as_ref().unwrap();
            ctx.queue.write_texture(
                t.texture.as_image_copy(),
                &champ.en_f16(),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(l * 4), rows_per_image: Some(h) },
                wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
            );
        }

        /// Taille d'affichage de la source : rapport d'aspect des pixels et rotation appliqués.
        fn taille_affichee(&self, largeur: u32, hauteur: u32) -> (u32, u32) {
            let l = (largeur as f64 * self.sar.max(1e-3)).round().max(1.0) as u32;
            if self.rotation % 180 == 90 { (hauteur, l) } else { (l, hauteur) }
        }

        /// Matrice de rotation (a, b, c, d) du shader : voir `tourner`.
        fn matrice_rotation(&self) -> [f32; 4] {
            match self.rotation.rem_euclid(360) {
                90 => [0.0, -1.0, 1.0, 0.0],
                180 => [-1.0, 0.0, 0.0, -1.0],
                270 => [0.0, 1.0, -1.0, 0.0],
                _ => [1.0, 0.0, 0.0, 1.0],
            }
        }

        /// Position voulue dans la vidéo (secondes), selon le mode de temps.
        fn position(&mut self, ctx: &Contexte<'_>, duree: f64) -> f64 {
            let lecture = ctx.params.booleen("lecture");
            let vitesse = ctx.params.float("vitesse") as f64;
            let decalage = ctx.params.float("decalage") as f64;
            let cale = ctx.params.entier("mode_temps") == 1;
            let maintenant = Instant::now();
            let dt = self.dernier_instant.map_or(0.0, |t| maintenant.duration_since(t).as_secs_f64());
            self.dernier_instant = Some(maintenant);
            let mut pos = if cale {
                match (lecture, self.derniere_position) {
                    // En pause, la position reste où elle était.
                    (false, Some(p)) => p,
                    _ => ctx.temps as f64 * vitesse + decalage,
                }
            } else {
                if lecture {
                    self.horloge += dt * vitesse;
                }
                decalage + self.horloge
            };
            if duree > 0.0 {
                pos = if ctx.params.booleen("boucle") { pos.rem_euclid(duree) } else { pos.clamp(0.0, duree) };
            }
            pos.max(0.0)
        }

        fn texte_info(&self) -> Option<String> {
            let l = self.lecteur.as_ref()?;
            let Some(i) = l.info() else {
                return l.erreur().is_none().then(|| "ouverture...".to_string());
            };
            let cadence = if self.cadence.valeur > 0.0 { format!("{:.1}", self.cadence.valeur) } else { "--".into() };
            let mut t = format!(
                "{} | {}x{} | {} | {cadence} i/s affichées (source {:.2})",
                nom_accelerateur(i.backend),
                i.width,
                i.height,
                i.codec,
                i.fps
            );
            if let Some(p) = &self.plans
                && p.disposition == Disposition::Yuv16
            {
                t.push_str(&format!(" | YUV 16 bits, chroma {}x{}", p.chroma_largeur, p.chroma_hauteur));
            }
            if i.rotation != 0 {
                t.push_str(&format!(" | rotation {} deg", i.rotation));
            }
            if i.mouvement {
                t.push_str(" | vecteurs de mouvement");
            }
            if !i.notes.is_empty() {
                t.push_str(&format!("\n{}", i.notes.join(" ; ")));
            }
            Some(t)
        }
    }

    impl Operateur for Video {
        fn temporel(&self, params: &Params<'_>) -> bool {
            // L'ouverture et l'arrivée des premières images se font dans le fil de décodage.
            params.booleen("lecture")
                || params.entier("mode_temps") == 1
                || self.lecteur.as_ref().is_some_and(|l| l.en_ouverture() || l.courante().is_none())
        }

        fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
            let sortie = ctx.texture_sortie()?;
            let fichier = ctx.params.texte("fichier");
            if fichier.trim().is_empty() {
                self.lecteur = None;
                self.ouvert = None;
                self.plans = None;
                self.info = None;
                ctx.effacer(&sortie.vue, [0.0; 4]);
                self.dessine = None;
                return Ok(Resultat::Image);
            }
            let chemin = resoudre_chemin(&fichier, ctx.dossier_projet);
            let choix_hw = ctx.params.entier("acceleration");
            let mouvement = ctx.params.booleen("vecteurs_mouvement");
            if self.ouvert.as_ref() != Some(&(chemin.clone(), choix_hw, mouvement)) {
                // Même fichier (seuls l'accélérateur ou les vecteurs changent) : la lecture
                // reprend à la position où elle en était.
                let meme_fichier = self.ouvert.as_ref().is_some_and(|(c, _, _)| *c == chemin);
                let reprise = self.derniere_position;
                self.lecteur = Some(Lecteur::ouvrir_avec(chemin.clone(), accelerateur(choix_hw), mouvement));
                self.ouvert = Some((chemin, choix_hw, mouvement));
                self.plans = None;
                self.dessine = None;
                self.horloge = if meme_fichier { reprise.unwrap_or(0.0) - ctx.params.float("decalage") as f64 } else { 0.0 };
                self.dernier_instant = None;
                self.derniere_position = if meme_fichier { reprise } else { None };
                self.cadence = Cadence::nouvelle();
                self.mouvement = None;
            }
            if !mouvement {
                self.mouvement = None;
            }
            let cale = ctx.params.entier("mode_temps") == 1;
            let duree = self.lecteur.as_ref().map_or(0.0, |l| l.duree());
            let position = self.position(ctx, duree);
            self.derniere_position = Some(position);

            let lecteur = self.lecteur.as_mut().unwrap();
            lecteur.definir_boucle(ctx.params.booleen("boucle"));
            // En mode calé, le moteur attend l'image voulue (ouverture comprise).
            let nouvelle = lecteur.avancer_vers(position, cale.then_some(ATTENTE_CALE));
            if let Some(e) = lecteur.erreur() {
                let e = e.to_string();
                self.info = None;
                return Err(e);
            }
            if nouvelle {
                self.cadence.image();
            }
            // L'image courante reste dans le lecteur : on la téléverse sans la copier.
            let lecteur = self.lecteur.take().unwrap();
            if let Some(i) = lecteur.info() {
                (self.rotation, self.sar) = (i.rotation, i.sar);
            }
            let televersement = match lecteur.courante() {
                Some(f) if nouvelle => {
                    self.televerser_mouvement(ctx, f);
                    self.televerser(ctx, f)
                }
                _ => Ok(()),
            };
            let pts = lecteur.courante().and_then(|f| f.pts_secondes).map(|s| (s * 1e6) as u64);
            self.lecteur = Some(lecteur);
            televersement?;
            self.info = self.texte_info();
            let Some(p) = &self.plans else {
                // Pas encore d'image (ouverture en cours) : sortie transparente.
                return Ok(Resultat::Inchange);
            };
            let ajustement = Ajustement::depuis_entier(ctx.params.entier("ajustement"));
            let echelle = ajustement.echelle(self.taille_affichee(p.largeur, p.hauteur), (sortie.largeur, sortie.hauteur));
            let courant = Dessin {
                sortie: sortie.texture.clone(),
                echelle: [echelle[0].to_bits(), echelle[1].to_bits()],
                pts,
                plan: self.plan,
            };
            if !nouvelle && self.dessine.as_ref() == Some(&courant) {
                return Ok(Resultat::Inchange);
            }
            let large = p.disposition == Disposition::Yuv16;
            let pipeline = ctx.pipeline(if large { "texture.video.16" } else { "texture.video" }, &["luma", "chroma"], || {
                let fragment = if large { FRAGMENT_16 } else { FRAGMENT };
                format!("{}{}{}{}", entete(&["luma", "chroma"]), WGSL_AJUSTEMENT, CONVERSION, fragment)
            })?;
            let (kr, kb) = self.matrice.coefficients();
            let u = Uniformes {
                p: [echelle[0], echelle[1], f32::from(self.plage_complete), if large { self.unite } else { 256.0 }],
                q: [kr, kb, 0.0, 0.0],
                r: self.matrice_rotation(),
                ..Default::default()
            };
            ctx.dessiner(&pipeline, &sortie.vue, &u, &[&p.luma_vue, &p.chroma_vue]);
            self.dessine = Some(courant);
            Ok(Resultat::Image)
        }

        fn info(&self) -> Option<String> {
            self.info.clone()
        }

        /// Prêt dès qu'une image est affichable, ou en erreur (pas d'attente possible), ou sans
        /// fichier : tant que le décodeur n'a pas fourni sa première image, le nœud ne l'est pas.
        fn pret(&self) -> bool {
            self.plans.is_some() || self.lecteur.as_ref().is_none_or(|l| l.erreur().is_some())
        }

        fn textures_secondaires(&self) -> Vec<(String, TextureNoeud)> {
            self.mouvement.iter().map(|t| ("mouvement".to_string(), t.clone())).collect()
        }
    }

    operateur!("texture.video", Video);
}

/// Sans la feature `video`, le type de nœud existe (les projets s'ouvrent) mais ne lit rien.
#[cfg(not(feature = "video"))]
mod lecture {
    use crate::{Contexte, Operateur, Resultat, operateur};

    #[derive(Default)]
    struct Video;

    impl Operateur for Video {
        fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
            let sortie = ctx.texture_sortie()?;
            ctx.effacer(&sortie.vue, [0.0; 4]);
            Err("lecture vidéo non compilée (feature cargo `video`, voir docs/video-v3.md)".into())
        }
    }

    operateur!("texture.video", Video);
}

#[cfg(all(test, feature = "video"))]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn dossier(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-video-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Mire `testsrc2` générée par le binaire `ffmpeg` (rien de lourd dans le dépôt). `None`
    /// si ffmpeg est absent : le test est alors sauté.
    fn mire(d: &Path, nom: &str, taille: &str, fps: u32, secondes: u32) -> Option<PathBuf> {
        let sortie = d.join(nom);
        let codec = |c: &str| {
            Command::new("ffmpeg")
                .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"])
                .arg(format!("testsrc2=size={taille}:rate={fps}"))
                .args(["-t", &secondes.to_string(), "-c:v", c, "-pix_fmt", "yuv420p"])
                .args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"])
                .args(["-g", "15"])
                .arg(&sortie)
                .status()
                .is_ok_and(|s| s.success())
        };
        // libx264 si disponible, sinon MPEG-4 partie 2 (toujours présent).
        if codec("libx264") || codec("mpeg4") { Some(sortie) } else { None }
    }

    fn noeud_video(g: &mut History, fichier: &Path, acceleration: i32, cale: bool, l: i32, h: i32) -> NodeId {
        let n = ajouter(g, "texture.video");
        param(g, n, "fichier", ParamValue::Texte(fichier.to_string_lossy().into_owned()));
        param(g, n, "acceleration", ParamValue::Int(acceleration));
        param(g, n, "mode_temps", ParamValue::Int(cale as i32));
        param(g, n, "boucle", ParamValue::Bool(false));
        param(g, n, "tex_resolution", ParamValue::Int(2));
        param(g, n, "tex_largeur", ParamValue::Int(l));
        param(g, n, "tex_hauteur", ParamValue::Int(h));
        param(g, n, "tex_format", ParamValue::Int(1)); // RGBA 8 bits : comparaisons exactes
        n
    }

    #[test]
    fn la_mire_est_decodee_et_convertie_en_rgb() {
        let Some(mut e) = moteur() else { return };
        let d = dossier("mire");
        let Some(video) = mire(&d, "mire.mp4", "320x180", 30, 2) else {
            eprintln!("test sauté : ffmpeg introuvable");
            return;
        };
        // Référence : première image convertie par ffmpeg (BT.709, plage limitée).
        let reference = d.join("ref.png");
        let ok = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(&video)
            .args(["-frames:v", "1", "-vf", "scale=in_color_matrix=bt709:in_range=tv:out_range=pc:flags=accurate_rnd+full_chroma_int,format=rgb24"])
            .arg(&reference)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "ffmpeg n'a pas extrait l'image de référence");
        let attendu = image::open(&reference).unwrap().to_rgba8();

        for (acceleration, nom) in [(0, "auto"), (4, "logiciel")] {
            let mut g = History::new(Graph::new());
            let n = noeud_video(&mut g, &video, acceleration, true, 320, 180);
            e.evaluate(g.graph(), 0.0, &[n]).unwrap();
            assert_eq!(e.erreur(n), None, "accélérateur {nom}");
            let lu = e.read_rgba8(n).unwrap();
            assert_eq!(lu.dimensions(), (320, 180));
            // Écart moyen par canal : la conversion de chroma de ffmpeg (bicubique) diffère
            // un peu de notre filtrage bilinéaire, surtout sur les bords des motifs.
            let total: u64 = lu
                .enumerate_pixels()
                .map(|(x, y, p)| (0..3).map(|i| p.0[i].abs_diff(attendu.get_pixel(x, y).0[i]) as u64).sum::<u64>())
                .sum();
            let moyen = total as f64 / (320.0 * 180.0 * 3.0);
            assert!(moyen < 4.0, "écart moyen {moyen:.2} avec l'accélérateur {nom}");
            // La mire n'est pas uniforme.
            let premier = lu.get_pixel(0, 0).0;
            assert!(lu.pixels().any(|p| p.0[..3].iter().zip(&premier).any(|(a, b)| a.abs_diff(*b) > 40)));
            // L'information du nœud annonce accélérateur, résolution et cadence.
            let info = e.info(n).expect("information du nœud");
            assert!(info.contains("320x180") && info.contains("i/s"), "{info}");
            eprintln!("{nom} : écart moyen {moyen:.2} ; {info}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// Lit l'image du nœud calé à l'instant `t`.
    fn image_a(e: &mut crate::Engine, g: &History, n: NodeId, t: f32) -> image::RgbaImage {
        e.evaluate(g.graph(), t, &[n]).unwrap();
        assert_eq!(e.erreur(n), None);
        e.read_rgba8(n).unwrap()
    }

    #[test]
    fn le_mode_cale_est_deterministe() {
        let Some(mut a) = moteur() else { return };
        let mut b = moteur().unwrap();
        let d = dossier("cale");
        let Some(video) = mire(&d, "cale.mp4", "160x90", 30, 3) else {
            eprintln!("test sauté : ffmpeg introuvable");
            return;
        };
        let instants: Vec<f32> = (0..=14).map(|i| i as f32 * 0.1).collect();
        for acceleration in [0, 4] {
            let mut g = History::new(Graph::new());
            let n = noeud_video(&mut g, &video, acceleration, true, 160, 90);
            // Lecture séquentielle (export image par image) : une image par instant.
            let sequence: Vec<_> = instants.iter().map(|t| image_a(&mut a, &g, n, *t)).collect();
            // Autre moteur, autre ordre : sauts en arrière puis en avant (seek).
            let mut ordre: Vec<usize> = (0..instants.len()).rev().collect();
            ordre.rotate_left(5);
            for i in ordre {
                let img = image_a(&mut b, &g, n, instants[i]);
                assert!(img == sequence[i], "t = {} : image différente (accélérateur {acceleration})", instants[i]);
            }
            // Même instant redemandé : même image.
            assert!(image_a(&mut b, &g, n, 0.7) == sequence[7]);
            assert!(image_a(&mut b, &g, n, 0.7) == sequence[7]);
            // Les images varient bien avec le temps (compteur de la mire).
            assert!(sequence[0] != sequence[10], "la vidéo n'avance pas");
            assert!(sequence[3] != sequence[4]);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn mode_libre_sans_fichier_et_fichier_absent() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "texture.video");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.erreur(n), None); // pas de fichier : sortie transparente
        param(&mut g, n, "fichier", ParamValue::Texte("/introuvable/x.mp4".into()));
        for i in 0..200 {
            e.evaluate(g.graph(), i as f32 * 0.01, &[n]).unwrap();
            if e.erreur(n).is_some() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("l'erreur d'ouverture n'est jamais remontée");
    }

    fn ffmpeg_ok(args: &[&str]) -> bool {
        Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(args)
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Génère une mire `testsrc2` avec les options d'encodage données ; `None` si ffmpeg ou
    /// l'encodeur manque.
    fn mire_encodee(d: &Path, nom: &str, taille: &str, fps: u32, secondes: f32, encodage: &[&str]) -> Option<PathBuf> {
        let sortie = d.join(nom);
        let source = format!("testsrc2=size={taille}:rate={fps}");
        let t = secondes.to_string();
        let mut args = vec!["-f", "lavfi", "-i", &source, "-t", &t];
        args.extend_from_slice(encodage);
        args.extend_from_slice(&["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"]);
        let chemin = sortie.to_string_lossy().into_owned();
        args.push(&chemin);
        ffmpeg_ok(&args).then_some(sortie)
    }

    const HEVC_10: &[&str] =
        &["-c:v", "libx265", "-preset", "ultrafast", "-x265-params", "log-level=error", "-pix_fmt", "yuv420p10le", "-profile:v", "main10"];
    const PRORES_422: &[&str] = &["-c:v", "prores_ks", "-profile:v", "3", "-pix_fmt", "yuv422p10le"];
    const H264_8: &[&str] = &["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"];

    /// Image de référence : première image décodée par ffmpeg (rotation automatique comprise),
    /// ramenée à `l` x `h` en RGB (BT.709, plage limitée vers pleine).
    fn reference_rgb(video: &Path, d: &Path, l: u32, h: u32) -> image::RgbaImage {
        let png = d.join(format!("ref-{l}x{h}.png"));
        let filtre = format!("scale={l}:{h}:in_color_matrix=bt709:in_range=tv:out_range=pc:flags=area+accurate_rnd+full_chroma_int,format=rgb24");
        assert!(ffmpeg_ok(&["-i", video.to_str().unwrap(), "-frames:v", "1", "-vf", &filtre, png.to_str().unwrap()]), "référence ffmpeg");
        image::open(&png).unwrap().to_rgba8()
    }

    /// Écart moyen par canal entre les moyennes de blocs de `bloc` pixels de côté : insensible
    /// au filtrage, sensible aux couleurs, à l'orientation et à la place des éléments.
    fn ecart_par_blocs(a: &image::RgbaImage, b: &image::RgbaImage, bloc: u32) -> f64 {
        assert_eq!(a.dimensions(), b.dimensions());
        let (l, h) = a.dimensions();
        let (mut total, mut compte) = (0.0, 0);
        for by in 0..h / bloc {
            for bx in 0..l / bloc {
                let moyenne = |img: &image::RgbaImage| {
                    let mut m = [0.0f64; 3];
                    for y in 0..bloc {
                        for x in 0..bloc {
                            let p = img.get_pixel(bx * bloc + x, by * bloc + y).0;
                            for c in 0..3 {
                                m[c] += f64::from(p[c]);
                            }
                        }
                    }
                    m.map(|v| v / f64::from(bloc * bloc))
                };
                let (ma, mb) = (moyenne(a), moyenne(b));
                total += (0..3).map(|c| (ma[c] - mb[c]).abs()).sum::<f64>();
                compte += 3;
            }
        }
        total / f64::from(compte)
    }

    #[test]
    fn les_videos_uhd_10_bits_et_prores_sont_converties_en_rgb() {
        let Some(mut e) = moteur() else { return };
        let d = dossier("uhd-formats");
        let cas: [(&str, &str, &[&str], &str); 3] = [
            ("hevc10.mp4", "HEVC Main 10", HEVC_10, "YUV 16 bits"),
            ("prores.mov", "ProRes 422", PRORES_422, "YUV 16 bits"),
            ("h264.mp4", "H.264 8 bits", H264_8, ""),
        ];
        for (fichier, nom, encodage, attendu_info) in cas {
            let Some(video) = mire_encodee(&d, fichier, "3840x2160", 24, 0.25, encodage) else {
                eprintln!("{nom} : test sauté (ffmpeg ou encodeur absent)");
                continue;
            };
            let reference = reference_rgb(&video, &d, 960, 540);
            for (acceleration, accel) in [(0, "auto"), (4, "logiciel")] {
                let mut g = History::new(Graph::new());
                let n = noeud_video(&mut g, &video, acceleration, true, 960, 540);
                e.evaluate(g.graph(), 0.0, &[n]).unwrap();
                assert_eq!(e.erreur(n), None, "{nom} ({accel})");
                let lu = e.read_rgba8(n).unwrap();
                let ecart = ecart_par_blocs(&lu, &reference, 30);
                let info = e.info(n).unwrap_or("").to_string();
                eprintln!("{nom} ({accel}) : écart moyen {ecart:.2} ; {info}");
                assert!(ecart < 6.0, "{nom} ({accel}) : écart moyen {ecart:.2} avec ffmpeg\n{info}");
                assert!(info.contains("3840x2160") && info.contains(attendu_info), "{info}");
                // La mire n'est pas uniforme (les pixels viennent bien de la vidéo).
                let premier = lu.get_pixel(0, 0).0;
                assert!(lu.pixels().any(|p| p.0[..3].iter().zip(&premier).any(|(a, b)| a.abs_diff(*b) > 40)));
            }
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn la_rotation_du_conteneur_est_appliquee() {
        let Some(mut e) = moteur() else { return };
        let d = dossier("rotation");
        // Moitié haute rouge, moitié basse bleue.
        let base = d.join("base.mp4");
        if !ffmpeg_ok(&[
            "-f", "lavfi", "-i", "color=c=red:size=320x90:rate=25", "-f", "lavfi", "-i", "color=c=blue:size=320x90:rate=25",
            "-filter_complex", "[0][1]vstack", "-t", "0.4", "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
            "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv", base.to_str().unwrap(),
        ]) {
            eprintln!("test sauté : ffmpeg ou libx264 absent");
            return;
        }
        for angle in ["90", "180", "270"] {
            let tourne = d.join(format!("tourne{angle}.mp4"));
            if !ffmpeg_ok(&["-display_rotation", angle, "-i", base.to_str().unwrap(), "-c", "copy", tourne.to_str().unwrap()]) {
                eprintln!("test sauté : ffmpeg sans -display_rotation");
                return;
            }
            let (l, h) = if angle == "180" { (320, 180) } else { (180, 320) };
            let reference = reference_rgb(&tourne, &d, l, h);
            let mut g = History::new(Graph::new());
            let n = noeud_video(&mut g, &tourne, 4, true, l as i32, h as i32);
            param(&mut g, n, "ajustement", ParamValue::Int(2)); // étirer : toute l'image affichée
            e.evaluate(g.graph(), 0.0, &[n]).unwrap();
            assert_eq!(e.erreur(n), None);
            let lu = e.read_rgba8(n).unwrap();
            let ecart = ecart_par_blocs(&lu, &reference, 10);
            assert!(ecart < 12.0, "rotation {angle} : écart moyen {ecart:.2} avec la rotation automatique de ffmpeg");
            assert!(e.info(n).unwrap().contains(&format!("rotation {angle}")));
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn la_sortie_mouvement_est_exposee_avec_l_option() {
        let Some(mut e) = moteur() else { return };
        let d = dossier("mouvement");
        let video = d.join("mv.mp4");
        // Une mire qui défile de 10 pixels vers la droite à chaque image.
        if !ffmpeg_ok(&[
            "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25", "-f", "lavfi", "-i", "color=c=gray:size=320x180:rate=25",
            "-filter_complex", "[1][0]overlay=x='10*n':y=40:eval=frame,crop=320:180:0:0", "-t", "1", "-c:v", "libx264", "-preset", "medium",
            "-bf", "0", "-g", "50", "-pix_fmt", "yuv420p", video.to_str().unwrap(),
        ]) {
            eprintln!("test sauté : ffmpeg ou libx264 absent");
            return;
        }
        let mut g = History::new(Graph::new());
        let n = noeud_video(&mut g, &video, 0, true, 320, 180);
        // Option désactivée : la sortie « mouvement » n'a pas de texture.
        e.evaluate(g.graph(), 0.2, &[n]).unwrap();
        assert!(e.texture_port(n, "mouvement").is_none());
        assert!(e.texture_port(n, "sortie").is_some());
        // Activée : texture RG16Float, une cellule de 8 pixels par texel, étalée sur l'image.
        param(&mut g, n, "vecteurs_mouvement", ParamValue::Bool(true));
        for i in 1..=8 {
            e.evaluate(g.graph(), 0.2 + i as f32 / 25.0, &[n]).unwrap();
        }
        assert_eq!(e.erreur(n), None);
        let info = e.info(n).unwrap();
        assert!(info.contains("logiciel") && info.contains("vecteurs de mouvement"), "{info}");
        let tex = e.texture_port(n, "mouvement").expect("sortie mouvement");
        assert_eq!(tex.texture.format(), wgpu::TextureFormat::Rg16Float);
        assert_eq!((tex.largeur, tex.hauteur), (40, 23));
        let (l, h, valeurs) = e.read_rg16f(n, "mouvement").unwrap();
        assert_eq!((l, h), (40, 23));
        let non_nuls: Vec<f32> = valeurs.chunks_exact(2).filter(|v| v[0] != 0.0 || v[1] != 0.0).map(|v| v[0]).collect();
        assert!(non_nuls.len() > 20, "{} cellules en mouvement", non_nuls.len());
        let moyenne = non_nuls.iter().sum::<f32>() / non_nuls.len() as f32;
        assert!(moyenne > 3.0, "déplacement horizontal moyen {moyenne:.2} (attendu vers +10)");
        // La sortie principale reste l'image : elle n'est pas écrasée par le champ de mouvement.
        assert_eq!(e.taille(n), Some((320, 180)));

        // Un nœud en aval relié au port « mouvement » reçoit le champ, pas l'image.
        let m = ajouter(&mut g, "texture.mix");
        g.apply(projekt_graph::Command::Connect { from: (n, "mouvement".into()), to: (m, "a".into()) }).unwrap();
        g.apply(projekt_graph::Command::Connect { from: (n, "mouvement".into()), to: (m, "b".into()) }).unwrap();
        param(&mut g, m, "facteur", ParamValue::Float(0.0));
        param(&mut g, m, "tex_format", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.2 + 8.0 / 25.0, &[m]).unwrap();
        let img = e.read_rgba8(m).unwrap();
        // Rouge = déplacement horizontal (saturé), bleu = 0, alpha = 1 (RG16Float).
        assert!(img.pixels().any(|p| p.0[0] > 200 && p.0[2] == 0 && p.0[3] == 255));
        let _ = std::fs::remove_dir_all(d);
    }

    /// Lecture longue en boucle dans le nœud (mode libre) : aucune erreur, l'image avance,
    /// et le saut du dernier au premier tour ne vide pas l'affichage.
    #[test]
    fn la_boucle_du_noeud_enchaine_sans_trou() {
        let Some(mut e) = moteur() else { return };
        let d = dossier("boucle");
        let Some(video) = mire_encodee(&d, "boucle.mp4", "160x90", 25, 1.0, H264_8) else {
            eprintln!("test sauté : ffmpeg absent");
            return;
        };
        let mut g = History::new(Graph::new());
        let n = noeud_video(&mut g, &video, 4, true, 160, 90);
        param(&mut g, n, "boucle", ParamValue::Bool(true));
        let mut precedente: Option<image::RgbaImage> = None;
        for i in 0..80 {
            e.evaluate(g.graph(), i as f32 / 25.0, &[n]).unwrap();
            assert_eq!(e.erreur(n), None);
            let img = e.read_rgba8(n).unwrap();
            assert!(img.pixels().any(|p| p.0[3] == 255), "image vide à l'instant {i}");
            if let Some(p) = &precedente {
                assert!(*p != img, "l'image n'avance pas à l'instant {i}");
            }
            precedente = Some(img);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// Cadences UHD du nœud (non lancée par défaut) : génère H.264 8 bits, HEVC 10 bits et ProRes
    /// 422 en 4K à 24 / 25 / 30 / 60 i/s et mesure les images par seconde que le nœud tient
    /// (sortie 1920x1080, mode calé, en boucle). `PROJEKT_VIDEO_UHD=chemin_du_rapport` écrit
    /// aussi le tableau dans ce fichier.
    /// `cargo test -p projekt-engine --features video --release mesure_uhd -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn mesure_uhd() {
        let Some(mut e) = moteur() else { return };
        let d = dossier("uhd");
        let formats: [(&str, &[&str], &str); 3] =
            [("h264", H264_8, "mp4"), ("hevc10", HEVC_10, "mp4"), ("prores422", PRORES_422, "mov")];
        let mut rapport = String::new();
        for (nom, encodage, ext) in formats {
            for fps in [24u32, 25, 30, 60] {
                let secondes = if nom == "prores422" { 1.0 } else { 2.0 };
                let Some(video) = mire_encodee(&d, &format!("{nom}-{fps}.{ext}"), "3840x2160", fps, secondes, encodage) else {
                    println!("MESURE {nom} {fps} : encodeur absent");
                    break;
                };
                for (acceleration, accel) in [(0, "auto"), (4, "logiciel")] {
                    let mut g = History::new(Graph::new());
                    let n = noeud_video(&mut g, &video, acceleration, true, 1920, 1080);
                    param(&mut g, n, "boucle", ParamValue::Bool(true));
                    param(&mut g, n, "tex_format", ParamValue::Int(0));
                    let t0 = std::time::Instant::now();
                    e.evaluate(g.graph(), 0.0, &[n]).unwrap();
                    let ouverture = t0.elapsed();
                    assert_eq!(e.erreur(n), None, "{nom} {fps} {accel}");
                    let images = 240;
                    let debut = std::time::Instant::now();
                    for i in 1..=images {
                        e.evaluate(g.graph(), i as f32 / fps as f32, &[n]).unwrap();
                    }
                    let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
                    let duree = debut.elapsed().as_secs_f64();
                    let ligne = format!(
                        "| {nom} 4K {fps} i/s | {accel} | {:.0} i/s | {:.0} ms | {} |\n",
                        images as f64 / duree,
                        ouverture.as_secs_f64() * 1000.0,
                        e.info(n).unwrap_or("").lines().next().unwrap_or("")
                    );
                    print!("MESURE {ligne}");
                    rapport.push_str(&ligne);
                }
            }
        }
        if let Ok(chemin) = std::env::var("PROJEKT_VIDEO_UHD") {
            let _ = std::fs::write(chemin, rapport);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// Mesure de cadence (non lancée par défaut) :
    /// `PROJEKT_VIDEO_MESURE=fichier.mp4 cargo test -p projekt-engine --features video --release
    /// mesure_de_cadence -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn mesure_de_cadence() {
        let Some(mut e) = moteur() else { return };
        let Ok(fichiers) = std::env::var("PROJEKT_VIDEO_MESURE") else { return };
        for fichier in fichiers.split(',') {
            for (acceleration, nom) in [(0, "auto"), (4, "logiciel")] {
                let mut g = History::new(Graph::new());
                let n = noeud_video(&mut g, Path::new(fichier), acceleration, true, 1920, 1080);
                param(&mut g, n, "tex_format", ParamValue::Int(0));
                // Ouverture comprise dans la première évaluation (calé : on attend l'image).
                let t0 = std::time::Instant::now();
                e.evaluate(g.graph(), 0.0, &[n]).unwrap();
                let ouverture = t0.elapsed();
                assert_eq!(e.erreur(n), None);
                let images = 300;
                let debut = std::time::Instant::now();
                for i in 1..=images {
                    e.evaluate(g.graph(), i as f32 / 60.0, &[n]).unwrap();
                }
                let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
                let duree = debut.elapsed().as_secs_f64();
                println!(
                    "MESURE {fichier} {nom} : {:.0} i/s ({images} images en {duree:.2} s, ouverture {:.0} ms) | {}",
                    images as f64 / duree,
                    ouverture.as_secs_f64() * 1000.0,
                    e.info(n).unwrap_or("")
                );
            }
        }
    }
}
