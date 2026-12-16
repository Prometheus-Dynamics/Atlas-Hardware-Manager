// A board that says nothing. Every page is opened against a world in which each device is there and not one of them
// reports a reading: the device list has their names, every value in it is null, and every call is refused. Nothing
// reading-shaped may then be on the page: no number, no state word, no green light. What a board does not say shows as
// "—", or is not drawn (the user, 2026-12-10).
//
// Any text with a digit in it, or that is a state word, fails, unless ALLOWED names it and says why it is not a reading.
import type { Page } from "@playwright/test";
import { DEMO, SETTLE, expect, test } from "./bridge";

const ID = DEMO.running.id;
const BOARD = `#/board/${encodeURIComponent(ID)}`;
const CONTROLLER = `#/systemcore/${encodeURIComponent(DEMO.controller.id)}`;

/** Where, and the part of the page that shows a device's values. */
type Screen = { name: string; hash: string; scope?: string; open?: (page: Page) => Promise<unknown> };
const SCREENS: Screen[] = [
  { name: "devices", hash: "#/devices" },
  { name: "telemetry grid", hash: "#/dashboard" },
  { name: "telemetry grid window", hash: "#/dashboard-win", scope: ".app" },
  { name: "color calibration", hash: "#/color" },
  { name: "led studio", hash: `#/leds/${encodeURIComponent(ID)}` },
  { name: "flash", hash: "#/flash" },
  { name: "flash board", hash: `#/flash/${encodeURIComponent(ID)}` },
  { name: "flash boot rom", hash: `#/flash/${encodeURIComponent(DEMO.bootRom.id)}` },
  { name: "disk", hash: `#/disk/${encodeURIComponent(DEMO.disk.id)}` },
  { name: "settings", hash: "#/settings", scope: '[data-panel="orion-nt4"]' },
  { name: "stream window", hash: `#/stream/${encodeURIComponent(ID)}`, scope: ".app" },
  { name: "terminal window", hash: `#/terminal/${encodeURIComponent(ID)}`, scope: ".app" },
  ...["overview", "hardware", "can", "orion", "logs", "updates"].map((tab) => ({
    name: `controller ${tab}`,
    hash: CONTROLLER,
    open: async (page: Page) => {
      const button = page.locator(`[data-sc-tab="${tab}"]`);
      if (await button.isVisible().catch(() => false)) await button.click();
    },
  })),
  ...["overview", "pipelines", "results", "depth3d", "field", "calibration", "addons", "hardware", "orion", "files", "logs", "slots", "terminal"].map((tab) => ({
    name: `board ${tab}`,
    hash: `${BOARD}?tab=${tab}`,
  })),
];

