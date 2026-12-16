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
import {
  EIDOS_CATALOG,
  PARAM_FALLBACK_OPTIONS,
  type CatalogNode,
  type CatalogParam,
  type CatalogPort,
  type SocketType,
} from "./eidosCatalog";
import type { GraphFrame, GraphReroute } from "./graphTools";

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
  "localization-live": ["layout", "tag_size_m"],
  "mapping-3d-live": ["family", "tracked", "pyramid_level", "tag_size_m", "layout", "upstream_pipeline"],
  "depth-live": ["depth_mode", "socket", "left_socket", "right_socket", "swap_eyes", "stereo_algorithm", "upstream_pipeline"],
  "mono-depth-live": ["upstream_pipeline"],
  "stereo-depth-live": ["swap_eyes", "stereo_algorithm", "left_socket", "right_socket", "upstream_pipeline"],
  "stereo-mapping-3d-live": ["swap_eyes", "stereo_algorithm", "left_socket", "right_socket", "upstream_pipeline"],
  "ml-live": ["task", "model_path", "labels_path", "confidence", "top_k", "accelerator"],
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
  stereo_algorithm: ["sgbm", "bm"],
  algorithm: ["sgbm", "bm"],
  lens_model: ["pinhole", "fisheye", "equidistant"],
  colormap: ["turbo", "inferno", "magma", "grayscale"],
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

// Daedalus represents both fixed-width and pointer-sized integers as `int` in graph documents.
const INTEGER_TYPE = /^[ui](?:\d+|size)$/;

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
      const whole = INTEGER_TYPE.test(type);
      const liveChoicesRaw = Array.isArray(f.options)
        ? f.options
        : Array.isArray(f.choices)
          ? f.choices
          : Array.isArray(f.enum)
            ? f.enum
            : Array.isArray(f.variants)
              ? f.variants
              : null;
      const liveChoices = liveChoicesRaw
        ? liveChoicesRaw.map((v) => String(v).trim()).filter(Boolean)
        : null;
      const choices =
        liveChoices && liveChoices.length > 0
          ? liveChoices
          : type === "eidos:aruco_dictionary"
            ? BOARD_FAMILIES
            : type === "bool"
              ? ["true", "false"]
              : SETTING_CHOICES[key] ?? PARAM_FALLBACK_OPTIONS[key.toLowerCase()];
      if (choices) {
        const choice = String(given ?? choices[0]);
        const options = choices.includes(choice) ? [...choices] : [choice, ...choices];
        out.push({ key, label, value: Math.max(0, options.indexOf(choice)), min: 0, max: options.length - 1, step: 1, options, choice, boardType: type, boardDefault: given });
      } else if (typeof given === "number" && (whole || /^f\d+$/.test(type))) {
        // A slider runs over exactly the range the board declares: the port's `min` and `max` (HeliOS 9cbe8105),
        // else a run setting's checked range (`SETTING_RANGES`), and only where it can set the value
        // (`sliderCanSet`). Otherwise a number box, kept within what is declared and showing it (a range made up from
        // the default, 0 to 4 times it, put a setting's real values out of reach: Contrast Stretch's High, 0 to 255,
        // on a 0 to 940 slider; a declared validity bound, Tag size 0 to 1000, left its slider unable to set it).
        // `step` is the control's step, not a limit; `odd` keeps the value odd.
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
      inputs: ensureCalibrationExtrinsicsPorts(id, (kind?.inputs ?? []).map((p) => ({ ...p }))),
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
  for (const key of [
    "family",
    "tracked",
    "pyramid_level",
    "tag_size_m",
    "layout",
    "swap_eyes",
    "stereo_algorithm",
    "left_socket",
    "right_socket",
    "upstream_pipeline",
    "model_path",
    "labels_path",
    "confidence",
    "top_k",
    "accelerator",
  ]) {
    const v = d[key];
    if (v !== undefined && v !== null && v !== "") out[key] = typeof v === "boolean" ? String(v) : v;
  }
  return out;
}

/** What `board.pipeline.patch` is sent for a setting changed to `value`, held to the board's range; null for a
 *  setting the patch does not take. */
