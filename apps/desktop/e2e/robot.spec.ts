// F6 Controller (SystemCore) management E2E: gated overlays before Orion install, one-click
// Install Orion unlocking live resources & products, product .ipk install/remove, flashing
// boards behind controller, inline-confirmed Orion removal, and zero overflow across all 3 sizes.
import { readFileSync } from "node:fs";
import { DEMO, SETTLE, SIZES, demoSettled, expect, expectNoOverflow, test } from "./bridge";
import { describeRun, renderer, sampleSlice, sliceSpan } from "./conditions";

test("F6 controller screen shows clean Orion setup, installs Orion one-click, manages products & gateway boards, and removes Orion cleanly", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
  await expect(app.locator("header.top h1")).toHaveText(DEMO.controller.name);
  await expect(app.locator('[data-orion-state="absent"]')).toBeVisible();
  await expect(app.locator('[data-panel="controller-setup"]')).toBeVisible();
  await expect(app.locator('[data-panel="controller-products"]')).toHaveCount(0);

  // One-click Install Orion (zero file picker!) unlocks live resources, products, and gateway boards.
  await app.locator("[data-controller-install]").click();
  await expect(app.locator('[data-orion-state="installed"]')).toBeVisible();
  await expect(app.locator('[data-panel="controller-setup"]')).toHaveCount(0);
  await expect(app.locator('[data-panel="controller-products"]')).toContainText("gateway");
  await expect(app.locator('[data-behind-board="1-1"]')).toBeVisible();

  // Install and remove a product .ipk package.
  const prod = app.locator('[data-product="controller-vision-bridge"]');
  await prod.getByRole("button", { name: "Install" }).click();
  await expect(prod.getByRole("button", { name: "Remove" })).toBeVisible();
  await prod.getByRole("button", { name: "Remove" }).click();
  await expect(prod.getByRole("button", { name: "Install" })).toBeVisible();

  // Flash board behind the controller.
  await app.locator('[data-flash-behind="1-1"]').click();
  await expect(app.locator("[data-controller-notice]")).toContainText("port 1-1");

  // Remove Orion with inline confirmation (no layout shift).
  await app.locator("[data-controller-remove]").click();
  await expect(app.locator("[data-controller-remove-confirm]")).toBeVisible();
  await app.locator("[data-controller-remove-confirm]").click();
  await expect(app.locator('[data-orion-state="absent"]')).toBeVisible();
  await expect(app.locator('[data-panel="controller-setup"]')).toBeVisible();
});

// A controller whose hardware cannot be read says why where the hardware would be, on the overview and the Hardware
// tab, instead of a spinner or a blank list (Lemnos read the SystemCore healthy while Atlas showed nothing,
// 2026-12-05). Once the read gets through, the readings show.
const REASON = "orion+tcp://10.99.99.2:9200 was not read: no session: the node does not answer";
for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });
    test(`a hardware read that fails says why on the controller page (${colorScheme})`, async ({ app, bridge }) => {
      await bridge.call("sim.controller_hardware_problem", { id: DEMO.controller.id, reason: REASON });
      await demoSettled(app);
      await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
      await app.locator("[data-controller-install]").click();
      await expect(app.locator('[data-orion-state="installed"]')).toBeVisible();
      const vitals = app.locator('[data-panel="controller-hardware"]');
      await expect(vitals.locator("[data-hardware-error]")).toHaveText(REASON);
      await expect(vitals.locator(".chip.warn")).toHaveText("Hardware not read");
      await vitals.getByRole("button", { name: "Hardware" }).click();
      await expect(app.locator('[data-panel="controller-hardware-tab"]')).toContainText(`Hardware not read: ${REASON}`);

      await bridge.call("sim.controller_hardware_problem", { id: DEMO.controller.id, reason: null });
      await expect(app.locator('[data-panel="controller-hardware-tab"]')).not.toContainText("Hardware not read", SETTLE);
    });
  });
}

