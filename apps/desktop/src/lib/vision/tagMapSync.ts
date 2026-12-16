// Unified live board Tag Map sync (`board.pipeline.tag_map` <-> Orion `field.tag_map`)
// shared between PipelinesWorkspace (Graph Inspector) and Field3DWorkspace (Results + Map Editor).
import { call } from "../api/client";
import type { MapTag, TagFamily } from "./localizationMath";

export type BoardTagWire = {
  id: number;
  x: number;
  y: number;
  z: number;
  roll_deg: number;
  pitch_deg: number;
  yaw_deg: number;
  side_m?: number;
  family?: string;
};

export type BoardTagMapPreset = {
  id: string;
  name: string;
  tag_count: number;
};

export type SavedCustomTagMapMeta = {
  id: string;
  name: string;
  tag_count: number;
  tag_size_m: number;
  field_length_m: number;
  field_width_m: number;
};

export type LocalSavedTagMap = SavedCustomTagMapMeta & {
  tags: BoardTagWire[];
};

export type BoardTagMapState = {
  ok: boolean;
  id: string;
  name: string;
  tag_size_m: number;
  field_length_m: number;
  field_width_m: number;
  tag_count: number;
  tags: BoardTagWire[];
  presets: BoardTagMapPreset[];
  saved_maps: SavedCustomTagMapMeta[];
};

export const DEFAULT_BOARD_TAG_MAP_PRESETS: readonly BoardTagMapPreset[] = [
  { id: "2026-rebuilt-welded", name: "FRC 2026 REBUILT (Welded)", tag_count: 32 },
  { id: "2026-rebuilt-andymark", name: "FRC 2026 REBUILT (AndyMark)", tag_count: 32 },
  { id: "2025-2026-ftc-decode", name: "FTC 2025–2026 DECODE", tag_count: 5 },
  { id: "2026-2027-ftc-biobuzz", name: "FTC 2026–2027 BIOBUZZ", tag_count: 0 },
  { id: "2025-reefscape-welded", name: "FRC 2025 REEFSCAPE (Welded)", tag_count: 22 },
  { id: "none", name: "None (Open World)", tag_count: 0 },
];

const LOCAL_MAPS_KEY = "atlas.custom_tag_maps.v1";

export function slugifyTagMapId(name: string): string {
  const s = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return s || `custom-map-${Date.now()}`;
}

export function loadLocalSavedTagMaps(): LocalSavedTagMap[] {
  if (typeof window === "undefined") return [];
  try {
    const raw = window.localStorage.getItem(LOCAL_MAPS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter((m) => m && typeof m.id === "string" && typeof m.name === "string");
  } catch {
    return [];
  }
}

export function upsertLocalSavedTagMap(map: LocalSavedTagMap): LocalSavedTagMap[] {
  const existing = loadLocalSavedTagMaps().filter((m) => m.id !== map.id);
  const next = [...existing, map];
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(LOCAL_MAPS_KEY, JSON.stringify(next));
    } catch {
      // Ignore storage quota errors
    }
  }
  return next;
}

export function deleteLocalSavedTagMap(id: string): LocalSavedTagMap[] {
  const next = loadLocalSavedTagMaps().filter((m) => m.id !== id);
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(LOCAL_MAPS_KEY, JSON.stringify(next));
    } catch {
      // Ignore storage quota errors
    }
  }
  return next;
}

export const TAG_MAP_CHANGED_EVENT = "atlas:tag-map-changed";

export function dispatchTagMapChanged(boardId: string, state: BoardTagMapState) {
  if (typeof window === "undefined") return;
  window.dispatchEvent(new CustomEvent(TAG_MAP_CHANGED_EVENT, { detail: { boardId, state } }));
}

export function mapTagsToBoardWire(tags: readonly MapTag[], sideM = 0.1651): BoardTagWire[] {
  return tags.map((t) => ({
    id: Math.round(t.id),
    x: Number(t.x.toFixed(4)),
    y: Number(t.y.toFixed(4)),
    z: Number(t.z.toFixed(4)),
    roll_deg: Number(t.roll.toFixed(2)),
    pitch_deg: Number(t.pitch.toFixed(2)),
    yaw_deg: Number(t.yaw.toFixed(2)),
    side_m: sideM,
    family: t.family,
  }));
}

export function boardWireToMapTags(wire: readonly BoardTagWire[], defaultFamily: TagFamily = "36h11"): MapTag[] {
  const out: MapTag[] = [];
  for (const w of wire) {
    if (!w || typeof w !== "object") continue;
    const id = Number(w.id);
    const x = Number(w.x);
    const y = Number(w.y);
    const z = Number(w.z);
    if (!Number.isFinite(id) || !Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) continue;
    const fam =
      typeof w.family === "string" &&
      ["36h11", "16h5", "25h9", "36h10", "aruco_4x4", "aruco_5x5", "aruco_6x6"].includes(w.family)
        ? (w.family as TagFamily)
        : defaultFamily;
    out.push({
      id: Math.round(id),
      family: fam,
      x,
      y,
      z,
      roll: Number.isFinite(Number(w.roll_deg)) ? Number(w.roll_deg) : 0,
      pitch: Number.isFinite(Number(w.pitch_deg)) ? Number(w.pitch_deg) : 0,
      yaw: Number.isFinite(Number(w.yaw_deg)) ? Number(w.yaw_deg) : 0,
    });
  }
  return out;
}

