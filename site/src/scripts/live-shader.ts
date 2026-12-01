// Live background shader: a light in the dark, ported from the BEYOND MATTER
// "prismatic light" visual (source, anamorphic cross, spikes, off-centre
// iridescent slivers, ghosts) and simplified for a single WebGL2 pass.
// No audio: the envelopes that drive it are simulated slowly in JS.

export interface LiveShaderOptions {
  /** Cold fringe colour (linear-ish sRGB, 0..1). Default: cyan complementary to the magenta. */
  cold?: [number, number, number];
  /** Warm fringe colour. Default: logo magenta #E64DB3. */
  warm?: [number, number, number];
  /** Time (seconds) used for the still frame (reduced motion). */
  stillTime?: number;
  /** Fixed start time (seconds) of the simulation, for reproducible captures. Default: random. */
  startTime?: number;
  /** Force a still frame whatever the user preference says. */
  forceStill?: boolean;
  /** Called once the first frame has been drawn. */
  onReady?: () => void;
  /** Called when WebGL2 is unavailable or the context is lost for good. */
  onUnsupported?: () => void;
}

export interface LiveShaderStats {
  scale: number;
  fpsCap: number;
  /** Average GPU time per frame in ms (needs EXT_disjoint_timer_query_webgl2), else null. */
  gpuMs: number | null;
  /** Average CPU time spent issuing a frame, ms. */
  cpuMs: number;
  frames: number;
  running: boolean;
}

export interface LiveShaderHandle {
  destroy(): void;
  stats(): LiveShaderStats;
}

const VERT = `#version 300 es
in vec2 aPos;
out vec2 vUv;
void main() { vUv = aPos * 0.5 + 0.5; gl_Position = vec4(aPos, 0.0, 1.0); }`;

