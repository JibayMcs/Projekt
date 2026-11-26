import { setUserEffects } from '@projekt/core';
import { ProjektRenderer } from '@projekt/render';
import { api } from '../shared/api.ts';

// Les effets ajoutés par l'utilisateur doivent être connus avant de construire le shader.
setUserEffects((await api.getEffectModules()).modules);
api.onEffectModules((modules) => setUserEffects(modules));

const canvas = document.querySelector<HTMLCanvasElement>('#out')!;
const renderer = new ProjektRenderer(canvas, { mode: 'projector', resolveAsset: api.assetUrl });

const resize = () => renderer.resize(window.innerWidth, window.innerHeight);
window.addEventListener('resize', resize);
resize();

renderer.setScene(await api.getScene());
api.onScene((scene) => renderer.setScene(scene));
api.onAudio((frame) => renderer.setAudio(frame));
api.onLink((state) => renderer.setLink(state));
api.onBlack((v) => renderer.setBlack(v));
renderer.setBlack(await api.getBlack());
api.onMaskPatch((p) => renderer.patchIndexMap(p.x, p.y, p.w, p.h, p.data));
api.onMaskReplace((m) => renderer.setIndexMap(m));
api.onCursor((c) => renderer.setCursor(c));
api.onFocus((f) => renderer.setFocus(f.index, f.dim));

const loop = () => {
  renderer.render();
  requestAnimationFrame(loop);
};
loop();
