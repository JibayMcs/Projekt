//! `geometrie.import_gltf` : maillages d'un fichier glTF (`.gltf` avec ses `.bin` et images,
//! ou `.glb`). Toute la scène par défaut est lue : la hiérarchie des nœuds est cuite dans les
//! sommets, les primitives triangulaires sont réunies en un seul maillage. Sans normales dans
//! le fichier, elles sont calculées (lissées). Matériau : le facteur de couleur de base de la
//! première primitive devient la couleur de l'instance, et sa texture de couleur de base
//! (première primitive texturée) celle du maillage. Les autres propriétés (métal, rugosité,
//! animations, peaux) sont ignorées.
//!
//! Le fichier est surveillé (date et taille) : une modification le recharge à chaud.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use super::geometrie_commun::{NoeudGeometrie, Producteur};
use crate::fichiers::resoudre_chemin;
use crate::geometrie::{Geometrie, ImageRgba, Instance, Maillage, Sommet, calculer_normales, echelle};
use crate::{Contexte, operateur};

/// Maillage lu et couleur de base du matériau.
struct Charge {
    maillage: Rc<Maillage>,
    couleur: [f32; 4],
}

#[derive(Default)]
struct ImportGltf {
    /// Dernier fichier lu avec succès : chemin, empreinte (date, taille) et contenu.
    charge: Option<(PathBuf, Option<(SystemTime, u64)>, Charge)>,
}

fn empreinte(chemin: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(chemin).ok()?;
    Some((m.modified().ok()?, m.len()))
}

impl Producteur for ImportGltf {
    fn produire(&mut self, ctx: &Contexte<'_>) -> Result<Geometrie, String> {
        let texte = ctx.params.texte("fichier");
        if texte.trim().is_empty() {
            return Err("aucun fichier glTF choisi".to_string());
        }
        let chemin = resoudre_chemin(&texte, ctx.dossier_projet);
        let vu = empreinte(&chemin);
        let a_jour = self.charge.as_ref().is_some_and(|(c, v, _)| *c == chemin && *v == vu && vu.is_some());
        if !a_jour {
            self.charge = None;
            let charge = charger(&chemin)?;
            self.charge = Some((chemin, vu, charge));
        }
        let (_, _, charge) = self.charge.as_ref().expect("fichier chargé");
        let e = ctx.params.float("echelle");
        Ok(Geometrie::avec_instances(
            Rc::clone(&charge.maillage),
            vec![Instance { matrice: echelle([e, e, e]), couleur: charge.couleur }],
        ))
    }

    /// Un fichier modifié sur le disque est relu.
    fn cle(&self, ctx: &Contexte<'_>) -> u64 {
        let chemin = resoudre_chemin(&ctx.params.texte("fichier"), ctx.dossier_projet);
        let mut h = DefaultHasher::new();
        empreinte(&chemin).hash(&mut h);
        h.finish()
    }
}

operateur!("geometrie.import_gltf", NoeudGeometrie<ImportGltf>);

fn charger(chemin: &Path) -> Result<Charge, String> {
    let erreur = |e: &dyn std::fmt::Display| format!("lecture de {} : {e}", chemin.display());
    let fichier = gltf::Gltf::open(chemin).map_err(|e| erreur(&e))?;
    let gltf::Gltf { document, blob } = fichier;
    let base = chemin.parent();
    let tampons = gltf::import_buffers(&document, base, blob).map_err(|e| erreur(&e))?;
    // Une image illisible (format non géré) ne doit pas empêcher d'importer les maillages.
    let images = gltf::import_images(&document, base, &tampons).ok();

    let mut sommets: Vec<Sommet> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut couleur: Option<[f32; 4]> = None;
    let mut texture: Option<Rc<ImageRgba>> = None;
    let mut sans_normales = false;

    let scene = document.default_scene().or_else(|| document.scenes().next());
    let racines: Vec<gltf::Node> = match &scene {
        Some(s) => s.nodes().collect(),
        None => document.nodes().collect(),
    };
    let mut pile: Vec<(gltf::Node, [[f32; 4]; 4])> = racines.into_iter().map(|n| (n, crate::identite())).collect();
    while let Some((noeud, parent)) = pile.pop() {
        let monde = crate::multiplier(&parent, &noeud.transform().matrix());
        for enfant in noeud.children() {
            pile.push((enfant, monde));
        }
        let Some(maillage) = noeud.mesh() else { continue };
        let cof = cofacteurs(&monde);
        let miroir = determinant(&monde) < 0.0;
        for primitive in maillage.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let lecteur = primitive.reader(|b| tampons.get(b.index()).map(|d| &d.0[..]));
            let Some(positions) = lecteur.read_positions() else { continue };
            let base_sommets = sommets.len() as u32;
            let positions: Vec<[f32; 3]> = positions.collect();
            let normales: Option<Vec<[f32; 3]>> = lecteur.read_normals().map(|n| n.collect());
            let uvs: Option<Vec<[f32; 2]>> = lecteur.read_tex_coords(0).map(|t| t.into_f32().collect());
            sans_normales |= normales.is_none();
            for (k, p) in positions.iter().enumerate() {
                let n = normales.as_ref().and_then(|n| n.get(k)).copied().unwrap_or([0.0, 1.0, 0.0]);
                sommets.push(Sommet {
                    position: crate::geometrie::transformer_point(&monde, *p),
                    normale: normaliser(appliquer(&cof, n)),
                    uv: uvs.as_ref().and_then(|u| u.get(k)).copied().unwrap_or([0.0, 0.0]),
                });
            }
            let lus: Vec<u32> = match lecteur.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            for t in lus.chunks_exact(3) {
                if t.iter().any(|&i| i as usize >= positions.len()) {
                    return Err(erreur(&"indice hors du maillage"));
                }
                let (a, b, c) = (base_sommets + t[0], base_sommets + t[1], base_sommets + t[2]);
                indices.extend(if miroir { [a, c, b] } else { [a, b, c] });
            }
            let materiau = primitive.material();
            let pbr = materiau.pbr_metallic_roughness();
            couleur.get_or_insert(pbr.base_color_factor());
            if texture.is_none()
                && let (Some(info), Some(images)) = (pbr.base_color_texture(), images.as_ref())
                && let Some(donnees) = images.get(info.texture().source().index())
            {
                texture = vers_rgba(donnees).map(Rc::new);
            }
        }
    }
    if sommets.is_empty() || indices.is_empty() {
        return Err(erreur(&"aucun maillage de triangles dans le fichier"));
    }
    if sans_normales {
        calculer_normales(&mut sommets, &indices);
    }
    Ok(Charge { maillage: Rc::new(Maillage::new(sommets, indices).avec_texture(texture)), couleur: couleur.unwrap_or([1.0; 4]) })
}