/** What may be shown with a digit or as a state word although no board said it, and why that is not a reading. */
const VALUELESS = "lists its devices, with no value";
const ALLOWED: { screen: RegExp; text: RegExp; why: string; only?: Silence }[] = [
  // What Atlas itself knows: where it reached a device, when, and that it is there.
  { screen: /^(devices|board |disk$|controller |stream window|settings)/, text: /^text: .*(\b\d+\.\d+\.\d+\.\d+\b|USB \d-\d|:SIM-CARD-1|simulated:\w+)/, why: "the address Atlas reached it at" },
  { screen: /^devices$/, text: /^text: (\d+ devices|Last seen \d\d:\d\d)$/, why: "Atlas's own list, and when it last saw each" },
  { screen: /^board /, text: /^green: \.dot\.ok\.pulse\S* in div bench-a$/, why: "the board's presence: Atlas reaches it" },
  { screen: /^flash board$/, text: /^green: bench-a/, why: "the same presence, where the board is picked" },
  { screen: /^controller /, text: /^text: (:5808|Open .* \(:\d+\)|USB \/ Ethernet · SSH :22|Probing Orion :9200 & SSH…|orion\+tcp:\/\/\S+)$/, why: "the ports Atlas tries" },
  { screen: /^controller /, text: /^green: (Orion live|Gateway active|\d+ Lemnos sensors)$|^state: Running$/, why: "its Orion answered, and said so", only: VALUELESS },
  // Names and labels.
  { screen: /./, text: /^text: .*\b(3D|2D|NT4|NetworkTables 4)\b/, why: "a name" },
  { screen: /^board orion$|^controller orion$/, text: /^text: [a-z.]+\/1$/, why: "a contract's name", only: VALUELESS },
  { screen: /^flash/, text: /^text: Step [1-4]$/, why: "the steps of the flash" },
  {
    screen: /^flash boot rom$/,
    text: /^text: (1 < li 1 Check file|2 < li 2 USB device|3 < li 3 Startup|4 < li 4 Connect|5 < li 5 Write & verify|6 < li 6 First boot)$/,
    why: "the six numbered steps Atlas lists before a bootloader flash starts",
  },
  { screen: /^board calibration$/, text: /^(text: [1-4] < button.*|text: Capture \(0\)|field: \d+ < label (Bumper|Wheelbase|Frame) .*)$/, why: "its steps, the pictures taken, and the robot's size as the person gave it" },
  // Counts of what is on the page, when the board did list it.
  { screen: /^board |^controller /, text: /^text: (\d+|\d+ (devices|drivers|cards|subsystems|topics|events|lines|resources|boards|Orion resources|Lemnos sensors)|— Orion actions.*|\d+ Orion actions.*|— pkgs · 0 boards|Live 1\.2 s)( <.*)?$/, why: "how many the board listed, and how often they are read", only: VALUELESS },
  { screen: /^controller can$/, text: /^text: can_s[04]$/, why: "the buses' names", only: VALUELESS },
  { screen: /^controller logs$/, text: /^text: 0 lines$/, why: "Atlas's own log of this controller" },
  { screen: /^board pipelines$/, text: /^text: 79 < button/, why: "the node library, which is Atlas's" },
  // What a person set, and the scales they set it on.
  { screen: /^telemetry grid/, text: /^(field: 12×8|text: (0|100|-?\d+°|0–1[45]|· !12|\d+s)( <.*)?)$/, why: "the dashboard's own layout, scales and limits" },
  { screen: /^led studio$/, text: /./, why: "the light design being drawn; what the ring has is the chip by the title, checked below" },
  { screen: /^board hardware$/, text: /^text: (\d+|\d+ %|500 ms · fade)( <.*)?$/, why: "the ring editor's own drawing", only: VALUELESS },
  { screen: /^color calibration$/, text: /^(field: (0°|Macbeth 24 \(6×4\)|bench-a \(1 cam\))|text: Click-and-drag on video .*|text: ([\d.]+×|[\d.]+ K)( <.*)?)$/, why: "the colour chart and its sliders" },
  { screen: /^board (field|results|depth3d)$/, text: /^((field|text): FRC 2026 REBUILT( \(Welded\))?( \(32\))?|text: · FIELD SPACE · 32 tags ·)$/, why: "the field's published map" },
];

/** A device the board lists with a reading of each of `names`, and says no value for one of them. */
const device = (name: string, kind: string, contracts: string[], names: string[]) => ({
  name,
  shown: name.replace("lemnos.", ""),
  bus: null,
  kind,
  state: null,
  reason: null,
  health: null,
  health_reason: null,
  contracts,
  listed: true,
  not_answering_for: null,
  readings: names.map((reading) => ({
    name: reading,
    number: null,
    text: null,
    unit: null,
    kind: null,
    item: "value",
    low: null,
    high: null,
    warn_low: null,
    warn_high: null,
    settable: false,
    history: [],
  })),
});
const HARDWARE = [
  device("lemnos.orientation", "imu", ["orientation/1"], ["roll", "pitch", "yaw"]),
  device("lemnos.imu", "imu", ["imu/1"], ["accel_x", "accel_y", "accel_z", "gyro_x", "gyro_y", "gyro_z"]),
  device("lemnos.stats", "system", ["system.stats/1"], ["cpu_busy", "mem_total_kib", "mem_available_kib", "load_one"]),
  device("lemnos.soc", "thermal", ["thermal/1"], ["temperature"]),
  device("lemnos.power", "power", ["power/1"], ["voltage", "current", "power"]),
  device("lemnos.storage", "storage", ["system.storage/1"], ["used_permille", "total_kib", "available_kib"]),
  device("lemnos.net", "system", ["system.netdev/1"], ["carrier", "rx_bytes", "tx_bytes"]),
  device("lemnos.can", "system", ["system.netdev/1"], ["is_can", "can_state", "can_bitrate", "rx_packets", "tx_packets"]),
  device("lemnos.usb", "usb", ["power.switch/1"], ["on"]),
  device("lemnos.fan", "fan", ["pwm/1"], ["duty", "rpm"]),
  device("lemnos.ring", "led", ["pixels/1"], ["brightness", "pixel_count"]),
];
const VIEW = {
  id: ID,
  reach: "orion",
  read: 1,
  read_ms: 0,
  said: null,
  connection: { live: true },
  hardware: HARDWARE,
  health: { status: "unknown", ok_count: 0, total_count: HARDWARE.length, issues: [], held: [] },
  cameras: [{ id: "topic:styx.front.preview:preview", name: "front", kind: "topic", topic: "styx.front.preview", field: "preview", styx: { camera: "front", processed: null, state: null } }],
  ring: { resource: "lemnos.ring", contract: "pixels/1", pixel_count: null, pixels: null, brightness: null, locating: null, layer: null, state: null, pattern: null, look: null, state_source: "not_reported" },
  can_locate: false,
  board_settings: null,
  logs: [],
  logs_missed: 0,
  actions: [],
  slots: { state: "not-reported" },
};