const FRAG = `#version 300 es
precision highp float;
in vec2 vUv;
out vec4 outColor;

uniform vec2 uRes;
uniform float uTime;
uniform vec2 uMouse;     // -0.5..0.5, eased in JS
uniform vec4 uEnv;       // x bass (source intensity), y treble (agitation), z mid (ghosts), w energy
uniform float uEvent;    // 0..1 sister sources spreading apart
uniform float uGlitch;   // 0..1 brief slicing burst
uniform vec3 uCold;
uniform vec3 uWarm;

const float TAU = 6.2831853;

float h11(float x) { return fract(sin(x * 127.1) * 43758.5453); }
float h21(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }

// Thin streak: segment centred on o, direction d, half length L, thickness e.
float sliver(vec2 p, vec2 o, vec2 d, float L, float e) {
  vec2 q = p - o;
  float l = dot(q, d);
  float off = abs(q.x * d.y - q.y * d.x);
  return exp(-off / e) * exp(-pow(abs(l) / L, 2.0) * 2.0);
}

// One light source: core, cross, spikes.
float source(vec2 s, float i, float t) {
  float r = length(s);
  float v = exp(-r * r / 0.000006) * 2.5 + 0.00025 / (r * r + 0.00008);
  v += exp(-abs(s.y) / 0.0007) * exp(-abs(s.x) / (0.05 + 0.4 * i)) * 0.7;
  v += exp(-abs(s.x) / 0.0008) * exp(-abs(s.y) / (0.03 + 0.22 * i)) * 0.45;
  float a = atan(s.y, s.x) + sin(t * 0.05) * 0.3;
  v += pow(abs(cos(a * 3.0)), 900.0) * exp(-r / (0.02 + 0.08 * i)) * 0.6;
  v += pow(abs(cos(a * 4.0 + 0.4)), 1500.0) * exp(-r / (0.015 + 0.04 * i)) * 0.4;
  return v * i;
}

void main() {
  vec2 uv = vUv;
  float aspect = uRes.x / max(uRes.y, 1.0);
  float bass = uEnv.x, treble = uEnv.y, mid = uEnv.z, energy = uEnv.w;
  float t = uTime;
  float disp = 0.012 + 0.01 * mid;

  // The source sits at the centre, slightly above the middle, right behind the title
  // (the page lays a veil under the text so it stays readable, see index.astro).
  vec2 centre = vec2(0.0, 0.06);
  vec2 s = (uv - vec2(0.5)) * vec2(aspect, 1.0) - centre;
  // Gentle mouse parallax: the whole light drifts toward the pointer.
  s -= uMouse * vec2(0.10, 0.07);

  // Glitch: horizontal slices shifted, renewed 30 times per second.
  float slice = floor(uv.y * 24.0);
  float kg = floor(t * 30.0);
  float hg = h21(vec2(slice, kg));
  s.x += (hg - 0.5) * 0.10 * uGlitch * step(0.55, h21(vec2(slice * 3.1, kg)));
  float cut = 1.0 - uGlitch * step(0.9, h11(kg * 1.37)) * 0.8;
  float i = bass * (0.25 + 0.75 * energy) * cut;

  float white = source(s, i, t);
  float gap = 0.12 * uEvent;
  white += source(s - vec2(gap, 0.02 * uEvent), i * uEvent * 0.7, t + 3.0);
  white += source(s + vec2(gap * 0.8, 0.03 * uEvent), i * uEvent * 0.5, t + 7.0);
  vec3 col = vec3(white) * vec3(0.95, 0.97, 1.0);
  // Atmosphere: magenta bloom around the source, a cooler one offset toward the lower left.
  float rr0 = length(s);
  col += vec3(1.0, 0.86, 0.96) * exp(-rr0 * rr0 / 0.0012) * 0.35 * i;
  col += uWarm * (exp(-rr0 * 2.2) * 0.24 + exp(-rr0 * rr0 / 0.006) * 0.45) * i
    + uCold * exp(-length(s + vec2(0.12, 0.05)) * 4.5) * 0.05 * i;

  // Off-centre slivers, each split into three channels like a prism.
  float cadence = 1.2 + 5.0 * treble + 14.0 * uGlitch;
  float k = floor(t * cadence);
  float n = 2.0 + 4.0 * clamp(treble * 0.8 + 0.3 * energy + uGlitch, 0.0, 1.0);
  for (int j = 0; j < 6; j++) {
    float fj = float(j);
    if (fj >= n) break;
    float h = h21(vec2(k, fj));
    float h2 = h21(vec2(k + 31.0, fj * 1.7));
    float h3 = h21(vec2(k - 17.0, fj * 2.3));
    float ang = h * TAU;
    vec2 d = vec2(cos(ang), sin(ang));
    vec2 nrm = vec2(-d.y, d.x);
    vec2 o = d * (h2 - 0.5) * 0.25 + nrm * (h3 - 0.5) * 0.12;
    float L = (0.04 + 0.3 * h2 * h2) * (1.0 + 0.4 * energy);
    float e = 0.0005 + 0.0008 * h3;
    float force = (0.25 + 0.9 * h3) * i * (0.6 + 0.8 * treble);
    vec2 off = nrm * disp * (0.3 + h3);
    float rr = sliver(s, o - off, d, L, e);
    float rg = sliver(s, o, d, L, e);
    float rb = sliver(s, o + off, d, L, e);
    float halo = sliver(s, o, d, L * 0.8, e * 9.0);
    // Mostly magenta slivers (the brand), one in four cold.
    vec3 tint = mix(uCold, uWarm, step(0.25, h2));
    vec3 core = mix(uCold, vec3(1.0), 0.65);
    vec3 fringe = uCold * rr + core * rg + uWarm * rb;
    col += (fringe * 0.7 + vec3(rg) * 0.35 + tint * halo * 0.32) * force;
  }

  // Ghosts: soft coloured halos along an axis that changes now and then.
  float axis = h11(floor(t * 0.35)) * TAU;
  vec2 dg = vec2(cos(axis), sin(axis));
  for (int g = 1; g <= 3; g++) {
    float fg = float(g);
    vec2 c = dg * (0.05 + 0.07 * fg) * (1.0 + 0.3 * sin(t * 0.4 + fg));
    float rg = length(s - c);
    float halo = exp(-rg * rg / (0.0004 * fg)) * (0.1 + 0.35 * mid) * i;
    col += halo * (g == 2 ? uCold : uWarm);
  }

  // Logo nod 1 (pixels): a faint coarse pixel grid lit around the source, magenta.
  vec2 cell = floor((uv * vec2(aspect, 1.0) - vec2(0.5 * aspect, 0.5)) * 46.0);
  float px = h21(cell + floor(t * 0.5));
  float rs = length(s);
  col += uWarm * step(0.86, px) * exp(-rs * 3.2) * 0.06 * (0.4 + 0.6 * bass);

  // Logo nod 2 (wave): the horizontal arm of the cross carries a very slow ripple.
  float wave = exp(-abs(s.y - 0.012 * sin(s.x * 26.0 - t * 0.8) * exp(-abs(s.x) * 2.0)) / 0.0016);
  col += mix(uCold, uWarm, 0.5 + 0.5 * sin(s.x * 5.0 + t * 0.2)) * wave * exp(-abs(s.x) / 0.55) * 0.06 * i;

  // Fine grain where there is light.
  float grain = h21(gl_FragCoord.xy + vec2(t * 61.0, t * 17.0)) - 0.5;
  col += col * grain * 0.25;

  // Grade: crushed blacks on #0B0B10, soft highlights.
  col = max(col - vec3(0.006), vec3(0.0));
  col = vec3(1.0) - exp(-col * (1.8 + 0.9 * energy));
  col += vec3(0.0431, 0.0431, 0.0627) * (1.0 - col);
  outColor = vec4(col, 1.0);
}`;

