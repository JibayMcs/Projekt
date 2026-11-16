/**
 * Effets livrés avec Projekt. Chacun est un module au même format que ceux qu'on peut
 * ajouter soi-même (voir effects.ts) : paramètres + corps GLSL.
 *
 * Rappels pour le GLSL : `uv` a y vers le haut (texture), `ruv` est la position dans la
 * boîte englobante de la région (0..1, y vers le bas), `p[i]` suit l'ordre des paramètres.
 */

const TAU = '6.2831853';

/** Pour une région en couleur unie, les effets qui déplacent l'image n'ont d'effet visible que via le trait projeté. */
const LINES_COLOR = 'return gFlat ? c * mix(1.0, lum(image(uv)), p[LINES]) : c;';

export const BUILTIN_EFFECTS = [
  {
    type: 'breathe',
    label: 'Respiration',
    description: 'La luminosité de la zone monte et descend doucement.',
    params: {
      speed: { default: 0.2, min: 0, max: 4, description: 'Cycles par seconde' },
      intensity: { default: 0.4, min: 0, max: 1, description: 'Amplitude de la variation' },
    },
    color: `float s = 0.5 + 0.5 * sin(${TAU} * p[0] * uTime);\nreturn c * (1.0 - p[1] * s);`,
  },
  {
    type: 'flow',
    label: 'Écoulement',
    description: "Reflets mouvants façon surface d'eau (bruit animé).",
    params: {
      speed: { default: 0.3, min: 0, max: 4, description: 'Vitesse du courant' },
      intensity: { default: 0.5, min: 0, max: 1, description: 'Contraste des reflets' },
      scale: { default: 0.5, min: 0, max: 1, description: 'Taille des motifs (petit à grand)' },
    },
    color: [
      'float freq = mix(40.0, 4.0, p[2]);',
      'vec2 drift = vec2(uTime * p[0] * 0.15, uTime * p[0] * 0.07);',
      'float n = fbm(uv * freq + drift + fbm(uv * freq * 0.5 - drift) * 1.5);',
      'float glint = smoothstep(0.62, 0.8, n);',
      'return c * (1.0 + p[1] * (n - 0.5) * 1.6) + glint * p[1] * 0.6 * c;',
    ].join('\n'),
  },
  {
    type: 'hueCycle',
    label: 'Rotation de teinte',
    description: 'La teinte de la zone tourne lentement sur le cercle chromatique.',
    params: {
      speed: { default: 0.02, min: 0, max: 1, description: 'Tours par seconde' },
      intensity: { default: 0.15, min: 0, max: 1, description: 'Amplitude de la rotation (1 = tour complet)' },
    },
    color: `return max(hueRotate(c, ${TAU} * p[1] * sin(${TAU} * p[0] * uTime)), 0.0);`,
  },
  {
    type: 'flicker',
    label: 'Scintillement',
    description: 'Variations rapides et irrégulières, façon flamme ou lumière vivante.',
    params: {
      speed: { default: 1.5, min: 0, max: 8, description: 'Fréquence du scintillement' },
      intensity: { default: 0.3, min: 0, max: 1, description: 'Amplitude' },
      scale: { default: 0.5, min: 0, max: 1, description: 'Grain spatial (0 = uniforme)' },
    },
    color: [
      'float tt = uTime * p[0] * 4.0;',
      'float n = noise(vec2(tt, 0.0)) * 0.6 + noise(vec2(tt * 2.3, 7.0)) * 0.4;',
      'n = mix(n, noise(uv * 12.0 + vec2(tt)), p[2] * 0.5);',
      'return c * (1.0 - p[1] * n);',
    ].join('\n'),
  },
  {
    type: 'ripple',
    label: 'Ondulation',
    description:
      "Déforme l'image projetée comme une surface d'eau. En couleur unie, c'est le trait projeté qui ondule par-dessus " +
      "le trait imprimé ; en « Image du dessin » ou en média, c'est l'image entière. Amplitude faible = effet « invisible ».",
    params: {
      speed: { default: 0.4, min: 0, max: 3, description: 'Vitesse du mouvement' },
      intensity: { default: 0.25, min: 0, max: 1, description: "Amplitude de la déformation (1 = 2 % de l'image)" },
      scale: { default: 0.5, min: 0, max: 1, description: 'Taille des vagues (petites à grandes)' },
      texture: { default: 0.8, min: 0, max: 1, description: 'Couleur unie : part du trait projeté (crée le mouvement)' },
      angle: { default: 0, min: 0, max: 360, description: 'Direction du courant en degrés (0 = droite, 90 = bas)' },
    },
    uv: [
      'float a = radians(p[4]);',
      'vec2 dir = vec2(cos(a), -sin(a));',
      'float freq = mix(30.0, 3.0, p[2]);',
      'vec2 q = uv * freq - dir * uTime * p[0];',
      'vec2 d = vec2(fbm(q), fbm(q + vec2(5.2, 1.3))) - 0.5;',
      'd += dir * 0.15 * sin(dot(uv, dir) * freq * 2.0 - uTime * p[0] * 3.0);',
      'return uv + d * p[1] * 0.04;',
    ].join('\n'),
    color: LINES_COLOR.replace('LINES', '3'),
  },
  {
    type: 'wind',
    label: 'Vent',
    description: "Balancement d'arbres, de voiles ou de drapeaux : le haut de la zone bouge, le pied reste fixe.",
    params: {
      speed: { default: 0.4, min: 0, max: 3, description: 'Vitesse du balancement' },
      intensity: { default: 0.3, min: 0, max: 1, description: 'Amplitude' },
      scale: { default: 0.3, min: 0, max: 1, description: 'Ondulation le long de la zone' },
      gust: { default: 0.5, min: 0, max: 1, description: 'Rafales irrégulières' },
      texture: { default: 0.8, min: 0, max: 1, description: 'Couleur unie : part du trait projeté' },
    },
    uv: [
      `float sway = sin(uTime * p[0] * ${TAU} + uv.x * mix(2.0, 30.0, p[2]));`,
      'sway += p[3] * (fbm(vec2(uTime * p[0], uv.y * 3.0)) - 0.5) * 3.0;',
      'float weight = pow(clamp(1.0 - ruv.y, 0.0, 1.0), 1.5);',
      'return uv + vec2(sway * p[1] * 0.012 * weight, 0.0);',
    ].join('\n'),
    color: LINES_COLOR.replace('LINES', '4'),
  },
  {
    type: 'pixelate',
    label: 'Pixelisation',
    description: "L'image projetée se découpe en gros pixels, qui peuvent respirer.",
    params: {
      size: { default: 0.3, min: 0, max: 1, description: 'Taille des pixels' },
      pulse: { default: 0, min: 0, max: 1, description: 'Variation animée de la taille' },
      speed: { default: 0.3, min: 0, max: 3, description: 'Vitesse de la variation' },
      texture: { default: 0.8, min: 0, max: 1, description: 'Couleur unie : part du trait projeté' },
    },
    uv: [
      `float s = mix(0.002, 0.06, p[0]) * (1.0 + 0.9 * p[1] * sin(uTime * p[2] * ${TAU}));`,
      'vec2 cell = vec2(s * uDrawingSize.y / uDrawingSize.x, s);',
      'return (floor(uv / cell) + 0.5) * cell;',
    ].join('\n'),
    color: LINES_COLOR.replace('LINES', '3'),
  },
  {
    type: 'sweep',
    label: 'Balayage lumineux',
    description: "Une bande de lumière traverse la zone, puis une pause : reflet sur un lettrage, une vitre, une armure.",
    params: {
      speed: { default: 0.3, min: 0, max: 3, description: 'Passages par seconde' },
      width: { default: 0.12, min: 0.01, max: 0.6, description: 'Largeur de la bande' },
      angle: { default: 20, min: 0, max: 360, description: 'Direction en degrés (0 = vers la droite)' },
      intensity: { default: 0.8, min: 0, max: 1, description: 'Éclat de la bande' },
      floor: { default: 0.35, min: 0, max: 1, description: 'Lumière en dehors de la bande' },
      pause: { default: 1.5, min: 0, max: 10, description: 'Pause entre deux passages (en durées de passage)' },
    },
    color: [
      'float a = radians(p[2]);',
      'vec2 dir = vec2(cos(a), sin(a));',
      'float d = dot(ruv - 0.5, dir) / (abs(dir.x) + abs(dir.y)) + 0.5;',
      'float pos = mod(uTime * p[0], 1.0 + p[5]) * (1.0 + 2.0 * p[1]) - p[1];',
      'float band = smoothstep(p[1], 0.0, abs(d - pos));',
      'return c * (p[4] + p[3] * band * 2.0);',
    ].join('\n'),
  },
  {
    type: 'reveal',
    label: 'Écriture',
    description: "La zone apparaît progressivement dans un sens, reste affichée, puis recommence : un lettrage qui s'écrit.",
    params: {
      speed: { default: 0.25, min: 0.01, max: 3, description: "Écritures par seconde (0.25 = 4 s pour s'écrire)" },
      angle: { default: 0, min: 0, max: 360, description: "Sens de l'écriture (0 = gauche à droite, 90 = haut en bas)" },
      softness: { default: 0.08, min: 0, max: 0.5, description: 'Douceur du front' },
      hold: { default: 2, min: 0, max: 10, description: 'Temps affiché avant de recommencer (en durées d\'écriture)' },
      floor: { default: 0, min: 0, max: 1, description: 'Lumière avant le passage' },
    },
    color: [
      'float a = radians(p[1]);',
      'vec2 dir = vec2(cos(a), sin(a));',
      'float d = dot(ruv - 0.5, dir) / (abs(dir.x) + abs(dir.y)) + 0.5;',
      'float soft = max(p[2], 0.001);',
      'float r = clamp(mod(uTime * p[0], 1.0 + p[3]), 0.0, 1.0) * (1.0 + soft);',
      'float shown = 1.0 - smoothstep(r - soft, r, d);',
      'return c * (p[4] + (1.0 - p[4]) * shown);',
    ].join('\n'),
  },
  {
    type: 'sparkle',
    label: 'Étincelles',
    description: 'De petits points scintillent au hasard : étoiles, reflets sur la mer, lettrage doré.',
    params: {
      speed: { default: 2, min: 0, max: 10, description: 'Vitesse du scintillement' },
      density: { default: 0.4, min: 0, max: 1, description: 'Finesse des points' },
      intensity: { default: 0.8, min: 0, max: 1, description: 'Éclat' },
      floor: { default: 0.4, min: 0, max: 1, description: 'Lumière de fond' },
      sharpness: { default: 0.6, min: 0, max: 1, description: 'Rareté et brièveté des éclats' },
    },
    color: [
      'vec2 cell = floor(uv * mix(10.0, 220.0, p[1]) * vec2(uDrawingSize.x / uDrawingSize.y, 1.0));',
      'float h = hash(cell);',
      `float tw = pow(max(0.0, sin(uTime * p[0] * (1.0 + h * 3.0) + h * ${TAU})), mix(1.0, 40.0, p[4]));`,
      'return c * (p[3] + p[2] * tw * 2.0);',
    ].join('\n'),
  },
  {
    type: 'edges',
    label: 'Trait vivant',
    description: "La lumière se concentre le long des contours du dessin et y circule en vagues.",
    params: {
      speed: { default: 0.3, min: 0, max: 3, description: 'Vitesse des vagues' },
      intensity: { default: 0.8, min: 0, max: 1, description: 'Éclat des contours' },
      frequency: { default: 0.3, min: 0, max: 1, description: 'Nombre de vagues' },
      floor: { default: 0.2, min: 0, max: 1, description: 'Lumière hors contours' },
      angle: { default: 0, min: 0, max: 360, description: 'Direction des vagues' },
    },
    color: [
      'vec2 e = 1.5 / uDrawingSize;',
      'float gx = lum(image(uv + vec2(e.x, 0.0))) - lum(image(uv - vec2(e.x, 0.0)));',
      'float gy = lum(image(uv + vec2(0.0, e.y))) - lum(image(uv - vec2(0.0, e.y)));',
      'float edge = clamp(length(vec2(gx, gy)) * 4.0, 0.0, 1.0);',
      'float a = radians(p[4]);',
      `float wave = 0.5 + 0.5 * sin(dot(ruv, vec2(cos(a), sin(a))) * mix(2.0, 60.0, p[2]) - uTime * p[0] * ${TAU});`,
      'return c * (p[3] + p[1] * 2.0 * edge * wave);',
    ].join('\n'),
  },
  {
    type: 'rain',
    label: 'Pluie',
    description: 'Des traits de lumière tombent dans la zone.',
    params: {
      speed: { default: 1, min: 0, max: 4, description: 'Vitesse de chute' },
      density: { default: 0.4, min: 0, max: 1, description: 'Nombre de gouttes' },
      intensity: { default: 0.6, min: 0, max: 1, description: 'Éclat des gouttes' },
      slant: { default: 10, min: -45, max: 45, description: 'Inclinaison en degrés' },
      floor: { default: 0.5, min: 0, max: 1, description: 'Lumière de fond' },
      length: { default: 0.3, min: 0, max: 1, description: 'Longueur des traits' },
    },
    color: [
      'vec2 r = ruv;',
      'r.x += r.y * tan(radians(p[3]));',
      'float cols = mix(20.0, 200.0, p[1]);',
      'float h = hash(vec2(floor(r.x * cols), 3.1));',
      'float y = fract(r.y * (0.6 + h) * 2.0 - uTime * p[0] * (0.7 + h));',
      'float len = mix(0.03, 0.3, p[5]);',
      'float streak = smoothstep(len, 0.0, y) * smoothstep(0.5, 0.15, abs(fract(r.x * cols) - 0.5));',
      'return c * p[4] + p[2] * streak * mix(vec3(1.0), c, 0.3);',
    ].join('\n'),
  },
  {
    type: 'lightning',
    label: 'Éclairs',
    description: 'Des éclats blancs brefs et irréguliers, comme un orage.',
    params: {
      rate: { default: 0.8, min: 0, max: 4, description: "Occasions d'éclair par seconde" },
      intensity: { default: 0.9, min: 0, max: 1, description: 'Force des éclairs' },
      floor: { default: 0.6, min: 0, max: 1, description: 'Lumière entre les éclairs' },
      duration: { default: 0.4, min: 0, max: 1, description: 'Durée des éclairs' },
    },
    color: [
      'float tt = fract(uTime * p[0]);',
      'float h = hash(vec2(floor(uTime * p[0]), 9.7));',
      'float flash = step(0.75, h) * exp(-tt * mix(30.0, 4.0, p[3])) * (0.6 + 0.4 * step(0.5, fract(tt * 13.0)));',
      'return mix(c * p[2], vec3(1.0), clamp(flash * p[1], 0.0, 1.0));',
    ].join('\n'),
  },
  {
    type: 'daynight',
    label: 'Jour / nuit',
    description: 'La zone passe lentement d\'une lumière chaude de jour à une lumière bleutée de nuit.',
    params: {
      speed: { default: 1, min: 0, max: 30, description: 'Cycles par minute' },
      night: { default: 0.5, min: 0, max: 1, description: 'Luminosité de la nuit' },
      warmth: { default: 0.5, min: 0, max: 1, description: 'Chaleur du jour' },
    },
    color: [
      `float ph = 0.5 + 0.5 * sin(${TAU} * uTime * p[0] / 60.0);`,
      'vec3 day = c * mix(vec3(1.0), vec3(1.1, 0.95, 0.8), p[2]);',
      'vec3 night = c * vec3(0.35, 0.45, 0.9) * p[1];',
      'return mix(night, day, ph);',
    ].join('\n'),
  },
];