/// Image glTF décodée vers du RGBA 8 bits (formats 8 bits seulement).
fn vers_rgba(d: &gltf::image::Data) -> Option<ImageRgba> {
    use gltf::image::Format;
    let n = (d.width * d.height) as usize;
    let mut rgba = Vec::with_capacity(n * 4);
    match d.format {
        Format::R8G8B8A8 => rgba.extend_from_slice(d.pixels.get(..n * 4)?),
        Format::R8G8B8 => d.pixels.get(..n * 3)?.chunks_exact(3).for_each(|p| rgba.extend([p[0], p[1], p[2], 255])),
        Format::R8G8 => d.pixels.get(..n * 2)?.chunks_exact(2).for_each(|p| rgba.extend([p[0], p[0], p[0], p[1]])),
        Format::R8 => d.pixels.get(..n)?.iter().for_each(|&p| rgba.extend([p, p, p, 255])),
        _ => return None,
    }
    ImageRgba::from_raw(d.width, d.height, rgba)
}

type Mat3 = [[f32; 3]; 3];

fn colonne(m: &[[f32; 4]; 4], c: usize) -> [f32; 3] {
    [m[c][0], m[c][1], m[c][2]]
}

fn croix(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn determinant(m: &[[f32; 4]; 4]) -> f32 {
    let x = croix(colonne(m, 1), colonne(m, 2));
    let a = colonne(m, 0);
    a[0] * x[0] + a[1] * x[1] + a[2] * x[2]
}

fn cofacteurs(m: &[[f32; 4]; 4]) -> Mat3 {
    let (a, b, c) = (colonne(m, 0), colonne(m, 1), colonne(m, 2));
    [croix(b, c), croix(c, a), croix(a, b)]
}

fn appliquer(m: &Mat3, v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|l| m[0][l] * v[0] + m[1][l] * v[1] + m[2][l] * v[2])
}

fn normaliser(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > 1e-12 { [v[0] / n, v[1] / n, v[2] / n] } else { [0.0, 1.0, 0.0] }
}

