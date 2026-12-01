// Deus Ex Solaris (live) : le Soleil piloté par Ableton (Projekt Link), section par section.
// Entrées : a = vidéo du Soleil, b = image précédente (vent solaire).
// p1 position Ableton (temps), p2 basse Reese (niveau), p3 kick (frappe), p4 glock (niveau),
// p5 charleston (frappe), p6 master (niveau), p7 snare (frappe), p8 nappes CS80 Poly (niveau).
// c1 : teinte chaude, c2 : teinte de l'apogée.
//
// Structure du morceau (temps Ableton, le tempo accélère de 20 à 212 bpm puis ralentit) :
//   0-8 intro, 8-72 montée 1 (le Soleil surgit), 72-136 stabilisation, 136-264 montée 2
//   (plongée), 264-328 apogée (le crâne), 328-456 soleil noir, 456-600 outro (il s'éloigne).

// Crâne caché dans le plasma : 0 = absent, 1 = bien visible.
const CRANE: f32 = 0.7;
// Rayon du disque solaire dans la vidéo, en hauteurs d'image.
const RAYON: f32 = 0.767;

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

// Crâne de face en distance signée (y vers le haut, hauteur environ 0.5).
// Renvoie (os, cavités) : négatif dedans.
fn crane(p0: vec2<f32>) -> vec2<f32> {
  let p = vec2<f32>(abs(p0.x), p0.y);
  var os = ellipse(p, vec2<f32>(0.0, 0.07), vec2<f32>(0.19, 0.2));
  os = union_douce(os, ellipse(p, vec2<f32>(0.1, -0.06), vec2<f32>(0.07, 0.05)), 0.04);
  os = union_douce(os, boite(p, vec2<f32>(0.0, -0.125), vec2<f32>(0.105, 0.06), 0.035), 0.05);
  os = max(os, -ellipse(p, vec2<f32>(0.2, -0.04), vec2<f32>(0.05, 0.08)));
  let oe = p - vec2<f32>(0.075, -0.01);
  let orbite = ellipse(vec2<f32>(oe.x * 0.97 + oe.y * 0.25, oe.y * 0.97 - oe.x * 0.25), vec2<f32>(0.0), vec2<f32>(0.052, 0.044));
  let nez = max(ellipse(p, vec2<f32>(0.012, -0.08), vec2<f32>(0.022, 0.035)), p.y + 0.105 - p.x * 1.5);
  let ligne = abs(p.y + 0.145) - 0.022;
  let fente = abs(fract(p.x / 0.024 + 0.5) - 0.5) * 0.024 - 0.0025;
  let dents = max(max(ligne, -fente), p.x - 0.07);
  let bouche = max(abs(p.y + 0.145) - 0.003, p.x - 0.075);
  let cav = min(min(orbite, nez), min(dents, bouche));
  return vec2<f32>(os, cav);
}

// Coordonnées vidéo d'un point du repère du Soleil (q, en hauteurs d'image, centré).
// Le disque de la vidéo est coupé en haut et en bas : avec `serre` = 1, chaque direction est
// ramenée dans la partie filmée (rayon disponible / rayon du disque), pour un disque complet.
fn vers_video(q: vec2<f32>, aspect: f32, serre: f32) -> vec2<f32> {
  let r = length(q);
  let d = q / max(r, 1e-5);
  // Minimum adouci : pas de cran là où le vrai bord rejoint la partie resserrée.
  let lim = 0.49 / max(abs(d.y), 1e-3);
  let hk = clamp(0.5 + 0.5 * (lim - RAYON) / 0.12, 0.0, 1.0);
  let dispo = min(mix(lim, RAYON, hk) - 0.12 * hk * (1.0 - hk), RAYON);
  let qq = mix(q, q * (dispo / RAYON), serre);
  return qq / vec2<f32>(aspect, 1.0) + vec2<f32>(0.5);
}

// 0 avant a, 1 après b, courbe douce entre les deux.
fn entre(a: f32, b: f32, x: f32) -> f32 { return smoothstep(a, b, x); }

