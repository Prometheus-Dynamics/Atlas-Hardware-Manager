// A pipeline as a board reports it, read the way a real board gives it (Raze #2 read 2026-12-11; HeliOS d55819d5):
// - `board.pipeline.list` names the stored pipelines only; no call returns a stored graph's document.
// - A run's whole plan is in `board.pipeline.heatmap`'s `run`: `nodes` (each node's name, by plan index),
//   `plan_explain.nodes` (each node's kind: `{id, node}`, the catalog's id) and `plan_explain.edges` (the wires:
//   `{from_node, from_port, to_node, to_port}`, ports by name). Index 0 is the host and `eidos_copy:*` nodes are
//   copies the planner added: neither is the pipeline's own.
// - A node kind's settings are in the catalog entry's `config[].fields` (`{name, label, type, default}`).
// - A run's settings are in `active`/`active_runs`; `board.pipeline.patch` changes them by name.
import type { CatalogNode, CatalogParam, CatalogPort, SocketType } from "./eidosCatalog";

/** The marker families a board takes, by the names it keeps (helios-api `normalize_family`). */
export const BOARD_FAMILIES = [
  "apriltag_36h11",
  "apriltag_16h5",
  "apriltag_25h9",
  "apriltag_36h10",
  "aruco_4x4_50",
  "aruco_5x5_50",
  "aruco_6x6_50",
];

/** The run settings each preset's patch applies (HeliOS 2026-12-11, `make_whole` / `Settings::take` at d55819d5);
 *  a setting not listed is kept by the board but changes nothing, so it is shown, not offered. A graph of the user's
 *  own takes none (its settings are in its document). */
export const PATCH_APPLIES: Record<string, readonly string[]> = {
  "apriltag-live": ["family", "tracked", "pyramid_level", "tag_size_m", "layout"],
  "mapping-3d-live": ["family", "tracked", "pyramid_level", "tag_size_m", "layout"],
  "mono-depth-live": [],
  "stereo-depth-live": ["swap_eyes"],
  "stereo-mapping-3d-live": ["swap_eyes"],
  "ml-detect-live": ["model_path", "labels_path", "confidence", "accelerator"],
  "ml-classify-live": ["model_path", "labels_path", "top_k", "accelerator"],
};

/** Each run setting's range, as a board refuses outside it (HeliOS 2eeca442 `Settings::check`). */
export const SETTING_RANGES: Record<string, { min: number; max: number; step: number; whole: boolean; open?: boolean }> = {
  pyramid_level: { min: 0, max: 3, step: 1, whole: true },
  top_k: { min: 1, max: 50, step: 1, whole: true },
  confidence: { min: 0.01, max: 0.99, step: 0.01, whole: false, open: true },
  tag_size_m: { min: 0.01, max: 1, step: 0.0005, whole: false },
};
export const SETTING_CHOICES: Record<string, readonly string[]> = {
  family: BOARD_FAMILIES,
  layout: ["field", "none"],
  accelerator: ["auto", "cpu", "npu"],
  tracked: ["true", "false"],
  swap_eyes: ["true", "false"],
};

const words = (name: string) => name.replace(/[_-]+/g, " ").replace(/^\w/, (c) => c.toUpperCase());

/** A catalog entry's settings (`config[].fields`) as the page's parameters, each at its default. A choice of the
 *  board's (a family, true or false) is a list; a number is a number (in the board's range for a run setting); any
 *  other kind is shown as text. */
export function paramsFromConfig(config: unknown): CatalogParam[] {
  if (!Array.isArray(config)) return [];
  const out: CatalogParam[] = [];
  for (const group of config) {
    const fields: unknown[] = Array.isArray(group?.fields) ? group.fields : [];
    for (const f of fields as Record<string, unknown>[]) {
      const key = typeof f?.name === "string" ? f.name.trim() : "";
      if (!key) continue;
      const label = typeof f.label === "string" && f.label.trim() ? f.label.trim() : words(key);
      const type = String(f.type ?? "");
      const given = f.default;
      const choices = type === "eidos:aruco_dictionary" ? BOARD_FAMILIES : type === "bool" ? ["true", "false"] : SETTING_CHOICES[key];
      if (choices) {
        const choice = String(given ?? choices[0]);
        const options = choices.includes(choice) ? [...choices] : [choice, ...choices];
        out.push({ key, label, value: Math.max(0, options.indexOf(choice)), min: 0, max: options.length - 1, step: 1, options, choice });
      } else if (typeof given === "number" && /^(u|i)\d+$|^f\d+$/.test(type)) {
        const range = SETTING_RANGES[key];
        const whole = type.startsWith("u") || type.startsWith("i");
        out.push({
          key,
          label,
          value: given,
          min: range?.min ?? (type.startsWith("u") ? 0 : Math.min(0, given)),
          max: range?.max ?? Math.max(1, Math.abs(given) * 4),
          step: range?.step ?? (whole ? 1 : 0.01),
        });
      } else {
        out.push({ key, label, value: 0, min: 0, max: 0, step: 1, text: given === undefined || given === null ? "" : typeof given === "string" ? given : JSON.stringify(given) });
      }
    }
  }
  return out;
}