#[cfg(test)]
mod tests {
    use super::super::geometrie_commun::tests::*;
    use super::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    /// Un GLB minimal : un triangle (positions, normales, uv, indices u16) sous un nœud
    /// translaté de (10, 0, 0), matériau rouge avec une texture PNG 2x2 intégrée.
    fn glb_minimal(avec_normales: bool) -> Vec<u8> {
        let positions: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let normales: [f32; 9] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
        let uvs: [f32; 6] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
        let indices: [u16; 3] = [0, 1, 2];
        let mut png = Vec::new();
        let img = image::RgbaImage::from_fn(2, 2, |x, y| image::Rgba([(x * 255) as u8, (y * 255) as u8, 0, 255]));
        image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();

        let mut bin: Vec<u8> = Vec::new();
        let vue = |octets: &[u8], bin: &mut Vec<u8>| {
            while bin.len() % 4 != 0 {
                bin.push(0);
            }
            let debut = bin.len();
            bin.extend_from_slice(octets);
            (debut, octets.len())
        };
        let v_pos = vue(bytemuck::cast_slice(&positions), &mut bin);
        let v_nor = vue(bytemuck::cast_slice(&normales), &mut bin);
        let v_uv = vue(bytemuck::cast_slice(&uvs), &mut bin);
        let v_idx = vue(bytemuck::cast_slice(&indices), &mut bin);
        let v_png = vue(&png, &mut bin);
        let normal = if avec_normales { r#","NORMAL":1"# } else { "" };
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],
"nodes":[{{"mesh":0,"translation":[10,0,0]}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0{normal},"TEXCOORD_0":2}},"indices":3,"material":0}}]}}],
"materials":[{{"pbrMetallicRoughness":{{"baseColorFactor":[1,0,0,1],"baseColorTexture":{{"index":0}}}}}}],
"textures":[{{"source":0}}],"images":[{{"bufferView":4,"mimeType":"image/png"}}],
"buffers":[{{"byteLength":{}}}],
"bufferViews":[{{"buffer":0,"byteOffset":{},"byteLength":{}}},{{"buffer":0,"byteOffset":{},"byteLength":{}}},{{"buffer":0,"byteOffset":{},"byteLength":{}}},{{"buffer":0,"byteOffset":{},"byteLength":{}}},{{"buffer":0,"byteOffset":{},"byteLength":{}}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}},
{{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}},
{{"bufferView":2,"componentType":5126,"count":3,"type":"VEC2"}},
{{"bufferView":3,"componentType":5123,"count":3,"type":"SCALAR"}}]}}"#,
            bin.len(),
            v_pos.0, v_pos.1, v_nor.0, v_nor.1, v_uv.0, v_uv.1, v_idx.0, v_idx.1, v_png.0, v_png.1
        );
        let mut json = json.into_bytes();
        while json.len() % 4 != 0 {
            json.push(b' ');
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let total = 12 + 8 + json.len() + 8 + bin.len();
        let mut glb = Vec::new();
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total as u32).to_le_bytes());
        glb.extend_from_slice(&(json.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&json);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin);
        glb
    }

    /// Dossier temporaire propre à un test.
    fn dossier(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-gltf-{nom}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn un_glb_minimal_est_importe_avec_sa_texture_et_sa_couleur() {
        let d = dossier("minimal");
        let f = d.join("triangle.glb");
        std::fs::write(&f, glb_minimal(true)).unwrap();
        let c = charger(&f).expect("import");
        assert_eq!(c.maillage.sommets.len(), 3);
        assert_eq!(c.maillage.indices, vec![0, 1, 2]);
        assert_eq!(c.couleur, [1.0, 0.0, 0.0, 1.0]);
        // La translation du nœud est cuite dans les sommets.
        assert_eq!(c.maillage.sommets[1].position, [11.0, 0.0, 0.0]);
        assert_eq!(c.maillage.sommets[2].uv, [0.0, 1.0]);
        assert_eq!(c.maillage.sommets[0].normale, [0.0, 0.0, 1.0]);
        let t = c.maillage.texture.as_ref().expect("texture de base");
        assert_eq!(t.dimensions(), (2, 2));
        assert_eq!(t.get_pixel(1, 0).0, [255, 0, 0, 255]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn les_normales_manquantes_sont_calculees() {
        let d = dossier("sans-normales");
        let f = d.join("t.glb");
        std::fs::write(&f, glb_minimal(false)).unwrap();
        let c = charger(&f).expect("import");
        for s in &c.maillage.sommets {
            assert!((s.normale[2] - 1.0).abs() < 1e-5, "{:?}", s.normale);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn un_fichier_absent_ou_invalide_donne_une_erreur_lisible() {
        let d = dossier("invalide");
        assert!(charger(&d.join("absent.glb")).is_err());
        let f = d.join("faux.glb");
        std::fs::write(&f, b"pas un glb").unwrap();
        assert!(charger(&f).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn le_noeud_importe_le_fichier_et_s_apercoit_de_sa_modification() {
        let Some(mut e) = moteur() else { return };
        let d = dossier("noeud");
        let f = d.join("triangle.glb");
        std::fs::write(&f, glb_minimal(true)).unwrap();
        let mut g = nouveau();
        let n = ajouter(&mut g, "geometrie.import_gltf");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.erreur(n).is_some_and(|m| m.contains("aucun fichier")));
        param(&mut g, n, "fichier", ParamValue::Texte(f.display().to_string()));
        param(&mut g, n, "echelle", ParamValue::Float(2.0));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.erreur(n), None);
        let geo = e.geometrie(n).expect("géométrie");
        assert_eq!((geo.nb_sommets(), geo.maillage.nb_triangles(), geo.nb_instances()), (3, 1, 1));
        assert_eq!(geo.instances[0].couleur, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(geo.instances[0].matrice[0][0], 2.0);
        assert!(geo.maillage.texture.is_some());
        assert!(apercu_dessine(&e, n), "aperçu du triangle texturé");
        let _ = std::fs::remove_dir_all(d);
    }
}
