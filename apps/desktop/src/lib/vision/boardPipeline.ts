// A pipeline as a board reports it, read the way a real board gives it (Raze #2 read 2026-12-11; HeliOS d55819d5,
// f56b2edc's fixture):
// - `board.pipeline.list` names the stored pipelines; `board.pipeline.graph` gives one's document.
// - A run's whole plan is in `board.pipeline.heatmap`'s `run`: `nodes` (each node's name, by plan index),
//   `plan_explain.nodes` (each node's kind: `{id, node}`, the catalog's id) and `plan_explain.edges` (the wires:
//   `{from_node, from_port, to_node, to_port}`, ports by name). Index 0 is the host and `eidos_copy:*` nodes are
//   copies the planner added: neither is the pipeline's own.
// - A node kind's settings are in the catalog entry's `config[].fields` (`{name, label, type, default}`), and in its
//   optional inputs that have a default (a document sets either as a constant by its name).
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

/** Whether a slider over `min`..`max` can set a value (the coordinator's rule, 2026-12-11): no more than about a
 *  thousand positions at its step (with no step, at the precision the value is shown at), and the default one of
 *  those positions (`min` plus a whole number of steps, within rounding), since a slider that cannot be put back on
 *  its default is broken. A declared range that is a validity bound (Tag size 0 to 1000 m in steps of 0.0001: three
 *  metres a pixel, the knob pinned at the left) is a number box with its limits instead. */
export function sliderCanSet(min: number, max: number, step: number, given: unknown): boolean {
  if (!Number.isFinite(min) || !Number.isFinite(max) || !(max > min) || !(step > 0)) return false;
  if ((max - min) / step > 1000) return false;
  if (typeof given !== "number" || !Number.isFinite(given)) return true;
  if (given < min - step * 1e-6 || given > max + step * 1e-6) return false;
  const steps = (given - min) / step;
  return Math.abs(steps - Math.round(steps)) <= 1e-6;
}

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
        out.push({ key, label, value: Math.max(0, options.indexOf(choice)), min: 0, max: options.length - 1, step: 1, options, choice, boardType: type, boardDefault: given });
      } else if (typeof given === "number" && /^(u|i)\d+$|^f\d+$/.test(type)) {
        // A slider runs over exactly the range the board declares: the port's `min` and `max` (HeliOS 9cbe8105),
        // else a run setting's checked range (`SETTING_RANGES`), and only where it can set the value
        // (`sliderCanSet`). Otherwise a number box, kept within what is declared and showing it (a range made up from
        // the default, 0 to 4 times it, put a setting's real values out of reach: Contrast Stretch's High, 0 to 255,
        // on a 0 to 940 slider; a declared validity bound, Tag size 0 to 1000, left its slider unable to set it).
        // `step` is the control's step, not a limit; `odd` keeps the value odd.
        const whole = type.startsWith("u") || type.startsWith("i");
        const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : null);
        const [low, high, hint] = [num(f.min), num(f.max), num(f.step)];
        const odd = f.odd === true;
        const declared = low !== null && high !== null && low <= high ? { min: low, max: high, step: hint ?? (whole ? 1 : 0.01) } : null;
        const range = declared ?? SETTING_RANGES[key];
        let min = range?.min ?? low ?? (type.startsWith("u") ? 0 : Number.NEGATIVE_INFINITY);
        let max = range?.max ?? high ?? Number.POSITIVE_INFINITY;
        let step = range?.step ?? hint ?? (whole ? 1 : 0.01);
        if (odd) {
          // Odd values only: a slider from the first odd value to the last, in steps of 2.
          if (Number.isFinite(min)) min = Math.ceil(min) % 2 === 0 ? Math.ceil(min) + 1 : Math.ceil(min);
          if (Number.isFinite(max)) max = Math.floor(max) % 2 === 0 ? Math.floor(max) - 1 : Math.floor(max);
          step = 2;
        }
        const slider = range !== undefined && sliderCanSet(min, max, step, given);
        out.push({
          key,
          label,
          value: given,
          min,
          max,
          step,
          ...(slider ? {} : { unranged: true }),
          ...(odd ? { odd: true } : {}),
          boardType: type,
          boardDefault: given,
        });
      } else {
        out.push({ key, label, value: 0, min: 0, max: 0, step: 1, text: given === undefined || given === null ? "" : typeof given === "string" ? given : JSON.stringify(given), boardType: type, boardDefault: given });
      }
    }
  }
  return out;
}

