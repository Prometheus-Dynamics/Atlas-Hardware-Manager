// The control sweep: every control a person can reach is operated once, and must do something. Each screen is opened on
// the simulated world; every visible, enabled control on it, and on each menu or dialog those controls open, is worked
// with the real pointer or keyboard. A control that leaves the page, the board and the computer as they were is dead; one
// under another element cannot be reached; one that raises a page error is broken. Any of the three is red, by name.
//
// A control "did something" when, after it, one of these happened that did not happen while the screen was left alone:
// a call to the core, another place in the app, a window, file picker, download, print or copy, or a change to a part
// of the page that does not change on its own. What changes on its own (live readings, a log) is watched first and not
// counted, so a live screen cannot hide a dead control.
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { test } from "@playwright/test";
import { DEMO, SETTLE, demoSettled, expect, startBridge, type Bridge } from "./bridge";
import { ONLINE_DOCS_BASE } from "../src/lib/docs/site/onlineDocs";

type Screen = {
  name: string;
  hash: string;
  /** The part of the page it covers; the rest is another screen's (the sidebar is `shell`'s). */
  scope: string;
  setup?: (bridge: Bridge) => Promise<unknown>;
  ready: (page: Page) => Promise<unknown>;
};

const BOARD = `#/board/${encodeURIComponent(DEMO.running.id)}`;
const vision = (bridge: Bridge) => bridge.call("sim.node", { helios_catalog: 3, helios: true, styx: true, calibration_target: true });
const board = (tab: string, within = `[data-workspace="${tab}"]`): Screen => ({
  name: `board ${tab}`,
  hash: `${BOARD}?tab=${tab}`,
  scope: ".main",
  setup: vision,
  ready: (page) => expect(page.locator(within).first()).toBeVisible(SETTLE),
});
const controller = (tab: string): Screen => ({
  name: `controller ${tab}`,
  hash: `#/systemcore/${encodeURIComponent(DEMO.controller.id)}`,
  scope: ".main",
  ready: async (page) => {
    // Its tabs are there once its software is.
    const installed = page.locator('[data-orion-state="installed"]');
    const install = page.locator("[data-controller-install]");
    await expect(installed.or(install).first()).toBeVisible(SETTLE);
    if (!(await installed.isVisible())) {
      await install.click();
      await expect(installed).toBeVisible(SETTLE);
    }
    await page.locator(`[data-sc-tab="${tab}"]`).click(SETTLE);
    await expect(page.locator(`[data-sc-tab="${tab}"]`)).toHaveClass(/\bon\b/, SETTLE);
  },
});
const main = (name: string, hash: string): Screen => ({
  name,
  hash,
  scope: ".main",
  ready: (page) => expect(page.locator(".main").first()).toBeVisible(SETTLE),
});

const SCREENS: Screen[] = [
  { ...main("shell", "#/devices"), scope: "aside.side, .titlebar" },
  main("devices", "#/devices"),
  main("telemetry grid", "#/dashboard"),
  main("color calibration", "#/color"),
  main("led studio", `#/leds/${encodeURIComponent(DEMO.running.id)}`),
  main("docs", "#/docs"),
  main("flash", "#/flash"),
  main("flash boot rom", `#/flash/${encodeURIComponent(DEMO.bootRom.id)}`),
  main("disk", `#/disk/${encodeURIComponent(DEMO.disk.id)}`),
  main("logs", "#/logs"),
  main("settings", "#/settings"),
  main("controller with nothing installed", `#/systemcore/${encodeURIComponent(DEMO.controller.id)}`),
  ...["overview", "hardware", "can", "orion", "logs", "updates"].map(controller),
  board("overview", ".main [data-board-heading]"),
  board("pipelines"),
  board("results", ".main [data-ws]"),
  board("depth3d", '[data-workspace="depth3d"]'),
  board("calibration", ".main [data-ws]"),
  board("addons", ".main [data-ws]"),
  board("hardware", ".main [data-ws]"),
  board("orion", ".main [data-ws]"),
  board("files", ".main [data-ws]"),
  board("logs", ".main [data-ws]"),
  board("slots", ".main [data-ws]"),
  board("terminal", ".main [data-ws]"),
];