// Interpolation exponentielle (sensation d'approche) de z0 à z1.
fn approche(z0: f32, z1: f32, u: f32) -> f32 { return z0 * pow(z1 / z0, u); }

// Flash qui retombe après le temps T (en temps Ableton).
fn flash(pos: f32, T: f32, duree: f32) -> f32 {
  let d = pos - T;
  return select(0.0, exp(-d / duree), d >= 0.0);
}

fn etoiles(s: vec2<f32>, t: f32) -> f32 {
  var e = 0.0;
  for (var k = 0; k < 3; k++) {
    let echelle = 60.0 + f32(k) * 55.0;
    let g = s * echelle;
    let c = floor(g);
    let h = h21(c + f32(k) * 17.0);
    let centre = vec2<f32>(h21(c + 3.1), h21(c + 7.7));
    let d = length(fract(g) - centre);
    let sc = 0.6 + 0.4 * sin(t * (1.0 + h * 3.0) + h * 40.0);
    e += step(0.93, h) * smoothstep(0.08, 0.0, d) * sc * (0.4 + 0.6 * h);
  }
  return e;
}

fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {
  let pos = p1;
  let basse = clamp(p2, 0.0, 1.5);
  let kick = clamp(p3, 0.0, 1.0);
  let glock = clamp(p4, 0.0, 1.5);
  let hat = clamp(p5, 0.0, 1.0);
  let master = clamp(p6, 0.0, 1.5);
  let snare = clamp(p7, 0.0, 1.0);
  let nappes = clamp(p8, 0.0, 1.5);
  let aspect = u.globals.y / max(u.globals.z, 1.0);

  // Sections.
  let surgit = entre(8.0, 72.0, pos);
  let stable = entre(72.0, 136.0, pos);
  let plonge = entre(136.0, 264.0, pos);
  let apogee = entre(262.0, 266.0, pos) * (1.0 - entre(326.0, 329.0, pos));
  let noir = entre(327.0, 330.0, pos) * (1.0 - entre(596.0, 600.0, pos));
  let eloigne = entre(456.0, 590.0, pos);
  let fin = 1.0 - entre(584.0, 600.0, pos);

  // Zoom de la caméra (taille apparente du Soleil) : point lointain, surgissement, plongée,
  // retour au soleil noir, éloignement.
  var zoom = approche(0.025, 0.62, pow(surgit, 1.3));
  zoom *= mix(1.0, 1.15, stable);
  zoom *= approche(1.0, 7.0, pow(plonge, 1.6));
  zoom = mix(zoom, 7.5 + 1.0 * entre(264.0, 328.0, pos), apogee);
  zoom = mix(zoom, approche(0.68, 0.03, pow(eloigne, 0.8)), noir);
  zoom *= 1.0 + 0.04 * kick * (1.0 - noir * 0.5);

  // Énergie globale (étalonnage) selon la section, plus le niveau du master.
  var energie = 0.1 + 0.45 * surgit + 0.1 * stable + 0.35 * plonge;
  energie = mix(energie, 0.55 - 0.45 * eloigne, noir);
  energie = clamp(energie + 0.25 * master, 0.0, 1.3);

  // Caméra : dérive, rotation lente qui s'emballe dans la plongée.
  let centre = vec2<f32>(0.5) + vec2<f32>(sin(t * 0.05), cos(t * 0.037)) * 0.015;
  let s = (uv - centre) * vec2<f32>(aspect, 1.0);
  var q = tourner(s, sin(t * 0.03) * 0.06 + plonge * plonge * 0.8 * (1.0 - noir) + noir * t * 0.0) / zoom;
  // Chaleur : ondulation du plasma sur la basse.
  let ond = vec2<f32>(bruit(q * 9.0 + vec2<f32>(t * 0.6, 0.0)), bruit(q * 9.0 + vec2<f32>(0.0, t * 0.5))) - vec2<f32>(0.5);
  q += ond * (0.002 + 0.008 * basse) / max(zoom, 1.0);
  // Tranches décalées sur la snare.
  let bande = floor(uv.y * 40.0);
  q.x += (h21(vec2<f32>(bande, floor(t * 20.0))) - 0.5) * snare * 0.05 / max(zoom, 1.0);

  // Crâne : dans le repère du Soleil, sauf à l'apogée où il occupe l'écran (on est dedans).
  let pc_soleil = vec2<f32>(q.x, -q.y) * 0.8 + vec2<f32>(0.0, 0.02);
  let pc_ecran = vec2<f32>(s.x, -s.y) * 1.05 + vec2<f32>(sin(t * 0.21) * 0.004, 0.0);
  let pc = mix(pc_soleil, pc_ecran, apogee);
  // Le crâne n'apparaît qu'une fois le Soleil assez proche (sinon une tache au centre).
  let proche = smoothstep(0.5, 1.0, zoom) * (1.0 - noir) + noir;
  let presence = min((CRANE * (0.35 + 0.25 * plonge + 0.4 * kick + 0.2 * basse)) * proche + 0.65 * apogee + 0.4 * noir, 1.3);
  let sk = crane(pc);
  let e = 0.004;
  let gx = crane(pc + vec2<f32>(e, 0.0)).y - sk.y;
  let gy = crane(pc + vec2<f32>(0.0, e)).y - sk.y;
  q -= vec2<f32>(gx, -gy) / e * 0.004 * presence * (1.0 - smoothstep(0.0, 0.03, abs(sk.y))) / max(zoom, 1.0);

  let r = length(q);
  // Vu de loin, le disque est resserré pour être complet ; de près, la vidéo telle quelle.
  let serre = 1.0 - smoothstep(0.9, 1.4, zoom);
  let tuv = vers_video(q, aspect, serre);
  let dedans = step(0.0, tuv.x) * step(tuv.x, 1.0) * step(0.0, tuv.y) * step(tuv.y, 1.0);
  // Masque rond autour de la couronne : le cadre rectangulaire de la vidéo ne se voit jamais.
  let rond = 1.0 - smoothstep(RAYON * 1.0, RAYON * 1.15, r);
  var col = sample_texture(a, tuv).rgb * dedans * rond;
  // Bord et couronne synthétiques (la vidéo n'a pas de couronne en haut et en bas).
  let limbe = exp(-abs(r - RAYON) * 30.0) * 0.35 + select(0.0, exp(-(r - RAYON) * 9.0) * 0.18, r > RAYON);
  col += c1.rgb * limbe * serre * (1.0 - noir);

  // Rayons : flou radial depuis le centre du disque, nourri par la basse et la plongée.
  var rayons = vec3<f32>(0.0);
  let dir = tuv - vec2<f32>(0.5);
  for (var i = 1; i <= 12; i++) {
    let k = 1.0 - f32(i) * (0.018 + 0.02 * basse + 0.03 * plonge * (1.0 - apogee));
    let qs = q * k;
    let sp = vers_video(qs, aspect, serre);
    let ds = step(0.0, sp.x) * step(sp.x, 1.0) * step(0.0, sp.y) * step(sp.y, 1.0);
    rayons += sample_texture(a, sp).rgb * ds * (1.0 - smoothstep(RAYON * 1.0, RAYON * 1.15, length(qs)));
  }
  rayons /= 12.0;
  col += rayons * rayons * (0.1 + 0.6 * basse + 0.5 * kick + 0.8 * plonge * (1.0 - apogee) + 1.2 * noir * (0.5 + nappes)) * c1.rgb;

  // Crâne : plasma plus dense sur l'os, éteint dans les cavités, liseré de feu.
  let grain = bruit(pc * 14.0 + vec2<f32>(t * 0.2, 0.0)) * 0.7 + bruit(pc * 37.0 - vec2<f32>(0.0, t * 0.3)) * 0.3;
  let dans_os = 1.0 - smoothstep(-0.03, 0.02, sk.x + (grain - 0.5) * 0.025);
  let dans_cav = (1.0 - smoothstep(-0.02, 0.015, sk.y + (grain - 0.5) * 0.015)) * dans_os;
  let lum_crane = dot(col, vec3<f32>(0.33));
  col *= 1.0 + presence * (0.35 * dans_os - 0.95 * dans_cav) * (1.0 - noir);
  let lisere = exp(-abs(sk.y) * 70.0) * dans_os;
  col += presence * (0.35 * lisere + 0.08 * dans_os * (1.0 - dans_cav)) * c1.rgb * (lum_crane + 0.08) * (1.0 - noir);

  // Soleil noir : le disque s'éteint, il ne reste que le bord et la couronne qui respire sur
  // les nappes ; le crâne y couve comme des braises.
  let disque = 1.0 - smoothstep(RAYON * 0.94, RAYON * 1.0, r);
  col *= mix(1.0, 0.04, noir * disque);
  col += noir * c1.rgb * exp(-abs(r - RAYON) * 45.0) * (0.5 + 0.8 * nappes + 0.6 * kick);
  col += noir * disque * c1.rgb * (lisere * 0.3 * (0.4 + grain) + dans_os * (1.0 - dans_cav) * 0.03 * grain) * (0.4 + 0.8 * nappes + 0.8 * kick);

  // Étalonnage : sombre et sourd au début, éclatant dans la plongée, blanc bleuté à l'apogée.
  let lum = dot(col, vec3<f32>(0.3, 0.59, 0.11));
  col = mix(vec3<f32>(lum), col, 0.7 + 0.5 * energie);
  col = mix(col, mix(col, c2.rgb * lum * 1.8, 0.5), apogee * 0.3);
  col *= 0.55 + 0.7 * energie + 0.35 * kick;
  col = pow(max(col, vec3<f32>(0.0)), vec3<f32>(1.15 - 0.3 * energie));

  // Point lumineux quand le Soleil est encore loin : halo d'étoile.
  let taille = RAYON * zoom;
  let loin = 1.0 - smoothstep(0.05, 0.35, taille);
  col += c1.rgb * exp(-length(s) / max(taille * 1.6, 0.004)) * loin * (0.9 + 0.8 * kick);

  // Étoiles : visibles hors du disque, effacées quand le Soleil remplit l'écran.
  let hors_disque = smoothstep(taille * 1.02, taille * 1.25, length(s));
  let ciel = (1.0 - entre(0.5, 1.2, taille)) * hors_disque;
  col += vec3<f32>(0.8, 0.85, 1.0) * etoiles(s + vec2<f32>(t * 0.002, 0.0), t) * ciel * (0.5 + 0.5 * glock);

  // Scintillement : charleston et glock sur la couronne.
  let couronne = smoothstep(0.32, 0.45, length(dir * vec2<f32>(aspect, 1.0)));
  col += vec3<f32>(h21(uv * 900.0 + vec2<f32>(t * 3.0, t))) * (glock * 0.12 + hat * 0.2) * couronne * c2.rgb;

  // Flashs aux changements de section.
  let fl = flash(pos, 8.0, 2.0) * 0.6 + flash(pos, 72.0, 3.0) * 0.5 + flash(pos, 136.0, 3.0) * 0.5
         + flash(pos, 264.0, 6.0) * 1.2 + flash(pos, 328.0, 8.0) * 1.0 + flash(pos, 456.0, 6.0) * 0.4;
  col += mix(c1.rgb, vec3<f32>(1.0), 0.6) * fl * fin;

  // Vent solaire : l'image précédente s'éloigne du centre.
  let z = (uv - vec2<f32>(0.5)) * (0.985 - 0.02 * kick - 0.01 * basse - 0.01 * plonge) + vec2<f32>(0.5);
  let prec = sample_texture(b, z).rgb;
  col = max(col, (prec - vec3<f32>(0.04)) * (0.5 + 0.2 * energie + 0.1 * basse));

  // Vignette et fondu final.
  let v = uv - vec2<f32>(0.5);
  col *= 1.0 - dot(v, v) * (1.4 - 0.6 * energie);
  col *= fin;
  return vec4<f32>(col, 1.0);
}
