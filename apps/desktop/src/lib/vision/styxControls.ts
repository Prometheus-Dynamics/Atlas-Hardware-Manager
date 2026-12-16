/**
 * Shared Styx ISP / sensor standard control parser and wire encoder.
 *
 * Used identically across Cameras, Calibration, and Pipelines workspaces so every sensor dial
 * matches the exact live-verified Raze / Styx `styx.set_control` wire contract:
 * - Never sends `"manual"` or `"flag"` on the wire.
 * - Handles `flicker` as a 4-way choice (`auto` -> `{kind:"auto"}`, `"off"|"50"|"60"` -> `{kind:"text", value}`),
 *   never `{kind:"bool"}`.
 * - Supplies exact allowed enum choices and float ranges for controls where Styx reports `range: null`
 *   or `{kind:"text", value:"0.00"}`.
 * - Seeds manual range fallback from `effective` / `default` (never `min`) when disabling Auto.
 */
import { controlSpan, flagAsOption } from "./camControlSets.svelte";

export type StyxWireValue =
  | { kind: "auto" }
  | { kind: "bool"; value: boolean }
  | { kind: "int"; value: number }
  | { kind: "float"; value: number }
  | { kind: "text"; value: string };

export type StyxStandardControl = {
  name: string;
  label: string;
  controlType: "range" | "flag" | "enum" | "text";
  /** Tagged JSON wire kind for `styx.set_control` (never `"manual"` or `"flag"`). */
  wireKind: "int" | "float" | "bool" | "text";
  value: number | boolean | string | undefined;
  auto: boolean;
  supportsAuto: boolean;
  defaultValue?: number | boolean | string;
  defaultAuto?: boolean;
  /** Last known numeric effective value from Styx so disabling Auto never slams to `min`. */
  effectiveValue?: number;
  unit: string;
  min?: number;
  max?: number;
  step: number;
  options?: string[];
  optionLabels?: Record<string, string>;
  range_text?: string;
  access: string;
};

type KnownControlSpec =
  | {
      kind: "enum";
      wireKind: "text" | "int";
      options: string[];
      optionLabels?: Record<string, string>;
      segmented?: boolean;
    }
  | {
      kind: "float";
      min: number;
      max: number;
      step: number;
    }
  | {
      kind: "int";
      supportsAuto?: boolean;
    }
  | {
      kind: "bool";
    };

/** Exact live-verified Styx control schema for Raze / PiSP / USB sensors. */
export const KNOWN_STYX_SPECS: Record<string, KnownControlSpec> = {
  // 4-way flicker selector: Styx reports `{kind:"flag", value:false}` with `auto:true`,
  // but `styx.set_control` REJECTS `{kind:"bool"}` — ONLY `{kind:"auto"}` or `{kind:"text", value:"off"|"50"|"60"}`.
  flicker: {
    kind: "enum",
    wireKind: "text",
    options: ["auto", "off", "50", "60"],
    optionLabels: { auto: "Auto", off: "Off", "50": "50 Hz", "60": "60 Hz" },
    segmented: true,
  },
  // Enum controls (Styx returns `range: null`)
  exposure_mode: {
    kind: "enum",
    wireKind: "text",
    options: ["long", "normal", "short"],
    optionLabels: { long: "Long", normal: "Normal", short: "Short" },
  },
  metering_mode: {
    kind: "enum",
    wireKind: "text",
    options: ["centre-weighted", "matrix", "spot"],
    optionLabels: { "centre-weighted": "Centre-weighted", matrix: "Matrix", spot: "Spot" },
  },
  constraint_mode: {
    kind: "enum",
    wireKind: "text",
    options: ["highlight", "normal", "shadows"],
    optionLabels: { highlight: "Highlight", normal: "Normal", shadows: "Shadows" },
  },
  awb_mode: {
    kind: "enum",
    wireKind: "text",
    options: ["auto", "cloudy", "daylight", "fluorescent", "incandescent", "indoor", "tungsten"],
    optionLabels: {
      auto: "Auto",
      cloudy: "Cloudy",
      daylight: "Daylight",
      fluorescent: "Fluorescent",
      incandescent: "Incandescent",
      indoor: "Indoor",
      tungsten: "Tungsten",
    },
  },
  colour: {
    kind: "enum",
    wireKind: "text",
    options: ["colour", "mono"],
    optionLabels: { colour: "Colour", mono: "Mono" },
  },
  rotation: {
    kind: "enum",
    wireKind: "int",
    options: ["0", "90", "180", "270"],
    optionLabels: { "0": "0°", "90": "90°", "180": "180°", "270": "270°" },
  },
  // Float controls (Styx reports `{kind:"text", value:"0.00"}`, accepts `{kind:"float", value}`)
  ev: { kind: "float", min: -2.0, max: 2.0, step: 0.1 },
  brightness: { kind: "float", min: -1.0, max: 1.0, step: 0.05 },
  contrast: { kind: "float", min: 0.0, max: 4.0, step: 0.1 },
  saturation: { kind: "float", min: 0.0, max: 4.0, step: 0.1 },
  sharpness: { kind: "float", min: 0.0, max: 4.0, step: 0.1 },
  // Int / auto controls
  exposure: { kind: "int", supportsAuto: true },
  gain: { kind: "int", supportsAuto: true },
  frame_rate: { kind: "int", supportsAuto: true },
  ae_exposure_max_us: { kind: "int", supportsAuto: true },
  ae_gain_max: { kind: "int", supportsAuto: true },
  red_gain: { kind: "int", supportsAuto: true },
  blue_gain: { kind: "int", supportsAuto: true },
  colour_temperature: { kind: "int", supportsAuto: true },
  // Bool controls
  h_flip: { kind: "bool" },
  v_flip: { kind: "bool" },
  ae: { kind: "bool" },
  awb: { kind: "bool" },
};

