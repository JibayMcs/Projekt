# Live shader captures (s3)

Headless Chrome (software WebGL2 via SwiftShader), 1600x900, demo page `_shader-demo.astro`
copied temporarily to `src/pages/shader-demo.astro` and served with `npm run preview --port 48217`.

- `t07.png`, `t18.png`, `t30.png`, `t41.png`, `t55.png`: simulation time forced with `?shader-t=<seconds>`.
- `still.png`: `?shader-still` (reduced-motion frame; the WebP fallback is the same frame without the demo text)
  (`src/assets/home/live-shader-fallback.webp`).

Cost: the frame is a single full-screen pass. On SwiftShader (CPU rasteriser, far slower than any
real GPU) the adaptive loop settled at its floor internal scale (0.4) and 60 fps cap; JS time to issue a
frame is ~0.03 ms. GPU time is read through EXT_disjoint_timer_query_webgl2 when the browser exposes
it (`window.__liveShader.stats().gpuMs`), otherwise the frame interval is the proxy: if frames miss
the budget the scale drops (floor 0.4), then the cap falls to 30 fps.
