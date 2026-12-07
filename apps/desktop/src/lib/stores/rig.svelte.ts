// Shared Multi-Camera Fleet Extrinsics / Robot Rig Store:
// Tracks camera mount poses (WPILib robot frame: +X forward, +Y left, +Z up; yaw CCW, pitch up, roll)
// across all boards on the robot (Raze, PhotonVision, ESP32, custom) so every camera's position is
// stored in one shared robot coordinate frame, rendered together in 3D Localization, and synced to
// boards that expose `board.camera.mount.set`.
import { call } from "../api/client";
import { mountTransform, type Mount } from "../vision/calibrationMath";

export type RigKind = "raze" | "photonvision" | "esp32" | "other";

export type RigEntry = {
  /** Stable key `${boardId}:${cameraId}` */
  key: string;
  boardId: string;
  boardName: string;
  cameraId: string;
  label: string;
  kind: RigKind;
  forward: number;
  left: number;
  up: number;
  turn: number;
  tilt: number;
  roll: number;
  linked: boolean;
  colorHex: string;
  updatedAtMs: number;
};

const STORAGE_KEY = "atlas.fleet.rig.v1";
const RIG_PALETTE = ["#06b6d4", "#f59e0b", "#10b981", "#a855f7", "#ec4899", "#38bdf8"];

function loadInitial(): RigEntry[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (x): x is RigEntry =>
        Boolean(x && typeof x === "object" && typeof x.key === "string" && typeof x.cameraId === "string"),
    );
  } catch {
    return [];
  }
}

export const fleetRig = $state<{ entries: RigEntry[] }>({
  entries: loadInitial(),
});

function persist() {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(fleetRig.entries));
  } catch {
    // Ignore storage quota errors in restricted webviews.
  }
}

export function rigKey(boardId: string, cameraId: string): string {
  return `${boardId}:${cameraId}`;
}

export function pickRigColor(index: number): string {
  return RIG_PALETTE[Math.abs(index) % RIG_PALETTE.length]!;
}

export function upsertRigEntry(
  input: Omit<RigEntry, "key" | "updatedAtMs" | "colorHex"> & { colorHex?: string },
): RigEntry {
  const key = rigKey(input.boardId, input.cameraId);
  const existingIdx = fleetRig.entries.findIndex((e) => e.key === key);
  const colorHex =
    input.colorHex ??
    (existingIdx >= 0 ? fleetRig.entries[existingIdx]!.colorHex : pickRigColor(fleetRig.entries.length));
  const entry: RigEntry = {
    ...input,
    key,
    colorHex,
    updatedAtMs: Date.now(),
  };
  if (existingIdx >= 0) {
    fleetRig.entries = fleetRig.entries.map((e, i) => (i === existingIdx ? entry : e));
  } else {
    fleetRig.entries = [...fleetRig.entries, entry];
  }
  persist();
  return entry;
}

export function updateRigMount(key: string, patch: Partial<Mount & { linked: boolean; label: string }>) {
  fleetRig.entries = fleetRig.entries.map((e) =>
    e.key === key ? { ...e, ...patch, updatedAtMs: Date.now() } : e,
  );
  persist();
}

export function removeRigEntry(key: string) {
  fleetRig.entries = fleetRig.entries.filter((e) => e.key !== key);
  persist();
}

export function toggleRigLink(key: string) {
  fleetRig.entries = fleetRig.entries.map((e) =>
    e.key === key ? { ...e, linked: !e.linked, updatedAtMs: Date.now() } : e,
  );
  persist();
}

/** Pushes a rig entry's robot-to-camera mount to its board via `board.camera.mount.set`. */
export async function syncRigEntryToBoard(entry: RigEntry): Promise<{ ok: boolean; message: string }> {
  if (!entry.boardId || entry.kind === "photonvision") {
    return {
      ok: true,
      message: `${entry.label} saved in Atlas shared robot rig (PhotonVision mounts stay synced here).`,
    };
  }
  try {
    const res = await call<{ path?: string; tag_graph?: string }>("board.camera.mount.set", {
      id: entry.boardId,
      camera: entry.cameraId,
      transform: mountTransform({
        forward: entry.forward,
        left: entry.left,
        up: entry.up,
        turn: entry.turn,
        tilt: entry.tilt,
        roll: entry.roll,
      }),
    });
    return {
      ok: true,
      message: `Synced ${entry.label} to ${entry.boardName}${res?.path ? ` (${res.path})` : ""}.`,
    };
  } catch (e) {
    return {
      ok: false,
      message: `${entry.label}: ${e instanceof Error ? e.message : String(e)}`,
    };
  }
}