type Silence = "lists its devices, with no value" | "is not read at all" | "never answers";

/** The app's core, with every device silent. The topics that are the app's own (what it is doing itself) are real. The
 *  page's own `fetch` is what is changed: Playwright's routes would stand between the page and all its files too. */
async function silence(page: Page, kind: Silence) {
  // The controller's Orion answers, and its devices say no value.
  const controllerSays: Record<string, unknown> = {
    "controller.status": {
      id: DEMO.controller.id,
      host: "controller",
      orion_installed: null,
      orion_version: null,
      orion_reachable: true,
      gateway: true,
      node: { name: "controller", state: null, clock: null, recovery_why: null },
      resources: [],
      products: [],
      boards_behind: [],
      hardware: HARDWARE,
      hardware_error: null,
      ssh_error: "refused",
    },
    "controller.hardware": { hardware: HARDWARE, hardware_error: null, ts_ms: 0 },
  };
  const says = kind === "lists its devices, with no value" ? controllerSays : {};
  const view = kind === "lists its devices, with no value" ? { [`board:${ID}`]: VIEW } : {};
  const OWN = ["inventory", "scan", "jobs", "settings", "trust", "app.notices", "update", "usb_gateway", "local_server", "device_ports"];
  await page.addInitScript(
    ({ says, view, own, hangs }) => {
      const real = window.fetch.bind(window);
      const never = new Promise<Response>(() => {});
      const quiet = (topics: Record<string, any>) => {
        const out: Record<string, any> = Object.fromEntries(Object.entries(topics).filter(([name]) => own.includes(name)));
        const inventory = out["inventory"];
        if (inventory) {
          inventory.activity = [];
          for (const d of inventory.devices) {
            d.identity.versions = {};
            d.identity.attributes = {};
            d.identity.model = null;
            d.identity.lemnos = { state: "absent" };
            Object.assign(d, { model_name: null, serial: null, ip: null, mdns_host: null, app_url: null, default_version: null, last_seen_ms: Date.now() });
            delete d.orion_ready;
          }
          for (const robot of inventory.robots) robot.team = null;
        }
        return { ...out, ...view };
      };
      window.fetch = async (what, init) => {
        const path = String(what);
        if (path.startsWith("/updates")) return never;
        if (path !== "/call") return real(what, init);
        const { name } = JSON.parse(String(init?.body)) as { name: string };
        if (name in says) return Response.json({ ok: says[name] });
        if (name !== "snapshot") return hangs ? never : Response.json({ error: "the board said nothing" });
        const reply = await (await real(what, init)).json();
        reply.ok.topics = quiet(reply.ok.topics);
        return Response.json(reply);
      };
    },
    { says, view, own: OWN, hangs: kind === "never answers" },
  );
}