/** The settings a catalog entry's optional inputs give: each optional input with a value of its own (a number, a
 *  word, true or false) as a field, by `paramsFromConfig`'s rules; a document sets it as a constant by its name. */
export function settingInputs(inputs: unknown): Record<string, unknown>[] {
  if (!Array.isArray(inputs)) return [];
  return inputs.filter(
    (i): i is Record<string, unknown> =>
      !!i && typeof i === "object" && i.optional === true && i.default !== null && i.default !== undefined && typeof i.default !== "object",
  );
}

/** A typed value made one the setting takes: whole where its steps are, within what is declared, odd where it must be. */
export function fitSetting(p: { min: number; max: number; step: number; odd?: boolean }, n: number): number {
  let v = p.step >= 1 || p.odd ? Math.round(n) : n;
  v = Math.min(p.max, Math.max(p.min, v));
  if (p.odd && Math.abs(v % 2) !== 1) v = v + 1 <= p.max ? v + 1 : v - 1;
  return v;
}

/** A catalog entry's settings: its config fields, then its optional inputs that have a default (`settingInputs`). */
export function paramsFromEntry(entry: { config?: unknown; inputs?: unknown }): CatalogParam[] {
  return [...paramsFromConfig(entry.config), ...paramsFromConfig([{ fields: settingInputs(entry.inputs) }])];
}

/** How a word of a kind's id is written in its title: an acronym in capitals, a joining word in lower case. */
const ID_WORDS: Record<string, string> = {
  hls: "HLS",
  hsv: "HSV",
  rgb: "RGB",
  lab: "Lab",
  luv: "Luv",
  xyz: "XYZ",
  ycbcr: "YCbCr",
  yuv: "YUV",
  orb: "ORB",
  fast: "FAST",
  brief: "BRIEF",
  io: "I/O",
  pnp: "PnP",
  ransac: "RANSAC",
  clahe: "CLAHE",
  clahe64: "CLAHE 64",
  lut: "LUT",
  imu: "IMU",
  ml: "ML",
  nt4: "NT4",
  json: "JSON",
  mjpeg: "MJPEG",
  pgm: "PGM",
  ppm: "PPM",
  sbs: "SBS",
  yolo: "YOLO",
  sim3: "Sim(3)",
  f32: "F32",
  "2d": "2D",
  "3d": "3D",
  to: "to",
  of: "of",
  and: "and",
  from: "from",
};

/** A node kind's id read as words, for a kind Atlas has none for and no board label is known: what follows its first
 *  part, `eidos:filter.contrast_stretch` → "Contrast Stretch", `eidos:color.hls_to_rgb` → "HLS to RGB",
 *  `eidos:draw.frame_overlay.additive` → "Frame Overlay Additive". */
/** A refused deploy's words, whole (HeliOS 8ed2c62e: `ok` false, `diagnostics[0].message` names the node, the port
 *  and the limit): each diagnostic's message, one a line; a board that says it in one string, that string. */
export function refusalText(diagnostics: unknown): string {
  if (typeof diagnostics === "string" && diagnostics.trim()) return diagnostics.trim();
  if (Array.isArray(diagnostics)) {
    const said = diagnostics
      .map((d) => (typeof d === "string" ? d : d && typeof d === "object" ? (d as { message?: unknown }).message : undefined))
      .filter((m): m is string => typeof m === "string" && m.trim() !== "")
      .map((m) => m.trim());
    if (said.length > 0) return said.join("\n");
  }
  return "The board did not store the graph, and did not say why.";
}

/** Made-up titles that read wrong with the family first, fixed by eye (coordinator, 2026-12-11). These and every
 *  title made from an id go once Eidos declares its labels. */
const FIXED_TITLES: Record<string, string> = {
  "eidos:features.orb": "ORB Features",
  "eidos:features.fast": "FAST Features",
  "eidos:features.brief": "BRIEF Features",
  "eidos:features.match": "Match Features",
  "eidos:features.track": "Track Features",
  "eidos:filter.canny": "Canny Edges",
  "eidos:filter.sobel": "Sobel Filter",
  "eidos:filter.edges": "Edge Filter",
  "eidos:filter.gradient": "Gradient Filter",
  "eidos:filter.local": "Local Filter",
  "eidos:filter.pyramid": "Pyramid Filter",
  "eidos:contour.find": "Find Contours",
  "eidos:contour.filter": "Filter Contours",
  "eidos:contour.rank": "Rank Contours",
  "eidos:contour.largest": "Largest Contour",
  "eidos:contour.analyze": "Analyze Contours",
  "eidos:contour.measure": "Measure Contours",
  "eidos:contour.simplify": "Simplify Contours",
  "eidos:color.convert": "Convert Color",
  "eidos:color.adjust": "Adjust Color",
  "eidos:calibration.camera": "Camera Calibration",
  "eidos:aruco.decode": "ArUco Decode",
  "eidos:aruco.quads": "ArUco Quads",
  "eidos:aruco.validate": "ArUco Validate",
  "eidos:mask.combine": "Combine Masks",
  "eidos:mask.copy": "Copy Mask",
  "eidos:mask.fill": "Fill Mask",
  "eidos:mask.invert": "Invert Mask",
};

