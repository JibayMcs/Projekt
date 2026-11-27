//! `texture.video` : lecture d'un fichier vidéo.
//!
//! - Le décodage (NVDEC, VAAPI, D3D11VA ou logiciel, voir `HwBackend::Auto`) tourne dans un
//!   fil dédié (`projekt_video::Lecteur`) qui remplit une file d'images bornée : le fil de
//!   rendu ne décode jamais, il choisit seulement l'image à afficher.
//! - Les images arrivent en NV12 et sont téléversées en deux textures (Y en R8, UV en RG8) ;
//!   un shader les convertit en RGB (BT.709, plage limitée ou pleine selon le flux). Pas de
//!   swscale vers RGBA : c'était le goulot mesuré à l'étape 0 (docs/video-v3.md).
//! - Deux modes de temps. **Libre** : une horloge propre au nœud avance quand la lecture est
//!   active. **Calé** : la position est une fonction du temps du projet (`temps * vitesse +
//!   décalage`) et le moteur attend l'image voulue : l'export hors ligne est déterministe.

#[cfg(feature = "video")]
mod lecture {
    use std::time::{Duration, Instant};

    use projekt_video::{FrameFormat, HwBackend, Lecteur, VideoFrame};

    use crate::fichiers::{Ajustement, WGSL_AJUSTEMENT, resoudre_chemin};
    use crate::{Contexte, Operateur, Params, Resultat, Uniformes, entete, operateur};

    /// Attente maximale de l'image voulue en mode calé.
    const ATTENTE_CALE: Duration = Duration::from_secs(10);

    /// Conversion NV12 vers RGB (BT.709), plage limitée ou pleine.
    const FRAGMENT: &str = r#"
// u.p = (échelle x, échelle y, plage complète (0 ou 1), 0)
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let c = uv_source(in.uv, u.p.xy);
    if (!dans_source(c)) {
        return vec4<f32>(0.0);
    }
    var y = textureSampleLevel(luma, smp, c, 0.0).r;
    var cc = textureSampleLevel(chroma, smp, c, 0.0).rg - vec2<f32>(128.0 / 255.0);
    if (u.p.z < 0.5) {
        y = (y - 16.0 / 255.0) * (255.0 / 219.0);
        cc = cc * (255.0 / 224.0);
    }
    let r = y + 1.5748 * cc.y;
    let g = y - 0.1873 * cc.x - 0.4681 * cc.y;
    let b = y + 1.8556 * cc.x;
    return vec4<f32>(clamp(vec3<f32>(r, g, b), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;

    struct Planes {
        luma: wgpu::Texture,
        luma_vue: wgpu::TextureView,
        chroma: wgpu::Texture,
        chroma_vue: wgpu::TextureView,
        largeur: u32,
        hauteur: u32,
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
        ouvert: Option<(std::path::PathBuf, i32)>,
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
            if f.format != FrameFormat::Nv12 {
                return Err("le décodeur n'a pas fourni du NV12".into());
            }
            let (l, h) = (f.width, f.height);
            let (lc, hc) = (l.div_ceil(2), h.div_ceil(2));
            if self.plans.as_ref().is_none_or(|p| (p.largeur, p.hauteur) != (l, h)) {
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
                let luma = creer(l, h, wgpu::TextureFormat::R8Unorm, "projekt.video.y");
                let chroma = creer(lc, hc, wgpu::TextureFormat::Rg8Unorm, "projekt.video.uv");
                self.plans = Some(Planes {
                    luma_vue: luma.create_view(&Default::default()),
                    chroma_vue: chroma.create_view(&Default::default()),
                    luma,
                    chroma,
                    largeur: l,
                    hauteur: h,
                });
                self.plan += 1;
            }
            let p = self.plans.as_ref().unwrap();
            let (y, uv) = f.data.split_at(l as usize * h as usize);
            ctx.queue.write_texture(
                p.luma.as_image_copy(),
                y,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(l), rows_per_image: Some(h) },
                wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
            );
            ctx.queue.write_texture(
                p.chroma.as_image_copy(),
                uv,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(lc * 2), rows_per_image: Some(hc) },
                wgpu::Extent3d { width: lc, height: hc, depth_or_array_layers: 1 },
            );
            self.plage_complete = f.plage_complete;
            Ok(())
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
            if self.ouvert.as_ref() != Some(&(chemin.clone(), choix_hw)) {
                self.lecteur = Some(Lecteur::ouvrir(chemin.clone(), accelerateur(choix_hw)));
                self.ouvert = Some((chemin, choix_hw));
                self.plans = None;
                self.dessine = None;
                self.horloge = 0.0;
                self.dernier_instant = None;
                self.derniere_position = None;
                self.cadence = Cadence::nouvelle();
            }
            let cale = ctx.params.entier("mode_temps") == 1;
            let duree = self.lecteur.as_ref().map_or(0.0, |l| l.duree());
            let position = self.position(ctx, duree);
            self.derniere_position = Some(position);

            let lecteur = self.lecteur.as_mut().unwrap();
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
            let televersement = match lecteur.courante() {
                Some(f) if nouvelle => self.televerser(ctx, f),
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
            let echelle = ajustement.echelle((p.largeur, p.hauteur), (sortie.largeur, sortie.hauteur));
            let courant = Dessin {
                sortie: sortie.texture.clone(),
                echelle: [echelle[0].to_bits(), echelle[1].to_bits()],
                pts,
                plan: self.plan,
            };
            if !nouvelle && self.dessine.as_ref() == Some(&courant) {
                return Ok(Resultat::Inchange);
            }
            let pipeline = ctx.pipeline("texture.video", &["luma", "chroma"], || {
                format!("{}{}{}", entete(&["luma", "chroma"]), WGSL_AJUSTEMENT, FRAGMENT)
            })?;
            let u = Uniformes::p([echelle[0], echelle[1], f32::from(self.plage_complete), 0.0]);
            ctx.dessiner(&pipeline, &sortie.vue, &u, &[&p.luma_vue, &p.chroma_vue]);
            self.dessine = Some(courant);
            Ok(Resultat::Image)
        }

        fn info(&self) -> Option<String> {
            self.info.clone()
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