/** The reading-shaped things a person sees inside `scope`, each as `what: text`. */
async function readings(page: Page, scope: string): Promise<string[]> {
  return page.evaluate((scope) => {
    const WORD =
      /^(ok|good|healthy|health ok|nominal|running|active|live|connected|streaming|tracking|idle|ready|on|off|synced|synced with board|up to date|update available|installed|passed|verified|solved|locked|done|yes|no|true|false|stopped|fused|valid|charging|kept)$/i;
    const seen = (el: Element | null) => {
      if (!el) return false;
      const box = el.getBoundingClientRect();
      return box.width > 0 && box.height > 0 && (el as HTMLElement).checkVisibility({ opacityProperty: true, visibilityProperty: true });
    };
    const out = new Set<string>();
    const where = (el: Element) => {
      const near = el.closest("button, label, header, tr, li, [data-panel], [class*=card], [class*=tile], [class*=row]") ?? el.parentElement ?? el;
      return `${near.tagName.toLowerCase()} ${near.textContent?.replace(/\s+/g, " ").trim().slice(0, 60)}`;
    };
    for (const root of document.querySelectorAll(scope)) {
      const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      for (let node = walk.nextNode(); node; node = walk.nextNode()) {
        const el = node.parentElement;
        const text = (node.textContent ?? "").replace(/\s+/g, " ").trim();
        if (!text || !el || el.closest("option, script, style, textarea") || !seen(el)) continue;
        // A control's own name is a choice, not a state: "On" and "Off" of a switch.
        const control = el.closest('button, a, label, [role="tab"], [role="radio"]');
        // A bare number says where it is.
        const bare = /^[\d.,+-]+$/.test(text);
        if (/\d/.test(text)) out.add(`text: ${text}${bare ? ` < ${where(el)}` : ""}`);
        else if (!control && WORD.test(text)) out.add(`state: ${text}`);
      }
      for (const el of root.querySelectorAll<HTMLInputElement>("input, select, textarea")) {
        if (!seen(el) || ["checkbox", "radio", "file", "color", "range"].includes(el.type)) continue;
        const value = el instanceof HTMLSelectElement ? (el.selectedOptions[0]?.text ?? "") : el.value;
        const bare = /^[\d.,+-]+$/.test(value.trim());
        if (/\d/.test(value) || WORD.test(value.trim())) out.add(`field: ${value.trim()}${bare ? ` < ${where(el)}` : ""}`);
      }
      for (const el of root.querySelectorAll<HTMLElement>(".dot.ok, .chip.ok")) {
        if (!seen(el)) continue;
        const said = (el.closest(".chip, .tile, .tr, button, a, header, .ph") ?? el).textContent?.replace(/\s+/g, " ").trim().slice(0, 80);
        out.add(`green: ${said || `.${[...el.classList].filter((c) => !c.startsWith("s-")).join(".")} in ${where(el)}`}`);
      }
    }
    return [...out];
  }, scope);
}

// The pages in five parts, each its own test: all of them in one, the 3D ones drawn in software on CI, took up to
// 2.4 min of its 2.1 (CI runs 48748190895, 48755344984).
const PARTS = 5;
for (const kind of ["lists its devices, with no value", "is not read at all", "never answers"] as const) for (let part = 0; part < PARTS; part++) {
  test(`no page shows a value when the board ${kind} (pages, part ${part + 1} of ${PARTS})`, async ({ page, bridge }) => {
    const broken: string[] = [];
    page.on("pageerror", (error) => broken.push(error.message));
    // The world is looked at once it has settled: a device found late would be missing from every page.
    await page.goto(bridge.url);
    await expect(page.locator("aside.side").getByText(DEMO.running.name, { exact: true })).toBeVisible(SETTLE);
    await expect(page.locator("aside.side").getByText(DEMO.disk.name, { exact: true })).toBeVisible(SETTLE);
    await silence(page, kind);

    const found: string[] = [];
    for (const screen of SCREENS.filter((_, at) => at % PARTS === part)) {
      await page.goto("about:blank");
      await page.goto(`${bridge.url}/${screen.hash}`);
      await expect(page.locator(".app").first()).toBeVisible(SETTLE);
      await expect(page.locator(".main, .app.solo").first()).toBeVisible(SETTLE);
      await screen.open?.(page);
      // Long enough for a page to give up waiting and show what it shows instead.
      await page.waitForTimeout(1200);
      const scope = screen.scope ?? ".main";
      for (const what of await readings(page, scope)) {
        if (ALLOWED.some((a) => (a.only ?? kind) === kind && a.screen.test(screen.name) && a.text.test(what))) continue;
        found.push(`${screen.name} | ${what}`);
      }
      // The light design has its own numbers; what the board's ring has is this one chip.
      if (screen.name === "led studio") await expect(page.locator(".led-title .chip").first()).toHaveText("— RGBW");
      for (const error of broken.splice(0)) found.push(`${screen.name} | page error: ${error}`);
    }
    expect(found, "shown, and no board said it").toEqual([]);
  });
}
