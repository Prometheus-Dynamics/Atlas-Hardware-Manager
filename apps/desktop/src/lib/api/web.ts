// A board's own page: its core is the board's helios-api, which answers the board API's calls by the board API's names
// (HeliOS api/board.toml). What the UI asks by the desktop core's names is said here by the board's, and what the
// desktop core does on the computer (a file dialog, a browser) is done by the page.
import type { Update } from "./client";

/** Runs a call of the board API, and gives its answer. */
type Ask = (name: string, args?: unknown) => Promise<any>;

/** The largest piece `addon.upload` takes, in bytes. */
const PIECE = 40_000;

export async function askBoard(ask: Ask, say: (update: Update) => void, name: string, args: any): Promise<unknown> {
  switch (name) {
    case "board.helios.offers": {
      const { modules } = await (await fetch("/v1/info")).json();
      return { calls: modules.includes("addons") ? ["addon.list"] : [] };
    }
    case "board.open_url":
      window.open(args.url, "_blank", "noopener");
      return null;
    case "board.addon.icon":
      return ask("addon.icon", { id: args.id, name: args.addon, variant: args.variant });
    case "board.addon.call":
      return ask("addon.call", { id: args.id, name: args.addon, call: args.call, args: args.args ?? {} });
    case "board.addon.install":
      return install(ask, say, args.id);
    case "board.addon.releases":
      return fetchWebAddonReleases(args?.repo, args?.channel);
    case "board.addon.install_url":
      return installFromUrl(ask, say, args.id, args.url, args.name);
  }
  return ask(name.replace(/^board\.(?=addon\.|calibration\.|camera\.mount\.)/, ""), args);
}

const DEFAULT_WEB_ADDON_REPO = "Prometheus-Dynamics/HeliOS";

function parseAddonAssetMeta(assetName: string, tag: string): { addon: string; version: string } {
  const stem = assetName.replace(/\.addon$/i, "").trim();
  const m = /^(.+?)[-_]v?(\d.*)$/.exec(stem);
  if (m) return { addon: m[1]!, version: m[2]! };
  return { addon: stem, version: tag.replace(/^v/i, "") };
}

async function fetchWebAddonReleases(repoArg?: string, channelArg?: string) {
  const repo = (typeof repoArg === "string" && repoArg.trim()) || DEFAULT_WEB_ADDON_REPO;
  const channel = (typeof channelArg === "string" && channelArg.trim()) || "dev";
  const resp = await fetch(`https://api.github.com/repos/${repo}/releases?per_page=15`, {
    headers: { Accept: "application/vnd.github+json" },
  });
  if (!resp.ok) throw new Error(`GitHub Releases returned HTTP ${resp.status} for ${repo}`);
  const raw = (await resp.json()) as Array<{
    tag_name: string;
    name?: string;
    body?: string;
    prerelease?: boolean;
    published_at?: string;
    html_url?: string;
    assets?: Array<{ name: string; size: number; browser_download_url: string }>;
  }>;
  const releases = [];
  for (const rel of raw) {
    if (channel === "stable" && rel.prerelease) continue;
    const assets = (rel.assets ?? [])
      .filter((a) => a.name.toLowerCase().endsWith(".addon"))
      .map((a) => {
        const meta = parseAddonAssetMeta(a.name, rel.tag_name);
        return {
          name: a.name,
          addon: meta.addon,
          version: meta.version,
          size: a.size,
          url: a.browser_download_url,
        };
      });
    if (assets.length === 0) continue;
    releases.push({
      tag: rel.tag_name,
      name: rel.name || rel.tag_name,
      prerelease: Boolean(rel.prerelease),
      published_at: rel.published_at ?? null,
      notes: rel.body ?? "",
      html_url: rel.html_url ?? null,
      assets,
    });
  }
  return { repo, channel, releases };
}

async function installBytes(ask: Ask, say: (update: Update) => void, id: string, bytes: Uint8Array) {
  const total = bytes.length;
  const named = manifestNames(bytes);
  const progress = (phase: string, sent: number) =>
    say({ topic: `addon_install:${id}`, data: { phase, sent, total, ...(phase === "checking" ? {} : named) } });
  try {
    progress("checking", 0);
    const sha256 = sha256hex(bytes);
    for (let offset = 0; ; ) {
      progress("sending", offset);
      const piece = bytes.subarray(offset, offset + PIECE);
      const data_base64 = btoa(String.fromCharCode(...piece));
      const got = await ask("addon.upload", { id, sha256, offset, total, data_base64 });
      if (got.done) break;
      if (!(got.next > offset)) throw new Error(`the board did not take the file past byte ${offset} of ${total}`);
      offset = got.next;
    }
    progress("installing", total);
    const installed = await ask("addon.install", { id, sha256 });
    progress("done", total);
    return { chosen: true, ...named, name: installed?.name, version: installed?.version, installed };
  } catch (error) {
    progress("refused", total);
    throw error;
  }
}

