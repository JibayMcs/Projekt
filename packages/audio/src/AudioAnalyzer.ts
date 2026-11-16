import { SILENCE, type AudioFrame } from '@projekt/core';

const BANDS = {
  bass: [20, 160],
  mid: [160, 2000],
  high: [2000, 12000],
} as const;

/**
 * Analyse un flux audio (micro ou fichier) et produit des valeurs normalisées 0..1.
 * La normalisation est adaptative : chaque bande est divisée par son maximum récent,
 * qui redescend lentement. Le volume de la source compte donc peu.
 */
export class AudioAnalyzer {
  private ctx: AudioContext | null = null;
  private analyser: AnalyserNode | null = null;
  private source: AudioNode | null = null;
  private spectrum = new Float32Array(0);
  private prevSpectrum = new Float32Array(0);
  private peaks = { bass: 1e-3, mid: 1e-3, high: 1e-3, energy: 1e-3, flux: 1e-3 };
  private onset = 0;
  private fluxAvg = 0;

  /** Vitesse de décroissance des maxima adaptatifs, par image. */
  peakDecay = 0.995;
  /** Seuil de détection d'attaque, en multiple du flux moyen. */
  onsetThreshold = 1.6;

  get active(): boolean {
    return this.source !== null;
  }

  async useMicrophone(): Promise<void> {
    const stream = await navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false },
    });
    const ctx = this.ensureContext();
    this.connect(ctx.createMediaStreamSource(stream), false);
  }

  /** Lit un fichier audio et l'envoie aussi vers les haut-parleurs. */
  async useElement(el: HTMLMediaElement): Promise<void> {
    const ctx = this.ensureContext();
    this.connect(ctx.createMediaElementSource(el), true);
    await el.play();
  }

  stop(): void {
    this.source?.disconnect();
    this.source = null;
  }

  /** À appeler une fois par image. */
  read(): AudioFrame {
    const a = this.analyser;
    if (!a || !this.source || !this.ctx) return SILENCE;

    a.getFloatFrequencyData(this.spectrum);
    const binHz = this.ctx.sampleRate / a.fftSize;
    const lin = (db: number) => (Number.isFinite(db) ? 10 ** (db / 20) : 0);

    const band = ([lo, hi]: readonly [number, number]) => {
      const i0 = Math.max(1, Math.floor(lo / binHz));
      const i1 = Math.min(this.spectrum.length - 1, Math.ceil(hi / binHz));
      let sum = 0;
      for (let i = i0; i <= i1; i++) sum += lin(this.spectrum[i]!);
      return sum / (i1 - i0 + 1);
    };

    let flux = 0;
    let energy = 0;
    for (let i = 0; i < this.spectrum.length; i++) {
      const m = lin(this.spectrum[i]!);
      energy += m;
      flux += Math.max(0, m - this.prevSpectrum[i]!);
      this.prevSpectrum[i] = m;
    }

    const raw = { bass: band(BANDS.bass), mid: band(BANDS.mid), high: band(BANDS.high), energy, flux };
    const norm = {} as Record<keyof typeof raw, number>;
    for (const k of Object.keys(raw) as (keyof typeof raw)[]) {
      this.peaks[k] = Math.max(raw[k], this.peaks[k] * this.peakDecay, 1e-6);
      norm[k] = Math.min(1, raw[k] / this.peaks[k]);
    }

    this.fluxAvg = this.fluxAvg * 0.95 + raw.flux * 0.05;
    this.onset = raw.flux > this.fluxAvg * this.onsetThreshold && norm.flux > 0.3 ? 1 : this.onset * 0.85;

    return { bass: norm.bass, mid: norm.mid, high: norm.high, energy: norm.energy, onset: this.onset };
  }

  private ensureContext(): AudioContext {
    if (!this.ctx) {
      this.ctx = new AudioContext();
      this.analyser = this.ctx.createAnalyser();
      this.analyser.fftSize = 2048;
      this.analyser.smoothingTimeConstant = 0.5;
      this.spectrum = new Float32Array(this.analyser.frequencyBinCount);
      this.prevSpectrum = new Float32Array(this.analyser.frequencyBinCount);
    }
    void this.ctx.resume();
    return this.ctx;
  }

  private connect(node: AudioNode, monitor: boolean): void {
    this.stop();
    node.connect(this.analyser!);
    if (monitor) node.connect(this.ctx!.destination);
    this.source = node;
  }
}
