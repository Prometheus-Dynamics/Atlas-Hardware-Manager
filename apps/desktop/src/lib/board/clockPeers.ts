// The board's clock against each peer it hears, as the Overview shows it (board.clock.peers, HeliOS
// docs/two-board-sync.md and board.toml `clock_peer`).

export type ClockPeer = {
  node: string;
  /** In sync while the board leans on a fresh method; drifting when none is fresh (HeliOS 2026-12-11). */
  inSync: boolean;
  /** This board's clock less the peer's, signed, in µs or ms. */
  offset: string;
  /** The offset's sigma, in the same unit. */
  sigma: string;
  /** The method the board leans on, in words; null when none is fresh. */
  method: string | null;
};

/** The methods helios-api's estimator names (`using`), in words. */
const METHODS: Record<string, string> = {
  ptp: "PTP",
  orion_exchange: "network exchange",
  gyro: "IMU motion",
  visual: "camera motion",
};

/** Nanoseconds in µs below a millisecond, else in ms; `unit` given, the same unit as another figure. */
function time(ns: number, unit: "µs" | "ms", signed: boolean): string {
  const v = unit === "µs" ? ns / 1e3 : ns / 1e6;
  const text = Math.abs(v).toFixed(unit === "µs" ? 1 : 2);
  return `${signed ? (v < 0 ? "−" : "+") : ""}${text} ${unit}`;
}

/** The peers of a `board.clock.peers` answer; an entry without a node or a finite offset and sigma is left out. */
export function clockPeersOf(raw: unknown): ClockPeer[] {
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((item) => {
    if (!item || typeof item !== "object") return [];
    const p = item as Record<string, unknown>;
    const node = typeof p.node === "string" ? p.node.trim() : "";
    const offset = Number(p.offset_ns);
    const sigma = Number(p.sigma_ns);
    if (!node || typeof p.offset_ns !== "number" || typeof p.sigma_ns !== "number" || !Number.isFinite(offset) || !Number.isFinite(sigma)) {
      return [];
    }
    const using = typeof p.using === "string" && p.using.trim() ? p.using.trim() : null;
    const unit = Math.max(Math.abs(offset), sigma) < 1e6 ? "µs" : "ms";
    return [
      {
        node,
        inSync: using !== null,
        offset: time(offset, unit, true),
        sigma: time(sigma, unit, false),
        method: using === null ? null : (METHODS[using] ?? using),
      },
    ];
  });
}
