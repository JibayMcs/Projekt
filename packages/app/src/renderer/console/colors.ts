/** Couleur par défaut d'une nouvelle région : teintes bien séparées (angle d'or), saturées mais douces. */
export function defaultColor(i: number): string {
  const h = (i * 137.508 + 20) % 360;
  const s = 0.65, l = 0.62;
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    const v = l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(v * 255).toString(16).padStart(2, '0');
  };
  return `#${f(0)}${f(8)}${f(4)}`;
}