/** A control that rightly does nothing here, and why. Nothing is listed without its reason. */
const EXPECTED: { screen: RegExp; control: RegExp; why: string }[] = [
  { screen: /^settings$/, control: /^button "Select All"$/, why: "every section is selected when the window opens" },
];

/** How deep an opened menu or dialog is followed: the control that opens it, and one that opens another from it. */
const DEPTH = 2;

/** `chosen`: it is the choice already made (a pressed segment, the open tab), so working it changes nothing. */
type Control = { key: string; kind: string; chosen: boolean };

/** Put in every page before it loads. */
function instrument() {
  const w = window as any;
  const calls: { text: string; at: number }[] = [];
  let left = 0;
  const signals: string[] = [];
  let moved = new Set<Node>();
  const alone = new WeakSet<Node>();
  let aloneCalls = new Set<string>();
  const fetched = window.fetch.bind(window);
  window.fetch = (input: any, init?: any) => {
    const url = String(input?.url ?? input);
    const body = typeof init?.body === "string" ? init.body : "";
    if (init?.method && init.method !== "GET") calls.push({ text: `${url} ${body}`, at: performance.now() });
    return fetched(input, init);
  };
  window.open = ((url: any) => (signals.push(`window ${url}`), null)) as any;
  window.print = () => void signals.push("print");
  window.confirm = () => (signals.push("confirm"), true);
  window.prompt = () => (signals.push("prompt"), null);
  if (navigator.clipboard) navigator.clipboard.writeText = async () => void signals.push("copy");
  const start = () => {
    new MutationObserver((list) => {
      for (const m of list) {
        // The sweep's own marks and a hover's title are not effects.
        if (m.attributeName?.startsWith("data-sweep")) continue;
        moved.add(m.target);
        for (const node of [...m.addedNodes, ...m.removedNodes]) moved.add(node);
      }
    }).observe(document.documentElement, { subtree: true, childList: true, attributes: true, characterData: true });
  };
  if (document.documentElement) start();
  else document.addEventListener("readystatechange", start, { once: true });

  const SELECTOR =
    'button, a[href], select, textarea, summary, input:not([type="hidden"]), [role="button"], [role="tab"], [role="switch"], [role="checkbox"], [role="radio"], [role="menuitem"], [role="option"], [role="slider"], [contenteditable="true"]';
  const named = (el: HTMLElement) => {
    const text = (
      el.getAttribute("aria-label") ||
      (el as HTMLInputElement).placeholder ||
      (el.matches("select") ? "" : el.innerText) ||
      el.closest("label")?.innerText ||
      el.title ||
      ""
    )
      .replace(/\s+/g, " ")
      .trim()
      .slice(0, 60);
    const data = [...el.attributes]
      .filter((a) => a.name.startsWith("data-") && !a.name.startsWith("data-sweep") && !/state|on$/.test(a.name))
      .map((a) => (a.value ? `${a.name}=${a.value}` : a.name))
      .slice(0, 2)
      .join(" ");
    return `${text}${data ? ` [${data}]` : ""}`.replace(/-?\d+(\.\d+)?/g, "#");
  };
  const layers = () => [...document.querySelectorAll<HTMLElement>('[role="dialog"], dialog[open], [role="menu"], [role="listbox"], .palette, .modal')].filter((l) => l.checkVisibility());
  // How a control itself looks: its state, whatever else changes it on its own.
  const of = (own: string) => {
    const el = [...document.querySelectorAll("[data-sweep]")].find((e) => e.getAttribute("data-sweep") === own) as HTMLInputElement | undefined;
    return el ? JSON.stringify([el.className, el.checked, el.value, el.getAttribute("aria-checked"), el.getAttribute("aria-pressed"), el.getAttribute("aria-expanded")]) : "";
  };
  let look = "";
  w.__sweep = {
    /** The controls now: those of `scope`, and those of any open menu or dialog, each by a name that stays. */
    list(scope: string) {
      const roots = [...document.querySelectorAll<HTMLElement>(scope), ...layers()];
      const count = new Map<string, number>();
      const seen = new Set<Element>();
      const out: { key: string; kind: string; chosen: boolean }[] = [];
      document.querySelectorAll("[data-sweep]").forEach((el) => el.removeAttribute("data-sweep"));
      for (const root of roots) {
        for (const el of root.querySelectorAll<HTMLElement>(SELECTOR)) {
          if (seen.has(el)) continue;
          seen.add(el);
          const box = el.getBoundingClientRect();
          if (!el.checkVisibility({ opacityProperty: true, visibilityProperty: true }) || box.width < 2 || box.height < 2) continue;
          if ((el as HTMLButtonElement).disabled || el.getAttribute("aria-disabled") === "true" || (el as HTMLInputElement).readOnly) continue;
          if (getComputedStyle(el).pointerEvents === "none") continue;
          const type = el.tagName === "INPUT" ? `input:${(el as HTMLInputElement).type}` : (el.getAttribute("role") ?? el.tagName.toLowerCase());
          const base = `${type} "${named(el)}"`;
          const n = (count.get(base) ?? 0) + 1;
          count.set(base, n);
          const key = n === 1 ? base : `${base} #${n}`;
          el.setAttribute("data-sweep", key);
          const chosen =
            (el as HTMLInputElement).type === "radio"
              ? (el as HTMLInputElement).checked
              : ["aria-checked", "aria-pressed", "aria-selected", "aria-current"].some((a) => !["", "false", null].includes(el.getAttribute(a))) || [el, el.parentElement].some((e) => /(^| )(on|active|sel|selected)( |$)/.test(String(e?.className)));
          out.push({ key, kind: type, chosen });
        }
      }
      return out;
    },
    /** What changed since the screen opened, left alone, is what changes on its own. */
    leave() {
      for (const node of moved) alone.add(node);
      for (const call of calls) aloneCalls.add(call.text.replace(/\d+/g, "#"));
      this.reset();
    },
    /** The calls that opening the screen made (an install it needed) are not ones the page makes on its own. */
    opened() {
      calls.length = 0;
    },
    /** From here on, what changes is the next control's. */
    reset(own = "") {
      look = of(own);
      moved = new Set();
      calls.length = 0;
      signals.length = 0;
      left = performance.now();
    },
    /** What happened since `reset`, in words; none when nothing did. `own` is the control itself. */
    happened(own: string) {
      const out = [...signals];
      if (own && of(own) !== look) out.push("the control");
      // A call the page also makes on its own (a refresh) is the control's when it comes with the click.
      for (const { text, at } of calls) if (at - left < 120 || !aloneCalls.has(text.replace(/\d+/g, "#"))) out.push(`call ${text.slice(0, 120)}`);
      const el = [...document.querySelectorAll("[data-sweep]")].find((e) => e.getAttribute("data-sweep") === own);
      for (const node of moved) {
        if (alone.has(node)) continue;
        let within: Node | null = node;
        let inAlone = false;
        while (within) {
          if (alone.has(within) && within !== document.body && within !== document.documentElement && within.contains(node) && within !== node) {
            inAlone = !(within as Element).contains(el ?? null);
            if (inAlone) break;
          }
          within = within.parentNode;
        }
        if (inAlone) continue;
        out.push(el && el.contains(node) ? "the control" : `${node.nodeName.toLowerCase()}.${(node as Element).className ?? ""}`.slice(0, 80));
        break;
      }
      return out;
    },
  };
}

