// Orbites polyrythmiques : les 34 pendules du pendulum wave (N = 416 + k oscillations en 898 temps),
// une bille par anneau (grave au centre), reliées par la ligne de phase.
// p[0] position (temps), p[1] pompe, p[2] kick (impulsion 1 -> 0), p[3] basse, p[4] taille,
// p[5] force des frappes, p[6] démo (1 = position tirée de l'horloge, sans Ableton).

const float pk_T = 898.0;
const int pk_NB = 34;

vec3 pk_hsv(float h, float s, float v) {
  vec3 k = clamp(abs(mod(h * 6.0 + vec3(0.0, 4.0, 2.0), 6.0) - 3.0) - 1.0, 0.0, 1.0);
  return v * mix(vec3(1.0), k, s);
}

float pk_seg(vec2 p, vec2 a, vec2 b) {
  vec2 pa = p - a, ba = b - a;
  float h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-8), 0.0, 1.0);
  return length(pa - ba * h);
}

vec3 pk_render(vec2 uv, float p[7]) {
  float asp = uDrawingSize.x / max(uDrawingSize.y, 1.0);
  vec2 q = (uv - 0.5) * vec2(asp, 1.0);
  float px = 1.0 / max(uDrawingSize.y, 1.0);
  float pos = p[6] > 0.5 ? mod(uTime * 2.0, 920.0) : p[0];

  // --- Sections du morceau ---
  float inB = smoothstep(158.0, 162.0, pos) * (1.0 - smoothstep(222.0, 226.0, pos));  // break
  float inD = smoothstep(832.0, 898.0, pos);                                        // convergence
  float after = smoothstep(898.4, 899.5, pos);                                      // après la frappe
  float flash = pos >= 898.0 ? exp(-(pos - 898.0) * 2.0) : 0.0;                     // frappe finale

  float zoom = p[4] * mix(1.0, 0.78, inB);
  float dim = mix(1.0, 0.5, inB);
  float sat = mix(0.85, 0.12, max(inB * 0.85, inD * inD));

  float r0 = 0.045 * zoom;
  float r1 = 0.47 * zoom;
  float dr = (r1 - r0) / float(pk_NB - 1);
  float ballR = dr * 0.36;
  float pump = 0.55 + 0.65 * clamp(p[1], 0.0, 1.0);
  float rr = length(q);

  vec3 col = vec3(0.0);
  // Lueur de basse au centre.
  col += vec3(0.38, 0.06, 0.28) * clamp(p[3], 0.0, 1.0) * 0.7 * exp(-rr / (0.35 * zoom)) * dim;

  vec2 prev = vec2(0.0);
  for (int k = 0; k < pk_NB; k++) {
    float fk = float(k);
    float N = 416.0 + fk;
    float ph = fract(N * pos / pk_T);
    float vis = smoothstep(fk * 2.6, fk * 2.6 + 4.0, pos + 1e-4) * (1.0 - after);
    float r = r0 + dr * fk;
    float ang = 6.2831853 * ph;
    vec2 b = r * vec2(sin(ang), cos(ang));
    vec3 hue = pk_hsv(0.78 * fk / float(pk_NB - 1), sat, 1.0);

    // Frappe : une par oscillation, au passage en haut.
    float since = ph * pk_T / N;
    float strike = exp(-since * 3.5) * p[5];

    float ring = (1.0 - smoothstep(0.0, px * 1.5, abs(rr - r))) * 0.09;
    float dB = length(q - b);
    float br = ballR * (1.0 + 0.6 * strike);
    float ball = 1.0 - smoothstep(br - px, br + px, dB);
    float halo = exp(-dB / (ballR * (1.4 + 3.0 * strike))) * (0.2 + 0.9 * strike);
    float line = 0.0;
    if (k > 0) line = (1.0 - smoothstep(px * 0.6, px * 2.2, pk_seg(q, prev, b))) * 0.5 * pump;
    prev = b;

    col += hue * vis * dim * (ring + ball * (0.85 + strike) + halo * 0.55 + line);
  }

  // Onde de choc du kick : part du centre et traverse les orbites.
  float kick = clamp(p[2], 0.0, 1.0);
  float kr = r1 * 1.1 * (1.0 - kick);
  col += vec3(1.0, 0.95, 0.9) * exp(-abs(rr - kr) / (px * 5.0 + 0.012 * (1.0 - kick))) * kick * 0.7 * dim * (1.0 - after);

  col *= mix(1.0, pump, 0.4);
  col = 1.0 - exp(-col * 1.3);
  col = mix(col, vec3(1.0), flash);
  return col;
}
