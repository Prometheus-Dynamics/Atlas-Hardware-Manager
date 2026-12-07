// Pure LED Studio engine: 15 procedural FRC/robotics effects, multi-zone compositor,
// gamma 2.2 LUT, keyframe timeline evaluator (Cut / Linear / Ease, Loop / Ping-Pong / Once),
// and ready-to-paste PDLib code generators (Java, C++20, Python, Rust).

export type RgbaPixel = [number, number, number, number]; // [R, G, B, W] 0..255
export type LayoutKind = "ring" | "strip" | "dual" | "matrix";
export type PaintTool = "brush" | "eraser" | "eyedropper" | "bucket" | "gradient";
export type EasingKind = "cut" | "linear" | "ease";
export type PlaybackMode = "loop" | "pingpong" | "once";
export type CodeLang = "java" | "cpp" | "python" | "rust";

export type EffectKind =
  | "solid"
  | "breathe"
  | "rainbow"
  | "rainbow_wave"
  | "chase"
  | "comet"
  | "scanner"
  | "twinkle"
  | "fire"
  | "plasma"
  | "gradient"
  | "strobe"
  | "alliance"
  | "meter"
  | "heartbeat";

export interface LedZone {
  id: number;
  name: string;
  start: number; // inclusive 0-based
  end: number; // inclusive 0-based
  effect: EffectKind;
  primary: RgbaPixel;
  secondary: RgbaPixel;
  speed: number;
  tail: number;
  reverse: boolean;
  meterPct: number; // 0..100 for Progress / Battery Meter
}

export interface Keyframe {
  id: number;
  name: string;
  durationMs: number;
  easing: EasingKind;
  pixels: RgbaPixel[];
}

export interface SavedAnim {
  id: string;
  name: string;
  mode: "effect" | "timeline";
  ledCount?: number;
  layout?: LayoutKind;
  brightness: number;
  gamma?: boolean;
  zones?: LedZone[];
  // Legacy single-zone fields kept for backward compatibility with v1 saved items
  effect?: EffectKind;
  primary?: RgbaPixel;
  secondary?: RgbaPixel;
  speed?: number;
  tail?: number;
  reverse?: boolean;
  meterPct?: number;
  keyframes?: Keyframe[];
  playbackMode?: PlaybackMode;
  builtIn?: boolean;
}

export const EFFECTS: readonly { id: EffectKind; label: string; group: string }[] = [
  { id: "solid", label: "Solid", group: "Core" },
  { id: "breathe", label: "Breathe", group: "Core" },
  { id: "rainbow", label: "Rainbow", group: "Spectrum" },
  { id: "rainbow_wave", label: "Rainbow Wave", group: "Spectrum" },
  { id: "chase", label: "Chase", group: "Motion" },
  { id: "comet", label: "Comet", group: "Motion" },
  { id: "scanner", label: "Cylon Scanner", group: "Motion" },
  { id: "twinkle", label: "Twinkle", group: "Organic" },
  { id: "fire", label: "Fire / Ember", group: "Organic" },
  { id: "plasma", label: "Plasma", group: "Organic" },
  { id: "gradient", label: "Gradient Sweep", group: "Spectrum" },
  { id: "strobe", label: "Strobe", group: "Alert" },
  { id: "alliance", label: "Alliance Split", group: "FRC" },
  { id: "meter", label: "Progress Meter", group: "FRC" },
  { id: "heartbeat", label: "Heartbeat", group: "FRC" },
];

export const FRC_SWATCHES: readonly { name: string; color: RgbaPixel; hex: string }[] = [
  { name: "Red Alliance", color: [220, 38, 38, 0], hex: "#dc2626" },
  { name: "Blue Alliance", color: [37, 99, 235, 0], hex: "#2563eb" },
  { name: "Gold", color: [234, 179, 8, 0], hex: "#eab308" },
  { name: "Emerald", color: [16, 185, 129, 0], hex: "#10b981" },
  { name: "Purple", color: [147, 51, 234, 0], hex: "#9333ea" },
  { name: "Coral", color: [249, 115, 22, 0], hex: "#f97316" },
  { name: "Algae", color: [20, 184, 166, 0], hex: "#14b8a6" },
  { name: "White (RGBW)", color: [255, 255, 255, 255], hex: "#ffffff" },
];