async function installFromUrl(ask: Ask, say: (update: Update) => void, id: string, url: string, name?: string) {
  say({ topic: `addon_install:${id}`, data: { phase: "downloading", sent: 0, total: 0, title: name || "package.addon" } });
  const resp = await fetch(url);
  if (!resp.ok) throw new Error(`Download failed: HTTP ${resp.status}`);
  const bytes = new Uint8Array(await resp.arrayBuffer());
  return installBytes(ask, say, id, bytes);
}

async function install(ask: Ask, say: (update: Update) => void, id: string) {
  const file = await pick(".addon");
  if (!file) return { chosen: false };
  const bytes = new Uint8Array(await file.arrayBuffer());
  return installBytes(ask, say, id, bytes);
}

/** The package's title and version, from its manifest: the archive's first file, `addon.toml`. Only for what the
 *  page says meanwhile: the board reads and checks the package itself. */
function manifestNames(bytes: Uint8Array): { title?: string; version?: string } {
  const text = (from: number, to: number) => new TextDecoder().decode(bytes.subarray(from, to));
  if (!text(0, 100).startsWith("addon.toml\0")) return {};
  const toml = text(512, 512 + Number.parseInt(text(124, 136), 8));
  const field = (key: string) => new RegExp(`^${key} = "(.*)"$`, "m").exec(toml)?.[1];
  return { title: field("title"), version: field("version") };
}

/** The file a person chooses; null when they choose none. */
function pick(accept: string): Promise<File | null> {
  return new Promise((done) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.onchange = () => done(input.files?.[0] ?? null);
    input.oncancel = () => done(null);
    input.click();
  });
}

/** SHA-256, here because a page served over plain http is given no `crypto.subtle`. */
export function sha256hex(bytes: Uint8Array): string {
  const K = new Uint32Array(64);
  const state = new Uint32Array(8);
  for (let n = 2, found = 0; found < 64; n++) {
    let prime = true;
    for (let d = 2; d * d <= n; d++) if (n % d === 0) prime = false;
    if (!prime) continue;
    if (found < 8) state[found] = (Math.sqrt(n) % 1) * 2 ** 32;
    K[found++] = (Math.cbrt(n) % 1) * 2 ** 32;
  }
  const padded = new Uint8Array(((bytes.length + 8) >> 6 << 6) + 64);
  padded.set(bytes);
  padded[bytes.length] = 0x80;
  const view = new DataView(padded.buffer);
  view.setUint32(padded.length - 8, Math.floor(bytes.length / 2 ** 29));
  view.setUint32(padded.length - 4, bytes.length << 3);
  const w = new Uint32Array(64);
  const turn = (x: number, by: number) => (x >>> by) | (x << (32 - by));
  for (let at = 0; at < padded.length; at += 64) {
    for (let i = 0; i < 16; i++) w[i] = view.getUint32(at + i * 4);
    for (let i = 16; i < 64; i++) {
      const a = w[i - 15]!;
      const b = w[i - 2]!;
      w[i] = w[i - 16]! + (turn(a, 7) ^ turn(a, 18) ^ (a >>> 3)) + w[i - 7]! + (turn(b, 17) ^ turn(b, 19) ^ (b >>> 10));
    }
    let [a, b, c, d, e, f, g, h] = state as unknown as [number, number, number, number, number, number, number, number];
    for (let i = 0; i < 64; i++) {
      const one = (h + (turn(e, 6) ^ turn(e, 11) ^ turn(e, 25)) + ((e & f) ^ (~e & g)) + K[i]! + w[i]!) | 0;
      const two = ((turn(a, 2) ^ turn(a, 13) ^ turn(a, 22)) + ((a & b) ^ (a & c) ^ (b & c))) | 0;
      [h, g, f, e, d, c, b, a] = [g, f, e, (d + one) | 0, c, b, a, (one + two) | 0];
    }
    [a, b, c, d, e, f, g, h].forEach((x, i) => (state[i] = state[i]! + x));
  }
  return [...state].map((x) => x.toString(16).padStart(8, "0")).join("");
}
