// Persisted local UI preferences synced across Settings, 3D Field, Calibration, Hardware, and Orion.

import { ONLINE_DOCS_BASE } from "../docs/site/onlineDocs";

export type Quality3D = "low" | "medium" | "high";
export type LengthUnit = "mm" | "m" | "in";
export type FpsCap = 30 | 60 | 120;

export type UiPrefs = {
  quality3d: Quality3D;
  fpsCap: FpsCap;
  showFrustums: boolean;
  unitLength: LengthUnit;
  telemetryHz: number;
  autoReconnect: boolean;
  /** The team number the person typed once; none until then (no team is built in). */
  defaultTeam: number | null;
  autoSaveMounts: boolean;
  /** Where the docs' walkthrough GIFs play from (the app ships only their stills); empty shows the stills only. */
  docsOnline: string;
};

const STORAGE_KEY = "atlas.ui.prefs.v2";

const DEFAULTS: UiPrefs = {
  quality3d: "medium",
  fpsCap: 60,
  showFrustums: true,
  unitLength: "mm",
  telemetryHz: 30,
  autoReconnect: true,
  defaultTeam: null,
  autoSaveMounts: true,
  docsOnline: ONLINE_DOCS_BASE,
};

function load(): UiPrefs {
  try {
    const raw = localStorage.getItem(STORAGE_KEY) ?? localStorage.getItem("atlas.ui.prefs.v1");
    if (!raw) return { ...DEFAULTS };
    const parsed = JSON.parse(raw) as Partial<UiPrefs>;
    return {
      quality3d:
        parsed.quality3d === "low" || parsed.quality3d === "medium" || parsed.quality3d === "high"
          ? parsed.quality3d
          : DEFAULTS.quality3d,
      fpsCap:
        parsed.fpsCap === 30 || parsed.fpsCap === 60 || parsed.fpsCap === 120
          ? parsed.fpsCap
          : DEFAULTS.fpsCap,
      showFrustums:
        typeof parsed.showFrustums === "boolean" ? parsed.showFrustums : DEFAULTS.showFrustums,
      unitLength:
        parsed.unitLength === "mm" || parsed.unitLength === "m" || parsed.unitLength === "in"
          ? parsed.unitLength
          : DEFAULTS.unitLength,
      telemetryHz:
        typeof parsed.telemetryHz === "number" && parsed.telemetryHz >= 10 && parsed.telemetryHz <= 60
          ? parsed.telemetryHz
          : DEFAULTS.telemetryHz,
      autoReconnect:
        typeof parsed.autoReconnect === "boolean" ? parsed.autoReconnect : DEFAULTS.autoReconnect,
      defaultTeam:
        typeof parsed.defaultTeam === "number" && parsed.defaultTeam >= 1 && parsed.defaultTeam <= 25599
          ? Math.round(parsed.defaultTeam)
          : DEFAULTS.defaultTeam,
      autoSaveMounts:
        typeof parsed.autoSaveMounts === "boolean" ? parsed.autoSaveMounts : DEFAULTS.autoSaveMounts,
      docsOnline: typeof parsed.docsOnline === "string" ? parsed.docsOnline.trim() : DEFAULTS.docsOnline,
    };
  } catch {
    return { ...DEFAULTS };
  }
}

export const prefs = $state<UiPrefs>(load());

export function setPref<K extends keyof UiPrefs>(key: K, value: UiPrefs[K]) {
  prefs[key] = value;
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // Storage unavailable (private/sandboxed context).
  }
}

/** Converts a meter value into the user's selected display unit (`mm`, `m`, or `in`). */
export function metersToUnit(meters: number, unit: LengthUnit = prefs.unitLength): number {
  if (unit === "mm") return meters * 1000;
  if (unit === "in") return meters / 0.0254;
  return meters;
}

/** Converts a value in `unit` (`mm`, `m`, or `in`) back into canonical meters. */
export function unitToMeters(val: number, unit: LengthUnit = prefs.unitLength): number {
  if (unit === "mm") return val / 1000;
  if (unit === "in") return val * 0.0254;
  return val;
}

/** Formats a meter measurement cleanly for the active length unit. */
export function fmtLength(meters: number, unit: LengthUnit = prefs.unitLength): string {
  const v = metersToUnit(meters, unit);
  if (unit === "mm") return `${v.toFixed(1)} mm`;
  if (unit === "in") return `${v.toFixed(2)} in`;
  return `${v.toFixed(3)} m`;
}
