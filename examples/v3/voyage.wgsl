// Voyage dans un système solaire, piloté par Ableton (morceau pendulum wave, 898 temps).
// Entrées : a = vidéo du Soleil (texture des soleils), b = image précédente (traînées).
// p1 position Ableton (noires), p2 niveau de la basse, p3 kick (frappe), p4 rim (frappe),
// p5 pendules (enveloppe des notes), p6 niveau de la pompe, p7 charleston (frappe),
// p8 lecture (1 quand Ableton joue). c1, c2 : palette des soleils et des nébuleuses.
//
// Sections (en noires) : A 0-160 approche, B 160-224 break au ras du Soleil, C 224-832 tournée
// des soleils (un nouveau tous les 64 temps), D 832-898 convergence des pendules, frappe à 898.

const PI: f32 = 3.14159265;
const NB_SOLEILS: i32 = 5;
const NB_PENDULES: i32 = 34;

fn h31(p: vec3<f32>) -> f32 { return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453); }

fn bruit3(p: vec3<f32>) -> f32 {
  let i = floor(p);
  let f = fract(p);
  let w = f * f * (3.0 - 2.0 * f);
  let a0 = mix(h31(i), h31(i + vec3<f32>(1.0, 0.0, 0.0)), w.x);
  let a1 = mix(h31(i + vec3<f32>(0.0, 1.0, 0.0)), h31(i + vec3<f32>(1.0, 1.0, 0.0)), w.x);
  let b0 = mix(h31(i + vec3<f32>(0.0, 0.0, 1.0)), h31(i + vec3<f32>(1.0, 0.0, 1.0)), w.x);
  let b1 = mix(h31(i + vec3<f32>(0.0, 1.0, 1.0)), h31(i + vec3<f32>(1.0, 1.0, 1.0)), w.x);
  return mix(mix(a0, a1, w.y), mix(b0, b1, w.y), w.z);
}

fn fbm(p0: vec3<f32>) -> f32 {
  var p = p0;
  var s = 0.0;
  var a = 0.5;
  for (var i = 0; i < 4; i++) {
    s += a * bruit3(p);
    p = p * 2.03 + vec3<f32>(1.7, 9.2, 3.1);
    a *= 0.5;
  }
  return s;
}

// Rotation de teinte (Rodrigues autour de l'axe gris).
fn teinte(c: vec3<f32>, h: f32) -> vec3<f32> {
  let k = vec3<f32>(0.57735);
  let ca = cos(h);
  return c * ca + cross(k, c) * sin(h) + k * dot(k, c) * (1.0 - ca);
}

fn rot_y(v: vec3<f32>, a: f32) -> vec3<f32> {
  let c = cos(a);
  let s = sin(a);
  return vec3<f32>(c * v.x + s * v.z, v.y, -s * v.x + c * v.z);
}

fn position_soleil(i: i32, s: f32) -> vec3<f32> {
  if (i == 0) { return vec3<f32>(0.0); }
  let fi = f32(i);
  let r = 9.0 + fi * 7.0;
  // Orbites lentes, périodes différentes (en noires).
  let ang = fi * 2.4 + s * 2.0 * PI / (96.0 * fi);
  return vec3<f32>(cos(ang) * r, sin(fi * 1.7) * 2.5, sin(ang) * r);
}

fn rayon_soleil(i: i32) -> f32 {
  if (i == 0) { return 2.4; }
  return 0.7 + 0.25 * f32(i % 3);
}

fn couleur_soleil(i: i32) -> vec3<f32> {
  if (i == 0) { return vec3<f32>(1.0, 0.75, 0.35); }
  let fi = f32(i);
  return teinte(mix(c1.rgb, c2.rgb, fract(fi * 0.37)), fi * 1.3);
}

fn fenetre(s: f32, a: f32, b: f32, m: f32) -> f32 {
  return smoothstep(a - m, a + m, s) * (1.0 - smoothstep(b - m, b + m, s));
}