// Precomputed 256-entry Gamma 2.2 LUT for true perceptual LED output.
const GAMMA_22 = Uint8Array.from({ length: 256 }, (_, i) => Math.round(Math.pow(i / 255, 2.2) * 255));

export function clampByte(v: number): number {
  return Math.max(0, Math.min(255, Math.round(v)));
}

export function lerpPixel(a: RgbaPixel, b: RgbaPixel, u: number): RgbaPixel {
  const t = Math.max(0, Math.min(1, u));
  return [
    clampByte(a[0] + (b[0] - a[0]) * t),
    clampByte(a[1] + (b[1] - a[1]) * t),
    clampByte(a[2] + (b[2] - a[2]) * t),
    clampByte(a[3] + (b[3] - a[3]) * t),
  ];
}

export function scalePixel(p: RgbaPixel, k: number): RgbaPixel {
  return [clampByte(p[0] * k), clampByte(p[1] * k), clampByte(p[2] * k), clampByte(p[3] * k)];
}

export function applyMasterAndGamma(px: RgbaPixel[], brightnessPct: number, useGamma: boolean): RgbaPixel[] {
  const k = Math.max(0, Math.min(1, brightnessPct / 100));
  return px.map(([r, g, b, w]) => {
    const sr = clampByte(r * k);
    const sg = clampByte(g * k);
    const sb = clampByte(b * k);
    const sw = clampByte(w * k);
    if (!useGamma) return [sr, sg, sb, sw];
    return [GAMMA_22[sr]!, GAMMA_22[sg]!, GAMMA_22[sb]!, GAMMA_22[sw]!];
  });
}

export function hsvToRgb(h: number, s: number, v: number): [number, number, number] {
  const hh = ((h % 360) + 360) % 360;
  const c = v * s;
  const x = c * (1 - Math.abs(((hh / 60) % 2) - 1));
  const m = v - c;
  let r = 0,
    g = 0,
    b = 0;
  if (hh < 60) [r, g, b] = [c, x, 0];
  else if (hh < 120) [r, g, b] = [x, c, 0];
  else if (hh < 180) [r, g, b] = [0, c, x];
  else if (hh < 240) [r, g, b] = [0, x, c];
  else if (hh < 300) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  return [clampByte((r + m) * 255), clampByte((g + m) * 255), clampByte((b + m) * 255)];
}

function hash01(seed: number): number {
  const s = Math.sin(seed * 12.9898 + 78.233) * 43758.5453;
  return s - Math.floor(s);
}