// The CAN view counts the buses Lemnos says are CAN (`is_can`), not every interface that carries the `can_*`
// readings: the bench SystemCore showed "0/9 buses active" with its eth0, usb0, usb1 and wlan0 among the buses and
// usb0's traffic as CAN frames (2026-12-05). Lemnos's `can_state` is its own code: 1 error-active, 0 unknown, when the
// carrier says up or down.
test("the CAN view shows the five CAN buses by Lemnos's is_can, each bus's state in words", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
  await app.locator("[data-controller-install]").click();
  await expect(app.locator('[data-orion-state="installed"]')).toBeVisible();
  await expect(app.locator("[data-controller-vitals]")).toContainText("5/5 CAN", SETTLE);

  await app.locator('[data-sc-tab="can"]').click();
  const can = app.locator('[data-panel="controller-can"]');
  await expect(can.locator("[data-can-bus]")).toHaveCount(5, SETTLE);
  await expect(can.locator('[data-can-bus="net_usb0"], [data-can-bus="net_eth0"]')).toHaveCount(0);
  await expect(can.locator('[data-can-bus="can_s0"] .can-card-head')).toContainText("error-active");
  await expect(can.locator('[data-can-bus="can_s1"] .can-card-head')).toContainText("up");
  await expect(can.locator("[data-can-vitals]")).toContainText(/5\s*\/\s*5/);
});

