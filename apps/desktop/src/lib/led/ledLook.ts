// An LED state's look (HeliOS docs/led-states.md): Lemnos's pattern text, as the board keeps it, read into the parts a
// person sets, written back, and drawn as Lemnos draws it (`lemnos-driver-indicator` pattern.rs).
import type { RgbaPixel } from "./ledEngine";

export const SHAPES = ["solid", "blink", "breathe", "comet", "chase", "fade", "bloom", "halves", "off"] as const;
export type Shape = (typeof SHAPES)[number];

export type Look = {
  shape: Shape;
  /** `#rrggbb`. The second is drawn by `halves` only. */
  colour: string;
  second: string;
  /** Milliseconds; nothing for a still shape. */
  period: number;
  /** The comet's length, in LEDs. */
  tail: number;
  /** 0 to 255. */
  brightness: number;
  /** A breath's `fast=` and `floor=`, kept as they are. */
  rest: string[];
};

export const MOVES: ReadonlySet<Shape> = new Set<Shape>(["blink", "breathe", "comet", "chase", "fade", "bloom", "halves"]);
/** The shortest period Lemnos takes. */
export const MIN_PERIOD = 100;
/** The share of a breath's top its bottom keeps (Lemnos `FLOOR_DEFAULT`). */
const FLOOR = 24;

/** The look `text` says, or nothing when it is not one a person can set here. */
export function parseLook(text: string): Look | null {
  const [shape, ...words] = text.trim().split(/\s+/);
  if (!SHAPES.includes(shape as Shape)) return null;
  const look: Look = { shape: shape as Shape, colour: "#ffffff", second: "#000000", period: 1000, tail: 4, brightness: 255, rest: [] };
  let colours = 0;
  for (const word of words) {
    const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(word)?.[1];
    const [, key, value] = /^(period|tail|brightness)=(\d+)$/.exec(word) ?? [];
    if (hex) {
      const full = `#${(hex.length === 3 ? [...hex].map((c) => c + c).join("") : hex).toLowerCase()}`;
      if (colours++ === 0) look.colour = full;
      else look.second = full;
    } else if (key) look[key as "period" | "tail" | "brightness"] = Number(value);
    else look.rest.push(word);
  }
  return look;
}

/** The pattern text of `look`. */
export function lookText(look: Look): string {
  if (look.shape === "off") return "off";
  const words: string[] = [look.shape, look.colour];
  if (look.shape === "halves") words.push(look.second);
  if (MOVES.has(look.shape)) words.push(`period=${Math.max(MIN_PERIOD, Math.round(look.period))}`);
  if (look.shape === "comet") words.push(`tail=${Math.max(1, Math.round(look.tail))}`);
  if (look.shape === "breathe") words.push(...look.rest);
  words.push(`brightness=${Math.round(look.brightness)}`);
  return words.join(" ");
}

const rgb = (hex: string) => [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16)) as [number, number, number];

/** A breath's level, 0 to 1 of its swing, `at` 0 to 1 through it. */
function swing(at: number): number {
  const up = at < 0.5 ? at * 2 : (1 - at) * 2;
  return up * up * (3 - 2 * up);
}

/** `look` on `count` LEDs, `elapsed` ms after it began. */
export function drawLook(look: Look, count: number, elapsed: number): RgbaPixel[] {
  const period = Math.max(MIN_PERIOD, look.period);
  const at = (elapsed % period) / period;
  const on = rgb(look.colour);
  const second = rgb(look.second);
  const lit = (c: readonly number[], level = 1): RgbaPixel => {
    const k = (level * look.brightness) / 255;
    return [c[0]! * k, c[1]! * k, c[2]! * k, 0];
  };
  const mix = (a: readonly number[], b: readonly number[], share: number) => a.map((x, i) => x * (1 - share) + b[i]! * share);
  const floor = FLOOR / 255;
  const head = Math.floor(at * count) % Math.max(1, count);
  const mid = Math.floor(count / 2);
  const pixel = (i: number): RgbaPixel => {
    switch (look.shape) {
      case "off":
        return [0, 0, 0, 0];
      case "solid":
        return lit(on);
      case "blink":
        return lit(on, at < 0.5 ? 1 : 0);
      case "breathe": {
        const kept = Number(/^floor=(\d+)$/.exec(look.rest.find((w) => w.startsWith("floor=")) ?? "")?.[1] ?? FLOOR) / 255;
        return lit(on, kept + (1 - kept) * swing(at));
      }
      case "chase":
        return lit(on, (i + count - head) % count < Math.max(1, Math.floor(count / 8)) ? 1 : 0);
      case "comet": {
        const behind = (head + count - i) % count;
        return lit(on, behind < look.tail ? (look.tail - behind) / look.tail : 0);
      }
      // These two rise once, and stay.
      case "fade":
        return lit(on, floor + (1 - floor) * Math.min(1, elapsed / period));
      case "bloom": {
        const radius = Math.max(1, Math.floor(Math.min(1, elapsed / period) * (Math.max(count - mid, mid) + 1)));
        return lit(on, Math.abs(i - mid) < radius ? 1 : floor);
      }
      case "halves":
        return lit(i < mid ? mix(on, second, swing(at)) : mix(second, on, swing(at)));
    }
  };
  return Array.from({ length: count }, (_, i) => pixel(i));
}

/** An LED's light as a screen shows it: an LED's level is linear, a screen's is not. */
export function onScreen(px: RgbaPixel[]): RgbaPixel[] {
  return px.map((p) => p.map((v) => Math.round(255 * Math.pow(Math.min(255, v) / 255, 1 / 2.2))) as RgbaPixel);
}