function compile(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader | null {
  const sh = gl.createShader(type);
  if (!sh) return null;
  gl.shaderSource(sh, src);
  gl.compileShader(sh);
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
    console.warn('[live-shader]', gl.getShaderInfoLog(sh));
    gl.deleteShader(sh);
    return null;
  }
  return sh;
}

const smooth = (a: number, b: number, k: number) => a + (b - a) * k;

/** Slow simulated "audio" envelopes: sums of incommensurate sines plus occasional events. */
function envelopes(t: number) {
  const bass = 0.8 + 0.2 * Math.sin(t * 0.55) + 0.1 * Math.sin(t * 1.3 + 1.7);
  const treble = 0.35 + 0.25 * Math.sin(t * 0.31 + 0.5) * Math.sin(t * 0.13) + 0.1 * Math.sin(t * 0.9);
  const mid = 0.5 + 0.4 * Math.sin(t * 0.23 + 2.0);
  const energy = 0.55 + 0.25 * Math.sin(t * 0.09) + 0.1 * Math.sin(t * 0.37 + 1.0);
  // Events: a sister-source spread every ~14 s lasting ~3 s, a glitch burst every ~23 s lasting ~0.5 s.
  const ev = Math.max(0, Math.sin(((t % 14) / 14) * Math.PI * 2 - 1.2));
  const event = Math.pow(ev, 6);
  const gp = (t % 23) / 23;
  const glitch = gp > 0.9 && gp < 0.92 ? 1 : 0;
  return { bass, treble: Math.max(0.05, treble), mid, energy, event, glitch };
}