/** Evaluates a single zone's procedural effect over `len` local pixels. */
export function evalZoneEffect(zone: LedZone, tSec: number, len: number): RgbaPixel[] {
  const n = Math.max(1, len);
  const out: RgbaPixel[] = new Array(n);
  const dir = zone.reverse ? -1 : 1;
  const ph = tSec * zone.speed * dir;
  const absPh = Math.abs(tSec * zone.speed);
  const { primary, secondary, effect, tail, meterPct } = zone;

  for (let rawIdx = 0; rawIdx < n; rawIdx++) {
    const i = zone.reverse ? n - 1 - rawIdx : rawIdx;
    const u = n > 1 ? i / (n - 1) : 0;

    if (effect === "solid") {
      out[rawIdx] = [...primary];
    } else if (effect === "breathe") {
      const k = 0.1 + 0.9 * (0.5 + 0.5 * Math.sin(absPh * Math.PI * 2));
      out[rawIdx] = lerpPixel(secondary, primary, k);
    } else if (effect === "rainbow") {
      const [r, g, b] = hsvToRgb(((i / n) * 360 + ph * 180) % 360, 1, 0.95);
      out[rawIdx] = [r, g, b, 0];
    } else if (effect === "rainbow_wave") {
      const wave = 0.55 + 0.45 * Math.sin((i / n) * Math.PI * 4 - ph * Math.PI * 3);
      const [r, g, b] = hsvToRgb(((i / n) * 240 + ph * 140) % 360, 0.95, wave);
      out[rawIdx] = [r, g, b, 0];
    } else if (effect === "chase") {
      const step = Math.max(2, Math.round(tail));
      const offset = ((Math.floor(ph * n) % n) + n) % n;
      const hit = ((i - offset) % step + step) % step === 0;
      out[rawIdx] = hit ? [...primary] : [...secondary];
    } else if (effect === "comet") {
      const head = (((absPh * n) % n) + n) % n;
      const dist = ((head - i) % n + n) % n;
      const k = dist <= tail ? Math.pow(1 - dist / Math.max(1, tail), 1.85) : 0;
      out[rawIdx] = lerpPixel(secondary, primary, k);
    } else if (effect === "scanner") {
      const pos = (0.5 + 0.5 * Math.sin(absPh * Math.PI)) * (n - 1);
      const d = Math.abs(i - pos);
      const k = Math.max(0, 1 - d / Math.max(1, tail * 0.65));
      out[rawIdx] = lerpPixel(secondary, primary, k * k);
    } else if (effect === "twinkle") {
      const bucket = Math.floor(absPh * 5 + hash01(i * 17.3) * 12);
      const spark = hash01(i * 91.7 + bucket * 31.1);
      const frac = (absPh * 5 + hash01(i * 17.3) * 12) % 1;
      const env = Math.sin(frac * Math.PI);
      const k = spark > 0.68 ? env : 0;
      out[rawIdx] = lerpPixel(secondary, primary, k);
    } else if (effect === "fire") {
      const flicker =
        0.5 +
        0.3 * Math.sin(absPh * 9.5 + i * 1.7) +
        0.2 * Math.sin(absPh * 17.3 - i * 2.9 + hash01(i) * 6);
      const heat = Math.max(0, Math.min(1, (1 - u * 0.68) * (0.45 + 0.65 * flicker)));
      const r = clampByte(Math.min(1, heat * 1.6) * 255);
      const g = clampByte(Math.max(0, heat - 0.35) * 1.45 * 220);
      const b = clampByte(Math.max(0, heat - 0.78) * 3.5 * 140);
      out[rawIdx] = [r, g, b, 0];
    } else if (effect === "plasma") {
      const v1 = Math.sin(u * Math.PI * 3 + ph * 2.4);
      const v2 = Math.sin(u * Math.PI * 5 - ph * 3.1 + 1.3);
      const v3 = Math.cos((u * 4 + ph) * Math.PI);
      const mix = 0.5 + 0.5 * ((v1 + v2 + v3) / 3);
      const hue = (mix * 280 + absPh * 45) % 360;
      const [r, g, b] = hsvToRgb(hue, 0.9, 0.95);
      out[rawIdx] = [r, g, b, 0];
    } else if (effect === "gradient") {
      const gU = 0.5 + 0.5 * Math.sin((u + ph * 0.4) * Math.PI * 2);
      out[rawIdx] = lerpPixel(primary, secondary, gU);
    } else if (effect === "strobe") {
      const on = Math.sin(absPh * Math.PI * 8) > 0.15;
      out[rawIdx] = on ? [...primary] : [...secondary];
    } else if (effect === "alliance") {
      const rot = (((Math.floor(ph * 4) % n) + n) % n);
      const half = ((i + rot) % n) < n / 2;
      out[rawIdx] = half ? [...primary] : [...secondary];
    } else if (effect === "meter") {
      const lit = (Math.max(0, Math.min(100, meterPct)) / 100) * n;
      if (i + 1 <= lit) {
        // Color shifts smoothly from red -> gold -> primary as fill rises
        const fillFrac = lit / n;
        const meterCol: RgbaPixel =
          fillFrac < 0.25 ? [220, 38, 38, 0] : fillFrac < 0.55 ? [234, 179, 8, 0] : primary;
        out[rawIdx] = [...meterCol];
      } else if (i < lit) {
        out[rawIdx] = lerpPixel(secondary, primary, lit - i);
      } else {
        out[rawIdx] = [...secondary];
      }
    } else {
      // Status Heartbeat: authentic systolic + diastolic double-pulse
      const cyc = (absPh * 0.85) % 1;
      const p1 = Math.exp(-Math.pow((cyc - 0.14) / 0.055, 2));
      const p2 = 0.72 * Math.exp(-Math.pow((cyc - 0.3) / 0.065, 2));
      const pulse = Math.max(0.08, Math.min(1, p1 + p2));
      out[rawIdx] = lerpPixel(secondary, primary, pulse);
    }
  }
  return out;
}

