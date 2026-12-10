// What a test whose verdict is drawn-frame timing ran on, measured by the test itself (coordinator, 2026-12-09): the
// host's timed slice (`RUN_TIMED=1 run.sh` puts a run in coordtimed.slice) with its own CPU pressure and the cores it
// used over the measured window, every process the test started (this worker's descendants: the browser, its GPU and
// renderer processes, the bridge) and whether each is in that slice, and whether the page draws on a GPU or in
// software. A process outside the slice is a launch bug; it is reported as one. So is a test process that could reach
// the desktop (DISPLAY, WAYLAND_DISPLAY, a session bus): the tests draw offscreen through the GPU's render node only.
// Linux only: elsewhere it says so.
import { readFileSync, readdirSync } from "node:fs";
import type { Page } from "@playwright/test";

const SLICE = "/coordtimed.slice";

function cgroupOf(pid: number | "self"): string | null {
  try {
    const line = readFileSync(`/proc/${pid}/cgroup`, "utf8").split("\n").find((l) => l.startsWith("0::"));
    return line ? line.slice(3) : null;
  } catch {
    return null;
  }
}

/** The timed slice this worker runs in (its cgroup path), or null when it runs outside one (CI, a plain run). */
export function timedSlice(): string | null {
  const own = cgroupOf("self");
  const at = own?.indexOf(`${SLICE}/`) ?? -1;
  return own && at >= 0 ? own.slice(0, at + SLICE.length) : null;
}

export type SliceSample = { usageUs: number; someUs: number; fullUs: number; atMs: number };

/** The slice's CPU used and its pressure totals now, or null outside a slice. */
export function sampleSlice(): SliceSample | null {
  const slice = timedSlice();
  if (!slice) return null;
  try {
    const dir = `/sys/fs/cgroup${slice}`;
    const stat = readFileSync(`${dir}/cpu.stat`, "utf8");
    const pressure = readFileSync(`${dir}/cpu.pressure`, "utf8");
    return {
      usageUs: Number(/usage_usec (\d+)/.exec(stat)?.[1] ?? NaN),
      someUs: Number(/some [^\n]*total=(\d+)/.exec(pressure)?.[1] ?? NaN),
      fullUs: Number(/full [^\n]*total=(\d+)/.exec(pressure)?.[1] ?? NaN),
      atMs: performance.now(),
    };
  } catch {
    return null;
  }
}

export type SliceSpan = { cores: number; somePct: number; fullPct: number };

/** The slice over a window: cores used, and the share of the window its tasks waited for CPU ("some": at least one
 *  waited; "full": all of them did). */
export function sliceSpan(a: SliceSample | null, b: SliceSample | null): SliceSpan | null {
  if (!a || !b || b.atMs <= a.atMs) return null;
  const us = (b.atMs - a.atMs) * 1000;
  return { cores: (b.usageUs - a.usageUs) / us, somePct: ((b.someUs - a.someUs) * 100) / us, fullPct: ((b.fullUs - a.fullUs) * 100) / us };
}

type Proc = { pid: number; comm: string; kind: string; nice: number; threads: number; cgroup: string; reaches: string[] };

/** What a test process could reach of the desktop: a display, a compositor socket, the user's session bus. The tests
 *  draw offscreen through the GPU's render node only (coordinator, 2026-12-09), so each of these is a fault. */
function desktopReach(pid: number): string[] {
  let env: string[];
  try {
    env = readFileSync(`/proc/${pid}/environ`, "utf8").split("\0");
  } catch {
    return [];
  }
  const out: string[] = [];
  for (const kv of env) {
    const eq = kv.indexOf("=");
    if (eq < 0) continue;
    const [k, v] = [kv.slice(0, eq), kv.slice(eq + 1)];
    if ((k === "DISPLAY" || k === "WAYLAND_DISPLAY") && v) out.push(k);
    if (k === "DBUS_SESSION_BUS_ADDRESS" && v && v !== "disabled:") out.push(k);
  }
  return out;
}