test.describe.configure({ mode: "parallel" });

for (const screen of SCREENS) {
  test(`every control of ${screen.name} does something`, { tag: "@controls" }, async ({ page }, testInfo) => {
    test.skip(process.env.ATLAS_CONTROLS === undefined, "the sweep runs on its own: ATLAS_CONTROLS=1");
    test.setTimeout(30 * 60_000);
    await page.addInitScript(instrument);
    await page.route(`${ONLINE_DOCS_BASE}/**`, (route) => route.abort());

    let dataDir = "";
    let bridge: Bridge | undefined;
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));
    page.on("console", (message) => {
      if (message.type() === "error" && !message.text().startsWith("Failed to load resource")) errors.push(message.text());
    });
    let outside: string[] = [];
    page.on("dialog", (dialog) => (outside.push(`dialog ${dialog.message()}`), void dialog.accept().catch(() => {})));
    page.on("filechooser", () => outside.push("file picker"));
    page.on("download", () => outside.push("download"));

    const restart = async () => {
      await bridge?.stop();
      if (dataDir) rmSync(dataDir, { recursive: true, force: true });
      dataDir = mkdtempSync(join(tmpdir(), "atlas-sweep-"));
      bridge = await startBridge(dataDir);
      await page.goto(bridge.url);
      await demoSettled(page);
      await screen.setup?.(bridge);
    };
    const list = () => page.evaluate((scope) => (window as any).__sweep.list(scope) as Control[], screen.scope);
    /** The screen as it opens, with nothing pending of its own. */
    const open = async () => {
      for (let attempt = 1; ; attempt++) {
        try {
          if (!bridge) await restart();
          await page.goto("about:blank");
          await page.goto(`${bridge!.url}/${screen.hash}`);
          await screen.ready(page);
          break;
        } catch (error) {
          // What an earlier control did to the simulated world can keep the screen away (a removed slot, a reboot).
          if (attempt === 2) throw error;
          await restart();
        }
      }
      // Settled: the same controls twice running.
      let last = "";
      for (let i = 0; i < 20; i++) {
        const now = JSON.stringify(await list());
        if (now === last) break;
        last = now;
        await page.waitForTimeout(250);
      }
    };
    const at = (key: string) => page.locator(`[data-sweep="${key.replace(/["\\]/g, "\\$&")}"]`).first();

    /** Works one control as a person does; answers what happened. */
    const work = async (control: Control): Promise<{ what: string[]; covered?: string }> => {
      await list();
      const el = at(control.key);
      await el.scrollIntoViewIfNeeded({ timeout: 3000 });
      const url = page.url();
      outside = [];
      if (/^input:(text|search|number|email|password|url|tel)|^textarea/.test(control.kind)) {
        const before = await el.inputValue();
        await page.evaluate((own) => (window as any).__sweep.reset(own), control.key);
        await el.fill(control.kind === "input:number" ? String(Number(before || "0") + 1) : `${before}a`, { timeout: 3000 });
        await el.press("Tab");
        // What it holds is its effect: the page keeps what was typed, or puts it right.
        return { what: ["typed"] };
      }
      if (control.kind === "select") {
        const options = await el.locator("option:not([disabled])").evaluateAll((all) => all.map((o) => (o as HTMLOptionElement).value));
        const now = await el.inputValue();
        const other = options.find((value) => value !== now);
        if (other === undefined) return { what: ["only one choice"] };
        await page.evaluate((own) => (window as any).__sweep.reset(own), control.key);
        await el.selectOption(other);
      } else if (control.kind === "input:color") {
        // The chooser is the system's own; what it gives back is the value.
        await page.evaluate((own) => (window as any).__sweep.reset(own), control.key);
        await el.fill((await el.inputValue()) === "#3366cc" ? "#cc6633" : "#3366cc");
      } else if (control.kind === "input:range" || control.kind === "slider") {
        await page.evaluate((own) => (window as any).__sweep.reset(own), control.key);
        await el.focus();
        await el.press("ArrowRight");
        await el.press("ArrowRight");
        await el.press("ArrowLeft");
      } else {
        try {
          await el.hover({ timeout: 3000 });
        } catch (error) {
          const words = String(error);
          const by = /(<[^\n]+) (?:from|intercepts)/.exec(words)?.[1];
          return { what: [], covered: by ?? words.split("\n")[0]! };
        }
        // What the pointer over it does (a hint, a highlight) is not what the click does.
        await page.waitForTimeout(200);
        await page.evaluate((own) => (window as any).__sweep.reset(own), control.key);
        await page.mouse.down();
        await page.mouse.up();
      }
      for (let i = 0; i < 30; i++) {
        // A handle may be for dragging: after the click, the same spot is dragged a little.
        if (i === 10 && !/^(input:range|select)/.test(control.kind)) {
          const box = await el.boundingBox().catch(() => null);
          if (box) {
            const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
            await page.mouse.move(x, y);
            await page.mouse.down();
            await page.mouse.move(x + 24, y + 16, { steps: 4 });
            await page.mouse.up();
          }
        }
        if (page.url() !== url) return { what: [`opened ${page.url().split("#")[1] ?? page.url()}`] };
        const inside = await page.evaluate((own) => (window as any).__sweep.happened(own) as string[], control.key).catch(() => ["another page"]);
        const what = [...outside, ...inside];
        if (what.length > 0) return { what };
        await page.waitForTimeout(50);
      }
      return { what: [] };
    };

    const findings: string[] = [];
    const worked: Record<string, string> = {};
    const tried = new Set<string>();
    type Job = { path: Control[]; control: Control };
    const queue: Job[] = [];

    const alone = async () => {
      await page.evaluate(() => (window as any).__sweep.opened());
      await page.waitForTimeout(2500);
      await page.evaluate(() => (window as any).__sweep.leave());
    };
    try {
      await open();
      const first = await list();
      let here = JSON.stringify(first.map((c) => c.key));
      await alone();
      for (const control of first) {
        tried.add(control.key);
        queue.push({ path: [], control });
      }
      let clean = true;
      while (queue.length > 0) {
        const { path, control } = queue.shift()!;
        const name = [...path.map((c) => c.key), control.key].join(" > ");
        if (!clean || path.length > 0) {
          await open();
          await alone();
          for (const step of path) await work(step).catch(() => undefined);
          if (path.length > 0) await page.waitForTimeout(400);
        }
        const before = await list();
        if (!before.some((c) => c.key === control.key)) {
          // It comes and goes with the simulated world; said, not judged.
          worked[name] = "not there any more";
          clean = false;
          continue;
        }
        const errorsBefore = errors.length;
        let result: Awaited<ReturnType<typeof work>>;
        try {
          result = await work(control);
        } catch (error) {
          result = { what: [], covered: String(error).split("\n")[0]! };
        }
        const expected = EXPECTED.find((e) => e.screen.test(screen.name) && e.control.test(control.key));
        // Gone between being listed and being worked (its name is a value that moved on): not a control to judge.
        if (result.covered?.includes("Timeout") && !(await list()).some((c) => c.key === control.key)) result = { what: ["not there any more"] };
        if (result.covered) findings.push(`cannot be reached: ${name} (${result.covered})`);
        else if (result.what.length === 0 && !expected && !before.find((c) => c.key === control.key)!.chosen) findings.push(`does nothing: ${name}`);
        if (errors.length > errorsBefore) findings.push(`page error: ${name}: ${errors.slice(errorsBefore).join(" | ").slice(0, 300)}`);
        worked[name] = result.covered ?? (result.what.join("; ") || (expected ? `expected: ${expected.why}` : control.chosen ? "already chosen" : "NOTHING"));

        // The controls it brought up are worked too, through it.
        const after = await list().catch(() => [] as Control[]);
        const moved = page.url().split("#")[1] !== screen.hash.slice(1);
        // A tab opens a screen of its own, which is in the list above.
        if (!moved && path.length < DEPTH && !/\[data-(ws|sc-tab)=/.test(control.key)) {
          const had = new Set(before.map((c) => c.key));
          for (const fresh of after) {
            if (had.has(fresh.key) || tried.has(fresh.key)) continue;
            tried.add(fresh.key);
            queue.push({ path: [...path, control], control: fresh });
          }
        }
        clean = !moved && path.length === 0 && JSON.stringify(after.map((c) => c.key)) === here;
        if (!clean && queue.length > 0 && queue[0]!.path.length === 0) {
          await open();
          here = JSON.stringify((await list()).map((c) => c.key));
          await alone();
          clean = true;
        }
      }
    } finally {
      await bridge?.stop();
      rmSync(dataDir, { recursive: true, force: true });
      const out = process.env.ATLAS_CONTROLS_OUT;
      if (out) writeFileSync(join(out, `${screen.name.replace(/\W+/g, "-")}.json`), JSON.stringify({ screen: screen.name, findings, worked }, null, 1));
    }
    testInfo.annotations.push({ type: "controls", description: String(Object.keys(worked).length) });
    console.log(`${screen.name}: ${Object.keys(worked).length} controls worked, ${findings.length} findings`);
    expect(findings, `${Object.keys(worked).length} controls of ${screen.name}`).toEqual([]);
  });
}