export function readableKind(id: string): string {
  if (FIXED_TITLES[id]) return FIXED_TITLES[id];
  const parts = id.split(":").pop()!.split(".");
  const rest = parts.length > 1 ? parts.slice(1) : parts;
  let words = rest.join("_").split(/[_-]+/).filter(Boolean);
  // One word says too little on its own ("Build", "Grid"): its family first ("Pyramid Build", "Sampling Grid").
  if (parts.length > 1 && words.length === 1) words = [...parts[0]!.split(/[_-]+/).filter(Boolean), ...words];
  return (
    words
      .map((w, at) => {
        const known = ID_WORDS[w.toLowerCase()];
        if (known && !(at === 0 && known === known.toLowerCase())) return known;
        return w[0]!.toUpperCase() + w.slice(1);
      })
      .join(" ") || id
  );
}

/** The group each part of the catalog's ids is listed in, by what its kinds do: one group for one meaning, Atlas's
 *  words (the board's catalog gives no group). */
const DOMAIN_GROUPS: Record<string, string> = {
  styx: "Camera & Input",
  io: "Camera & Input",
  stereo: "Camera & Input",
  lemnos: "Sensors",
  filter: "Filters & Preprocess",
  pyramid: "Filters & Preprocess",
  sampling: "Filters & Preprocess",
  geometry: "Filters & Preprocess",
  color: "Color & Threshold",
  mask: "Color & Threshold",
  contour: "Contours & Morphology",
  aruco: "AprilTag & Fiducials",
  detectors: "AprilTag & Fiducials",
  ml: "AI & ML",
  calibration: "Pose & Geometry",
  localization: "Pose & Geometry",
  estimation: "Pose & Geometry",
  mapping: "Pose & Geometry",
  dense: "Pose & Geometry",
  depth: "Pose & Geometry",
  helios: "Pose & Geometry",
  export: "Outputs & Publish",
  features: "Features & Motion",
  motion: "Features & Motion",
  draw: "Drawing & Overlays",
};

/** The group a board's node kind is listed in when Atlas has no words for it: the board's own category when it gives
 *  one, else its id part's (`DOMAIN_GROUPS`: `eidos:filter.x` → "Filters & Preprocess"), else that part as words. */
export function boardGroup(id: string, category?: unknown): string {
  if (typeof category === "string" && category.trim()) return category.trim();
  const rest = id.includes(":") ? id.slice(id.indexOf(":") + 1) : id;
  const first = rest.split(".")[0] || rest;
  return DOMAIN_GROUPS[first.toLowerCase()] ?? readableKind(first);
}

/** A board's description in pieces, its code marks (`low..=high`) apart: shown as code, never as backticks. */
export function codeSpans(text: string): { code: boolean; text: string }[] {
  return text
    .split("`")
    .map((piece, at) => ({ code: at % 2 === 1, text: piece }))
    .filter((piece) => piece.text.length > 0);
}