export function patchArg(key: string, value: number | string): [string, unknown] | null {
  if (key === "tracked" || key === "swap_eyes") return [key, String(value) === "true"];
  if (
    key === "family" ||
    key === "layout" ||
    key === "accelerator" ||
    key === "stereo_algorithm" ||
    key === "left_socket" ||
    key === "right_socket" ||
    key === "upstream_pipeline" ||
    key === "model_path" ||
    key === "labels_path"
  ) {
    const text = String(value).trim();
    return key === "upstream_pipeline" ? [key, text] : text ? [key, text] : null;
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
  } else if (INTEGER_TYPE.test(type) && p.text === undefined) {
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
  page: {
    nodes: readonly (ShownNode & { x?: number; y?: number; groupDef?: NodeGroupDef })[];
    edges: readonly ShownEdge[];
    exposedParams?: Record<string, string[]>;
    frames?: readonly GraphFrame[];
    reroutes?: Readonly<Record<string, readonly GraphReroute[]>>;
  },
): { document: Record<string, any>; indexOf: Map<string, number> } | { refused: string } {
  const flattened = flattenNodeGroups(page.nodes, page.edges);
  const flatPage = { nodes: flattened.nodes, edges: flattened.edges };
  const doc = boardDocument && typeof boardDocument === "object" ? (JSON.parse(JSON.stringify(boardDocument)) as Record<string, any>) : null;
  const nodes: any[] | null = Array.isArray(doc?.graph?.nodes) ? doc!.graph.nodes : null;
  const edges: any[] = Array.isArray(doc?.graph?.edges) ? doc!.graph.edges : [];
  if (!doc || !nodes) return { refused: "The board gave no graph document for this pipeline." };
  const boardIndex = new Map<string, number>();
  for (const node of flatPage.nodes) {
    const m = /^run(\d+)$/.exec(node.uid);
    if (!m) continue;
    const at = Number(m[1]);
    if (nodes[at]?.id !== node.catalogId) {
      return { refused: `The board's document for this pipeline does not hold "${node.name}" where its run does: Reset, then edit again.` };
    }
    boardIndex.set(node.uid, at);
  }
  const shown = new Set(boardIndex.values());
  // The document's own nodes (excluding any legacy host bridge) the page no longer shows are dropped — works cleanly with zero host node.
  const dropped = new Set(
    nodes.map((n, at) => (n?.kind !== "host_bridge" && n?.id !== "host" && !shown.has(at) ? at : -1)).filter((at) => at >= 0),
  );
  const renumber = new Map<number, number>();
  const kept: any[] = [];
  nodes.forEach((n, at) => {
    if (dropped.has(at)) return;
    renumber.set(at, kept.length);
    kept.push(n);
  });
  const indexOf = new Map<string, number>();
  for (const [uid, at] of boardIndex) indexOf.set(uid, renumber.get(at)!);
  for (const node of flatPage.nodes) {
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
  const byUid = new Map(flatPage.nodes.map((n) => [n.uid, n]));
  for (const e of flatPage.edges) {
    const from = byUid.get(e.fromNode);
    const to = byUid.get(e.toNode);
    const fromPort = from?.outputs[e.fromPort]?.name;
    const toPort = to?.inputs[e.toPort]?.name;
    if (!from || !to || !fromPort || !toPort) continue;
    wires.push({ from: { node: indexOf.get(e.fromNode), port: fromPort }, to: { node: indexOf.get(e.toNode), port: toPort }, policy: { kind: "latest_only" } });
  }
  delete doc.requires;
  // Daedalus `GraphDoc` uses `#[serde(deny_unknown_fields)]`: never write top-level `doc.groups`!
  delete doc.groups;
  const prevMeta = doc.metadata && typeof doc.metadata === "object" ? doc.metadata : {};
  const nextMeta: Record<string, unknown> = { ...prevMeta, editor: { edited: true } };
  if (page.exposedParams && Object.keys(page.exposedParams).length > 0) {
    nextMeta.exposed_params = page.exposedParams;
  }
  if (page.frames && page.frames.length > 0) {
    nextMeta.frames = page.frames.map((f) => ({
      id: f.id,
      title: f.title,
      color: f.color,
      x: Math.round(f.x),
      y: Math.round(f.y),
      w: Math.round(f.w),
      h: Math.round(f.h),
    }));
  } else {
    delete nextMeta.frames;
  }
  if (page.reroutes && Object.keys(page.reroutes).length > 0) {
    const cleanReroutes: Record<string, GraphReroute[]> = {};
    for (const [edgeId, dots] of Object.entries(page.reroutes)) {
      if (Array.isArray(dots) && dots.length > 0) {
        cleanReroutes[edgeId] = dots.map((d) => ({ id: d.id, x: Math.round(d.x), y: Math.round(d.y) }));
      }
    }
    if (Object.keys(cleanReroutes).length > 0) nextMeta.reroutes = cleanReroutes;
    else delete nextMeta.reroutes;
  } else {
    delete nextMeta.reroutes;
  }
  if (flattened.groupEntries.length > 0) {
    const nodeGroupsMeta: Record<string, NodeGroupMeta> = {};
    for (const ge of flattened.groupEntries) {
      const memberIndices = ge.memberUids
        .map((u) => indexOf.get(u))
        .filter((i): i is number => i !== undefined);
      const innerPos: Record<string, { x: number; y: number }> = {};
      ge.def.nodes.forEach((inner, idx) => {
        const mIdx = memberIndices[idx];
        if (mIdx !== undefined) innerPos[`run${mIdx}`] = { x: inner.x, y: inner.y };
      });
      nodeGroupsMeta[ge.id] = {
        id: ge.id,
        name: ge.def.name,
        ...(ge.def.desc ? { desc: ge.def.desc } : {}),
        memberIndices,
        ...(ge.x !== undefined ? { x: ge.x } : {}),
        ...(ge.y !== undefined ? { y: ge.y } : {}),
        innerPos,
        ...(ge.def.inputPos ? { inputPos: ge.def.inputPos } : {}),
        ...(ge.def.outputPos ? { outputPos: ge.def.outputPos } : {}),
      };
    }
    nextMeta.node_groups = nodeGroupsMeta;
  } else {
    delete nextMeta.node_groups;
  }
  doc.metadata = nextMeta;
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
      Object.entries(consts).flatMap(([key, c]) => {
        if (c && typeof c === "object" && "value" in c) return [[key, c.value]];
        if (typeof c === "string" || typeof c === "number" || typeof c === "boolean") return [[key, c]];
        return [];
      }),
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

/** Nodes whose calibration & extrinsics sockets must always be explicitly visible on the canvas and inspector. */
const CALIBRATION_EXTRINSICS_NODES = new Set([
  "eidos:dense.map",
  "eidos:mapping.live_map",
  "eidos:depth.stereo",
  "eidos:depth.stereo_sgbm",
  "eidos:depth.mono_keyframe",
  "eidos:detectors.apriltag_pose",
]);

export function ensureCalibrationExtrinsicsPorts(catalogId: string, inputs: CatalogPort[]): CatalogPort[] {
  if (!CALIBRATION_EXTRINSICS_NODES.has(catalogId)) return inputs;
  const out = inputs.map((p) => ({ ...p }));
  if (!out.some((p) => p.name === "calibration")) out.push({ name: "calibration", type: "Scalar" });
  if (!out.some((p) => p.name === "extrinsics")) out.push({ name: "extrinsics", type: "Pose" });
  return out;
}

export const GROUP_INPUT_UID = "__group_input__";
export const GROUP_OUTPUT_UID = "__group_output__";
export const GROUP_INPUT_CATALOG_ID = "atlas:group_input";
export const GROUP_OUTPUT_CATALOG_ID = "atlas:group_output";

export type GroupBoundaryPort = {
  name: string;
  type: SocketType;
  /** True when the user explicitly pinned a concrete SocketType in the inspector (disables auto-reversion to `Any`). */
  pinnedType?: boolean;
  /** Optional primary inner target/source (legacy single-target fallback when explicit boundary edges are absent). */
  innerNodeUid?: string;
  innerPortName?: string;
};

export type NodeGroupInnerNode = {
  uid: string;
  catalogId: string;
  name: string;
  x: number;
  y: number;
  params: CatalogParam[];
  inputs: CatalogPort[];
  outputs: CatalogPort[];
  exposedParams?: string[];
  bypassed?: boolean;
};

export type NodeGroupInnerEdge = {
  id: string;
  /** Either an inner node uid or `GROUP_INPUT_UID` (`__group_input__`) for group boundary inputs (supports 1-to-many fan-out). */
  fromNode: string;
  fromPortName: string;
  /** Either an inner node uid or `GROUP_OUTPUT_UID` (`__group_output__`) for group boundary outputs. */
  toNode: string;
  toPortName: string;
  type: SocketType;
};

export type NodeGroupDef = {
  id: string;
  name: string;
  desc?: string;
  nodes: NodeGroupInnerNode[];
  edges: NodeGroupInnerEdge[];
  inputs: GroupBoundaryPort[];
  outputs: GroupBoundaryPort[];
  inputPos?: { x: number; y: number };
  outputPos?: { x: number; y: number };
  savedAtMs?: number;
};

/** Stored inside `doc.metadata.node_groups` (both HeliOS presets & user-deployed groups). */
export type NodeGroupMeta = {
  id: string;
  name: string;
  desc?: string;
  /** Exact indices in `doc.graph.nodes` (`run{idx}`) belonging to this collapsed group. */
  memberIndices?: number[];
  x?: number;
  y?: number;
  innerPos?: Record<string, { x: number; y: number }>;
  inputPos?: { x: number; y: number };
  outputPos?: { x: number; y: number };
  // Optional legacy shape
  nodes?: NodeGroupInnerNode[];
  edges?: NodeGroupInnerEdge[];
  inputs?: GroupBoundaryPort[];
  outputs?: GroupBoundaryPort[];
};

export const NODE_GROUP_CATALOG_ID = "atlas:node_group";
const CUSTOM_GROUPS_KEY = "atlas.custom_node_groups.v1";

export function loadCustomGroups(): NodeGroupDef[] {
  try {
    const raw = localStorage.getItem(CUSTOM_GROUPS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as NodeGroupDef[]) : [];
  } catch {
    return [];
  }
}

export function saveCustomGroup(group: NodeGroupDef): NodeGroupDef[] {
  const existing = loadCustomGroups().filter((g) => g.id !== group.id && g.name !== group.name);
  const next = [{ ...group, savedAtMs: Date.now() }, ...existing].slice(0, 40);
  try {
    localStorage.setItem(CUSTOM_GROUPS_KEY, JSON.stringify(next));
  } catch {
    // Ignore storage quota errors.
  }
  return next;
}

export function deleteCustomGroup(id: string): NodeGroupDef[] {
  const next = loadCustomGroups().filter((g) => g.id !== id);
  try {
    localStorage.setItem(CUSTOM_GROUPS_KEY, JSON.stringify(next));
  } catch {
    // Ignore
  }
  return next;
}

/** Extracts `metadata.node_groups` from a stored board graph document (`board.pipeline.graph`). */
export function documentNodeGroups(document: unknown): Record<string, NodeGroupMeta> {
  const doc = document && typeof document === "object" ? (document as Record<string, any>) : null;
  const meta = (doc?.metadata && typeof doc.metadata === "object" ? doc.metadata : doc?.meta && typeof doc.meta === "object" ? doc.meta : {}) as Record<string, any>;
  return meta.node_groups && typeof meta.node_groups === "object"
    ? (meta.node_groups as Record<string, NodeGroupMeta>)
    : {};
}

/** Extracts `metadata.frames` (labeled comment regions) from a stored board graph document. */
export function documentFrames(document: unknown): GraphFrame[] {
  const doc = document && typeof document === "object" ? (document as Record<string, any>) : null;
  const meta = (doc?.metadata && typeof doc.metadata === "object" ? doc.metadata : doc?.meta && typeof doc.meta === "object" ? doc.meta : {}) as Record<string, any>;
  if (!Array.isArray(meta.frames)) return [];
  return meta.frames
    .filter((f: any) => f && typeof f === "object" && typeof f.id === "string")
    .map((f: any) => ({
      id: String(f.id),
      title: String(f.title ?? "Frame"),
      color: String(f.color ?? "#64748b"),
      x: Number(f.x) || 0,
      y: Number(f.y) || 0,
      w: Math.max(160, Number(f.w) || 360),
      h: Math.max(120, Number(f.h) || 240),
    }));
}

/** Extracts `metadata.reroutes` (wire junction dots) from a stored board graph document. */
export function documentReroutes(document: unknown): Record<string, GraphReroute[]> {
  const doc = document && typeof document === "object" ? (document as Record<string, any>) : null;
  const meta = (doc?.metadata && typeof doc.metadata === "object" ? doc.metadata : doc?.meta && typeof doc.meta === "object" ? doc.meta : {}) as Record<string, any>;
  if (!meta.reroutes || typeof meta.reroutes !== "object") return {};
  const out: Record<string, GraphReroute[]> = {};
  for (const [k, v] of Object.entries(meta.reroutes as Record<string, unknown>)) {
    if (!Array.isArray(v)) continue;
    const dots = v
      .filter((d: any) => d && typeof d === "object" && Number.isFinite(Number(d.x)) && Number.isFinite(Number(d.y)))
      .map((d: any, idx: number) => ({ id: String(d.id ?? `rr-${idx}`), x: Number(d.x), y: Number(d.y) }));
    if (dots.length > 0) out[k] = dots;
  }
  return out;
}

/**
 * Converts a stored Daedalus graph document (`board.pipeline.graph`'s `document`) directly into canvas
 * nodes & edges — works for BOTH stopped and running pipelines without needing a live `heatmap.run`!
 */
export function documentGraph(
  document: unknown,
  catalog: ReadonlyMap<string, CatalogNode>,
  portType: (name: string) => SocketType,
): {
  nodes: RunNode[];
  edges: RunEdge[];
  exposedParams: Record<string, string[]>;
  nodeGroups: Record<string, NodeGroupMeta>;
  frames: GraphFrame[];
  reroutes: Record<string, GraphReroute[]>;
} | null {
  if (!document || typeof document !== "object") return null;
  const doc = document as Record<string, any>;
  const docNodes: any[] = Array.isArray(doc?.graph?.nodes) ? doc.graph.nodes : [];
  const docEdges: any[] = Array.isArray(doc?.graph?.edges) ? doc.graph.edges : [];
  if (docNodes.length === 0) return null;

  const own = new Map<number, RunNode>();
  for (let idx = 0; idx < docNodes.length; idx++) {
    const dn = docNodes[idx];
    const id = typeof dn?.id === "string" ? dn.id.trim() : "";
    if (!id || dn?.kind === "host_bridge" || id === "host" || id.startsWith("eidos_copy:")) continue;
    const kind = catalog.get(id) ?? null;
    const label = typeof dn?.label === "string" && dn.label.trim() ? dn.label.trim() : "";
    const baseInputs = ensureCalibrationExtrinsicsPorts(
      id,
      (kind?.inputs ?? []).map((p) => ({ ...p })),
    );
    const baseOutputs = (kind?.outputs ?? []).map((p) => ({ ...p }));
    own.set(idx, {
      uid: `run${idx}`,
      catalogId: id,
      label,
      name: kind?.name || label || readableKind(id),
      kind,
      x: 0,
      y: 0,
      inputs: baseInputs,
      outputs: baseOutputs,
    });
  }
  if (own.size === 0) return null;

  const port = (ports: CatalogPort[], name: string) => {
    let at = ports.findIndex((p) => p.name === name);
    if (at < 0) {
      ports.push({ name, type: portType(name) });
      at = ports.length - 1;
    }
    return at;
  };

  const edges: RunEdge[] = [];
  for (const e of docEdges) {
    const fromIdx = Number(e?.from?.node ?? e?.from_node);
    const toIdx = Number(e?.to?.node ?? e?.to_node);
    const fromPortName = String(e?.from?.port ?? e?.from_port ?? "");
    const toPortName = String(e?.to?.port ?? e?.to_port ?? "");
    const from = own.get(fromIdx);
    const to = own.get(toIdx);
    if (!from || !to || !fromPortName || !toPortName) continue;
    const fromPort = port(from.outputs, fromPortName);
    const toPort = port(to.inputs, toPortName);
    edges.push({
      id: `${from.uid}.${fromPortName}>${to.uid}.${toPortName}`,
      fromNode: from.uid,
      fromPort,
      toNode: to.uid,
      toPort,
      type: from.outputs[fromPort]!.type,
    });
  }

  // Topological left-to-right column layout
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
  const below = new Map<number, number>();
  for (const node of own.values()) {
    const d = at(node.uid, new Set());
    const y = below.get(d) ?? 72;
    node.x = 36 + d * 252;
    node.y = y;
    below.set(d, y + 158 + 24 * Math.max(node.inputs.length, node.outputs.length));
  }

  const meta = (doc.metadata && typeof doc.metadata === "object" ? doc.metadata : doc.meta && typeof doc.meta === "object" ? doc.meta : {}) as Record<string, any>;
  const exposedParams: Record<string, string[]> =
    meta.exposed_params && typeof meta.exposed_params === "object" ? (meta.exposed_params as Record<string, string[]>) : {};
  const nodeGroups = documentNodeGroups(doc);
  const frames = documentFrames(doc);
  const reroutes = documentReroutes(doc);

  return { nodes: [...own.values()], edges, exposedParams, nodeGroups, frames, reroutes };
}

function catalogInnerNode(
  uid: string,
  catalogId: string,
  x: number,
  y: number,
  fallbackName?: string,
): NodeGroupInnerNode {
  const def = EIDOS_CATALOG.find((c) => c.id === catalogId);
  return {
    uid,
    catalogId,
    name: def?.name ?? fallbackName ?? readableKind(catalogId),
    x,
    y,
    params: (def?.params ?? []).map((p) => ({ ...p, ...(p.options ? { options: [...p.options] } : {}) })),
    inputs: ensureCalibrationExtrinsicsPorts(catalogId, (def?.inputs ?? []).map((p) => ({ ...p }))),
    outputs: (def?.outputs ?? []).map((p) => ({ ...p })),
  };
}

/** Built-in reusable Eidos Node Groups shown in the Nodes palette (double-click to inspect & rewire atomic stages!). */
export const BUILTIN_NODE_GROUPS: readonly NodeGroupDef[] = [
  {
    id: "grp_apriltag",
    name: "AprilTag Detector",
    desc: "Atomic Eidos AprilTag pipeline: adaptive runs, quad extraction, decode, validate, subpixel refine, and PnP pose.",
    inputPos: { x: 40, y: 120 },
    outputPos: { x: 1620, y: 120 },
    inputs: [
      { name: "frame", type: "Frame", innerNodeUid: "at1", innerPortName: "frame" },
      { name: "calibration", type: "Scalar", innerNodeUid: "at6", innerPortName: "calibration" },
    ],
    outputs: [
      { name: "detections", type: "Detections", innerNodeUid: "at4", innerPortName: "detections" },
      { name: "refined_corners", type: "Detections", innerNodeUid: "at5", innerPortName: "refined_corners" },
      { name: "poses", type: "Pose", innerNodeUid: "at6", innerPortName: "poses" },
    ],
    nodes: [
      catalogInnerNode("at1", "eidos:aruco.mask_prep_runs", 290, 60),
      catalogInnerNode("at2", "eidos:aruco.quads_from_runs", 540, 60),
      catalogInnerNode("at3", "eidos:aruco.decode", 790, 60),
      catalogInnerNode("at4", "eidos:aruco.validate", 1040, 60),
      catalogInnerNode("at5", "eidos:aruco.refine", 1290, 60),
      catalogInnerNode("at6", "eidos:aruco.pose", 1290, 270),
    ],
    edges: [
      // 1-to-many fan-out of `frame` from Group Input to mask_prep_runs, decode, validate, refine!
      { id: "at_in_f1", fromNode: GROUP_INPUT_UID, fromPortName: "frame", toNode: "at1", toPortName: "frame", type: "Frame" },
      { id: "at_in_f3", fromNode: GROUP_INPUT_UID, fromPortName: "frame", toNode: "at3", toPortName: "frame", type: "Frame" },
      { id: "at_in_f4", fromNode: GROUP_INPUT_UID, fromPortName: "frame", toNode: "at4", toPortName: "frame", type: "Frame" },
      { id: "at_in_f5", fromNode: GROUP_INPUT_UID, fromPortName: "frame", toNode: "at5", toPortName: "frame", type: "Frame" },
      { id: "at_in_cal", fromNode: GROUP_INPUT_UID, fromPortName: "calibration", toNode: "at6", toPortName: "calibration", type: "Scalar" },
      // Atomic processing chain
      { id: "at_e12", fromNode: "at1", fromPortName: "runs", toNode: "at2", toPortName: "runs", type: "Mask" },
      { id: "at_e23", fromNode: "at2", fromPortName: "quads", toNode: "at3", toPortName: "quads", type: "Detections" },
      { id: "at_e34", fromNode: "at3", fromPortName: "candidates", toNode: "at4", toPortName: "candidates", type: "Detections" },
      { id: "at_e45", fromNode: "at4", fromPortName: "detections", toNode: "at5", toPortName: "detections", type: "Detections" },
      { id: "at_e56", fromNode: "at5", fromPortName: "refined_corners", toNode: "at6", toPortName: "refined_corners", type: "Detections" },
      // Boundary outputs
      { id: "at_out_det", fromNode: "at4", fromPortName: "detections", toNode: GROUP_OUTPUT_UID, toPortName: "detections", type: "Detections" },
      { id: "at_out_ref", fromNode: "at5", fromPortName: "refined_corners", toNode: GROUP_OUTPUT_UID, toPortName: "refined_corners", type: "Detections" },
      { id: "at_out_pose", fromNode: "at6", fromPortName: "poses", toNode: GROUP_OUTPUT_UID, toPortName: "poses", type: "Pose" },
    ],
  },
  {
    id: "builtin_field_localization",
    name: "Field Localization",
    desc: "Multi-tag field pose solver fused with board IMU orientation & gyro telemetry.",
    inputPos: { x: 40, y: 110 },
    outputPos: { x: 860, y: 110 },
    inputs: [
      { name: "detections", type: "Detections", innerNodeUid: "fl1", innerPortName: "detections" },
      { name: "refined_corners", type: "Detections", innerNodeUid: "fl1", innerPortName: "refined_corners" },
      { name: "calibration", type: "Scalar", innerNodeUid: "fl1", innerPortName: "calibration" },
      { name: "extrinsics", type: "Pose", innerNodeUid: "fl1", innerPortName: "extrinsics" },
    ],
    outputs: [
      { name: "fused_pose", type: "Pose", innerNodeUid: "fl3", innerPortName: "fused_pose" },
      { name: "status", type: "Scalar", innerNodeUid: "fl3", innerPortName: "status" },
    ],
    nodes: [
      catalogInnerNode("fl1", "eidos:aruco.multi_tag_pose", 300, 60),
      catalogInnerNode("fl2", "lemnos.imu", 300, 270, "Board IMU"),
      catalogInnerNode("fl3", "eidos:localization.imu_fuse", 580, 120),
    ],
    edges: [
      { id: "fl_in_det", fromNode: GROUP_INPUT_UID, fromPortName: "detections", toNode: "fl1", toPortName: "detections", type: "Detections" },
      { id: "fl_in_ref", fromNode: GROUP_INPUT_UID, fromPortName: "refined_corners", toNode: "fl1", toPortName: "refined_corners", type: "Detections" },
      { id: "fl_in_cal", fromNode: GROUP_INPUT_UID, fromPortName: "calibration", toNode: "fl1", toPortName: "calibration", type: "Scalar" },
      { id: "fl_in_ext", fromNode: GROUP_INPUT_UID, fromPortName: "extrinsics", toNode: "fl1", toPortName: "extrinsics", type: "Pose" },
      { id: "fl_e13", fromNode: "fl1", fromPortName: "pose", toNode: "fl3", toPortName: "pose", type: "Pose" },
      { id: "fl_e23", fromNode: "fl2", fromPortName: "imu", toNode: "fl3", toPortName: "imu", type: "Scalar" },
      { id: "fl_out_pose", fromNode: "fl3", fromPortName: "fused_pose", toNode: GROUP_OUTPUT_UID, toPortName: "fused_pose", type: "Pose" },
      { id: "fl_out_stat", fromNode: "fl3", fromPortName: "status", toNode: GROUP_OUTPUT_UID, toPortName: "status", type: "Scalar" },
    ],
  },
  {
    id: "grp_features",
    name: "Feature Tracker",
    desc: "Atomic Eidos keypoint pipeline: image pyramid, FAST/ORB feature detection, and descriptor matching.",
    inputPos: { x: 40, y: 110 },
    outputPos: { x: 1080, y: 110 },
    inputs: [{ name: "frame", type: "Frame", innerNodeUid: "ft1", innerPortName: "frame" }],
    outputs: [
      { name: "features", type: "Detections", innerNodeUid: "ft2", innerPortName: "features" },
      { name: "tracks", type: "Detections", innerNodeUid: "ft3", innerPortName: "tracks" },
    ],
    nodes: [
      catalogInnerNode("ft1", "eidos:pyramid.build", 290, 80),
      catalogInnerNode("ft2", "eidos:features.detect", 550, 80),
      catalogInnerNode("ft3", "eidos:features.match", 810, 80),
    ],
    edges: [
      { id: "ft_in_f", fromNode: GROUP_INPUT_UID, fromPortName: "frame", toNode: "ft1", toPortName: "frame", type: "Frame" },
      { id: "ft_e12", fromNode: "ft1", fromPortName: "pyramid", toNode: "ft2", toPortName: "frame", type: "Frame" },
      { id: "ft_e13", fromNode: "ft1", fromPortName: "pyramid", toNode: "ft3", toPortName: "frame", type: "Frame" },
      { id: "ft_e23", fromNode: "ft2", fromPortName: "features", toNode: "ft3", toPortName: "features", type: "Detections" },
      { id: "ft_out_f", fromNode: "ft2", fromPortName: "features", toNode: GROUP_OUTPUT_UID, toPortName: "features", type: "Detections" },
      { id: "ft_out_t", fromNode: "ft3", fromPortName: "tracks", toNode: GROUP_OUTPUT_UID, toPortName: "tracks", type: "Detections" },
    ],
  },
  {
    id: "grp_mapping",
    name: "3D Mapping",
    desc: "Atomic visual-inertial SLAM pipeline: pyramid, features, visual odometry, IMU fusion, and bundle adjust.",
    inputPos: { x: 40, y: 120 },
    outputPos: { x: 1580, y: 120 },
    inputs: [
      { name: "frame", type: "Frame", innerNodeUid: "vm1", innerPortName: "frame" },
      { name: "detections", type: "Detections", innerNodeUid: "vm3", innerPortName: "detections" },
      { name: "calibration", type: "Scalar", innerNodeUid: "vm3", innerPortName: "calibration" },
      { name: "imu", type: "Scalar", innerNodeUid: "vm4", innerPortName: "imu" },
    ],
    outputs: [
      { name: "pose", type: "Pose", innerNodeUid: "vm5", innerPortName: "pose" },
      { name: "map", type: "Mesh", innerNodeUid: "vm5", innerPortName: "map" },
    ],
    nodes: [
      catalogInnerNode("vm1", "eidos:pyramid.build", 290, 70),
      catalogInnerNode("vm2", "eidos:features.detect", 540, 70),
      catalogInnerNode("vm3", "eidos:mapping.vo_track", 790, 70),
      catalogInnerNode("vm4", "eidos:localization.imu_fuse", 1040, 200),
      catalogInnerNode("vm5", "eidos:mapping.bundle_adjust", 1290, 100),
    ],
    edges: [
      { id: "vm_in_f", fromNode: GROUP_INPUT_UID, fromPortName: "frame", toNode: "vm1", toPortName: "frame", type: "Frame" },
      { id: "vm_in_det", fromNode: GROUP_INPUT_UID, fromPortName: "detections", toNode: "vm3", toPortName: "detections", type: "Detections" },
      { id: "vm_in_cal", fromNode: GROUP_INPUT_UID, fromPortName: "calibration", toNode: "vm3", toPortName: "calibration", type: "Scalar" },
      { id: "vm_in_imu", fromNode: GROUP_INPUT_UID, fromPortName: "imu", toNode: "vm4", toPortName: "imu", type: "Scalar" },
      { id: "vm_in_imu5", fromNode: GROUP_INPUT_UID, fromPortName: "imu", toNode: "vm5", toPortName: "imu", type: "Scalar" },
      { id: "vm_e12", fromNode: "vm1", fromPortName: "pyramid", toNode: "vm2", toPortName: "frame", type: "Frame" },
      { id: "vm_e23", fromNode: "vm2", fromPortName: "features", toNode: "vm3", toPortName: "tracks", type: "Detections" },
      { id: "vm_e34", fromNode: "vm3", fromPortName: "pose", toNode: "vm4", toPortName: "pose", type: "Pose" },
      { id: "vm_e45", fromNode: "vm4", fromPortName: "fused_pose", toNode: "vm5", toPortName: "pose", type: "Pose" },
      { id: "vm_e35", fromNode: "vm3", fromPortName: "keyframes", toNode: "vm5", toPortName: "keyframes", type: "Mesh" },
      { id: "vm_out_p", fromNode: "vm5", fromPortName: "pose", toNode: GROUP_OUTPUT_UID, toPortName: "pose", type: "Pose" },
      { id: "vm_out_m", fromNode: "vm5", fromPortName: "map", toNode: GROUP_OUTPUT_UID, toPortName: "map", type: "Mesh" },
    ],
  },
  {
    id: "grp_depth",
    name: "Unified Depth",
    desc: "Atomic multi-camera depth pipeline: stereo/mono disparity estimation and multi-camera fusion.",
    inputPos: { x: 40, y: 110 },
    outputPos: { x: 860, y: 110 },
    inputs: [
      { name: "cam_0", type: "Frame", innerNodeUid: "sd1", innerPortName: "cam_0" },
      { name: "cam_1", type: "Frame", innerNodeUid: "sd1", innerPortName: "cam_1" },
      { name: "calibration", type: "Scalar", innerNodeUid: "sd1", innerPortName: "calibration" },
      { name: "extrinsics", type: "Pose", innerNodeUid: "sd1", innerPortName: "extrinsics" },
    ],
    outputs: [
      { name: "depth", type: "Frame", innerNodeUid: "sd2", innerPortName: "depth" },
      { name: "cloud", type: "Mesh", innerNodeUid: "sd2", innerPortName: "cloud" },
    ],
    nodes: [
      catalogInnerNode("sd1", "eidos:depth.stereo_match", 300, 80),
      catalogInnerNode("sd2", "eidos:depth.fuse_multicam", 580, 80),
    ],
    edges: [
      { id: "sd_in_0", fromNode: GROUP_INPUT_UID, fromPortName: "cam_0", toNode: "sd1", toPortName: "cam_0", type: "Frame" },
      { id: "sd_in_1", fromNode: GROUP_INPUT_UID, fromPortName: "cam_1", toNode: "sd1", toPortName: "cam_1", type: "Frame" },
      { id: "sd_in_c", fromNode: GROUP_INPUT_UID, fromPortName: "calibration", toNode: "sd1", toPortName: "calibration", type: "Scalar" },
      { id: "sd_in_e", fromNode: GROUP_INPUT_UID, fromPortName: "extrinsics", toNode: "sd1", toPortName: "extrinsics", type: "Pose" },
      { id: "sd_in_e2", fromNode: GROUP_INPUT_UID, fromPortName: "extrinsics", toNode: "sd2", toPortName: "extrinsics", type: "Pose" },
      { id: "sd_e12d", fromNode: "sd1", fromPortName: "disparity", toNode: "sd2", toPortName: "depth_0", type: "Frame" },
      { id: "sd_e12c", fromNode: "sd1", fromPortName: "confidence", toNode: "sd2", toPortName: "confidence", type: "Mask" },
      { id: "sd_out_d", fromNode: "sd2", fromPortName: "depth", toNode: GROUP_OUTPUT_UID, toPortName: "depth", type: "Frame" },
      { id: "sd_out_cl", fromNode: "sd2", fromPortName: "cloud", toNode: GROUP_OUTPUT_UID, toPortName: "cloud", type: "Mesh" },
    ],
  },
  {
    id: "builtin_color_blob",
    name: "Color Blob Pipeline",
    desc: "Gaussian blur, HSV threshold, morphological open cleanup, and contour detection.",
    inputPos: { x: 40, y: 110 },
    outputPos: { x: 1320, y: 110 },
    inputs: [{ name: "frame", type: "Frame", innerNodeUid: "cb1", innerPortName: "frame" }],
    outputs: [{ name: "contours", type: "Detections", innerNodeUid: "cb4", innerPortName: "contours" }],
    nodes: [
      catalogInnerNode("cb1", "eidos:filter.gaussian_blur", 290, 100),
      catalogInnerNode("cb2", "eidos:color.hsv_threshold", 540, 100),
      catalogInnerNode("cb3", "eidos:mask.morph_open", 790, 100),
      catalogInnerNode("cb4", "eidos:contour.find", 1040, 100),
    ],
    edges: [
      { id: "cb_in_f", fromNode: GROUP_INPUT_UID, fromPortName: "frame", toNode: "cb1", toPortName: "frame", type: "Frame" },
      { id: "cb_e12", fromNode: "cb1", fromPortName: "out", toNode: "cb2", toPortName: "frame", type: "Frame" },
      { id: "cb_e23", fromNode: "cb2", fromPortName: "mask", toNode: "cb3", toPortName: "mask", type: "Mask" },
      { id: "cb_e34", fromNode: "cb3", fromPortName: "mask", toNode: "cb4", toPortName: "mask", type: "Mask" },
      { id: "cb_out_c", fromNode: "cb4", fromPortName: "contours", toNode: GROUP_OUTPUT_UID, toPortName: "contours", type: "Detections" },
    ],
  },
];

/** Built-in canonical pure Orion In / Orion Out preset graph templates (ZERO `To JSON`, ZERO `host` node)
 *  used ONLY if a board returns empty/error for a known preset. */
export function presetFallbackGraph(
  pipelineName: string,
  catalog: ReadonlyMap<string, CatalogNode>,
  portType: (name: string) => SocketType,
): { nodes: RunNode[]; edges: RunEdge[]; nodeGroups: Record<string, NodeGroupMeta>; docValues: Map<string, Record<string, unknown>> } | null {
  const lo = pipelineName.trim().toLowerCase();
  const makeDoc = (
    nodes: { id: string; label?: string; consts?: Record<string, { type: string; value: unknown }> }[],
    edges: [number, string, number, string][],
    nodeGroups?: Record<string, NodeGroupMeta>,
  ) => ({
    ...(nodeGroups ? { metadata: { node_groups: nodeGroups } } : {}),
    graph: {
      nodes,
      edges: edges.map(([f, fp, t, tp]) => ({
        from: { node: f, port: fp },
        to: { node: t, port: tp },
      })),
    },
  });
  const strConst = (value: string) => ({ type: "str", value });
  const intConst = (value: number) => ({ type: "int", value });

  let template: ReturnType<typeof makeDoc> | null = null;
  if (lo === "apriltag-live" || lo.includes("apriltag")) {
    // Pure AprilTag detection (NO multi_tag_pose, NO To JSON): publishes detections, refined_corners & poses over Orion.
    template = makeDoc(
      [
        { id: "styx.source", label: "Camera Input" }, // 0
        { id: "eidos:aruco.mask_prep_runs", label: "Adaptive Mask & Runs" }, // 1
        { id: "eidos:aruco.quads_from_runs", label: "Quad Extraction" }, // 2
        { id: "eidos:aruco.decode", label: "Tag Bit Decode" }, // 3
        { id: "eidos:aruco.validate", label: "Tag Validation" }, // 4
        { id: "eidos:aruco.refine", label: "Subpixel Corner Refine" }, // 5
        { id: "eidos:aruco.pose", label: "Single-Tag PnP Pose" }, // 6
        { id: "orion.publish", label: "Orion Publish", consts: { topic: strConst("vision.apriltag-live.detections") } }, // 7
        { id: "orion.publish", label: "Orion Publish", consts: { topic: strConst("vision.apriltag-live.refined_corners") } }, // 8
        { id: "orion.publish", label: "Orion Publish", consts: { topic: strConst("vision.apriltag-live.poses") } }, // 9
      ],
      [
        [0, "frame", 1, "frame"],
        [0, "frame", 3, "frame"],
        [0, "frame", 4, "frame"],
        [0, "frame", 5, "frame"],
        [1, "runs", 2, "runs"],
        [2, "quads", 3, "quads"],
        [3, "candidates", 4, "candidates"],
        [4, "detections", 5, "detections"],
        [5, "refined_corners", 6, "refined_corners"],
        [4, "detections", 7, "value"],
        [5, "refined_corners", 8, "value"],
        [6, "poses", 9, "value"],
      ],
      {
        grp_apriltag: {
          id: "grp_apriltag",
          name: "AprilTag Detector",
          desc: "Pure Eidos AprilTag pipeline: mask prep, quads, decode, validate, refine, single-tag pose",
          memberIndices: [1, 2, 3, 4, 5, 6],
          x: 300,
          y: 90,
        },
      },
    );
  } else if (lo === "localization-live" || lo.includes("localization")) {
    // Generic multi-source localization graph: explicit `field.tag_map` -> `Tag Map` + Tags + Mapping VO + Depth -> Multi-Source Pose Fusion.
    template = makeDoc(
      [
        { id: "orion.subscribe", label: "Orion Subscribe", consts: { topic: strConst("vision.apriltag-live.detections"), wait_ms: intConst(20) } }, // 0
        { id: "orion.subscribe", label: "Orion Subscribe", consts: { topic: strConst("vision.apriltag-live.refined_corners") } }, // 1
        { id: "orion.subscribe", label: "Orion Subscribe", consts: { topic: strConst("field.tag_map") } }, // 2
        { id: "eidos:aruco.tag_map", label: "Tag Map" }, // 3
        { id: "eidos:aruco.multi_tag_pose", label: "Tag Field Solver" }, // 4
        { id: "orion.subscribe", label: "Orion Subscribe", consts: { topic: strConst("vision.cam1.camera_pose") } }, // 5
        { id: "orion.subscribe", label: "Orion Subscribe", consts: { topic: strConst("vision.mapping-3d-live.pose") } }, // 6
        { id: "orion.subscribe", label: "Orion Subscribe", consts: { topic: strConst("vision.depth-live.depth") } }, // 7
        { id: "eidos:localization.multi_pose_fuse", label: "Multi-Source Pose Fusion" }, // 8
        { id: "orion.publish", label: "Orion Publish", consts: { topic: strConst("vision.localization-live.robot_pose") } }, // 9
        { id: "orion.publish", label: "Orion Publish", consts: { topic: strConst("vision.localization-live.camera_pose") } }, // 10
      ],
      [
        [2, "value", 3, "json"],
        [0, "value", 4, "detections"],
        [1, "value", 4, "refined_corners"],
        [3, "known_tags", 4, "known_tags"],
        [4, "pose", 8, "pose_0"],
        [5, "value", 8, "pose_1"],
        [6, "value", 8, "map_pose"],
        [7, "value", 8, "depth"],
        [8, "robot_pose", 9, "value"],
        [8, "camera_pose", 10, "value"],
      ],
    );
  } else if (lo === "depth-live") {
    // ONE unified depth pipeline: 1 or 2 Camera Input + Orion Subscribe pose -> Adaptive Depth -> Orion Publish.
    template = makeDoc(
      [
        { id: "styx.source", label: "Camera Input" }, // 0
        { id: "orion.subscribe", label: "Orion Subscribe", consts: { topic: strConst("vision.localization-live.robot_pose") } }, // 1
        { id: "eidos:depth.unified", label: "Adaptive Depth" }, // 2
        { id: "orion.publish", label: "Orion Publish", consts: { topic: strConst("vision.depth-live.depth") } }, // 3
      ],
      [
        [0, "frame", 2, "cam_0"],
        [1, "value", 2, "extrinsics"],
        [2, "depth", 3, "value"],
      ],
    );
  } else if (lo === "features-live" || lo.includes("feature")) {
    template = makeDoc(
      [
        { id: "styx.source", label: "Camera Input" }, // 0
        { id: "eidos:pyramid.build", label: "Pyramid Build" }, // 1
        { id: "eidos:features.detect", label: "Feature Detect" }, // 2
        { id: "eidos:features.match", label: "Feature Match" }, // 3
        { id: "orion.publish", label: "Orion Publish", consts: { topic: strConst("vision.features-live.tracks") } }, // 4
      ],
      [
        [0, "frame", 1, "frame"],
        [1, "pyramid", 2, "frame"],
        [2, "features", 3, "features"],
        [3, "tracks", 4, "value"],
      ],
      {
        grp_features: {
          id: "grp_features",
          name: "Feature Extraction & Tracking",
          desc: "Atomic Eidos keypoint pipeline: pyramid, feature detect, optical-flow matching",
          memberIndices: [1, 2, 3],
          x: 300,
          y: 90,
        },
      },
    );
  } else if (lo === "mapping-3d-live" || (!lo.startsWith("stereo-") && (lo.includes("mapping") || lo.includes("slam")))) {
    // Pure Orion In / Orion Out 3D Mapping: explicit `field.tag_map` -> `Tag Map` + AprilTag detections/corners & Feature tracks -> pose & map.
    template = makeDoc(
      [
        { id: "styx.source", label: "Camera Input" }, // 0
        { id: "orion.subscribe", label: "Orion Subscribe", consts: { topic: strConst("vision.apriltag-live.detections") } }, // 1
        { id: "orion.subscribe", label: "Orion Subscribe", consts: { topic: strConst("vision.apriltag-live.refined_corners") } }, // 2
        { id: "orion.subscribe", label: "Orion Subscribe", consts: { topic: strConst("vision.features-live.tracks") } }, // 3
        { id: "orion.subscribe", label: "Orion Subscribe", consts: { topic: strConst("field.tag_map") } }, // 4
        { id: "eidos:aruco.tag_map", label: "Tag Map" }, // 5
        { id: "eidos:mapping.vo_track", label: "Visual Odometry Track" }, // 6
        { id: "eidos:mapping.live_map", label: "Live 3D Mapper" }, // 7
        { id: "eidos:mapping.bundle_adjust", label: "Bundle Adjust" }, // 8
        { id: "orion.publish", label: "Orion Publish", consts: { topic: strConst("vision.mapping-3d-live.pose") } }, // 9
        { id: "orion.publish", label: "Orion Publish", consts: { topic: strConst("vision.mapping-3d-live.map") } }, // 10
      ],
      [
        [4, "value", 5, "json"],
        [0, "frame", 6, "frame"],
        [1, "value", 6, "detections"],
        [2, "value", 6, "refined_corners"],
        [3, "value", 6, "tracks"],
        [5, "known_tags", 6, "layout"],
        [0, "frame", 7, "frame"],
        [6, "pose", 7, "pose"],
        [5, "known_tags", 7, "tag_constraints"],
        [7, "pose", 8, "pose"],
        [8, "pose", 9, "value"],
        [8, "map", 10, "value"],
      ],
      {
        grp_mapping: {
          id: "grp_mapping",
          name: "3D Mapping",
          desc: "Visual-inertial 3D mapping: VO track, live 3D mapper, local bundle adjust",
          memberIndices: [6, 7, 8],
          x: 340,
          y: 90,
        },
      },
    );
  } else if (lo === "ml-live") {
    // Just 3 clean nodes: Camera Input -> ML Inference -> Orion Publish.
    template = makeDoc(
      [
        { id: "styx.source", label: "Camera Input" }, // 0
        { id: "eidos:ml.infer", label: "ML Inference" }, // 1
        { id: "orion.publish", label: "Orion Publish", consts: { topic: strConst("vision.ml-live.output") } }, // 2
      ],
      [
        [0, "frame", 1, "frame"],
        [1, "output", 2, "value"],
      ],
    );
  }
  if (!template) return null;
  const parsed = documentGraph(template, catalog, portType);
  return parsed ? { nodes: parsed.nodes, edges: parsed.edges, nodeGroups: parsed.nodeGroups, docValues: documentValues(template) } : null;
}

export type FlattenedGroupEntry = {
  id: string;
  def: NodeGroupDef;
  x?: number;
  y?: number;
  memberUids: string[];
};

/**
 * Flattens any `atlas:node_group` nodes in a graph into atomic Eidos/Styx/Daedalus nodes & edges
 * for deployment to Daedalus, supporting 1-to-many fan-out from `Group Input` (`__group_input__`)
 * and recording `memberUids` so `editedDocument` writes exact `memberIndices` into `doc.metadata.node_groups`.
 */
export function flattenNodeGroups(
  nodes: readonly (ShownNode & { x?: number; y?: number; groupDef?: NodeGroupDef })[],
  edges: readonly ShownEdge[],
): {
  nodes: ShownNode[];
  edges: ShownEdge[];
  groupMeta: Record<string, NodeGroupDef>;
  groupEntries: FlattenedGroupEntry[];
} {
  const flatNodes: ShownNode[] = [];
  const flatEdges: ShownEdge[] = [];
  const groupMeta: Record<string, NodeGroupDef> = {};
  const groupEntries: FlattenedGroupEntry[] = [];
  const groupMap = new Map<string, NodeGroupDef>();

  // Map `(groupUid:boundaryPortIdx)` -> array of `{ uid, portIdx }` (1-to-many fan-out!)
  const inRedirects = new Map<string, { uid: string; portIdx: number }[]>();
  const outRedirects = new Map<string, { uid: string; portIdx: number }[]>();

  for (const n of nodes) {
    if (n.catalogId === NODE_GROUP_CATALOG_ID && n.groupDef) {
      groupMeta[n.uid] = n.groupDef;
      groupMap.set(n.uid, n.groupDef);
      const innerUidMap = new Map<string, ShownNode>();
      const memberUids: string[] = [];
      for (const inner of n.groupDef.nodes) {
        // Keep `run<idx>` uids directly if untouched so `editedDocument` preserves existing board node identity!
        const flatUid = /^run\d+$/.test(inner.uid) ? inner.uid : `${n.uid}__${inner.uid}`;
        const flatInner: ShownNode = {
          uid: flatUid,
          catalogId: inner.catalogId,
          name: inner.name,
          params: inner.params,
          inputs: inner.inputs,
          outputs: inner.outputs,
        };
        flatNodes.push(flatInner);
        innerUidMap.set(inner.uid, flatInner);
        memberUids.push(flatUid);
      }
      groupEntries.push({ id: n.uid, def: n.groupDef, x: n.x, y: n.y, memberUids });

      // Boundary inputs: collect ALL explicit `__group_input__` edges for each boundary input port name (fan-out!),
      // falling back to `bp.innerNodeUid`/`bp.innerPortName` for legacy single-target group defs.
      n.groupDef.inputs.forEach((bp, idx) => {
        const targets: { uid: string; portIdx: number }[] = [];
        for (const ie of n.groupDef!.edges) {
          if (ie.fromNode !== GROUP_INPUT_UID || ie.fromPortName !== bp.name) continue;
          const tNode = innerUidMap.get(ie.toNode);
          if (!tNode) continue;
          const pIdx = Math.max(0, tNode.inputs.findIndex((p) => p.name === ie.toPortName));
          if (!targets.some((t) => t.uid === tNode.uid && t.portIdx === pIdx)) {
            targets.push({ uid: tNode.uid, portIdx: pIdx });
          }
        }
        if (targets.length === 0 && bp.innerNodeUid && bp.innerPortName) {
          const innerNode = innerUidMap.get(bp.innerNodeUid);
          if (innerNode) {
            const pIdx = Math.max(0, innerNode.inputs.findIndex((p) => p.name === bp.innerPortName));
            targets.push({ uid: innerNode.uid, portIdx: pIdx });
          }
        }
        if (targets.length > 0) inRedirects.set(`${n.uid}:${idx}`, targets);
      });

      // Boundary outputs: collect explicit `-> __group_output__` edges, else fallback `bp.innerNodeUid`.
      n.groupDef.outputs.forEach((bp, idx) => {
        const sources: { uid: string; portIdx: number }[] = [];
        for (const ie of n.groupDef!.edges) {
          if (ie.toNode !== GROUP_OUTPUT_UID || ie.toPortName !== bp.name) continue;
          const fNode = innerUidMap.get(ie.fromNode);
          if (!fNode) continue;
          const pIdx = Math.max(0, fNode.outputs.findIndex((p) => p.name === ie.fromPortName));
          if (!sources.some((s) => s.uid === fNode.uid && s.portIdx === pIdx)) {
            sources.push({ uid: fNode.uid, portIdx: pIdx });
          }
        }
        if (sources.length === 0 && bp.innerNodeUid && bp.innerPortName) {
          const innerNode = innerUidMap.get(bp.innerNodeUid);
          if (innerNode) {
            const pIdx = Math.max(0, innerNode.outputs.findIndex((p) => p.name === bp.innerPortName));
            sources.push({ uid: innerNode.uid, portIdx: pIdx });
          }
        }
        if (sources.length > 0) outRedirects.set(`${n.uid}:${idx}`, sources);
      });

      // Internal edges (between two inner nodes)
      for (const ie of n.groupDef.edges) {
        if (ie.fromNode === GROUP_INPUT_UID || ie.toNode === GROUP_OUTPUT_UID) continue;
        const fNode = innerUidMap.get(ie.fromNode);
        const tNode = innerUidMap.get(ie.toNode);
        if (!fNode || !tNode) continue;
        const fp = Math.max(0, fNode.outputs.findIndex((p) => p.name === ie.fromPortName));
        const tp = Math.max(0, tNode.inputs.findIndex((p) => p.name === ie.toPortName));
        flatEdges.push({ fromNode: fNode.uid, fromPort: fp, toNode: tNode.uid, toPort: tp });
      }
    } else {
      flatNodes.push(n);
    }
  }

  for (const e of edges) {
    const fromTargets = groupMap.has(e.fromNode)
      ? (outRedirects.get(`${e.fromNode}:${e.fromPort}`) ?? [])
      : [{ uid: e.fromNode, portIdx: e.fromPort }];
    const toTargets = groupMap.has(e.toNode)
      ? (inRedirects.get(`${e.toNode}:${e.toPort}`) ?? [])
      : [{ uid: e.toNode, portIdx: e.toPort }];
    for (const f of fromTargets) {
      for (const t of toTargets) {
        flatEdges.push({
          fromNode: f.uid,
          fromPort: f.portIdx,
          toNode: t.uid,
          toPort: t.portIdx,
        });
      }
    }
  }

  return { nodes: flatNodes, edges: flatEdges, groupMeta, groupEntries };
}

export type CollapsibleNode = {
  uid: string;
  catalogId: string;
  label?: string;
  name: string;
  source: CatalogNode["source"];
  category: CatalogNode["category"];
  x: number;
  y: number;
  inputs: CatalogPort[];
  outputs: CatalogPort[];
  params: CatalogParam[];
  exposedParams?: string[];
  bypassed?: boolean;
  groupDef?: NodeGroupDef;
};

export type CollapsibleEdge = {
  id: string;
  fromNode: string;
  fromPort: number;
  toNode: string;
  toPort: number;
  type: SocketType;
  inserted?: string[];
};

/**
 * Re-collapses flattened board nodes back into `atlas:node_group` cards using `doc.metadata.node_groups`
 * (`memberIndices` or legacy `nodes`). Preserves every inner node's live params & ports, derives 1-to-many
 * `Group Input` / `Group Output` boundary sockets and explicit boundary edges from the real graph edges,
 * and rewires external edges onto the collapsed group card.
 */
export function recollapseNodeGroups<N extends CollapsibleNode, E extends CollapsibleEdge>(
  nodes: readonly N[],
  edges: readonly E[],
  nodeGroups: Record<string, NodeGroupMeta> | undefined,
): { nodes: N[]; edges: E[] } {
  if (!nodeGroups || Object.keys(nodeGroups).length === 0) {
    return { nodes: [...nodes], edges: [...edges] };
  }
  const byUid = new Map(nodes.map((n) => [n.uid, n]));
  const consumedUids = new Set<string>();
  const collapsedGroups: N[] = [];
  // Rewriting maps: `(memberUid:portIdx) -> (groupUid, boundaryPortIdx)`
  const memberInToGroup = new Map<string, { groupUid: string; boundaryIdx: number }>();
  const memberOutToGroup = new Map<string, { groupUid: string; boundaryIdx: number }>();

  for (const [key, meta] of Object.entries(nodeGroups)) {
    if (!meta || typeof meta !== "object") continue;
    const groupUid = meta.id || key;
    const members: N[] = [];
    if (Array.isArray(meta.memberIndices) && meta.memberIndices.length > 0) {
      for (const idx of meta.memberIndices) {
        const found = byUid.get(`run${idx}`) ?? byUid.get(`n${idx}`);
        if (found && !consumedUids.has(found.uid)) members.push(found);
      }
    } else if (Array.isArray(meta.nodes) && meta.nodes.length > 0) {
      for (const mn of meta.nodes) {
        const found = byUid.get(mn.uid) ?? byUid.get(`${groupUid}__${mn.uid}`);
        if (found && !consumedUids.has(found.uid)) members.push(found);
      }
    }
    if (members.length === 0) continue;

    const memberSet = new Set(members.map((m) => m.uid));
    for (const u of memberSet) consumedUids.add(u);

    // Collect internal edges between members
    const innerEdges: NodeGroupInnerEdge[] = [];
    for (const e of edges) {
      if (memberSet.has(e.fromNode) && memberSet.has(e.toNode)) {
        const fn = byUid.get(e.fromNode)!;
        const tn = byUid.get(e.toNode)!;
        innerEdges.push({
          id: e.id,
          fromNode: e.fromNode,
          fromPortName: fn.outputs[e.fromPort]?.name ?? "out",
          toNode: e.toNode,
          toPortName: tn.inputs[e.toPort]?.name ?? "in",
          type: e.type,
        });
      }
    }

    // Group external incoming edges by `(extFromNode, extFromPort)` OR matching port name for clean 1-to-many fan-out!
    const boundaryInputs: GroupBoundaryPort[] = [];
    const inKeyToIdx = new Map<string, number>();
    const extInEdges = edges.filter((e) => !memberSet.has(e.fromNode) && memberSet.has(e.toNode));
    for (const e of extInEdges) {
      const tn = byUid.get(e.toNode)!;
      const toPortObj = tn.inputs[e.toPort];
      if (!toPortObj) continue;
      const sourceKey = `${e.fromNode}:${e.fromPort}`;
      let bIdx = inKeyToIdx.get(sourceKey);
      if (bIdx === undefined) {
        let name = toPortObj.name;
        let suffix = 2;
        while (boundaryInputs.some((b) => b.name === name)) {
          name = `${toPortObj.name}_${suffix++}`;
        }
        bIdx = boundaryInputs.length;
        boundaryInputs.push({
          name,
          type: toPortObj.type,
          innerNodeUid: tn.uid,
          innerPortName: toPortObj.name,
        });
        inKeyToIdx.set(sourceKey, bIdx);
      }
      const bName = boundaryInputs[bIdx]!.name;
      memberInToGroup.set(`${e.toNode}:${e.toPort}`, { groupUid, boundaryIdx: bIdx });
      const edgeId = `gi_${bName}_${tn.uid}_${toPortObj.name}`;
      if (!innerEdges.some((ie) => ie.id === edgeId)) {
        innerEdges.push({
          id: edgeId,
          fromNode: GROUP_INPUT_UID,
          fromPortName: bName,
          toNode: tn.uid,
          toPortName: toPortObj.name,
          type: toPortObj.type,
        });
      }
    }
    // Also expose unconnected `calibration` / `extrinsics` or primary inputs if none wired yet
    if (boundaryInputs.length === 0) {
      for (const m of members) {
        for (const p of m.inputs) {
          if (innerEdges.some((ie) => ie.toNode === m.uid && ie.toPortName === p.name)) continue;
          if (!boundaryInputs.some((b) => b.name === p.name)) {
            boundaryInputs.push({ name: p.name, type: p.type, innerNodeUid: m.uid, innerPortName: p.name });
            innerEdges.push({
              id: `gi_${p.name}_${m.uid}_${p.name}`,
              fromNode: GROUP_INPUT_UID,
              fromPortName: p.name,
              toNode: m.uid,
              toPortName: p.name,
              type: p.type,
            });
            if (boundaryInputs.length >= 4) break;
          }
        }
        if (boundaryInputs.length >= 4) break;
      }
    }

    // Group external outgoing edges into `Group Output` sockets
    const boundaryOutputs: GroupBoundaryPort[] = [];
    const outKeyToIdx = new Map<string, number>();
    const extOutEdges = edges.filter((e) => memberSet.has(e.fromNode) && !memberSet.has(e.toNode));
    for (const e of extOutEdges) {
      const fn = byUid.get(e.fromNode)!;
      const fromPortObj = fn.outputs[e.fromPort];
      if (!fromPortObj) continue;
      const srcKey = `${e.fromNode}:${e.fromPort}`;
      let bIdx = outKeyToIdx.get(srcKey);
      if (bIdx === undefined) {
        let name = fromPortObj.name;
        let suffix = 2;
        while (boundaryOutputs.some((b) => b.name === name)) {
          name = `${fromPortObj.name}_${suffix++}`;
        }
        bIdx = boundaryOutputs.length;
        boundaryOutputs.push({
          name,
          type: fromPortObj.type,
          innerNodeUid: fn.uid,
          innerPortName: fromPortObj.name,
        });
        outKeyToIdx.set(srcKey, bIdx);
      }
      const bName = boundaryOutputs[bIdx]!.name;
      memberOutToGroup.set(`${e.fromNode}:${e.fromPort}`, { groupUid, boundaryIdx: bIdx });
      const edgeId = `go_${fn.uid}_${fromPortObj.name}_${bName}`;
      if (!innerEdges.some((ie) => ie.id === edgeId)) {
        innerEdges.push({
          id: edgeId,
          fromNode: fn.uid,
          fromPortName: fromPortObj.name,
          toNode: GROUP_OUTPUT_UID,
          toPortName: bName,
          type: fromPortObj.type,
        });
      }
    }
    if (boundaryOutputs.length === 0) {
      for (const m of members) {
        for (const p of m.outputs) {
          if (innerEdges.some((ie) => ie.fromNode === m.uid && ie.fromPortName === p.name)) continue;
          if (!boundaryOutputs.some((b) => b.name === p.name)) {
            boundaryOutputs.push({ name: p.name, type: p.type, innerNodeUid: m.uid, innerPortName: p.name });
            innerEdges.push({
              id: `go_${m.uid}_${p.name}_${p.name}`,
              fromNode: m.uid,
              fromPortName: p.name,
              toNode: GROUP_OUTPUT_UID,
              toPortName: p.name,
              type: p.type,
            });
            if (boundaryOutputs.length >= 4) break;
          }
        }
        if (boundaryOutputs.length >= 4) break;
      }
    }

    // Topological interior layout (starting at x = 290 so Group Input sits cleanly at x = 40!)
    const innerDepth = new Map<string, number>();
    const depthOf = (u: string, seen: Set<string>): number => {
      const k = innerDepth.get(u);
      if (k !== undefined) return k;
      if (seen.has(u)) return 0;
      seen.add(u);
      const feeds = innerEdges
        .filter((ie) => ie.toNode === u && ie.fromNode !== GROUP_INPUT_UID)
        .map((ie) => depthOf(ie.fromNode, seen) + 1);
      const d = Math.max(0, ...feeds);
      innerDepth.set(u, d);
      return d;
    };
    const colY = new Map<number, number>();
    let maxInnerX = 290;
    const innerNodes: NodeGroupInnerNode[] = members.map((m) => {
      const savedPos = meta.innerPos?.[m.uid];
      const d = depthOf(m.uid, new Set());
      const autoX = 290 + d * 252;
      const autoY = colY.get(d) ?? 68;
      colY.set(d, autoY + 150 + 24 * Math.max(m.inputs.length, m.outputs.length));
      const ix = savedPos?.x ?? autoX;
      const iy = savedPos?.y ?? autoY;
      if (ix > maxInnerX) maxInnerX = ix;
      return {
        uid: m.uid,
        catalogId: m.catalogId,
        name: m.name,
        x: ix,
        y: iy,
        params: m.params.map((p) => ({ ...p, ...(p.options ? { options: [...p.options] } : {}) })),
        inputs: m.inputs.map((p) => ({ ...p })),
        outputs: m.outputs.map((p) => ({ ...p })),
        ...(m.exposedParams ? { exposedParams: [...m.exposedParams] } : {}),
        ...(m.bypassed ? { bypassed: true } : {}),
      };
    });

    const avgX = meta.x ?? Math.round(members.reduce((s, m) => s + m.x, 0) / members.length);
    const avgY = meta.y ?? Math.round(members.reduce((s, m) => s + m.y, 0) / members.length);
    const groupDef: NodeGroupDef = {
      id: groupUid,
      name: meta.name || `Node Group (${members.length})`,
      desc: meta.desc ?? `Group of ${members.length} atomic nodes`,
      nodes: innerNodes,
      edges: innerEdges,
      inputs: boundaryInputs,
      outputs: boundaryOutputs,
      inputPos: meta.inputPos ?? { x: 40, y: 110 },
      outputPos: meta.outputPos ?? { x: maxInnerX + 260, y: 110 },
    };

    collapsedGroups.push({
      uid: groupUid,
      catalogId: NODE_GROUP_CATALOG_ID,
      label: groupDef.name,
      name: groupDef.name,
      source: "Daedalus",
      category: "Pose & Geometry",
      x: avgX,
      y: avgY,
      inputs: boundaryInputs.map((b) => ({ name: b.name, type: b.type })),
      outputs: boundaryOutputs.map((b) => ({ name: b.name, type: b.type })),
      params: [],
      groupDef,
    } as unknown as N);
  }

  if (collapsedGroups.length === 0) {
    return { nodes: [...nodes], edges: [...edges] };
  }

  // Build final root node list (remaining ungrouped nodes + collapsed group cards) and rewired external edges (deduplicated!).
  const outNodes = [...nodes.filter((n) => !consumedUids.has(n.uid)), ...collapsedGroups];
  const outEdges: E[] = [];
  const seenEdge = new Set<string>();
  for (const e of edges) {
    const fromIn = consumedUids.has(e.fromNode);
    const toIn = consumedUids.has(e.toNode);
    if (fromIn && toIn) {
      const fg = memberOutToGroup.get(`${e.fromNode}:${e.fromPort}`);
      const tg = memberInToGroup.get(`${e.toNode}:${e.toPort}`);
      if (!fg || !tg || fg.groupUid === tg.groupUid) continue;
      const key = `${fg.groupUid}:${fg.boundaryIdx}>${tg.groupUid}:${tg.boundaryIdx}`;
      if (!seenEdge.has(key)) {
        seenEdge.add(key);
        outEdges.push({ ...e, id: key, fromNode: fg.groupUid, fromPort: fg.boundaryIdx, toNode: tg.groupUid, toPort: tg.boundaryIdx });
      }
      continue;
    }
    if (!fromIn && !toIn) {
      outEdges.push(e);
      continue;
    }
    if (!fromIn && toIn) {
      const tg = memberInToGroup.get(`${e.toNode}:${e.toPort}`);
      if (!tg) continue;
      const key = `${e.fromNode}:${e.fromPort}>${tg.groupUid}:${tg.boundaryIdx}`;
      if (!seenEdge.has(key)) {
        seenEdge.add(key);
        outEdges.push({ ...e, id: key, toNode: tg.groupUid, toPort: tg.boundaryIdx });
      }
    } else if (fromIn && !toIn) {
      const fg = memberOutToGroup.get(`${e.fromNode}:${e.fromPort}`);
      if (!fg) continue;
      const key = `${fg.groupUid}:${fg.boundaryIdx}>${e.toNode}:${e.toPort}`;
      if (!seenEdge.has(key)) {
        seenEdge.add(key);
        outEdges.push({ ...e, id: key, fromNode: fg.groupUid, fromPort: fg.boundaryIdx });
      }
    }
  }

  // Re-run clean topological column layout on the collapsed root graph so cards never overlap!
  const rootDepth = new Map<string, number>();
  const rAt = (uid: string, seen: Set<string>): number => {
    const k = rootDepth.get(uid);
    if (k !== undefined) return k;
    if (seen.has(uid)) return 0;
    seen.add(uid);
    const feeds = outEdges.filter((e) => e.toNode === uid).map((e) => rAt(e.fromNode, seen) + 1);
    const d = Math.max(0, ...feeds);
    rootDepth.set(uid, d);
    return d;
  };
  const rBelow = new Map<number, number>();
  for (const n of outNodes) {
    const d = rAt(n.uid, new Set());
    const y = rBelow.get(d) ?? 72;
    n.x = 36 + d * 270;
    n.y = y;
    rBelow.set(d, y + 168 + 24 * Math.max(n.inputs.length, n.outputs.length));
  }

  return { nodes: outNodes, edges: outEdges };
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
