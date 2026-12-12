import type { BoardDevice } from "./types";

/** The board's neural accelerator as Lemnos reports it, agreed with Lemnos and HeliOS 2026-12-11. */
export type NpuStatus = {
  /** `ready` only when its device runs with health ok; `absent` when no listed device serves `npu/1`. */
  state: "ready" | "degraded" | "failed" | "held" | "not-ready" | "absent";
  /** The word shown: "Ready", "Degraded", "Failed", "Held", "Not ready" or "Not present". */
  word: string;
  /** Lemnos's own reason, as given; null when it gives none. */
  reason: string | null;
  /** The device's shown name; null when absent. */
  device: string | null;
};

const ABSENT: NpuStatus = { state: "absent", word: "Not present", reason: null, device: null };

/** Whether a device serves the neural accelerator contract (`npu/<version>`). */
export const servesNpu = (dev: BoardDevice) => dev.contracts.some((tag) => tag.split("/")[0] === "npu");

/**
 * The NPU's status from the board's devices. A chip whose runs fail keeps health `degraded` with how it failed until a
 * run succeeds (Lemnos 63891fc0), so "Ready" needs the device running AND its health ok: a degraded NPU never reads
 * Ready, whatever its state. With more than one NPU the worst is shown.
 */
export function npuStatus(hardware: readonly BoardDevice[]): NpuStatus {
  const all = hardware.filter((dev) => dev.listed && servesNpu(dev)).map(statusOf);
  if (all.length === 0) return ABSENT;
  return all.reduce((worst, s) => (RANK[s.state] > RANK[worst.state] ? s : worst));
}

const RANK: Record<NpuStatus["state"], number> = { ready: 0, held: 1, degraded: 2, "not-ready": 3, failed: 4, absent: 5 };

function statusOf(dev: BoardDevice): NpuStatus {
  const health = (dev.health ?? "").toLowerCase();
  const reason = (dev.health_reason ?? dev.reason ?? "").trim() || null;
  const device = dev.shown;
  if (health === "degraded" || health === "warn" || health === "warning")
    return { state: "degraded", word: "Degraded", reason, device };
  if (health === "failed" || health === "faulted") return { state: "failed", word: "Failed", reason, device };
  if (health === "held") return { state: "held", word: "Held", reason, device };
  if (dev.state === "running" && (health === "ok" || health === "healthy"))
    return { state: "ready", word: "Ready", reason: null, device };
  // Retrying, off, or a health this page does not know: not ready, with the board's reason.
  return { state: "not-ready", word: "Not ready", reason: (dev.reason ?? dev.health_reason ?? "").trim() || null, device };
}