// The controller's Overview shows its IMU live (the coordinator's C5, 2026-12-05): the SystemCore's Lemnos serves
// `lemnos.imu` (accelerometer/1, gyroscope/1) on the controller's own Orion node, and the viewer the Raze's Overview
// has turns with each sample over Orion (the board's fast topic, published per sample), never with the 1.2 s
// hardware read. The simulated controller's node (off until brought up) has that IMU only, a sample every 20 ms
// tick, resting tilted about 22° about one axis as the bench SystemCore does and swaying a few degrees. Before, the
// viewer ran on the hardware read and its chip said 2 Hz.
const CONTROLLER_NODE = "sim:controller-node";
for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });
    test(`the controller Overview shows its IMU live at its sample rate, turned by its tilt (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      await demoSettled(app);
      await bridge.call("sim.set_online", { id: CONTROLLER_NODE, online: true });
      await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
      await expect(app.locator('[data-orion-state="installed"]')).toBeVisible(SETTLE);
      const imu = app.locator('[data-panel="controller-imu"] [data-imu-viewer]');
      await expect(imu).toBeVisible();
      await expect(imu.locator("[data-imu-unavailable]")).toHaveCount(0);
      // The chip's rate is the IMU's own: a sample every 20 ms, 50 a second (49 to 51 as the window rounds), neither
      // the hardware read's 1 to 2 nor a burst of frames that reached the page together.
      const rate = async () =>
        Number((await imu.locator(".imu-head .chip").textContent())?.match(/(\d+) Hz/)?.[1] ?? 0);
      // Waited for, not read once: the chip counts over the samples' last 2 s, and until it has them a few samples the
      // loaded node gave late read a few hertz over (56, 2026-12-10).
      await expect
        .poll(async () => {
          const hz = await rate();
          return hz >= 48 && hz <= 55;
        }, SETTLE)
        .toBe(true);
      // Its tilt shows as an angle well away from level on roll or pitch.
      await expect
        .poll(async () => {
          const [roll, pitch] = await imu.locator(".imu-readouts b").allTextContents();
          return Math.max(Math.abs(parseFloat(roll ?? "0")), Math.abs(parseFloat(pitch ?? "0")));
        }, SETTLE)
        .toBeGreaterThan(12);
      await expectNoOverflow(app);
    });
  });
}

// The controller's IMU at a slow and a fast rate (the user, 2026-12-05: on the bench SystemCore the view "bounces
// between a few positions" while it turns; its bridge publishes at 4 Hz). The simulated controller's IMU rolls back
// and forth between ±30° at a steady 40°/s, a new sample 4 or 50 times a second, each held until the next
// (`sim.imu_sweep`). The view's roll is read off its readout, timed by the frame it was drawn on, for 3.2 s once the
// sweep has settled. It never goes past where the samples go (±30°, give or take 1.5°): no running ahead of a
// sample and snapping back. It turns back only where the sweep does (at most 3 turns in 3.2 s). It never holds
// still for 200 ms away from a turn, and never runs away: at most 2.5 times the sweep over any 240 ms (a sample the
// page gets late, as a loaded gate delivers them, is caught up within its period: 60°/s was seen). Before, a 4 Hz
// sample was integrated for 100 ms of its 250 ms with its own rate, and the view ran 180 ms ahead on that rate, so
// at every turn it overshot and was pulled back.
for (const hz of [4, 50]) {
  // Judged by drawn-frame timing: the gate runs these alone, one at a time, in the host's timed slice (ui-gate.sh --frames).
  test(`the controller's IMU view follows a steady ${hz} Hz sweep smoothly, never past a sample`, { tag: "@frames" }, async ({ app, bridge }) => {
    await demoSettled(app);
    await bridge.call("sim.set_online", { id: CONTROLLER_NODE, online: true });
    await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
    const imu = app.locator('[data-panel="controller-imu"] [data-imu-viewer]');
    await expect(imu.locator(".imu-head .chip")).toContainText("Hz", SETTLE);
    await bridge.call("sim.imu_sweep", { hz, deg_per_s: 40, amplitude_deg: 30 });
    const rate = async () => Number((await imu.locator(".imu-head .chip").textContent())?.match(/(\d+) Hz/)?.[1] ?? 0);
    await expect.poll(rate, SETTLE).toBe(hz);
    // Settled: the view has caught up with the sweep from the resting tilt (the fusion's pull takes about 1 s).
    await app.waitForTimeout(1500);
    // Each reading with the time of the frame it was drawn on (the readout's `data-at`): the page's own timers run
    // late under a gate's load, so the motion is timed by the view's frames, not by when the test looked.
    const gl = await renderer(app);
    const before = sampleSlice();
    const rolls = await imu.locator(".imu-readouts b").first().evaluate(
      (el) =>
        new Promise<[number, number, number][]>((done) => {
          const out: [number, number, number][] = [];
          const timer = setInterval(() => {
            const at = Number((el as HTMLElement).dataset.at ?? NaN);
            const samples = Number((el as HTMLElement).dataset.samples ?? NaN);
            if (!out.length || at !== out[out.length - 1]![0]) out.push([at, parseFloat(el.textContent ?? "NaN"), samples]);
            if (out.length > 2 && out[out.length - 1]![0] - out[0]![0] > 3200) {
              clearInterval(timer);
              done(out);
            }
          }, 40);
        }),
    );
    const span = sliceSpan(before, sampleSlice());
    const run = describeRun(span, gl);
    const shown = `(ms, roll) ${rolls.map(([at, r]) => `${(at - rolls[0]![0]).toFixed(0)}:${r.toFixed(1)}`).join(" ")}`;
    // The run's own conditions: how fast the feed reached the view (samples taken in, from the readout) and how often the
    // page drew (the readout's frame times; its HUD writes every 80 ms). A machine that starves either fails the run with
    // a line saying so and by how much, apart from "the view held": nobody chases the viewer for a starved machine
    // (2026-12-09: frames 200-433 ms apart at load 80). Still a failure, never a pass or a skip.
    const spanMs = rolls[rolls.length - 1]![0] - rolls[0]![0];
    const fed = ((rolls[rolls.length - 1]![2] - rolls[0]![2]) * 1000) / spanMs;
    const gaps = rolls.slice(1).map(([at], i) => at - rolls[i]![0]).sort((a, b) => a - b);
    const medianGap = gaps[Math.floor(gaps.length / 2)] ?? Infinity;
    const longestGap = gaps[gaps.length - 1] ?? Infinity;
    const starved = [
      fed < hz * 0.75 ? `the feed reached the page at ${fed.toFixed(1)} of ${hz} samples/s` : "",
      medianGap > 160 ? `the page drew every ${medianGap.toFixed(0)} ms (median; 80 ms when fed)` : "",
      longestGap > 300 ? `a frame came ${longestGap.toFixed(0)} ms after the one before` : "",
    ].filter(Boolean);
    const failures: string[] = [];
    const check = (ok: boolean, what: string) => {
      if (!ok) failures.push(what);
    };
    let load = "unknown";
    try {
      load = readFileSync("/proc/loadavg", "utf8").split(" ").slice(0, 3).join(" ");
    } catch {
      // Not Linux: the load is not known.
    }
    const conditions = `feed ${fed.toFixed(1)} of ${hz} samples/s, frames every ${medianGap.toFixed(0)} ms (median) and ${longestGap.toFixed(0)} ms (longest), load ${load}; ${run.line}`;
    // Said on every run, passed or not, so the gate's record has what each run ran on.
    console.log(`IMU ${hz} Hz conditions: ${conditions}`);
    // A process of this test outside the timed slice is a fault of the launch, not of the view or the machine.
    expect(run.outside, `the test runs partly outside the timed slice (a launch bug): ${run.outside.join("; ")}`).toEqual([]);
    expect(run.desktop, `a test process can reach the desktop (a launch bug): ${run.desktop.join("; ")}`).toEqual([]);
    const values = rolls.map(([, r]) => r);
    check(Math.max(...values) < 31.5, "past +30");
    check(Math.min(...values) > -31.5, "past -30");
    // Turns: changes of direction between steps of more than 0.15°.
    let turns = 0;
    let way = 0;
    for (let i = 1; i < rolls.length; i++) {
      const d = rolls[i]![1] - rolls[i - 1]![1];
      if (Math.abs(d) < 0.15) continue;
      if (way && Math.sign(d) !== way) turns++;
      way = Math.sign(d);
    }
    check(turns <= 3, `${turns} turns where the sweep has at most 3`);
    for (let i = 0; i < rolls.length; i++) {
      const j = rolls.findIndex(([at]) => at - rolls[i]![0] >= 240);
      if (j <= i) continue;
      const [t0, r0] = rolls[i]!;
      const [t1, r1] = rolls[j]!;
      const speed = (Math.abs(r1 - r0) / (t1 - t0)) * 1000;
      check(speed < 100, `ran away at ${speed.toFixed(0)}°/s at ${(t0 - rolls[0]![0]).toFixed(0)} ms`);
      const k = rolls.findIndex(([at]) => at - t0 >= 200);
      // Away from a turn (more than a 4 Hz sample's 10° from ±30°, and no reversal within a sample's 250 ms of the
      // window) it is never still for 200 ms. A reversal is read from the readings themselves: the view turns where
      // it draws the turn, which on a slow drawing can be well short of ±30° (CI 6c8fd5c4: +16.8° at the run's first
      // reading, where no step came before it).
      const near = k > i ? rolls.filter(([at]) => at >= t0 - 250 && at <= rolls[k]![0] + 250).map(([, r]) => r) : [];
      const ends = near.length ? [near[0]!, near[near.length - 1]!] : [];
      const turnsNear =
        near.length > 2 && (Math.max(...near) > Math.max(...ends) + 0.15 || Math.min(...near) < Math.min(...ends) - 0.15);
      if (k > i && !turnsNear && Math.max(Math.abs(r0), Math.abs(rolls[k]![1])) < 20) {
        const moved = Math.abs(rolls[k]![1] - r0);
        check(moved > 0.5, `held: ${moved.toFixed(1)}° in ${(rolls[k]![0] - t0).toFixed(0)} ms at ${(t0 - rolls[0]![0]).toFixed(0)} ms`);
      }
    }
    await bridge.call("sim.imu_sweep", {});
    if (failures.length > 0) {
      const said = `${failures.slice(0, 3).join("; ")}${failures.length > 3 ? `; and ${failures.length - 3} more` : ""}`;
      expect(
        failures,
        starved.length > 0
          ? `the machine starved this run, not the view: ${starved.join("; ")} (${conditions}). The view then: ${said}. ${shown}`
          : `the view: ${said} (${conditions}). ${shown}`,
      ).toEqual([]);
    }
  });
}