function parseBoardTagMapAnswer(raw: unknown): BoardTagMapState | null {
  if (!raw || typeof raw !== "object") return null;
  const o = raw as Record<string, unknown>;
  const id = typeof o.id === "string" && o.id.trim() ? o.id.trim() : "2026-rebuilt-welded";
  const name = typeof o.name === "string" && o.name.trim() ? o.name.trim() : id;
  const tagSizeM = typeof o.tag_size_m === "number" && Number.isFinite(o.tag_size_m) && o.tag_size_m > 0 ? o.tag_size_m : 0.1651;
  const isFtc = id.includes("ftc");
  const fieldLengthM =
    typeof o.field_length_m === "number" && Number.isFinite(o.field_length_m) && o.field_length_m > 0
      ? o.field_length_m
      : isFtc
        ? 3.6368
        : 16.541;
  const fieldWidthM =
    typeof o.field_width_m === "number" && Number.isFinite(o.field_width_m) && o.field_width_m > 0
      ? o.field_width_m
      : isFtc
        ? 3.6368
        : 8.069;
  const tags = Array.isArray(o.tags) ? (o.tags as BoardTagWire[]) : [];
  const tagCount = typeof o.tag_count === "number" && Number.isFinite(o.tag_count) ? Math.round(o.tag_count) : tags.length;
  const presets: BoardTagMapPreset[] =
    Array.isArray(o.presets) && o.presets.length > 0
      ? (o.presets as Record<string, unknown>[])
          .filter((p) => p && typeof p.id === "string")
          .map((p) => ({
            id: String(p.id),
            name: typeof p.name === "string" ? p.name : String(p.id),
            tag_count: typeof p.tag_count === "number" ? Math.round(p.tag_count) : 0,
          }))
      : [...DEFAULT_BOARD_TAG_MAP_PRESETS];
  const savedMaps: SavedCustomTagMapMeta[] = Array.isArray(o.saved_maps)
    ? (o.saved_maps as Record<string, unknown>[])
        .filter((m) => m && typeof m.id === "string")
        .map((m) => ({
          id: String(m.id),
          name: typeof m.name === "string" ? m.name : String(m.id),
          tag_count: typeof m.tag_count === "number" ? Math.round(m.tag_count) : 0,
          tag_size_m: typeof m.tag_size_m === "number" && m.tag_size_m > 0 ? m.tag_size_m : 0.1651,
          field_length_m: typeof m.field_length_m === "number" && m.field_length_m > 0 ? m.field_length_m : 16.541,
          field_width_m: typeof m.field_width_m === "number" && m.field_width_m > 0 ? m.field_width_m : 8.069,
        }))
    : [];
  return {
    ok: o.ok !== false,
    id,
    name,
    tag_size_m: tagSizeM,
    field_length_m: fieldLengthM,
    field_width_m: fieldWidthM,
    tag_count: tagCount,
    tags,
    presets,
    saved_maps: savedMaps,
  };
}

export async function fetchBoardTagMap(boardId: string): Promise<BoardTagMapState | null> {
  if (!boardId) return null;
  try {
    const raw = await call<unknown>("board.pipeline.tag_map", { id: boardId });
    return parseBoardTagMapAnswer(raw);
  } catch {
    return null;
  }
}

export async function setBoardTagMap(
  boardId: string,
  payload: {
    action?: "save" | "delete";
    preset?: string;
    name?: string;
    tag_size_m?: number;
    field_length_m?: number;
    field_width_m?: number;
    tags?: BoardTagWire[];
  },
): Promise<BoardTagMapState | null> {
  if (!boardId) return null;
  try {
    const raw = await call<unknown>("board.pipeline.tag_map", {
      id: boardId,
      ...(payload.action !== undefined ? { action: payload.action } : {}),
      ...(payload.preset !== undefined ? { preset: payload.preset } : {}),
      ...(payload.name !== undefined ? { name: payload.name } : {}),
      ...(payload.tag_size_m !== undefined ? { tag_size_m: payload.tag_size_m } : {}),
      ...(payload.field_length_m !== undefined ? { field_length_m: payload.field_length_m } : {}),
      ...(payload.field_width_m !== undefined ? { field_width_m: payload.field_width_m } : {}),
      ...(payload.tags !== undefined ? { tags: payload.tags } : {}),
    });
    const parsed = parseBoardTagMapAnswer(raw);
    if (parsed) dispatchTagMapChanged(boardId, parsed);
    return parsed;
  } catch {
    return null;
  }
}

export async function saveBoardTagMap(
  boardId: string,
  map: {
    preset: string;
    name: string;
    field_length_m: number;
    field_width_m: number;
    tag_size_m: number;
    tags: BoardTagWire[];
  },
): Promise<BoardTagMapState | null> {
  upsertLocalSavedTagMap({
    id: map.preset,
    name: map.name,
    tag_count: map.tags.length,
    tag_size_m: map.tag_size_m,
    field_length_m: map.field_length_m,
    field_width_m: map.field_width_m,
    tags: map.tags,
  });
  return setBoardTagMap(boardId, { action: "save", ...map });
}

export async function deleteBoardTagMap(boardId: string, preset: string): Promise<BoardTagMapState | null> {
  deleteLocalSavedTagMap(preset);
  return setBoardTagMap(boardId, { action: "delete", preset });
}
