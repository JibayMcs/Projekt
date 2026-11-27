//! Construit un petit graphe (bruit + shader + mix) et écrit le rendu en PNG.
//! Usage : cargo run -p projekt-engine --example snapshot -- sortie.png

use projekt_engine::Engine;
use projekt_graph::{Command, Graph, NodeId, ParamValue};

fn ajouter(g: &mut Graph, kind: &str) -> NodeId {
    g.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], nom: None }).unwrap().created.unwrap()
}

fn main() {
    let sortie = std::env::args().nth(1).unwrap_or_else(|| "snapshot.png".into());
    let mut g = Graph::new();
    let bruit = ajouter(&mut g, "texture.bruit");
    g.apply(Command::SetParam { node: bruit, param: "echelle".into(), value: ParamValue::Float(6.0) }).unwrap();
    let shader = ajouter(&mut g, "texture.shader");
    let code = "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {\n    let d = distance(uv, vec2<f32>(0.5, 0.5));\n    let v = 0.5 + 0.5 * sin(d * 20.0 - t * 2.0);\n    return vec4<f32>(v, 0.3 * v, 1.0 - v, 1.0);\n}";
    g.apply(Command::SetParam { node: shader, param: "code".into(), value: ParamValue::Texte(code.into()) }).unwrap();
    let mix = ajouter(&mut g, "texture.mix");
    for (de, port) in [(bruit, "a"), (shader, "b")] {
        g.apply(Command::Connect { from: (de, "sortie".into()), to: (mix, port.into()) }).unwrap();
    }

    let mut moteur = Engine::new_headless().expect("adaptateur GPU");
    moteur.evaluate(&g, 1.0, &[mix]).expect("évaluation");
    if let Some(e) = moteur.erreur(shader) {
        eprintln!("erreur du shader : {e}");
    }
    let img = moteur.read_rgba8(mix).expect("lecture");
    img.save(&sortie).expect("écriture du PNG");
    println!("{sortie} écrit ({}x{})", img.width(), img.height());
}