test("unknown controller id shows clean empty state", async ({ app }) => {
  await demoSettled(app);
  await app.evaluate(() => (location.hash = "#/systemcore/systemcore%3A1"));
  await expect(app.locator(".empty-box")).toHaveText("Atlas has no record of this controller.");
});

for (const size of SIZES) {
  test(`controller screen does not overflow at ${size.width}x${size.height}`, async ({ app }) => {
    await app.setViewportSize(size);
    await demoSettled(app);
    await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
    await expect(app.locator('[data-panel="controller-summary"]')).toBeVisible();
    await expectNoOverflow(app);
  });
}

// On a computer that draws in software the 3D view takes seconds to make, and nothing else on the page runs meanwhile.
// The view then read that as an IMU gone quiet, took itself down and was made again, for ever (2026-12-10, CI).
test("the controller's IMU view stays up on a computer that takes seconds to draw it", async ({ app, bridge }) => {
  await app.addInitScript(() => {
    const real = HTMLCanvasElement.prototype.getContext;
    const slow = new Set<unknown>();
    HTMLCanvasElement.prototype.getContext = function (this: HTMLCanvasElement, kind: string, ...rest: unknown[]) {
      if (kind.startsWith("webgl") && this.isConnected === false && !slow.has(this)) {
        slow.add(this);
        (window as any).views = slow.size;
        for (const until = performance.now() + 3000; performance.now() < until; );
      }
      return (real as any).call(this, kind, ...rest);
    } as typeof real;
  });
  await app.goto("about:blank");
  await app.goto(bridge.url);
  await demoSettled(app);
  await bridge.call("sim.set_online", { id: CONTROLLER_NODE, online: true });
  await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
  const imu = app.locator('[data-panel="controller-imu"] [data-imu-viewer]');
  const tilt = () => imu.locator(".imu-readouts b").first().textContent();
  await expect.poll(tilt, SETTLE).toMatch(/^-?\d/);
  expect(await app.evaluate(() => (window as any).views), "views made").toBe(1);
});
