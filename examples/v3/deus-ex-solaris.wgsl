// Deus Ex Solaris : le Soleil (vidéo NASA) animé par la musique (analyse de la sortie système).
// Entrées : a = vidéo du Soleil, b = image précédente (vent solaire, traînées).
// p1 montée (niveau très lissé), p2 basses, p3 attaque des basses, p4 aigus,
// p5 attaque des aigus, p6 médiums, p7 attaque des médiums, p8 aigus lents (montée des aigus).
// c1 : teinte chaude (couronne), c2 : teinte de l'apogée (aigus).

fn h21(p: vec2<f32>) -> f32 { return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453); }

fn bruit(p: vec2<f32>) -> f32 {
  let i = floor(p);
  let f = fract(p);
  let w = f * f * (3.0 - 2.0 * f);
  return mix(mix(h21(i), h21(i + vec2<f32>(1.0, 0.0)), w.x),
             mix(h21(i + vec2<f32>(0.0, 1.0)), h21(i + vec2<f32>(1.0, 1.0)), w.x), w.y);
}

fn tourner(v: vec2<f32>, a: f32) -> vec2<f32> {
  let c = cos(a);
  let s = sin(a);
  return vec2<f32>(c * v.x - s * v.y, s * v.x + c * v.y);
}

// Crâne caché dans le plasma : 0 = absent, 1 = bien visible. Reste à peine distinguable,
// ressort un peu avec la montée et sur les impacts de basse.
const CRANE: f32 = 0.7;

fn ellipse(p: vec2<f32>, c: vec2<f32>, r: vec2<f32>) -> f32 {
  let q = (p - c) / r;
  return (length(q) - 1.0) * min(r.x, r.y);
}

fn boite(p: vec2<f32>, c: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
  let d = abs(p - c) - b + vec2<f32>(r);
  return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0) - r;
}

fn union_douce(a: f32, b: f32, k: f32) -> f32 {
  let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
  return mix(b, a, h) - k * h * (1.0 - h);
}

// Crâne de face en distance signée, p centré sur le disque solaire (y vers le haut,
// hauteur totale environ 0.5). Renvoie (os, cavités) : os < 0 dans le crâne,
// cavités < 0 dans les orbites, le nez et entre les dents.
fn crane(p0: vec2<f32>) -> vec2<f32> {
  let p = vec2<f32>(abs(p0.x), p0.y);
  // Boîte crânienne, pommettes, mâchoire.
  var os = ellipse(p, vec2<f32>(0.0, 0.07), vec2<f32>(0.19, 0.2));
  os = union_douce(os, ellipse(p, vec2<f32>(0.1, -0.06), vec2<f32>(0.07, 0.05)), 0.04);
  os = union_douce(os, boite(p, vec2<f32>(0.0, -0.125), vec2<f32>(0.105, 0.06), 0.035), 0.05);
  // Tempes creusées sous la boîte crânienne.
  os = max(os, -ellipse(p, vec2<f32>(0.2, -0.04), vec2<f32>(0.05, 0.08)));
  // Orbites légèrement inclinées, nez en cœur inversé.
  let oe = p - vec2<f32>(0.075, -0.01);
  let orbite = ellipse(vec2<f32>(oe.x * 0.97 + oe.y * 0.25, oe.y * 0.97 - oe.x * 0.25), vec2<f32>(0.0), vec2<f32>(0.052, 0.044));
  let nez = max(ellipse(p, vec2<f32>(0.012, -0.08), vec2<f32>(0.022, 0.035)), p.y + 0.105 - p.x * 1.5);
  // Dents : fentes verticales le long de la ligne de la bouche.
  let ligne = abs(p.y + 0.145) - 0.022;
  let fente = abs(fract(p.x / 0.024 + 0.5) - 0.5) * 0.024 - 0.0025;
  let dents = max(max(ligne, -fente), p.x - 0.07);
  let bouche = max(abs(p.y + 0.145) - 0.003, p.x - 0.075);
  let cav = min(min(orbite, nez), min(dents, bouche));
  return vec2<f32>(os, cav);
}

fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {
  let montee = clamp(p1 * 1.6, 0.0, 1.0);
  let basse = clamp(p2, 0.0, 1.5);
  let kick = clamp(p3, 0.0, 1.0);
  let aigu = clamp(p4, 0.0, 1.5);
  let hat = clamp(p5, 0.0, 1.0);
  let medium = clamp(p6, 0.0, 1.5);
  let snare = clamp(p7, 0.0, 1.0);
  let apogee = clamp(p8 * 1.8, 0.0, 1.0);
  let aspect = u.globals.y / max(u.globals.z, 1.0);

  // Caméra : lente plongée vers le Soleil avec la montée, à-coup sur le kick, dérive.
  let centre = vec2<f32>(0.5) + vec2<f32>(sin(t * 0.05), cos(t * 0.037)) * 0.02 * (1.0 - montee);
  let zoom = 0.88 + 0.3 * montee + 0.05 * kick;
  var q = (uv - centre) * vec2<f32>(aspect, 1.0);
  q = tourner(q, sin(t * 0.03) * 0.06 + montee * 0.12) / zoom;
  // Chaleur : ondulation du plasma sur les médiums.
  let ond = vec2<f32>(bruit(q * 9.0 + vec2<f32>(t * 0.6, 0.0)), bruit(q * 9.0 + vec2<f32>(0.0, t * 0.5))) - vec2<f32>(0.5);
  q += ond * (0.002 + 0.01 * medium);
  // Tranches décalées sur la snare.
  let bande = floor(uv.y * 40.0);
  q.x += (h21(vec2<f32>(bande, floor(t * 20.0))) - 0.5) * snare * 0.05;
  // Crâne : le plasma se courbe légèrement autour de ses contours (réfraction),
  // il suit le Soleil (zoom, rotation) et respire avec la musique.
  let presence = min(CRANE * (0.85 + 0.5 * montee + 0.6 * kick + 0.3 * basse), 1.0);
  let pc = vec2<f32>(q.x, -q.y) * 0.8 + vec2<f32>(sin(t * 0.21) * 0.004, 0.02);
  let sk = crane(pc);
  let e = 0.004;
  let gx = crane(pc + vec2<f32>(e, 0.0)).y - sk.y;
  let gy = crane(pc + vec2<f32>(0.0, e)).y - sk.y;
  q -= vec2<f32>(gx, -gy) / e * 0.004 * presence * (1.0 - smoothstep(0.0, 0.03, abs(sk.y)));
  let tuv = q / vec2<f32>(aspect, 1.0) + vec2<f32>(0.5);
  // Hors de l'image : noir (pas d'étirement des bords).
  let dedans = step(0.0, tuv.x) * step(tuv.x, 1.0) * step(0.0, tuv.y) * step(tuv.y, 1.0);
  var col = sample_texture(a, tuv).rgb * dedans;

  // Le crâne n'a pas de trait : l'os est un plasma un peu plus dense et chaud, les
  // cavités un plasma qui s'éteint, avec des bords fondus dans la granulation.
  let grain = bruit(pc * 14.0 + vec2<f32>(t * 0.2, 0.0)) * 0.7 + bruit(pc * 37.0 - vec2<f32>(0.0, t * 0.3)) * 0.3;
  let dans_os = 1.0 - smoothstep(-0.03, 0.02, sk.x + (grain - 0.5) * 0.025);
  let dans_cav = (1.0 - smoothstep(-0.02, 0.015, sk.y + (grain - 0.5) * 0.015)) * dans_os;
  let lum_crane = dot(col, vec3<f32>(0.33));
  col *= 1.0 + presence * (0.5 * dans_os - 0.95 * dans_cav);
  // Liseré de feu au bord des orbites et du nez, comme des boucles coronales.
  let lisere = exp(-abs(sk.y) * 70.0) * dans_os;
  col += presence * (0.35 * lisere + 0.08 * dans_os * (1.0 - dans_cav)) * c1.rgb * (lum_crane + 0.08);

  // Rayons : flou radial depuis le centre du disque, nourri par les basses.
  var rayons = vec3<f32>(0.0);
  let dir = tuv - vec2<f32>(0.5);
  for (var i = 1; i <= 12; i++) {
    let k = 1.0 - f32(i) * (0.018 + 0.02 * basse);
    rayons += sample_texture(a, vec2<f32>(0.5) + dir * k).rgb;
  }
  rayons /= 12.0;
  col += rayons * rayons * (0.1 + 0.6 * basse + 0.5 * kick) * c1.rgb;

  // Étalonnage : sombre et sourd au début, éclatant avec la montée, blanc chaud à l'apogée.
  let lum = dot(col, vec3<f32>(0.3, 0.59, 0.11));
  col = mix(vec3<f32>(lum), col, 0.95 + 0.45 * montee);
  col = mix(col, mix(col, c2.rgb * lum * 1.8, 0.5), apogee * 0.6);
  col *= 0.7 + 0.6 * montee + 0.35 * kick;
  col = pow(max(col, vec3<f32>(0.0)), vec3<f32>(1.15 - 0.35 * montee));

  // Scintillement des aigus : grain lumineux sur la couronne.
  let couronne = smoothstep(0.32, 0.45, length(dir * vec2<f32>(aspect, 1.0)));
  col += vec3<f32>(h21(uv * 900.0 + vec2<f32>(t * 3.0, t))) * (aigu * 0.08 + hat * 0.25) * couronne * c2.rgb;

  // Vent solaire : l'image précédente s'éloigne du centre (traînées qui s'étirent).
  let z = (uv - vec2<f32>(0.5)) * (0.985 - 0.02 * kick - 0.01 * basse) + vec2<f32>(0.5);
  let prec = sample_texture(b, z).rgb;
  col = max(col, (prec - vec3<f32>(0.04)) * (0.55 + 0.2 * montee + 0.1 * basse));

  // Vignette.
  let v = uv - vec2<f32>(0.5);
  col *= 1.0 - dot(v, v) * (1.4 - 0.6 * montee);
  return vec4<f32>(col, 1.0);
}
