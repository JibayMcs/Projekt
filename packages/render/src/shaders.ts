export const fullscreenVertex = /* glsl */ `
varying vec2 vUv;
void main() {
  vUv = uv;
  gl_Position = vec4(position.xy, 0.0, 1.0);
}
`;

/** Rangées de la table des régions (voir Renderer.updateRegionTable). */
export const REGION_ROWS = 3 + 2 * 4;

/**
 * Passe 1, dans l'espace du dessin : calcule la lumière à projeter sur chaque région.
 * Le shader est assemblé à partir des modules d'effets enregistrés.
 *
 * Table des régions (256 x REGION_ROWS texels, indexée par le canal rouge du masque) :
 *   rangée 0 : couleur rgb + opacité
 *   rangée 1 : source (0 couleur, 1 image du dessin, 2 média), case média, calage, proportions du média
 *   rangée 2 : boîte englobante de la région dans le dessin (x0, y0, x1, y1, y vers le bas)
 *   rangées 3+2k et 4+2k : effet k de la pile (id, puis 7 paramètres)
 */
export function compositeFragment(modules: { shaderId: number; type: string; uv?: string; color?: string; glsl?: string }[]): string {
  const globals = modules.filter((m) => m.glsl).map((m) => `// ${m.type}\n${m.glsl}`);
  const uvFns = modules.filter((m) => m.uv).map((m) => `vec2 uv_${m.type}(vec2 uv, vec2 ruv, float p[7]) {\n${m.uv}\n}`);
  const colorFns = modules.filter((m) => m.color).map((m) => `vec3 col_${m.type}(vec3 c, vec2 uv, vec2 ruv, float p[7]) {\n${m.color}\n}`);
  const uvCases = modules.filter((m) => m.uv).map((m) => `  if (id == ${m.shaderId}) return uv_${m.type}(uv, ruv, p);`);
  const colorCases = modules.filter((m) => m.color).map((m) => `  if (id == ${m.shaderId}) return col_${m.type}(c, uv, ruv, p);`);

  return /* glsl */ `
precision highp float;
varying vec2 vUv;

uniform sampler2D uPrint;
uniform sampler2D uMask;
uniform sampler2D uRegions;
uniform sampler2D uMedia0;
uniform sampler2D uMedia1;
uniform sampler2D uMedia2;
uniform sampler2D uMedia3;
uniform bool uHasPrint;
uniform bool uHasMask;
uniform float uTime;
uniform float uPrintMix;   // 0 = lumière seule, 1 = trait du dessin visible
uniform bool uSimulatePaper; // aperçu : simule le papier éclairé
uniform vec4 uCursor;      // croix de visée : x, y (dessin, y vers le bas), rayon, visible
uniform float uFocus;      // index de la région en cours d'édition (-1 : aucune)
uniform float uDim;        // atténuation des autres régions pendant l'édition
uniform vec2 uDrawingSize;
uniform bool uBackgroundImage; // hors des régions : projeter l'image du dessin

const float ROWS = ${REGION_ROWS}.0;

// État de la région en cours, lisible par les modules.
bool gFlat;   // région en couleur unie
vec4 gBox;    // boîte englobante (x0, y0, x1, y1), y vers le bas

float hash(vec2 p) {
  return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

float noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
             mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

float fbm(vec2 p) {
  float v = 0.0;
  float a = 0.5;
  for (int i = 0; i < 5; i++) {
    v += a * noise(p);
    p *= 2.02;
    a *= 0.5;
  }
  return v;
}

vec3 hueRotate(vec3 c, float angle) {
  const vec3 k = vec3(0.57735);
  float ca = cos(angle);
  return c * ca + cross(k, c) * sin(angle) + k * dot(k, c) * (1.0 - ca);
}

vec3 image(vec2 uv) {
  return uHasPrint ? texture2D(uPrint, uv).rgb : vec3(1.0);
}

float lum(vec3 c) {
  return dot(c, vec3(0.299, 0.587, 0.114));
}

vec4 row(float x, float r) {
  return texture2D(uRegions, vec2(x, (r + 0.5) / ROWS));
}

/** Média calé dans la boîte de la région : r va de 0 à 1 dans la boîte, y vers le bas. */
vec3 media(vec4 src, vec2 r) {
  float ra = (gBox.z - gBox.x) * uDrawingSize.x / max((gBox.w - gBox.y) * uDrawingSize.y, 1e-5);
  float ma = max(src.w, 1e-5);
  vec2 s = vec2(1.0);
  if (src.z < 0.5) {          // remplir en rognant
    if (ra > ma) s.y = ma / ra; else s.x = ra / ma;
  } else if (src.z < 1.5) {   // tout montrer
    if (ra > ma) s.x = ra / ma; else s.y = ma / ra;
  }
  vec2 m = (r - 0.5) * s + 0.5;
  if (any(lessThan(m, vec2(0.0))) || any(greaterThan(m, vec2(1.0)))) return vec3(0.0);
  m.y = 1.0 - m.y;
  int slot = int(src.y + 0.5);
  if (slot == 0) return texture2D(uMedia0, m).rgb;
  if (slot == 1) return texture2D(uMedia1, m).rgb;
  if (slot == 2) return texture2D(uMedia2, m).rgb;
  return texture2D(uMedia3, m).rgb;
}

/** Position dans la boîte de la région (0..1, y vers le bas). */
vec2 regionUv(vec2 uv) {
  return (vec2(uv.x, 1.0 - uv.y) - gBox.xy) / max(gBox.zw - gBox.xy, vec2(1e-5));
}

// --- Modules ---
${globals.join('\n\n')}

${uvFns.join('\n\n')}

${colorFns.join('\n\n')}

vec2 applyUv(int id, vec2 uv, vec2 ruv, float p[7]) {
${uvCases.join('\n')}
  return uv;
}

vec3 applyColor(int id, vec3 c, vec2 uv, vec2 ruv, float p[7]) {
${colorCases.join('\n')}
  return c;
}

/** Anneau + croix d'épaisseur constante à l'écran, en blanc : visible sur le papier. */
float cursorMask(vec2 q) {
  if (uCursor.w < 0.5) return 0.0;
  vec2 d = (q - uCursor.xy) * uDrawingSize;
  float px = length(fwidth(q * uDrawingSize));
  float r = uCursor.z * max(uDrawingSize.x, uDrawingSize.y);
  float ring = 1.0 - smoothstep(0.0, 1.5 * px, abs(length(d) - r));
  float arm = r + 18.0 * px;
  float cr = (1.0 - smoothstep(0.0, 1.2 * px, abs(d.x))) * step(abs(d.y), arm) * step(r * 0.5, abs(d.y))
           + (1.0 - smoothstep(0.0, 1.2 * px, abs(d.y))) * step(abs(d.x), arm) * step(r * 0.5, abs(d.x));
  return clamp(ring + cr, 0.0, 1.0);
}

void main() {
  // Le masque est stocké de haut en bas, les textures image de bas en haut.
  vec2 q = vec2(vUv.x, 1.0 - vUv.y);
  vec3 paper = image(vUv);
  vec3 light = uBackgroundImage ? paper : vec3(0.0);

  float idx = uHasMask ? floor(texture2D(uMask, q).r * 255.0 + 0.5) : 0.0;
  float x = (idx + 0.5) / 256.0;
  vec4 src = row(x, 1.0);
  // src.w (proportions du média) vaut au moins 1 pour une région active : un index sans
  // région, ou une région désactivée, laisse voir le fond au lieu de faire un trou noir.
  if (idx > 0.0 && src.w > 0.0) {
    vec4 base = row(x, 0.0);
    gBox = row(x, 2.0);
    gFlat = src.x < 0.5;
    vec2 ruv = regionUv(vUv);

    // Pile d'effets, étape 1 : où lire l'image.
    vec2 uv = vUv;
    for (int k = 0; k < 4; k++) {
      vec4 a = row(x, 3.0 + 2.0 * float(k));
      int id = int(a.x + 0.5);
      if (id == 0) continue;
      vec4 b = row(x, 4.0 + 2.0 * float(k));
      float p[7] = float[7](a.y, a.z, a.w, b.x, b.y, b.z, b.w);
      uv = applyUv(id, uv, ruv, p);
    }

    // Source, teintée par la couleur de la région.
    vec3 c = base.rgb;
    if (src.x > 1.5) c *= media(src, regionUv(uv));
    else if (src.x > 0.5) c *= image(uv);

    // Pile d'effets, étape 2 : la couleur.
    for (int k = 0; k < 4; k++) {
      vec4 a = row(x, 3.0 + 2.0 * float(k));
      int id = int(a.x + 0.5);
      if (id == 0) continue;
      vec4 b = row(x, 4.0 + 2.0 * float(k));
      float p[7] = float[7](a.y, a.z, a.w, b.x, b.y, b.z, b.w);
      c = applyColor(id, c, uv, ruv, p);
    }

    light = max(c, 0.0) * base.a;
    if (uFocus >= 0.0 && abs(idx - uFocus) > 0.5) light *= uDim;
  }

  // Aide au calage : le trait est ajouté par-dessus, sans écraser les animations.
  vec3 col = uSimulatePaper
    ? paper * (0.18 + light)          // papier sous lumière ambiante faible + projection
    : light + paper * 0.3 * uPrintMix;
  col = mix(col, vec3(1.0), cursorMask(q));
  gl_FragColor = vec4(col, 1.0);
}
`;
}