/** Every process this worker started, directly or not, with its cgroup, nice and thread count. */
export function testProcesses(): Proc[] {
  const parent = new Map<number, number>();
  const stats = new Map<number, string[]>();
  for (const name of readdirSync("/proc")) {
    const pid = Number(name);
    if (!Number.isInteger(pid)) continue;
    try {
      const raw = readFileSync(`/proc/${pid}/stat`, "utf8");
      // Fields after the command, which is in parentheses and may hold spaces.
      const rest = raw.slice(raw.lastIndexOf(")") + 2).split(" ");
      parent.set(pid, Number(rest[1]));
      stats.set(pid, [raw.slice(raw.indexOf("(") + 1, raw.lastIndexOf(")")), ...rest]);
    } catch {
      // Gone since the directory was read.
    }
  }
  const mine = (pid: number) => {
    for (let p = parent.get(pid); p !== undefined && p > 1; p = parent.get(p)) if (p === process.pid) return true;
    return false;
  };
  const out: Proc[] = [];
  for (const [pid, f] of stats) {
    if (!mine(pid)) continue;
    let kind = f[0]!;
    try {
      const type = /--type=([a-z-]+)/.exec(readFileSync(`/proc/${pid}/cmdline`, "utf8").replaceAll("\0", " "))?.[1];
      if (type) kind = type === "utility" ? "utility" : type;
      else if (/chrom/i.test(kind)) kind = "browser";
    } catch {
      // Gone.
    }
    // stat fields after the command: state is [0], so nice (field 19) is [16] and num_threads (field 20) is [17].
    out.push({ pid, comm: f[0]!, kind, nice: Number(f[17]), threads: Number(f[18]), cgroup: cgroupOf(pid) ?? "?", reaches: desktopReach(pid) });
  }
  return out;
}

/** The page's WebGL renderer, and whether that is the CPU drawing (SwiftShader, llvmpipe and the like). */
export async function renderer(page: Page): Promise<{ name: string; software: boolean }> {
  const name = await page.evaluate(() => {
    const canvas = document.createElement("canvas");
    const gl = (canvas.getContext("webgl2") ?? canvas.getContext("webgl")) as WebGLRenderingContext | null;
    if (!gl) return "no WebGL";
    const info = gl.getExtension("WEBGL_debug_renderer_info");
    return String(gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER));
  });
  return { name, software: /swiftshader|llvmpipe|softpipe|software|no webgl/i.test(name) };
}

/** One line on what the run ran on, and the processes outside the timed slice (a launch bug) when it runs in one. */
export function describeRun(
  span: SliceSpan | null,
  gl: { name: string; software: boolean },
): { line: string; outside: string[]; desktop: string[] } {
  const slice = timedSlice();
  let procs: Proc[] = [];
  try {
    procs = testProcesses();
  } catch {
    // Not Linux.
  }
  const outside = slice ? procs.filter((p) => !p.cgroup.startsWith(`${slice}/`)).map((p) => `${p.pid} ${p.kind} in ${p.cgroup}`) : [];
  const desktop = procs.filter((p) => p.reaches.length > 0).map((p) => `${p.pid} ${p.kind} has ${p.reaches.join(", ")}`);
  const byKind = new Map<string, { n: number; threads: number; nice: Set<number> }>();
  for (const p of procs) {
    const k = byKind.get(p.kind) ?? { n: 0, threads: 0, nice: new Set<number>() };
    k.n += 1;
    k.threads += p.threads;
    k.nice.add(p.nice);
    byKind.set(p.kind, k);
  }
  const kinds = [...byKind].map(([kind, k]) => `${k.n > 1 ? `${k.n} ` : ""}${kind} ${k.threads} threads nice ${[...k.nice].join("/")}`).join(", ");
  const where = slice
    ? `timed slice ${span ? `${span.cores.toFixed(2)} cores used, cpu pressure some ${span.somePct.toFixed(0)}% full ${span.fullPct.toFixed(0)}%` : "(not read)"}`
    : "not in the timed slice";
  const draws = `${gl.software ? "drawn in software" : "drawn on the GPU"} (${gl.name})`;
  return { line: `${where}; ${procs.length} processes, ${outside.length} outside the slice (${kinds}); ${draws}`, outside, desktop };
}
