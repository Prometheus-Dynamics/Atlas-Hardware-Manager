// Persisted local UI preferences synced across Settings, 3D Field, Calibration, and Hardware.

export type Quality3D = "low" | "medium" | "high";
export type LengthUnit = "m" | "in";

export type UiPrefs = {
  quality3d: Quality3D;
  showFrustums: boolean;
  unitLength: LengthUnit;
  telemetryHz: number;
  autoReconnect: boolean;
};

const STORAGE_KEY = "atlas.ui.prefs.v1";

const DEFAULTS: UiPrefs = {
  quality3d: "medium",
  showFrustums: true,
  unitLength: "m",
  telemetryHz: 30,
  autoReconnect: true,
};

function load(): UiPrefs {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { ...DEFAULTS };
    const parsed = JSON.parse(raw) as Partial<UiPrefs>;
    return {
      quality3d: parsed.quality3d === "low" || parsed.quality3d === "medium" || parsed.quality3d === "high" ? parsed.quality3d : DEFAULTS.quality3d,
      showFrustums: typeof parsed.showFrustums === "boolean" ? parsed.showFrustums : DEFAULTS.showFrustums,
      unitLength: parsed.unitLength === "in" ? "in" : "m",
      telemetryHz: typeof parsed.telemetryHz === "number" && parsed.telemetryHz >= 10 && parsed.telemetryHz <= 60 ? parsed.telemetryHz : DEFAULTS.telemetryHz,
      autoReconnect: typeof parsed.autoReconnect === "boolean" ? parsed.autoReconnect : DEFAULTS.autoReconnect,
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