export type RunNode = {
  uid: string;
  catalogId: string;
  name: string;
  kind: CatalogNode | null;
  x: number;
  y: number;
  inputs: CatalogPort[];
  outputs: CatalogPort[];
};
export type RunEdge = { id: string; fromNode: string; fromPort: number; toNode: string; toPort: number; type: SocketType };

/** The pipeline's own nodes and wires from a run report (`board.pipeline.heatmap`'s `run`), each node of its
 *  catalog kind where the catalog has it; null when the report holds no plan. A wire whose port a kind does not
 *  list adds the port by its name (the board named it); nothing is drawn that the plan does not hold. Laid out in
 *  columns by how far each node is from a source. */
export function runGraph(run: unknown, catalog: ReadonlyMap<string, CatalogNode>, portType: (name: string) => SocketType): { nodes: RunNode[]; edges: RunEdge[] } | null {
  if (!run || typeof run !== "object") return null;
  const r = run as Record<string, any>;
  const planNodes: any[] = Array.isArray(r.plan_explain?.nodes) ? r.plan_explain.nodes : [];
  const planEdges: any[] = Array.isArray(r.plan_explain?.edges) ? r.plan_explain.edges : [];
  const names: unknown[] = Array.isArray(r.nodes) ? r.nodes : [];
  if (planNodes.length === 0) return null;
  const own = new Map<number, RunNode>();
  for (const pn of planNodes) {
    const index = Number(pn?.node);
    const id = String(pn?.id ?? "");
    if (!Number.isInteger(index) || !id || id === "host" || id.startsWith("eidos_copy:")) continue;
    const kind = catalog.get(id) ?? null;
    const named = typeof names[index] === "string" ? (names[index] as string).replace(/#\d+$/, "").trim() : "";
    own.set(index, {
      uid: `run${index}`,
      catalogId: id,
      name: named || kind?.name || id,
      kind,
      x: 0,
      y: 0,
      inputs: (kind?.inputs ?? []).map((p) => ({ ...p })),
      outputs: (kind?.outputs ?? []).map((p) => ({ ...p })),
    });
  }
  const port = (ports: CatalogPort[], name: string) => {
    let at = ports.findIndex((p) => p.name === name);
    if (at < 0) {
      ports.push({ name, type: portType(name) });
      at = ports.length - 1;
    }
    return at;
  };
  const edges: RunEdge[] = [];
  for (const e of planEdges) {
    const from = own.get(Number(e?.from_node));
    const to = own.get(Number(e?.to_node));
    if (!from || !to || typeof e.from_port !== "string" || typeof e.to_port !== "string") continue;
    const fromPort = port(from.outputs, e.from_port);
    const toPort = port(to.inputs, e.to_port);
    edges.push({ id: `${from.uid}.${e.from_port}>${to.uid}.${e.to_port}`, fromNode: from.uid, fromPort, toNode: to.uid, toPort, type: from.outputs[fromPort]!.type });
  }
  // Columns: a node's is one past the furthest of the nodes that feed it.
  const depth = new Map<string, number>();
  const at = (uid: string, seen: Set<string>): number => {
    const known = depth.get(uid);
    if (known !== undefined) return known;
    if (seen.has(uid)) return 0;
    seen.add(uid);
    const feeds = edges.filter((e) => e.toNode === uid).map((e) => at(e.fromNode, seen) + 1);
    const d = Math.max(0, ...feeds);
    depth.set(uid, d);
    return d;
  };
  const rows = new Map<number, number>();
  for (const node of own.values()) {
    const d = at(node.uid, new Set());
    const row = rows.get(d) ?? 0;
    rows.set(d, row + 1);
    node.x = 36 + d * 252;
    node.y = 72 + row * 150;
  }
  return { nodes: [...own.values()], edges };
}

/** The run settings a run descriptor (`active`/`active_runs`) reports, by the names a node kind's settings use. */
export function runSettings(desc: unknown): Record<string, unknown> {
  if (!desc || typeof desc !== "object") return {};
  const d = desc as Record<string, unknown>;
  const out: Record<string, unknown> = {};
  for (const key of ["family", "tracked", "pyramid_level", "tag_size_m", "layout", "swap_eyes", "model_path", "labels_path", "confidence", "top_k", "accelerator"]) {
    const v = d[key];
    if (v !== undefined && v !== null && v !== "") out[key] = typeof v === "boolean" ? String(v) : v;
  }
  return out;
}

/** What `board.pipeline.patch` is sent for a setting changed to `value`, held to the board's range; null for a
 *  setting the patch does not take. */
export function patchArg(key: string, value: number | string): [string, unknown] | null {
  if (key === "tracked" || key === "swap_eyes") return [key, String(value) === "true"];
  if (key === "family" || key === "layout" || key === "accelerator" || key === "model_path" || key === "labels_path") {
    const text = String(value).trim();
    return text ? [key, text] : null;
  }
  const range = SETTING_RANGES[key];
  if (!range) return null;
  let n = Number(value);
  if (!Number.isFinite(n)) return null;
  n = Math.min(range.max, Math.max(range.min, n));
  return [key, range.whole ? Math.round(n) : n];
}
