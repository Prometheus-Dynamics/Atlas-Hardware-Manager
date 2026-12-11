// A fresh app for each test: the UI bridge started on its own port with its own data directory,
// so every test sees the simulated devices from the beginning and no test sees another's state.
import { test as base, expect, type Page } from "@playwright/test";
import { spawn, type ChildProcess } from "node:child_process";
import { copyFileSync, existsSync, mkdtempSync, rmSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import { loadavg, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { LOAD_FACTOR } from "./load";
import { ONLINE_DOCS_BASE } from "../src/lib/docs/site/onlineDocs";

const BRIDGE = process.env.ATLAS_UI_BRIDGE ?? "";
// Set by scripts/ui-gate.sh, which starts the tests while it still builds the bridge: the file
// appears once this run's bridge is in place.
const READY = process.env.ATLAS_UI_BRIDGE_READY ?? "";
// Another built UI can be tested without touching dist/, which the app crate embeds.
const DIST = process.env.ATLAS_UI_DIST || resolve(import.meta.dirname, "../dist");

/** A flash-page state for `Bridge.ready`: the run's step `step` in one of `states` (by default any
 *  state it rests in: not pending or running) with at least `attempt` tries, the run's status in
 *  `status`, the disk write's status in `disk` and its phase in `phase`. Each that is given must hold. */
export type FlashReady = { step?: string; states?: string[]; attempt?: number; status?: string[]; disk?: string[]; phase?: string[] };

export type Bridge = {
  url: string;
  dataDir: string;
  /** Asks the core directly, as the test harness (not as a click). Used only to change the
   *  simulated world: unplug a board, bring it back. */
  call(name: string, args?: unknown): Promise<unknown>;
  /** Waits until the app is ready for the test to look (the bridge's `POST /ready`): the page's
   *  `answered.call` on `answered.id` answered `answered.count` times, and the open board `board`
   *  read again after that, answering, with the page holding that read (with `log`, a read whose
   *  log lines hold a line with those words; with `install_ended`, a read whose install has ended, as it ended). No time of its own: it waits as long
   *  as the app takes, and the test's timeout is the only bound. Answers every call's count so far,
   *  by `name` or `name id`. With `flash`, it waits instead for the flash page holding a view in that
   *  state (see `FlashReady`). */
  ready(ask?: { answered?: { call: string; id?: string; count: number }; board?: string; log?: string; install_ended?: boolean; flash?: FlashReady }): Promise<Record<string, number>>;
  stop(): Promise<void>;
};

export type Scene = "demo" | "empty" | "plain";

/** How many times shorter the bridge makes every wait between tries (`--retry-scale`): a job's
 *  backoff and the update feed's double from a tenth of the app's first wait to a tenth of its
 *  5 s cap. A test that needs the app's own waits says `test.use({ retryScale: 1 })`. */
export const RETRY_SCALE = 10;
/** The app's cap on a wait between tries (5 s), as a bridge with `scale` runs it. */
export const capMs = (scale: number = RETRY_SCALE) => 5000 / scale;

/** Starts the bridge. With `requestLog`, the bridge writes each request's begin and end there (see
 *  `--request-log`), so a request that stalls is seen from the server's side too. */
export async function startBridge(dataDir: string, scene: Scene = "demo", requestLog?: string, retryScale: number = RETRY_SCALE): Promise<Bridge> {
  if (!BRIDGE) throw new Error("ATLAS_UI_BRIDGE is not set: run scripts/ui-gate.sh");
  // Every start waits for this run's bridge, not only the tests on the `bridge` fixture: a test that starts its own
  // (on `browser` alone) once ran the previous run's binary while the new one was still building (2026-12-09).
  while (READY && !existsSync(READY)) await sleep(50);
  const extra = ["--retry-scale", String(retryScale), ...(requestLog ? ["--request-log", requestLog] : [])];
  const child: ChildProcess = spawn(BRIDGE, ["--dist", DIST, "--port", "0", "--data", dataDir, "--scene", scene, ...extra], {
    stdio: ["ignore", "pipe", "inherit"],
  });
  const url = await new Promise<string>((done, fail) => {
    let text = "";
    child.stdout!.on("data", (chunk) => {
      text += chunk;
      const found = /listening on (http:\/\/127\.0\.0\.1:\d+)/.exec(text);
      if (found) done(found[1]!);
    });
    child.once("exit", (code) => fail(new Error(`the bridge exited (${code}) before it listened`)));
  });
  return {
    url,
    dataDir,
    async call(name, args) {
      const reply = await (
        await fetch(`${url}/call`, {
          method: "POST",
          headers: { "Content-Type": "application/json", Origin: url },
          body: JSON.stringify({ name, args: args ?? null }),
        })
      ).json();
      if (reply.error !== undefined) throw new Error(reply.error);
      return reply.ok;
    },
    async ready(ask) {
      const reply = await (
        await fetch(`${url}/ready`, {
          method: "POST",
          headers: { "Content-Type": "application/json", Origin: url },
          body: JSON.stringify(ask ?? {}),
        })
      ).json();
      if (reply.error !== undefined) throw new Error(reply.error);
      return reply.ok.answered;
    },
    stop: () =>
      new Promise<void>((done) => {
        if (child.exitCode !== null) return done();
        child.once("exit", () => done());
        child.kill();
      }),
  };
}

export const test = base.extend<{ scene: Scene; retryScale: number; bridge: Bridge; app: Page }, { bridgeBuilt: void }>({
  // Once per worker: waits until the gate says this run's bridge is built. No timeout of its own:
  // a build that fails ends the gate, and the tests with it.
  bridgeBuilt: [
    async ({}, use) => {
      while (READY && !existsSync(READY)) await sleep(50);
      await use();
    },
    { scope: "worker", timeout: 0 },
  ],
  // The simulated world a test runs in: `test.use({ scene: "empty" })` for nothing plugged in.
  scene: ["demo", { option: true }],
  // How many times shorter the waits between tries are (see RETRY_SCALE).
  retryScale: [RETRY_SCALE, { option: true }],
  // A test that fails keeps, beside its output (and its trace), the bridge's request log and the
  // app's own log; a test that passes keeps neither.
  bridge: async ({ scene, retryScale, bridgeBuilt }, use, testInfo) => {
    void bridgeBuilt;
    const dataDir = mkdtempSync(join(tmpdir(), "atlas-e2e-"));
    const requestLog = testInfo.outputPath("bridge-requests.log");
    const bridge = await startBridge(dataDir, scene, requestLog, retryScale);
    await use(bridge);
    await bridge.stop();
    if (testInfo.status === testInfo.expectedStatus) {
      rmSync(requestLog, { force: true });
    } else {
      try {
        copyFileSync(join(dataDir, "state", "log", "atlas.log"), testInfo.outputPath("atlas.log"));
      } catch {
        // An app that never wrote its log leaves nothing to keep.
      }
    }
    rmSync(dataDir, { recursive: true, force: true });
  },
  // The page, opened on the app, with every console error and page error failing the test.
  // No test reaches the internet: the online docs (where the app plays walkthrough GIFs from) are unreachable unless
  // a test routes them itself; a page route set later wins over this one.
  context: async ({ context }, use) => {
    await context.route(`${ONLINE_DOCS_BASE}/**`, (route) => route.abort());
    await use(context);
  },
  app: async ({ page, bridge }, use) => {
    const problems: string[] = [];
    page.on("console", (message) => {
      // An unreachable online docs host is a state the docs page shows (the walkthrough's still), not a fault.
      const offlineDocs = message.text().startsWith("Failed to load resource") && message.location().url.startsWith(ONLINE_DOCS_BASE);
      // This computer's own networks came or went (a board on its USB restarts): Chromium ends what it was loading.
      const networkChanged = message.text().includes("net::ERR_NETWORK_CHANGED");
      if (message.type() === "error" && !offlineDocs && !networkChanged) problems.push(`console: ${message.text()}`);
    });
    page.on("pageerror", (error) => problems.push(`page error: ${error.message}`));
    await page.goto(bridge.url);
    await use(page);
    expect(problems, "the page logged errors").toEqual([]);
  },
});

export { expect };

/** Fails when the page scrolls or any element's box leaves the viewport (design language,
 *  "No page scroll, ever"). */
export async function expectNoOverflow(page: Page) {
  const report = await page.evaluate(() => {
    const root = document.documentElement;
    const out: string[] = [];
    if (root.scrollHeight > root.clientHeight || root.scrollWidth > root.clientWidth) {
      out.push(`the document scrolls: ${root.scrollWidth}x${root.scrollHeight} in ${root.clientWidth}x${root.clientHeight}`);
    }
    for (const element of document.querySelectorAll<HTMLElement>(".app *")) {
      const box = element.getBoundingClientRect();
      if (box.width === 0 || box.height === 0) continue;
      if (box.right > root.clientWidth + 0.5 || box.bottom > root.clientHeight + 0.5) {
        // A box cut off by a parent that hides overflow is not seen past the viewport.
        let clipped = false;
        for (let parent = element.parentElement; parent; parent = parent.parentElement) {
          const style = getComputedStyle(parent);
          const edge = parent.getBoundingClientRect();
          if (style.overflow !== "visible" && edge.right <= root.clientWidth + 0.5 && edge.bottom <= root.clientHeight + 0.5) {
            clipped = true;
            break;
          }
        }
        if (!clipped) out.push(`${element.tagName.toLowerCase()}.${element.className} leaves the viewport`);
      }
    }
    return out;
  });
  expect(report, "overflow").toEqual([]);
}

/** The three window sizes the design language is checked at. */
export const SIZES = [
  { width: 1024, height: 680 },
  { width: 1320, height: 860 },
  { width: 1830, height: 1030 },
] as const;

/** The demo world's records by the name each is shown under, and the id a call names it by. */
export const DEMO = {
  controller: { name: "sc-practice", id: "systemcore:9999" },
  radio: { name: "field-radio", id: "frc-radio:9999" },
  running: { name: "bench-a", id: "simulated:0123456789abcdef" },
  bootRom: { name: "bench-b", id: "rockchip-maskrom:usb-1-3" },
  recovery: { name: "bench-c", id: "sim-bench:SIM-REC-1" },
  offline: { name: "old-bench", id: "sim-bench:SIM-OLD-1" },
  disk: { name: "SD card 64 GB", id: "removable-disk:SIM-CARD-1" },
} as const;

/** Waits until the demo world has settled in the tree: every record found, named, and the old
 *  board gone offline. The robot's own device (the radio) is a row of the robot's screen and of
 *  the device list, not of the tree; its robot is. */
export async function demoSettled(page: Page) {
  const side = page.locator("aside.side");
  await settles(page, "the demo tree's six records", () => expect(side.locator("a.nav .dot")).toHaveCount(6, { timeout: SETTLE_MS }));
  await expect(side.locator(".sec")).toHaveText([
    "Devices",
    "Controllers",
    "Boards & Sensors",
    "Bootloaders",
    "Offline",
    "Disks",
    "Tools",
  ]);
  // A record shows its model ("board") until its name comes with the board's hello: a state the app reaches by
  // itself, so it is waited for as long as the records are (a gate at load once saw "board" past the default).
  for (const record of Object.values(DEMO)) {
    if (record !== DEMO.radio) await expect(side.getByText(record.name, { exact: true })).toBeVisible(SETTLE);
  }
}

/** The bound of a wait for the app's first state: 60 s on an idle computer, grown with the load per CPU as the
 *  test's own timeout is (load.ts), and half of it. */
export const SETTLE_MS = Math.round(60_000 * LOAD_FACTOR);

/** The bound of every wait on a state the app or the simulated world reaches by itself (a sample, a scan, a try): the
 *  state is what is waited for; the bound only stops a test that will never get there, and holds at a gate's load. */
export const SETTLE = { timeout: SETTLE_MS };

/** Runs `wait`; when it stops, adds the machine's load and what the page showed to its error. */
export async function settles(page: Page, what: string, wait: () => Promise<unknown>) {
  try {
    await wait();
  } catch (error) {
    const shown = await page.locator("body").innerText({ timeout: 2_000 }).catch(() => "(the page did not answer)");
    const load = loadavg().map((l) => l.toFixed(1)).join(" ");
    throw new Error(`${what}: not reached in ${SETTLE_MS / 1000} s at load ${load}; the page showed:\n${shown.slice(0, 1500)}\n${error}`);
  }
}

/** Does what `act` does to the board `id` (a click that makes the page's call `call` on it), then
 *  waits until the app is ready: that call answered, the board read again after it, and the page
 *  holding the read. What the page shows next is then asked with the usual wait, which covers only
 *  the page drawing it: a slow computer makes this wait longer, not the test fail. */
export async function acted(bridge: Bridge, call: string, id: string, act: () => Promise<void>) {
  const before = (await bridge.ready())[`${call} ${id}`] ?? 0;
  await act();
  await bridge.ready({ answered: { call, id, count: before + 1 }, board: id });
}

/** Holds the page's first snapshot back until the returned function is called: the app as it is
 *  before the core has answered. Every other call goes through. Set before the page is opened. */
export async function holdSnapshot(page: Page): Promise<() => void> {
  let release!: () => void;
  const held = new Promise<void>((done) => (release = done));
  await page.route("**/call", async (route) => {
    if ((route.request().postDataJSON() as { name?: string } | null)?.name === "snapshot") await held;
    await route.continue();
  });
  return release;
}
