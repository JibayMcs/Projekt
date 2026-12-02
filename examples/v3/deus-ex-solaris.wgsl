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
  let tuv = q / vec2<f32>(aspect, 1.0) + vec2<f32>(0.5);
  // Hors de l'image : noir (pas d'étirement des bords).
  let dedans = step(0.0, tuv.x) * step(tuv.x, 1.0) * step(0.0, tuv.y) * step(tuv.y, 1.0);
  var col = sample_texture(a, tuv).rgb * dedans;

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
