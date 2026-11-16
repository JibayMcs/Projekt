type Attrs = Record<string, string | number | boolean | EventListener | undefined>;
type Child = Node | string | null | undefined | false;

/** Petit utilitaire de création d'éléments : h('div', { class: 'row' }, enfant1, enfant2). */
export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attrs: Attrs = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === false) continue;
    if (typeof v === 'function') el.addEventListener(k.replace(/^on/, ''), v);
    else if (k in el && typeof v !== 'string') (el as unknown as Record<string, unknown>)[k] = v;
    else el.setAttribute(k, v === true ? '' : String(v));
  }
  for (const c of children) if (c) el.append(c);
  return el;
}

export interface SliderOptions {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  title?: string;
  onInput: (v: number) => void;
}

export function slider(o: SliderOptions): HTMLElement {
  const out = h('span', { class: 'value' }, o.value.toFixed(2));
  const input = h('input', {
    type: 'range',
    min: o.min,
    max: o.max,
    step: o.step ?? (o.max - o.min) / 200,
    value: String(o.value),
    oninput: () => {
      const v = Number(input.value);
      out.textContent = v.toFixed(2);
      o.onInput(v);
    },
  });
  return h('div', { class: 'row', title: o.title }, h('label', {}, o.label), input, out);
}