export function isSegmentedStyxControl(name: string): boolean {
  const spec = KNOWN_STYX_SPECS[name.toLowerCase()];
  return Boolean(spec && spec.kind === "enum" && spec.segmented);
}

export function styxOptionLabel(ctl: Pick<StyxStandardControl, "optionLabels">, opt: string): string {
  return ctl.optionLabels?.[opt] ?? ctl.optionLabels?.[opt.toLowerCase()] ?? opt;
}

export function humanizeStyxControlName(name: string): string {
  const map: Record<string, string> = {
    ae: "Auto Exposure (AE)",
    awb: "Auto White Balance (AWB)",
    awb_mode: "AWB Mode",
    ae_exposure_max_us: "Max AE Exposure",
    ae_gain_max: "Max AE Gain",
    ev: "Exposure Comp (EV)",
    h_flip: "Horizontal Flip",
    v_flip: "Vertical Flip",
    colour: "Colour Mode",
    colour_temperature: "Colour Temperature",
    flicker: "Anti-Flicker",
  };
  const key = name.toLowerCase();
  if (map[key]) return map[key]!;
  return name
    .replace(/[_-]+/g, " ")
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

export function isPreviewStyxControl(name: string): boolean {
  const n = name.toLowerCase();
  return (
    n === "preview" ||
    n === "preview_fps" ||
    n === "preview_fps_milli" ||
    n === "preview_width" ||
    n === "preview_max_width" ||
    n === "preview_quality" ||
    n.startsWith("preview_")
  );
}

export function toFiniteNumber(v: unknown): number | undefined {
  if (typeof v === "number" && Number.isFinite(v)) return v;
  if (typeof v === "string" && v.trim() !== "") {
    const n = Number(v);
    if (Number.isFinite(n)) return n;
  }
  return undefined;
}

export function extractStyxScalar(obj: unknown): number | boolean | string | undefined {
  if (obj === null || obj === undefined) return undefined;
  if (typeof obj === "number" || typeof obj === "boolean" || typeof obj === "string") return obj;
  if (Array.isArray(obj)) return obj.length > 1 ? extractStyxScalar(obj[1]) : undefined;
  if (typeof obj === "object") {
    const rec = obj as Record<string, unknown>;
    if ("value" in rec) return extractStyxScalar(rec.value);
    if ("current" in rec) return extractStyxScalar(rec.current);
  }
  return undefined;
}

function styxValueKind(obj: unknown): string {
  if (!obj) return "";
  if (Array.isArray(obj) && typeof obj[0] === "string") return obj[0].toLowerCase();
  if (typeof obj === "object" && "kind" in (obj as Record<string, unknown>)) {
    return String((obj as Record<string, unknown>).kind ?? "").toLowerCase();
  }
  return "";
}

function parseRangeText(text: string | undefined): {
  min?: number;
  max?: number;
  options?: string[];
  hasFloat?: boolean;
} {
  if (!text) return {};
  const trimmed = text.trim();
  if (trimmed.includes("|")) {
    const options = trimmed
      .split("|")
      .map((s) => s.trim())
      .filter(Boolean);
    if (options.length >= 2) return { options };
  }
  const m = /^(-?\d+(?:\.\d+)?)\s*(?:\.\.=?\s*|\.{2,3}\s*|to\s+)(-?\d+(?:\.\d+)?)/i.exec(trimmed);
  if (m) {
    const min = Number(m[1]);
    const max = Number(m[2]);
    const hasFloat = m[1]!.includes(".") || m[2]!.includes(".");
    if (Number.isFinite(min) && Number.isFinite(max)) return { min, max, hasFloat };
  }
  return {};
}

function computeStep(min: number | undefined, max: number | undefined, isFloat: boolean): number {
  if (min === undefined || max === undefined) return isFloat ? 0.1 : 1;
  const span = Math.abs(max - min);
  if (span <= 0) return isFloat ? 0.1 : 1;
  if (isFloat) {
    if (span <= 2) return 0.05;
    if (span <= 10) return 0.1;
    return Number((span / 100).toFixed(2));
  }
  if (span <= 100) return 1;
  if (span <= 1000) return 5;
  if (span <= 10000) return 50;
  return Math.max(1, Math.round(span / 200));
}

function normalizeEnumValue(
  name: string,
  options: string[],
  valKind: string,
  scalar: number | boolean | string | undefined,
): string | undefined {
  const autoOption = options.find((o) => o.toLowerCase() === "auto");
  if (valKind === "auto" && autoOption) return autoOption;
  if (scalar === undefined) return undefined;
  if (name.toLowerCase() === "flicker" && typeof scalar === "boolean") {
    return scalar ? "auto" : "off";
  }
  const raw = String(flagAsOption(options, scalar));
  const exact = options.find((o) => o === raw) ?? options.find((o) => o.toLowerCase() === raw.toLowerCase());
  return exact ?? raw;
}

/**
 * Parses `styx.controls`'s `standard` array into normalized `StyxStandardControl` descriptors
 * matching the live Raze Styx wire contract.
 */
export function parseStyxStandardControls(
  rawStandard: unknown[],
  opts: { skipReadOnly?: boolean; skipPreview?: boolean } = {},
): StyxStandardControl[] {
  const skipRo = opts.skipReadOnly === true;
  const skipPreview = opts.skipPreview !== false;
  const out: StyxStandardControl[] = [];

  for (const item of rawStandard) {
    if (!item || typeof item !== "object") continue;
    const c = item as Record<string, unknown>;
    const name = String(c.name ?? "").trim();
    if (!name) continue;
    if (skipPreview && isPreviewStyxControl(name)) continue;
    const access = String(c.access ?? "rw");
    if (skipRo && access.toLowerCase() === "ro") continue;

    const key = name.toLowerCase();
    const spec = KNOWN_STYX_SPECS[key];

    const valKind = styxValueKind(c.value);
    const defKind = styxValueKind(c.default);
    const effKind = styxValueKind(c.effective);
    const rangeKind = styxValueKind(c.range);

    const rangeText = typeof c.range_text === "string" ? c.range_text : undefined;
    const parsedRange = parseRangeText(rangeText);
    const span = controlSpan(c, parsedRange);

    const valScalar = extractStyxScalar(c.value);
    const effScalar = extractStyxScalar(c.effective);
    const defScalar = extractStyxScalar(c.default);

    const isAuto = valKind === "auto";
    const defaultAuto =
      defKind === "auto" ? true : c.default !== undefined && c.default !== null ? false : undefined;

    let controlType: StyxStandardControl["controlType"];
    let wireKind: StyxStandardControl["wireKind"];
    let min = span.min;
    let max = span.max;
    let step = 1;
    let options = parsedRange.options;
    let optionLabels: Record<string, string> | undefined;

    if (spec?.kind === "enum") {
      controlType = "enum";
      wireKind = spec.wireKind;
      // Prefer known spec options (or merge with board-reported options if the board gives more)
      options = options && options.length >= 2 ? options : spec.options;
      if (key === "flicker" && !options.includes("auto")) {
        options = ["auto", ...options];
      }
      optionLabels = spec.optionLabels;
    } else if (spec?.kind === "float") {
      controlType = "range";
      wireKind = "float";
      min = min ?? spec.min;
      max = max ?? spec.max;
      step = typeof c.step === "number" && Number.isFinite(c.step) && c.step > 0 ? c.step : spec.step;
    } else if (spec?.kind === "bool") {
      controlType = "flag";
      wireKind = "bool";
    } else if (spec?.kind === "int") {
      controlType = "range";
      wireKind = "int";
      const rawStep =
        typeof c.step === "number" && Number.isFinite(c.step) && c.step > 0
          ? c.step
          : computeStep(min, max, false);
      step = Math.max(1, Math.round(rawStep));
    } else {
      // Generic fallback for unknown future Styx controls
      const explicitInt =
        valKind === "int" || defKind === "int" || effKind === "int" || rangeKind === "int";
      const explicitFloat =
        valKind === "float" || defKind === "float" || effKind === "float" || rangeKind === "float";
      const rawStep =
        typeof c.step === "number" && Number.isFinite(c.step) && c.step > 0
          ? c.step
          : computeStep(min, max, explicitFloat || (!explicitInt && Boolean(parsedRange.hasFloat)));
      step = explicitInt ? Math.max(1, Math.round(rawStep)) : rawStep;

      if (options && options.length >= 2) {
        controlType = "enum";
      } else if (
        valKind === "flag" ||
        valKind === "bool" ||
        defKind === "flag" ||
        defKind === "bool" ||
        rangeKind === "bool" ||
        typeof valScalar === "boolean" ||
        typeof defScalar === "boolean"
      ) {
        controlType = "flag";
      } else if (
        (min !== undefined && max !== undefined) ||
        valKind === "auto" ||
        valKind === "manual" ||
        valKind === "int" ||
        valKind === "float" ||
        defKind === "int" ||
        defKind === "float" ||
        rangeKind === "int" ||
        rangeKind === "float" ||
        typeof valScalar === "number" ||
        typeof defScalar === "number" ||
        typeof effScalar === "number"
      ) {
        controlType = "range";
      } else {
        controlType = "text";
      }

      if (controlType === "flag") {
        wireKind = "bool";
      } else if (controlType === "enum" && options && options.every((o) => /^-?\d+$/.test(o))) {
        wireKind = "int";
      } else if (controlType === "enum" || controlType === "text") {
        wireKind = "text";
      } else if (explicitInt) {
        wireKind = "int";
      } else if (
        explicitFloat ||
        parsedRange.hasFloat ||
        !Number.isInteger(step) ||
        (typeof valScalar === "number" && !Number.isInteger(valScalar)) ||
        (typeof defScalar === "number" && !Number.isInteger(defScalar)) ||
        (typeof effScalar === "number" && !Number.isInteger(effScalar))
      ) {
        wireKind = "float";
      } else {
        wireKind = "int";
      }
    }

    let value: number | boolean | string | undefined;
    let defaultValue: number | boolean | string | undefined;
    let effectiveValue: number | undefined;
    let supportsAuto = false;
    let autoFlag = false;

    if (controlType === "enum" && options) {
      const autoOption = options.find((o) => o.toLowerCase() === "auto");
      const held = valScalar ?? effScalar ?? defScalar;
      value = normalizeEnumValue(name, options, valKind, held);
      defaultValue = normalizeEnumValue(name, options, defKind, defScalar);
      if (isAuto) {
        autoFlag = true;
        if (!autoOption) supportsAuto = true;
      }
    } else if (controlType === "flag") {
      const held = valScalar ?? effScalar ?? defScalar;
      value = held === undefined ? undefined : Boolean(held);
      if (typeof defScalar === "boolean") defaultValue = defScalar;
    } else if (controlType === "range") {
      const defNum = toFiniteNumber(defScalar);
      const effNum = toFiniteNumber(effScalar);
      const valNum = toFiniteNumber(valScalar);
      effectiveValue = effNum ?? defNum;
      // On Auto the board holds no manual number (the Auto pill says so); `effectiveValue` keeps a safe seed.
      value = isAuto ? undefined : (valNum ?? effNum ?? defNum);
      defaultValue = defNum;
      autoFlag = isAuto;
      supportsAuto =
        isAuto ||
        defKind === "auto" ||
        Boolean(c.supports_auto) ||
        (c.auto === true && (valKind === "manual" || valKind === "int" || spec?.kind === "int")) ||
        Boolean(spec?.kind === "int" && spec.supportsAuto && (c.auto === true || valKind === "auto"));
    } else {
      const held = valScalar ?? effScalar ?? defScalar;
      value = held === undefined ? undefined : String(held);
      if (defScalar !== undefined) defaultValue = String(defScalar);
    }

    out.push({
      name,
      label: humanizeStyxControlName(name),
      controlType,
      wireKind,
      value,
      auto: autoFlag,
      supportsAuto,
      defaultValue,
      defaultAuto: controlType === "range" ? defaultAuto : undefined,
      effectiveValue,
      unit: String(c.unit ?? ""),
      min,
      max,
      step,
      options,
      optionLabels,
      range_text: rangeText ?? (min !== undefined && max !== undefined ? `${min}..=${max}` : undefined),
      access,
    });
  }

  return out;
}

/**
 * Computes a sane manual starting number when toggling Auto -> Manual on a range control
 * (prefers current value -> `effective` -> `default` -> midpoint, clamped to `[min, max]`, never `min`).
 */
export function seedManualRangeValue(ctl: StyxStandardControl): number {
  const clamp = (n: number) => {
    let v = n;
    if (ctl.min !== undefined) v = Math.max(ctl.min, v);
    if (ctl.max !== undefined) v = Math.min(ctl.max, v);
    return ctl.wireKind === "int" ? Math.round(v) : v;
  };
  const candidate =
    toFiniteNumber(ctl.value) ??
    ctl.effectiveValue ??
    toFiniteNumber(ctl.defaultValue) ??
    (ctl.min !== undefined && ctl.max !== undefined ? (ctl.min + ctl.max) / 2 : (ctl.min ?? 0));
  return clamp(candidate);
}

/**
 * Encodes a control value into the exact Styx `styx.set_control` tagged JSON payload.
 * Never produces `"manual"` or `"flag"`.
 */
export function encodeStyxWireValue(
  ctl: Pick<StyxStandardControl, "name" | "controlType" | "wireKind">,
  nextVal: number | boolean | string,
  nextAuto = false,
): StyxWireValue {
  if (nextAuto) return { kind: "auto" };
  if (ctl.controlType === "enum" && String(nextVal).trim().toLowerCase() === "auto") {
    return { kind: "auto" };
  }
  if (ctl.wireKind === "bool") {
    return { kind: "bool", value: Boolean(nextVal) };
  }
  if (ctl.wireKind === "text") {
    return { kind: "text", value: String(nextVal) };
  }
  const num = Number(nextVal);
  if (ctl.wireKind === "float") {
    return { kind: "float", value: Number.isFinite(num) ? num : 0 };
  }
  return { kind: "int", value: Number.isFinite(num) ? Math.round(num) : 0 };
}

/**
 * Applies a fresh `styx.controls` readback onto an existing control list, returning updated controls
 * plus a per-control summary for confirmation / mismatch notices.
 */
export function applyStyxReadBack(
  controls: StyxStandardControl[],
  rawStandard: unknown[],
): {
  controls: StyxStandardControl[];
  heldByName: Map<string, { held?: number | boolean | string; auto: boolean }>;
} {
  const byName = new Map<string, Record<string, unknown>>();
  for (const item of rawStandard) {
    if (item && typeof item === "object" && typeof (item as Record<string, unknown>).name === "string") {
      byName.set(String((item as Record<string, unknown>).name), item as Record<string, unknown>);
    }
  }
  const heldByName = new Map<string, { held?: number | boolean | string; auto: boolean }>();

  const nextControls = controls.map((c) => {
    const entry = byName.get(c.name);
    if (!entry) return c;
    const valKind = styxValueKind(entry.value);
    const effNum = toFiniteNumber(extractStyxScalar(entry.effective));
    const effectiveValue = effNum ?? c.effectiveValue;

    if (valKind === "auto") {
      const autoOption = c.options?.find((o) => o.toLowerCase() === "auto");
      const value = autoOption ?? c.value;
      heldByName.set(c.name, { held: autoOption, auto: true });
      return { ...c, auto: true, value, effectiveValue };
    }

    const rawScalar = extractStyxScalar(entry.value);
    if (rawScalar === undefined) return { ...c, effectiveValue };

    if (c.controlType === "enum" && c.options) {
      const normalized = normalizeEnumValue(c.name, c.options, valKind, rawScalar);
      heldByName.set(c.name, { held: normalized, auto: normalized?.toLowerCase() === "auto" });
      return { ...c, auto: normalized?.toLowerCase() === "auto", value: normalized, effectiveValue };
    }
    if (c.controlType === "range") {
      const num = toFiniteNumber(rawScalar) ?? c.value;
      heldByName.set(c.name, { held: num, auto: false });
      return { ...c, auto: false, value: num, effectiveValue };
    }
    if (c.controlType === "flag") {
      const b = Boolean(rawScalar);
      heldByName.set(c.name, { held: b, auto: false });
      return { ...c, auto: false, value: b, effectiveValue };
    }
    const s = String(rawScalar);
    heldByName.set(c.name, { held: s, auto: false });
    return { ...c, auto: false, value: s, effectiveValue };
  });

  return { controls: nextControls, heldByName };
}