/**
 * Passe 2, dans l'espace du projecteur. La déformation (4 coins ou grille) est portée
 * par le maillage : vUv contient déjà les coordonnées dans le dessin (y vers le bas).
 * On applique ensuite luminosité, contraste et gamma.
 */
export const outputFragment = /* glsl */ `
precision highp float;
varying vec2 vUv;

uniform sampler2D uComposite;
uniform float uBrightness;
uniform float uContrast;
uniform float uGamma;
uniform float uBlack;
uniform bool uTestPattern;
uniform vec2 uPrintSize;

vec3 testPattern(vec2 q) {
  vec2 cells = uPrintSize / max(uPrintSize.x, uPrintSize.y) * 16.0;
  vec2 g = abs(fract(q * cells + 0.5) - 0.5) / fwidth(q * cells);
  float line = 1.0 - min(min(g.x, g.y), 1.0);
  vec2 e = min(q, 1.0 - q);
  float border = step(min(e.x, e.y), 0.004);
  float cross = step(abs(q.x - 0.5), 0.002) + step(abs(q.y - 0.5), 0.002);
  vec3 c = vec3(line * 0.6);
  c = mix(c, vec3(1.0, 0.2, 0.2), border);
  c = mix(c, vec3(0.2, 1.0, 0.4), clamp(cross, 0.0, 1.0));
  return c;
}

void main() {
  vec2 q = vUv;
  vec3 c = uTestPattern ? testPattern(q) : texture2D(uComposite, vec2(q.x, 1.0 - q.y)).rgb;
  c = (c - 0.5) * uContrast + 0.5;
  c = max(c * uBrightness, 0.0);
  c = pow(c, vec3(1.0 / uGamma));
  c *= 1.0 - uBlack;
  gl_FragColor = vec4(c, 1.0);
}
`;