// Soleil visé pendant la tournée (section C), avec glissement vers le suivant.
fn cible_tournee(s: f32) -> vec3<f32> {
  let x = max(s - 224.0, 0.0) / 64.0;
  let k = floor(x);
  let f = smoothstep(0.0, 1.0, clamp((fract(x) - 0.7) / 0.3, 0.0, 1.0));
  let i0 = 1 + i32(k) % (NB_SOLEILS - 1);
  let i1 = 1 + i32(k + 1.0) % (NB_SOLEILS - 1);
  return mix(position_soleil(i0, s), position_soleil(i1, s), f);
}

fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {
  let s = max(p1, 0.0);
  let basse = clamp(p2 * 2.0, 0.0, 1.5);
  let kick = clamp(p3, 0.0, 1.0);
  let rim = clamp(p4, 0.0, 1.0);
  let pend = clamp(p5, 0.0, 1.0);
  let pompe = clamp(p6 * 2.0, 0.0, 1.5);
  let hat = clamp(p7, 0.0, 1.0);
  let aspect = u.globals.y / max(u.globals.z, 1.0);

  // --- Sections ---
  let wa = 1.0 - smoothstep(150.0, 170.0, s);
  let wb = fenetre(s, 160.0, 226.0, 10.0);
  let wc = fenetre(s, 226.0, 832.0, 10.0);
  let wd = smoothstep(822.0, 842.0, s);
  let somme = max(wa + wb + wc + wd, 1e-3);

  // --- Caméra ---
  let lent = s * 0.03 + t * 0.02;
  let eye_a = vec3<f32>(sin(lent) * 6.0, 4.0, -70.0 + 58.0 * smoothstep(0.0, 160.0, s));
  let tgt_a = vec3<f32>(0.0);
  let eye_b = rot_y(vec3<f32>(0.0, 1.2, -6.2 + 0.6 * basse), s * 0.02);
  let tgt_b = vec3<f32>(0.0, 0.3, 0.0);
  let tgt_c = cible_tournee(s);
  let eye_c = tgt_c + rot_y(vec3<f32>(0.0, 1.8, -5.5 - 1.5 * sin(s * 0.05)), s * 0.04) ;
  let eye_d = rot_y(vec3<f32>(0.0, 32.0 - 10.0 * smoothstep(842.0, 898.0, s), -30.0), s * 0.01);
  let tgt_d = vec3<f32>(0.0);
  let eye = (eye_a * wa + eye_b * wb + eye_c * wc + eye_d * wd) / somme;
  let tgt = (tgt_a * wa + tgt_b * wb + tgt_c * wc + tgt_d * wd) / somme;

  // Tranches décalées sur le rim.
  var uv2 = uv;
  let bande = floor(uv.y * 30.0);
  uv2.x += (h31(vec3<f32>(bande, floor(t * 15.0), 3.0)) - 0.5) * rim * 0.12;
  let q = (uv2 - vec2<f32>(0.5)) * vec2<f32>(aspect, -1.0);
  let fw = normalize(tgt - eye);
  let rt = normalize(cross(fw, vec3<f32>(0.0, 1.0, 0.0)));
  let up = cross(rt, fw);
  let focale = 1.5 + 0.35 * kick;
  let rd = normalize(fw * focale + rt * q.x + up * q.y);

  // --- Fond : étoiles et nébuleuse ---
  var col = vec3<f32>(0.0);
  for (var l = 0; l < 3; l++) {
    let fl = f32(l);
    let p = rd * (120.0 + fl * 90.0);
    let c = floor(p);
    let f = fract(p) - vec3<f32>(0.5);
    let h = h31(c + vec3<f32>(fl * 13.0));
    let etoile = step(0.985, h) * smoothstep(0.35, 0.0, length(f));
    let scintille = 0.6 + 0.4 * sin(t * 3.0 + h * 50.0) + hat * 0.8;
    col += vec3<f32>(0.8, 0.85, 1.0) * etoile * scintille * (0.5 + 0.5 * h);
  }
  let n = fbm(rd * 2.5 + vec3<f32>(0.0, 0.0, s * 0.004));
  let neb = pow(clamp(n, 0.0, 1.0), 3.0) * (0.25 + 0.35 * pompe);
  col += mix(c1.rgb, c2.rgb, smoothstep(0.3, 0.7, fbm(rd * 1.3 + vec3<f32>(5.0)))) * neb * (0.6 + 0.6 * wc);

  // --- Soleils : surface (vidéo) puis couronnes ---
  var tmin = 1e9;
  var surface = vec3<f32>(0.0);
  for (var i = 0; i < NB_SOLEILS; i++) {
    let c = position_soleil(i, s);
    var r = rayon_soleil(i);
    if (i == 0) { r *= 1.0 + 0.06 * basse; }
    let oc = eye - c;
    let b = dot(oc, rd);
    let h = b * b - (dot(oc, oc) - r * r);
    if (h > 0.0) {
      let tt = -b - sqrt(h);
      if (tt > 0.0 && tt < tmin) {
        tmin = tt;
        let nrm = normalize(eye + rd * tt - c);
        // Projection de face du disque de la vidéo, tournée dans le plan (rotation propre).
        let loc = vec2<f32>(dot(nrm, rt), dot(nrm, up));
        let ar = s * 0.004 * (1.0 + f32(i)) + f32(i) * 1.1;
        let rl = vec2<f32>(loc.x * cos(ar) - loc.y * sin(ar), loc.x * sin(ar) + loc.y * cos(ar));
        let tuv = vec2<f32>(0.5 + rl.x * 0.43 / aspect, 0.5 - rl.y * 0.43);
        let video = sample_texture(a, tuv).rgb;
        let lum = dot(video, vec3<f32>(0.3, 0.55, 0.15));
        var teinte_s = video;
        if (i > 0) { teinte_s = couleur_soleil(i) * lum * 2.6; }
        let bord = pow(max(dot(nrm, -rd), 0.0), 0.35);
        surface = teinte_s * (0.7 + 0.5 * bord) * (1.0 + 0.6 * kick + 0.5 * basse * f32(i == 0));
      }
    }
  }
  if (tmin < 1e8) { col = surface; }
  for (var i = 0; i < NB_SOLEILS; i++) {
    let c = position_soleil(i, s);
    let r = rayon_soleil(i);
    let v = c - eye;
    let tt = dot(v, rd);
    if (tt > 0.0 && tt < tmin + r) {
      let d = length(v - rd * tt);
      let couronne = exp(-max(d - r, 0.0) * 2.2 / r) * (0.35 + 0.9 * basse * f32(i == 0) + 0.25 * pompe);
      col += couleur_soleil(i) * couronne * step(r * 0.98, d);
    }
  }

  // --- Pendules : 34 billes en orbite autour du soleil central (416 + k tours en 898 temps) ---
  let vis_p = 0.25 + 0.75 * max(wa, wd) + 0.2 * wc;
  for (var k = 0; k < NB_PENDULES; k++) {
    let fk = f32(k);
    let rayon = 3.4 + fk * 0.22;
    let ang = 2.0 * PI * (416.0 + fk) * s / 898.0;
    let pos = vec3<f32>(cos(ang) * rayon, sin(ang) * rayon * 0.18, sin(ang) * rayon);
    let v = pos - eye;
    let tt = dot(v, rd);
    if (tt > 0.0 && tt < tmin) {
      let d = length(v - rd * tt);
      let taille = 0.035 + 0.03 * pend;
      let g = taille * taille / (d * d + 1e-5);
      col += teinte(c1.rgb, fk * 0.11) * min(g, 4.0) * vis_p * (0.5 + 1.2 * pend);
    }
  }

  // --- Break : désaturé ; frappe finale ; fin ---
  let gris = vec3<f32>(dot(col, vec3<f32>(0.3, 0.59, 0.11)));
  col = mix(col, gris * vec3<f32>(1.0, 0.92, 0.8), wb * 0.6);
  let flash = select(0.0, exp(-(s - 898.0) * 1.2), s >= 898.0);
  col += vec3<f32>(1.0, 0.95, 0.85) * flash * 3.0;
  col *= 1.0 - smoothstep(902.0, 912.0, s) * 0.95;

  // --- Traînées : image précédente légèrement zoomée ---
  let z = (uv - vec2<f32>(0.5)) * (0.992 - 0.02 * kick) + vec2<f32>(0.5);
  let prec = sample_texture(b, z).rgb;
  col = max(col, prec * (0.72 + 0.12 * wc + 0.1 * basse));
  return vec4<f32>(col, 1.0);
}