export type RunNode = {
  uid: string;
  catalogId: string;
  /** The node's name in this run (`run.nodes`), as the board's heatmap names its step; "" when it gives none. */
  label: string;
  name: string;
  kind: CatalogNode | null;
  x: number;
  y: number;
  inputs: CatalogPort[];
  outputs: CatalogPort[];
};
export type RunEdge = {
  id: string;
  fromNode: string;
  fromPort: number;
  toNode: string;
  toPort: number;
  type: SocketType;
  /** What the board's planner put on this wire (`conversion`, then `transfer`: its nodes' ids, `eidos_copy:*`), as
   *  it reports them; shown on the wire. */
  inserted?: string[];
};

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
      label: named,
      name: kind?.name || named || id,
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
    const inserted = [...(Array.isArray(e.conversion) ? e.conversion : []), ...(Array.isArray(e.transfer) ? e.transfer : [])].filter(
      (x: unknown): x is string => typeof x === "string" && x.length > 0,
    );
    edges.push({
      id: `${from.uid}.${e.from_port}>${to.uid}.${e.to_port}`,
      fromNode: from.uid,
      fromPort,
      toNode: to.uid,
      toPort,
      type: from.outputs[fromPort]!.type,
      ...(inserted.length > 0 ? { inserted } : {}),
    });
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
  // Down each column, a node starts below the one above it: a node is as tall as its longer port column (the Graph
  // view's 34 px header, rows of 24 px, a settings row) with room for the timing strip and a gap.
  const below = new Map<number, number>();
  for (const node of own.values()) {
    const d = at(node.uid, new Set());
    const y = below.get(d) ?? 72;
    node.x = 36 + d * 252;
    node.y = y;
    below.set(d, y + 158 + 24 * Math.max(node.inputs.length, node.outputs.length));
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

/** A node and the wires of the plan the page shows, as the Graph view holds them. */
type ShownNode = { uid: string; catalogId: string; name: string; params: CatalogParam[]; inputs: CatalogPort[]; outputs: CatalogPort[] };
type ShownEdge = { fromNode: string; fromPort: number; toNode: string; toPort: number };

/** A setting as a daedalus graph document's typed constant (`{type, value}`, HeliOS 2026-12-11: a bare value is
 *  refused), when the user changed it from the board's default; null when it is the default or its board type has
 *  no constant type here (it is then left to the node's own default, never guessed). */
function constOf(p: CatalogParam): { type: string; value: unknown } | null {
  const type = p.boardType ?? "";
  let value: unknown;
  let lit: string;
  if (type === "bool") {
    value = (p.choice ?? String(p.boardDefault)) === "true";
    lit = "bool";
  } else if (/^(u|i)\d+$/.test(type)) {
    value = Math.round(p.value);
    lit = "int";
  } else if (/^f\d+$/.test(type)) {
    value = p.value;
    lit = "float";
  } else if (type === "string" || type === "str" || p.options !== undefined) {
    value = p.options !== undefined ? p.choice : p.text;
    lit = "str";
  } else {
    return null;
  }
  return value === p.boardDefault ? null : { type: lit, value };
}

/** The document Apply sends: the board's own document for the pipeline (`board.pipeline.graph`), edited as the page
 *  shows the plan. Nodes are referred to by their index in `nodes[]`, so: the page's nodes from the board's plan are
 *  its document's (`run<index>`, of the same kind, else refused: the board's document is not the plan shown);
 *  a node the page dropped leaves the array and every edge is renumbered; a node the page added is appended (its kind
 *  as `id`, its name as `label`, the settings changed from the board's defaults as typed constants); the wires
 *  between the page's nodes are the page's, and every other wire of the document (the host bridge's, node 0, among
 *  them) is kept. `requires` is left out: the board fills it from the nodes (HeliOS 56baa5d8). */
export function editedDocument(
  boardDocument: unknown,
  page: { nodes: readonly ShownNode[]; edges: readonly ShownEdge[] },
): { document: Record<string, any>; indexOf: Map<string, number> } | { refused: string } {
  const doc = boardDocument && typeof boardDocument === "object" ? (JSON.parse(JSON.stringify(boardDocument)) as Record<string, any>) : null;
  const nodes: any[] | null = Array.isArray(doc?.graph?.nodes) ? doc!.graph.nodes : null;
  const edges: any[] = Array.isArray(doc?.graph?.edges) ? doc!.graph.edges : [];
  if (!doc || !nodes) return { refused: "The board gave no graph document for this pipeline." };
  const boardIndex = new Map<string, number>();
  for (const node of page.nodes) {
    const m = /^run(\d+)$/.exec(node.uid);
    if (!m) continue;
    const at = Number(m[1]);
    if (nodes[at]?.id !== node.catalogId) {
      return { refused: `The board's document for this pipeline does not hold "${node.name}" where its run does: Reset, then edit again.` };
    }
    boardIndex.set(node.uid, at);
  }
  const shown = new Set(boardIndex.values());
  // The document's own nodes (not the host bridge) the page no longer shows are dropped.
  const dropped = new Set(nodes.map((n, at) => (at > 0 && n?.kind !== "host_bridge" && !shown.has(at) ? at : -1)).filter((at) => at >= 0));
  const renumber = new Map<number, number>();
  const kept: any[] = [];
  nodes.forEach((n, at) => {
    if (dropped.has(at)) return;
    renumber.set(at, kept.length);
    kept.push(n);
  });
  const indexOf = new Map<string, number>();
  for (const [uid, at] of boardIndex) indexOf.set(uid, renumber.get(at)!);
  for (const node of page.nodes) {
    if (indexOf.has(node.uid)) continue;
    const consts = Object.fromEntries(node.params.flatMap((p) => {
      const c = constOf(p);
      return c ? [[p.key, c]] : [];
    }));
    indexOf.set(node.uid, kept.length);
    kept.push({ id: node.catalogId, label: node.name, ...(Object.keys(consts).length > 0 ? { consts } : {}) });
  }
  const shownAfter = new Set(indexOf.values());
  const wires: any[] = [];
  for (const e of edges) {
    const from = renumber.get(Number(e?.from?.node));
    const to = renumber.get(Number(e?.to?.node));
    if (from === undefined || to === undefined) continue;
    if (shownAfter.has(from) && shownAfter.has(to)) continue;
    wires.push({ ...e, from: { ...e.from, node: from }, to: { ...e.to, node: to } });
  }
  const byUid = new Map(page.nodes.map((n) => [n.uid, n]));
  for (const e of page.edges) {
    const from = byUid.get(e.fromNode);
    const to = byUid.get(e.toNode);
    const fromPort = from?.outputs[e.fromPort]?.name;
    const toPort = to?.inputs[e.toPort]?.name;
    if (!from || !to || !fromPort || !toPort) continue;
    wires.push({ from: { node: indexOf.get(e.fromNode), port: fromPort }, to: { node: indexOf.get(e.toNode), port: toPort }, policy: { kind: "latest_only" } });
  }
  delete doc.requires;
  doc.metadata = { ...(doc.metadata && typeof doc.metadata === "object" ? doc.metadata : {}), editor: { edited: true } };
  doc.graph = { ...doc.graph, nodes: kept, edges: wires };
  // `indexOf`: each page node's index in the document sent, which is its index in the run's plan (`run<index>`).
  return { document: doc, indexOf };
}

/** Each node's settings as a stored document holds them (`board.pipeline.graph`'s `document`), by the uid its run's
 *  plan gives it (`run<index>`): its typed constants' values. */
export function documentValues(document: unknown): Map<string, Record<string, unknown>> {
  const nodes: any[] = Array.isArray((document as any)?.graph?.nodes) ? (document as any).graph.nodes : [];
  const out = new Map<string, Record<string, unknown>>();
  nodes.forEach((n, at) => {
    const consts = n?.consts && typeof n.consts === "object" ? (n.consts as Record<string, any>) : null;
    if (!consts) return;
    const values = Object.fromEntries(
      Object.entries(consts).flatMap(([key, c]) => (c && typeof c === "object" && "value" in c ? [[key, c.value]] : [])),
    );
    if (Object.keys(values).length > 0) out.set(`run${at}`, values);
  });
  return out;
}

/** Where a node the board added (one the page never placed) stands: beside the placed nodes it is wired to, a column
 *  after those that feed it (or before those it feeds), below them; null when it is wired to none of them. */
export function besideNeighbours(
  uid: string,
  placed: ReadonlyMap<string, { x: number; y: number }>,
  edges: readonly { fromNode: string; toNode: string }[],
): { x: number; y: number } | null {
  const feeds = edges.filter((e) => e.toNode === uid).map((e) => placed.get(e.fromNode)).filter((p) => p !== undefined);
  const fed = edges.filter((e) => e.fromNode === uid).map((e) => placed.get(e.toNode)).filter((p) => p !== undefined);
  const near = feeds.length > 0 ? feeds : fed;
  if (near.length === 0) return null;
  const x = (feeds.length > 0 ? Math.max(...feeds.map((p) => p.x)) + 252 : Math.min(...fed.map((p) => p.x)) - 252);
  const y = Math.max(...near.map((p) => p.y)) + 40;
  return { x: Math.max(12, x), y };
}

/** Whether a run's plan (`run.plan_explain`) is the document sent: each of its nodes at its index, of its kind. The
 *  planner may add nodes after them (conversions, copies): those do not make it another plan. */
export function runIsDocument(run: unknown, document: Record<string, any>): boolean {
  const plan: any[] = Array.isArray((run as any)?.plan_explain?.nodes) ? (run as any).plan_explain.nodes : [];
  const nodes: any[] = Array.isArray(document?.graph?.nodes) ? document.graph.nodes : [];
  if (nodes.length === 0) return false;
  const kindAt = new Map(plan.map((p) => [Number(p?.node), String(p?.id ?? "")]));
  return nodes.every((n, at) => kindAt.get(at) === (n?.kind === "host_bridge" ? "host" : n?.id));
}