/** Composites all active zones onto one `ledCount`-length frame. */
export function evalZonesFrame(zones: LedZone[], tSec: number, ledCount: number): RgbaPixel[] {
  const frame: RgbaPixel[] = Array.from({ length: ledCount }, () => [0, 0, 0, 0]);
  for (const z of zones) {
    const s = Math.max(0, Math.min(ledCount - 1, Math.round(Math.min(z.start, z.end))));
    const e = Math.max(s, Math.min(ledCount - 1, Math.round(Math.max(z.start, z.end))));
    const sub = evalZoneEffect(z, tSec, e - s + 1);
    for (let k = 0; k < sub.length && s + k < ledCount; k++) {
      frame[s + k] = sub[k]!;
    }
  }
  return frame;
}

export function evalTimelineFrame(
  keyframes: Keyframe[],
  elapsedMs: number,
  playbackMode: PlaybackMode,
): { frame: RgbaPixel[]; playheadMs: number; done: boolean } {
  if (keyframes.length === 0) return { frame: [], playheadMs: 0, done: true };
  const total = Math.max(1, keyframes.reduce((s, k) => s + Math.max(20, k.durationMs), 0));
  let ms = elapsedMs;
  let done = false;
  if (playbackMode === "loop") {
    ms = ((elapsedMs % total) + total) % total;
  } else if (playbackMode === "pingpong") {
    const cycle = total * 2;
    const p = ((elapsedMs % cycle) + cycle) % cycle;
    ms = p <= total ? p : cycle - p;
  } else {
    if (elapsedMs >= total) {
      ms = total - 1;
      done = true;
    }
  }

  let acc = 0;
  let idx = 0;
  for (let i = 0; i < keyframes.length; i++) {
    const dur = Math.max(20, keyframes[i]!.durationMs);
    if (ms < acc + dur || i === keyframes.length - 1) {
      idx = i;
      break;
    }
    acc += dur;
  }
  const cur = keyframes[idx]!;
  const nxt = keyframes[(idx + 1) % keyframes.length]!;
  const rawU = Math.max(0, Math.min(1, (ms - acc) / Math.max(1, cur.durationMs)));
  if (cur.easing === "cut") {
    return { frame: cur.pixels, playheadMs: Math.round(ms), done };
  }
  const u = cur.easing === "ease" ? rawU * rawU * (3 - 2 * rawU) : rawU;
  const frame = cur.pixels.map((p, i) => lerpPixel(p, nxt.pixels[i] ?? [0, 0, 0, 0], u));
  return { frame, playheadMs: Math.round(ms), done };
}

export function generatePdLibCode(opts: {
  lang: CodeLang;
  mode: "effect" | "timeline";
  ledCount: number;
  brightness: number;
  gamma: boolean;
  zone: LedZone;
  pixels: RgbaPixel[];
  boardName: string;
}): string {
  const { lang, mode, ledCount, brightness, gamma, zone, pixels, boardName } = opts;
  const [pr, pg, pb, pw] = zone.primary;
  const [sr, sg, sb, sw] = zone.secondary;
  const samplePx = pixels.slice(0, Math.min(ledCount, 16));

  if (lang === "java") {
    if (mode === "effect") {
      return `// PDLib (Java) — ${boardName || "Raze / SystemCore"} LED Studio (${zone.effect})
import com.prometheusdynamics.pdlib.led.LedStrip;
import com.prometheusdynamics.pdlib.led.LedPattern;
import com.prometheusdynamics.pdlib.led.ColorRgbw;

LedStrip leds = new LedStrip("${boardName || "raze-0"}", ${ledCount});
leds.setBrightness(${(brightness / 100).toFixed(2)});
leds.setGammaCorrection(${gamma});

LedPattern pattern = LedPattern.${zone.effect.toUpperCase()}(
    ColorRgbw.of(${pr}, ${pg}, ${pb}, ${pw}),
    ColorRgbw.of(${sr}, ${sg}, ${sb}, ${sw})
)
    .withSpeed(${zone.speed.toFixed(2)})
    .withTail(${zone.tail})
    .reversed(${zone.reverse});

leds.apply(pattern); // Publish live over Orion`;
    }
    const rows = samplePx.map(([r, g, b, w]) => `    ColorRgbw.of(${r}, ${g}, ${b}, ${w})`).join(",\n");
    return `// PDLib (Java) — Painted LED Frame (${ledCount} RGBW pixels)
import com.prometheusdynamics.pdlib.led.LedStrip;
import com.prometheusdynamics.pdlib.led.ColorRgbw;

LedStrip leds = new LedStrip("${boardName || "raze-0"}", ${ledCount});
leds.setBrightness(${(brightness / 100).toFixed(2)});
leds.setPixels(new ColorRgbw[] {
${rows}${ledCount > 16 ? `,\n    // ... ${ledCount - 16} more pixels` : ""}
});`;
  }

  if (lang === "cpp") {
    if (mode === "effect") {
      return `// PDLib (C++20) — ${boardName || "Raze / SystemCore"} LED Studio (${zone.effect})
