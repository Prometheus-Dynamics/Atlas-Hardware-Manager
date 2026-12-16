// Pure Graph Architecture utilities for Vision Pipeline Studio:
// - Honest microsecond/millisecond duration formatting (never `µs` uppercased into `MS`)
// - Complete upstream + downstream dependency chain tracing for hover/selection highlighting
// - Topological layered auto-layout with barycenter crossing reduction
// - Align/Distribute & Snap-to-Grid helpers
// - Smooth multi-segment Bezier path builder through Reroute / Junction dots
// - Comment Frame & Orion / Logic node helpers
// - Live Stage Preview (Tap) classification & structured JSON fallback builder

import type { SocketType } from "./eidosCatalog";

export interface GraphFrame {
  id: string;
  title: string;
  color: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface GraphReroute {
  id: string;
  x: number;
  y: number;
}

export const FRAME_COLORS = [
  { id: "slate", label: "Slate", color: "#64748b" },
  { id: "cyan", label: "Cyan", color: "#06b6d4" },
  { id: "violet", label: "Violet", color: "#a855f7" },
  { id: "emerald", label: "Emerald", color: "#10b981" },
  { id: "amber", label: "Amber", color: "#f59e0b" },
  { id: "rose", label: "Rose", color: "#f43f5e" },
] as const;

export const ORION_SUBSCRIBE_ID = "orion.subscribe";
export const ORION_PUBLISH_ID = "orion.publish";
export const TO_JSON_ID = "daedalus:data.to_json";

export function isOrionSubscribe(catalogId: string): boolean {
  const lo = catalogId.toLowerCase();
  return (
    lo === ORION_SUBSCRIBE_ID ||
    lo.endsWith(":orion.subscribe") ||
    lo === "daedalus:pipeline.subscribe" ||
    lo === "pipeline.subscribe" ||
    lo.endsWith(":pipeline.subscribe")
  );
}

export function isOrionPublish(catalogId: string): boolean {
  const lo = catalogId.toLowerCase();
  return (
    lo === ORION_PUBLISH_ID ||
    lo.endsWith(":orion.publish") ||
    lo === "daedalus:pipeline.publish" ||
    lo === "pipeline.publish" ||
    lo.endsWith(":pipeline.publish")
  );
}

export function isGenericAnyNode(catalogId: string): boolean {
  const lo = catalogId.toLowerCase();
  return (
    isOrionSubscribe(lo) ||
    isOrionPublish(lo) ||
    lo === TO_JSON_ID ||
    lo === "data.to_json" ||
    lo.endsWith(":data.to_json") ||
    lo === "logic.switch" ||
    lo.endsWith(":logic.switch") ||
    lo === "logic.gate" ||
    lo.endsWith(":logic.gate") ||
    lo === "logic.coalesce" ||
    lo.endsWith(":logic.coalesce")
  );
}

export function isLogicNode(catalogId: string): boolean {
  const lo = catalogId.toLowerCase();
  return (
    lo.startsWith("logic.") ||
    lo.includes(":logic.") ||
    lo === TO_JSON_ID ||
    lo === "data.to_json" ||
    lo.endsWith(":data.to_json")
  );
}

export function isMultiCamDepthNode(catalogId: string): boolean {
  const lo = catalogId.toLowerCase();
  return (
    lo === "eidos:depth.unified" ||
    lo === "eidos:depth.fuse_multicam" ||
    lo === "eidos:depth.stereo" ||
    lo === "eidos:depth.stereo_match" ||
    lo === "eidos:depth.rectify" ||
    lo === "depth.unified" ||
    lo === "depth.stereo" ||
    lo === "depth.rectify"
  );
}

/** Parses a board catalog / Daedalus port type or port name into an Atlas `SocketType`.
 *  Crucially maps `generic:t`, `generic`, `any`, `t` -> `"Any"` and `string`/`json`/`bytes` -> `"Scalar"`,
 *  never letting generic wildcard ports silently fall through to `"Frame"`. */
export function parseSocketType(raw: unknown): SocketType {
  const s = String(raw ?? "").trim().toLowerCase();
  if (
    !s ||
    s === "any" ||
    s === "t" ||
    s.startsWith("generic") ||
    s === "unknown" ||
    s === "value" ||
    s === "out" ||
    s === "fallback"
  ) {
    return "Any";
  }
  if (s.includes("gray") || s.includes("luma") || s === "r8" || s === "y8") return "Gray";
  if (s.includes("image") || s.includes("frame") || s.includes("rgb") || s.includes("bgr") || s.includes("yuv") || s.includes("nv12") || s.includes("depth")) return "Frame";
  if (s.includes("mask") || s.includes("bin")) return "Mask";
  if (s.includes("det") || s.includes("tag") || s.includes("blob") || s.includes("contour") || s.includes("corner")) return "Detections";
  if (s.includes("pose") || s.includes("tf") || s.includes("transform") || s.includes("orient") || s.includes("quat") || s.includes("extrinsic")) return "Pose";
  if (s.includes("bool") || s.includes("flag") || s.includes("trigger")) return "Bool";
  if (s.includes("mesh") || s.includes("cloud") || s.includes("map")) return "Mesh";
  if (
    s.includes("string") ||
    s === "str" ||
    s.includes("json") ||
    s.includes("bytes") ||
    s.includes("text") ||
    s.includes("scalar") ||
    s.includes("num") ||
    s.includes("float") ||
    s.includes("int") ||
    s.includes("count") ||
    s.includes("imu") ||
    s.includes("accel") ||
    s.includes("gyro") ||
    s === "mag" ||
    s.includes("magnet") ||
    s.includes("temp") ||
    s.includes("volt") ||
    s.includes("watt") ||
    s.includes("power") ||
    s.includes("calib") ||
    s.includes("intrinsic")
  ) {
    return "Scalar";
  }
  return "Frame";
}

/**
 * Formats a microsecond timing measurement with honest units:
 * - `< 1000 µs` -> integer `µs` (e.g. `9 µs`, `420 µs`)
 * - `>= 1000 µs` -> 2-decimal `ms` (e.g. `1.42 ms`, `12.80 ms`)
 */
export function fmtTimingUs(us: number | null | undefined): string {
  if (us === null || us === undefined || !Number.isFinite(us)) return "—";
  if (Math.abs(us) < 1000) return `${Math.round(us)} µs`;
  return `${(us / 1000).toFixed(2)} ms`;
}

/** Snaps a world coordinate to a regular grid when `enabled` is true. */
export function snapCoord(value: number, enabled: boolean, step = 20): number {
  if (!enabled || step <= 1) return Math.round(value);
  return Math.round(value / step) * step;
}

/**
 * Traces the complete upstream + downstream dependency chain starting from one or more
 * seed node UIDs or seed edge IDs. Used to brightly highlight connected paths and gently
 * dim unrelated nodes/wires (`opacity: 0.28`).
 */
export function traceDependencyChain(
  seedNodeUids: readonly string[],
  seedEdgeIds: readonly string[],
  edges: readonly { id: string; fromNode: string; toNode: string }[],
): { nodeUids: Set<string>; edgeIds: Set<string> } {
  const nodeUids = new Set<string>(seedNodeUids);
  const edgeIds = new Set<string>(seedEdgeIds);

  for (const e of edges) {
    if (edgeIds.has(e.id)) {
      nodeUids.add(e.fromNode);
      nodeUids.add(e.toNode);
    }
  }

  if (nodeUids.size === 0) return { nodeUids, edgeIds };

  const upstreamAdj = new Map<string, { edgeId: string; node: string }[]>();
  const downstreamAdj = new Map<string, { edgeId: string; node: string }[]>();
  for (const e of edges) {
    let up = upstreamAdj.get(e.toNode);
    if (!up) {
      up = [];
      upstreamAdj.set(e.toNode, up);
    }
    up.push({ edgeId: e.id, node: e.fromNode });

    let dn = downstreamAdj.get(e.fromNode);
    if (!dn) {
      dn = [];
      downstreamAdj.set(e.fromNode, dn);
    }
    dn.push({ edgeId: e.id, node: e.toNode });
  }

  // Walk strictly upstream from seeds
  const upVisited = new Set<string>(nodeUids);
  const upQ = [...nodeUids];
  while (upQ.length > 0) {
    const cur = upQ.shift()!;
    for (const prev of upstreamAdj.get(cur) ?? []) {
      edgeIds.add(prev.edgeId);
      if (!upVisited.has(prev.node)) {
        upVisited.add(prev.node);
        nodeUids.add(prev.node);
        upQ.push(prev.node);
      }
    }
  }

  // Walk strictly downstream from seeds
  const dnVisited = new Set<string>(seedNodeUids);
  for (const e of edges) {
    if (seedEdgeIds.includes(e.id)) dnVisited.add(e.toNode);
  }
  const dnQ = [...dnVisited];
  while (dnQ.length > 0) {
    const cur = dnQ.shift()!;
    for (const next of downstreamAdj.get(cur) ?? []) {
      edgeIds.add(next.edgeId);
      if (!dnVisited.has(next.node)) {
        dnVisited.add(next.node);
        nodeUids.add(next.node);
        dnQ.push(next.node);
      }
    }
  }

  return { nodeUids, edgeIds };
}

/**
 * Topological layered auto-layout with barycenter Y-ordering to minimize wire crossings
 * and respect variable node/group heights.
 */
export function computeLayeredLayout<
  N extends { uid: string; x: number; y: number; inputs: readonly unknown[]; outputs: readonly unknown[]; catalogId?: string },
>(
  nodes: readonly N[],
  edges: readonly { fromNode: string; toNode: string }[],
  opts: { colStep?: number; rowGap?: number; showHeatmap?: boolean; startX?: number; startY?: number } = {},
): Map<string, { x: number; y: number }> {
  const colStep = opts.colStep ?? 276;
  const rowGap = opts.rowGap ?? 34;
  const startX = opts.startX ?? 36;
  const startY = opts.startY ?? 56;

  const nodeMap = new Map(nodes.map((n) => [n.uid, n]));
  const inDeg = new Map<string, number>();
  const outAdj = new Map<string, string[]>();
  const inAdj = new Map<string, string[]>();
  for (const n of nodes) {
    inDeg.set(n.uid, 0);
    outAdj.set(n.uid, []);
    inAdj.set(n.uid, []);
  }
  for (const e of edges) {
    if (!nodeMap.has(e.fromNode) || !nodeMap.has(e.toNode) || e.fromNode === e.toNode) continue;
    outAdj.get(e.fromNode)!.push(e.toNode);
    inAdj.get(e.toNode)!.push(e.fromNode);
    inDeg.set(e.toNode, (inDeg.get(e.toNode) ?? 0) + 1);
  }

  // Longest-path topological layering
  const layer = new Map<string, number>();
  const q = nodes.filter((n) => (inDeg.get(n.uid) ?? 0) === 0).map((n) => n.uid);
  for (const uid of q) layer.set(uid, 0);
  const visited = new Set<string>();
  while (q.length > 0) {
    const cur = q.shift()!;
    visited.add(cur);
    const curL = layer.get(cur) ?? 0;
    for (const nxt of outAdj.get(cur) ?? []) {
      layer.set(nxt, Math.max(layer.get(nxt) ?? 0, curL + 1));
      const rem = (inDeg.get(nxt) ?? 1) - 1;
      inDeg.set(nxt, rem);
      if (rem <= 0) q.push(nxt);
    }
  }
  // Handle any disconnected/cyclic nodes cleanly
  for (const n of nodes) {
    if (!layer.has(n.uid)) layer.set(n.uid, 0);
  }

  const maxLayer = Math.max(0, ...layer.values());
  const cols: N[][] = Array.from({ length: maxLayer + 1 }, () => []);
  for (const n of nodes) {
    cols[layer.get(n.uid) ?? 0]!.push(n);
  }

  // Initial stable Y order inside each column
  for (const col of cols) {
    col.sort((a, b) => a.y - b.y);
  }

  // 2 passes of barycenter ordering (left-to-right then right-to-left) to minimize crossings
  const rankOf = new Map<string, number>();
  const refreshRanks = () => {
    for (const col of cols) col.forEach((n, idx) => rankOf.set(n.uid, idx));
  };
  refreshRanks();
  for (let pass = 0; pass < 2; pass++) {
    for (let c = 1; c < cols.length; c++) {
      cols[c]!.sort((a, b) => {
        const avg = (uid: string) => {
          const parents = inAdj.get(uid) ?? [];
          if (parents.length === 0) return rankOf.get(uid) ?? 0;
          return parents.reduce((s, p) => s + (rankOf.get(p) ?? 0), 0) / parents.length;
        };
        return avg(a.uid) - avg(b.uid);
      });
      refreshRanks();
    }
    for (let c = cols.length - 2; c >= 0; c--) {
      cols[c]!.sort((a, b) => {
        const avg = (uid: string) => {
          const kids = outAdj.get(uid) ?? [];
          if (kids.length === 0) return rankOf.get(uid) ?? 0;
          return kids.reduce((s, k) => s + (rankOf.get(k) ?? 0), 0) / kids.length;
        };
        return avg(a.uid) - avg(b.uid);
      });
      refreshRanks();
    }
  }

  const estHeight = (n: N): number => {
    const portRows = Math.max(1, n.inputs.length, n.outputs.length);
    const heatExtra = opts.showHeatmap ? 26 : 0;
    const grpExtra = n.catalogId === "atlas:node_group" ? 28 : 0;
    return 76 + portRows * 24 + heatExtra + grpExtra;
  };

  const pos = new Map<string, { x: number; y: number }>();
  cols.forEach((col, colIdx) => {
    let curY = startY;
    for (const n of col) {
      pos.set(n.uid, { x: startX + colIdx * colStep, y: Math.round(curY) });
      curY += estHeight(n) + rowGap;
    }
  });
  return pos;
}

/** Aligns or horizontally distributes a set of selected nodes. */
export function alignSelectedNodes<N extends { uid: string; x: number; y: number }>(
  nodes: readonly N[],
  selectedUids: readonly string[],
  mode: "left" | "top" | "distribute-h",
): Map<string, { x: number; y: number }> {
  const chosen = nodes.filter((n) => selectedUids.includes(n.uid));
  const out = new Map<string, { x: number; y: number }>();
  if (chosen.length < 2) return out;

  if (mode === "left") {
    const minX = Math.min(...chosen.map((n) => n.x));
    for (const n of chosen) out.set(n.uid, { x: Math.round(minX), y: n.y });
  } else if (mode === "top") {
    const minY = Math.min(...chosen.map((n) => n.y));
    for (const n of chosen) out.set(n.uid, { x: n.x, y: Math.round(minY) });
  } else {
    const sorted = [...chosen].sort((a, b) => a.x - b.x);
    const firstX = sorted[0]!.x;
    const lastX = sorted[sorted.length - 1]!.x;
    const span = Math.max(lastX - firstX, (sorted.length - 1) * 260);
    const step = span / (sorted.length - 1);
    sorted.forEach((n, idx) => {
      out.set(n.uid, { x: Math.round(firstX + idx * step), y: n.y });
    });
  }
  return out;
}

/** Builds a smooth SVG cubic Bezier path passing through 0..N reroute junction dots. */
export function buildRoutedPath(
  p1: { x: number; y: number },
  p2: { x: number; y: number },
  reroutes: readonly GraphReroute[] = [],
): { d: string; mid: { x: number; y: number } } {
  const pts = [p1, ...reroutes, p2];
  let d = `M ${pts[0]!.x} ${pts[0]!.y}`;
  for (let i = 0; i < pts.length - 1; i++) {
    const a = pts[i]!;
    const b = pts[i + 1]!;
    const dx = Math.max(36, Math.abs(b.x - a.x) * 0.48);
    d += ` C ${a.x + dx} ${a.y}, ${b.x - dx} ${b.y}, ${b.x} ${b.y}`;
  }
  const midIdx = Math.floor(pts.length / 2);
  const mid =
    pts.length === 2
      ? { x: (p1.x + p2.x) / 2, y: (p1.y + p2.y) / 2 }
      : { x: pts[midIdx]!.x, y: pts[midIdx]!.y };
  return { d, mid };
}

export type StagePreviewKind = "camera" | "mask" | "quads" | "keypoints" | "depth" | "json";

/** Extracts the numeric Daedalus node index from a runtime/document UID (`"run1"` -> `1`, `"4"` -> `4`). */
export function parseNumericNodeIndex(uid: string | null | undefined): number | null {
  if (!uid) return null;
  const m = /^(?:run)?(\d+)$/.exec(uid.trim());
  if (!m) return null;
  const n = Number(m[1]);
  return Number.isSafeInteger(n) ? n : null;
}

/** Classifies a node+port tap so the Live Stage Preview shows the right visual or JSON view.
 *  Orion Publish/Subscribe, generic `Any` ports, Detections/Pose/Scalar/Bool/Logic/ML/JSON ports
 *  ALWAYS classify as `"json"` rather than falling through to raw `"camera"` video. */
export function classifyStagePreview(
  catalogId: string,
  portName: string,
  portType?: string,
): StagePreviewKind {
  const id = catalogId.toLowerCase();
  const port = portName.toLowerCase();
  const ptype = (portType ?? "").toLowerCase();

  const isCameraSource = id.includes("styx.") || id.includes("camera");

  if (
    isOrionPublish(id) ||
    isOrionSubscribe(id) ||
    ptype === "detections" ||
    ptype === "pose" ||
    ptype === "scalar" ||
    ptype === "bool" ||
    ptype === "mesh" ||
    (ptype === "any" && !isCameraSource && port !== "frame") ||
    id.includes("to_json") ||
    id.includes("export.") ||
    id.includes("pose") ||
    id.includes("decode") ||
    id.includes("validate") ||
    id.includes("localize") ||
    id.includes("imu") ||
    id.startsWith("logic.") ||
    id.includes(":logic.") ||
    (id.includes("ml.") && port !== "overlay" && port !== "depth" && port !== "frame") ||
    port.includes("json") ||
    port.includes("pose") ||
    port.includes("detection") ||
    port.includes("candidate") ||
    port.includes("result") ||
    port === "value" ||
    port === "out" ||
    port === "output" ||
    port === "classes" ||
    port === "status"
  ) {
    return "json";
  }
  if (id.includes("depth") || id.includes("stereo") || port.includes("depth") || port.includes("disparity")) {
    return "depth";
  }
  if (id.includes("quad") || id.includes("refine") || port.includes("quad") || port.includes("corner")) {
    return "quads";
  }
  if (id.includes("feature") || id.includes("vo_") || id.includes("keypoint") || port.includes("feature") || port.includes("match") || port === "tracks") {
    return "keypoints";
  }
  if (
    ptype === "mask" ||
    id.includes("mask") ||
    id.includes("threshold") ||
    id.includes("canny") ||
    id.includes("runs") ||
    port.includes("mask") ||
    port.includes("runs")
  ) {
    return "mask";
  }
  return "camera";
}