export function mountLiveShader(canvas: HTMLCanvasElement, opts: LiveShaderOptions = {}): LiveShaderHandle | null {
  const gl = canvas.getContext('webgl2', {
    alpha: false,
    antialias: false,
    depth: false,
    stencil: false,
    powerPreference: 'low-power',
    preserveDrawingBuffer: false,
  });
  if (!gl) {
    opts.onUnsupported?.();
    return null;
  }

  const vs = compile(gl, gl.VERTEX_SHADER, VERT);
  const fs = compile(gl, gl.FRAGMENT_SHADER, FRAG);
  const prog = gl.createProgram();
  if (!vs || !fs || !prog) {
    opts.onUnsupported?.();
    return null;
  }
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    console.warn('[live-shader]', gl.getProgramInfoLog(prog));
    opts.onUnsupported?.();
    return null;
  }
  gl.useProgram(prog);

  const vao = gl.createVertexArray();
  gl.bindVertexArray(vao);
  const buf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buf);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const loc = gl.getAttribLocation(prog, 'aPos');
  gl.enableVertexAttribArray(loc);
  gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);

  const U = (n: string) => gl.getUniformLocation(prog, n);
  const uRes = U('uRes'), uTime = U('uTime'), uMouse = U('uMouse'), uEnv = U('uEnv');
  const uEvent = U('uEvent'), uGlitch = U('uGlitch'), uCold = U('uCold'), uWarm = U('uWarm');
  const cold = opts.cold ?? [0.31, 0.76, 0.91];
  const warm = opts.warm ?? [0.902, 0.302, 0.702];
  gl.uniform3fv(uCold, cold);
  gl.uniform3fv(uWarm, warm);

  // Optional GPU timer (often disabled in browsers; the CPU/rAF proxy covers the rest).
  const timerExt = gl.getExtension('EXT_disjoint_timer_query_webgl2');
  let pendingQuery: WebGLQuery | null = null;
  let gpuAvg: number | null = null;

  const reduced = opts.forceStill || window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const stillTime = opts.stillTime ?? 7.3;
  const MAX_DPR = 1.5;
  const BUDGET_MS = 4;

  let scale = 0.75;        // adaptive internal resolution factor
  let fpsCap = 60;
  let running = false;
  let visible = true;
  let destroyed = false;
  let raf = 0;
  let frames = 0;
  let cpuAvg = 0;
  let slowFrames = 0;
  let fastFrames = 0;
  let lastDraw = 0;
  let lastTick = 0;
  let simTime = 0;
  let ready = false;
  const mouseTarget = { x: 0, y: 0 };
  const mouse = { x: 0, y: 0 };

  function resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, MAX_DPR);
    const w = Math.max(2, Math.round(canvas.clientWidth * dpr * scale));
    const h = Math.max(2, Math.round(canvas.clientHeight * dpr * scale));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
      gl!.viewport(0, 0, w, h);
    }
  }

  function draw(t: number) {
    resize();
    const e = envelopes(t);
    const cpuStart = performance.now();
    let timing: WebGLQuery | null = null;
    if (timerExt && !pendingQuery && !reduced) {
      timing = gl!.createQuery();
      if (timing) gl!.beginQuery(timerExt.TIME_ELAPSED_EXT, timing);
    }
    gl!.uniform2f(uRes, canvas.width, canvas.height);
    gl!.uniform1f(uTime, t);
    gl!.uniform2f(uMouse, mouse.x, mouse.y);
    gl!.uniform4f(uEnv, e.bass, e.treble, e.mid, e.energy);
    gl!.uniform1f(uEvent, e.event);
    gl!.uniform1f(uGlitch, e.glitch);
    gl!.drawArrays(gl!.TRIANGLES, 0, 3);
    if (timerExt && timing) {
      gl!.endQuery(timerExt.TIME_ELAPSED_EXT);
      pendingQuery = timing;
    } else if (timerExt && pendingQuery) {
      if (gl!.getQueryParameter(pendingQuery, gl!.QUERY_RESULT_AVAILABLE)) {
        if (!gl!.getParameter(timerExt.GPU_DISJOINT_EXT)) {
          const ms = (gl!.getQueryParameter(pendingQuery, gl!.QUERY_RESULT) as number) / 1e6;
          gpuAvg = gpuAvg === null ? ms : smooth(gpuAvg, ms, 0.1);
        }
        gl!.deleteQuery(pendingQuery);
        pendingQuery = null;
      }
    }
    const cpu = performance.now() - cpuStart;
    cpuAvg = frames === 0 ? cpu : smooth(cpuAvg, cpu, 0.05);
    frames++;
    if (!ready) {
      ready = true;
      opts.onReady?.();
    }
  }

  /** Adapt the internal resolution and frame cap from the measured frame interval / GPU time. */
  function adapt(interval: number) {
    // Frame interval is the proxy that works everywhere: a struggling device misses its vsync.
    const target = 1000 / fpsCap;
    const costly = (gpuAvg !== null && gpuAvg > BUDGET_MS) || interval > target * 1.35;
    const cheap = (gpuAvg !== null ? gpuAvg < BUDGET_MS * 0.5 : interval < target * 1.1) && scale < 1;
    if (costly) {
      slowFrames++;
      fastFrames = 0;
    } else if (cheap) {
      fastFrames++;
      slowFrames = 0;
    } else {
      slowFrames = fastFrames = 0;
    }
    if (slowFrames > 20) {
      slowFrames = 0;
      if (scale > 0.4) scale = Math.max(0.4, scale * 0.8);
      else if (fpsCap > 30) fpsCap = 30;
    } else if (fastFrames > 180 && fpsCap === 60) {
      fastFrames = 0;
      scale = Math.min(1, scale * 1.1);
    }
  }

  function tick(now: number) {
    raf = 0;
    if (!running || destroyed) return;
    raf = requestAnimationFrame(tick);
    const sinceDraw = now - lastDraw;
    if (sinceDraw < 1000 / fpsCap - 2) return; // frame cap
    const interval = lastTick ? now - lastTick : 16.7;
    lastTick = now;
    lastDraw = now;
    simTime += Math.min(interval, 100) / 1000;
    mouse.x = smooth(mouse.x, mouseTarget.x, 0.04);
    mouse.y = smooth(mouse.y, mouseTarget.y, 0.04);
    draw(simTime);
    if (frames > 10) adapt(interval);
  }

  function start() {
    if (running || destroyed || reduced) return;
    running = true;
    lastTick = 0;
    raf = requestAnimationFrame(tick);
  }
  function stop() {
    running = false;
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
  }
  function update() {
    if (visible && !document.hidden) start();
    else stop();
  }

  const io = new IntersectionObserver((entries) => {
    visible = entries.some((en) => en.isIntersecting);
    update();
  });
  io.observe(canvas);
  const onVis = () => update();
  document.addEventListener('visibilitychange', onVis);

  const onMove = (ev: PointerEvent) => {
    mouseTarget.x = ev.clientX / window.innerWidth - 0.5;
    mouseTarget.y = -(ev.clientY / window.innerHeight - 0.5);
  };
  if (!reduced) window.addEventListener('pointermove', onMove, { passive: true });

  const onResize = () => {
    if (!running) draw(reduced ? stillTime : simTime);
  };
  window.addEventListener('resize', onResize);

  canvas.addEventListener('webglcontextlost', (e) => {
    e.preventDefault();
    stop();
    opts.onUnsupported?.();
  });

  if (reduced) {
    scale = 1;
    draw(stillTime);
  } else {
    simTime = opts.startTime ?? 4 + Math.random() * 10;
    draw(simTime);
    update();
  }

  return {
    destroy() {
      destroyed = true;
      stop();
      io.disconnect();
      document.removeEventListener('visibilitychange', onVis);
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('resize', onResize);
      gl.getExtension('WEBGL_lose_context')?.loseContext();
    },
    stats: () => ({ scale, fpsCap, gpuMs: gpuAvg, cpuMs: cpuAvg, frames, running }),
  };
}