#include <pdlib/led.hpp>

pd::LedStrip leds{"${boardName || "raze-0"}", ${ledCount}};
leds.set_brightness(${(brightness / 100).toFixed(2)}f);
leds.set_gamma(${gamma ? "true" : "false"});

auto pattern = pd::LedPattern::${zone.effect}(
    pd::Rgbw{${pr}, ${pg}, ${pb}, ${pw}},
    pd::Rgbw{${sr}, ${sg}, ${sb}, ${sw}}
).speed(${zone.speed.toFixed(2)}f).tail(${zone.tail}).reverse(${zone.reverse ? "true" : "false"});

leds.apply(pattern);`;
    }
    const rows = samplePx.map(([r, g, b, w]) => `  {${r}, ${g}, ${b}, ${w}}`).join(",\n");
    return `// PDLib (C++20) — Painted LED Frame (${ledCount} RGBW pixels)
#include <pdlib/led.hpp>
#include <array>

pd::LedStrip leds{"${boardName || "raze-0"}", ${ledCount}};
constexpr std::array<pd::Rgbw, ${samplePx.length}> frame = {{
${rows}
}};
leds.set_pixels(frame, ${(brightness / 100).toFixed(2)}f);`;
  }

  if (lang === "python") {
    if (mode === "effect") {
      return `# PDLib (Python) — ${boardName || "Raze / SystemCore"} LED Studio (${zone.effect})
from pdlib.led import LedStrip, LedPattern, Rgbw

leds = LedStrip("${boardName || "raze-0"}", count=${ledCount})
leds.set_brightness(${(brightness / 100).toFixed(2)}, gamma=${gamma ? "True" : "False"})

pattern = LedPattern.${zone.effect}(
    primary=Rgbw(${pr}, ${pg}, ${pb}, ${pw}),
    secondary=Rgbw(${sr}, ${sg}, ${sb}, ${sw}),
    speed=${zone.speed.toFixed(2)},
    tail=${zone.tail},
    reverse=${zone.reverse ? "True" : "False"},
)
leds.apply(pattern)`;
    }
    const rows = samplePx.map(([r, g, b, w]) => `    (${r}, ${g}, ${b}, ${w}),`).join("\n");
    return `# PDLib (Python) — Painted LED Frame (${ledCount} RGBW pixels)
from pdlib.led import LedStrip

leds = LedStrip("${boardName || "raze-0"}", count=${ledCount})
leds.set_pixels([
${rows}${ledCount > 16 ? `\n    # ... ${ledCount - 16} more pixels` : ""}
], brightness=${(brightness / 100).toFixed(2)})`;
  }

  // Rust
  if (mode === "effect") {
    return `// PDLib (Rust) — ${boardName || "Raze / SystemCore"} LED Studio (${zone.effect})
use pdlib::led::{LedPattern, LedStrip, Rgbw};

let leds = LedStrip::new("${boardName || "raze-0"}", ${ledCount});
leds.set_brightness(${(brightness / 100).toFixed(2)}, ${gamma});

let pattern = LedPattern::${zone.effect}(
    Rgbw::new(${pr}, ${pg}, ${pb}, ${pw}),
    Rgbw::new(${sr}, ${sg}, ${sb}, ${sw}),
)
.speed(${zone.speed.toFixed(2)})
.tail(${zone.tail})
.reverse(${zone.reverse});

leds.apply(&pattern).await?;`;
  }
  const rows = samplePx.map(([r, g, b, w]) => `    Rgbw::new(${r}, ${g}, ${b}, ${w}),`).join("\n");
  return `// PDLib (Rust) — Painted LED Frame (${ledCount} RGBW pixels)
use pdlib::led::{LedStrip, Rgbw};

let leds = LedStrip::new("${boardName || "raze-0"}", ${ledCount});
let frame = [
${rows}${ledCount > 16 ? `\n    // ... ${ledCount - 16} more pixels` : ""}
];
leds.set_pixels(&frame, ${(brightness / 100).toFixed(2)}).await?;`;
}
