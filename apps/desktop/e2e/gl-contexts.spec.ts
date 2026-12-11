// A 3D view keeps its one WebGL context. The board's orientation view used to take itself away when the motion
// stream went quiet (2 s without a sample) and make a new context when samples came back: a board whose stream
// paused made a context per pause, and a browser keeps only a few before it drops the oldest. Now a quiet stream
// shows the view stale (the last pose, dimmed) on the same context.
//
// A context can still be taken away (a driver out of graphics memory drops contexts): every 3D view stops drawing
// while it is lost and draws again once it is back, without being touched.
import type { Locator, Page } from "@playwright/test";
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

/** Counts the WebGL contexts the page makes from now on (`__glMade`) and the draws that reach a canvas's screen
 *  (`canvas.__draws`: clears of its own framebuffer, one a render). */
async function watchGl(app: Page) {
  await app.evaluate(() => {
    const w = window as unknown as { __glWatched?: boolean; __glMade: number };
    if (w.__glWatched) return;
    w.__glWatched = true;
    w.__glMade = 0;
    const getContext = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = function (this: HTMLCanvasElement & { __gl?: boolean }, kind: string, ...rest: unknown[]) {
      const made = (getContext as (...a: unknown[]) => RenderingContext | null).call(this, kind, ...rest);
      if (made && /webgl/.test(kind) && !this.__gl) {
        this.__gl = true;
        w.__glMade += 1;
      }
      return made;
    } as typeof HTMLCanvasElement.prototype.getContext;
    for (const C of [WebGLRenderingContext, WebGL2RenderingContext]) {
      const clear = C.prototype.clear;
      C.prototype.clear = function (this: WebGLRenderingContext, bits: number) {
        if (this.getParameter(this.FRAMEBUFFER_BINDING) === null) {
          const canvas = this.canvas as unknown as { __draws?: number };
          canvas.__draws = (canvas.__draws ?? 0) + 1;
        }
        return clear.call(this, bits);
      };
    }
  });
}

const made = (app: Page) => app.evaluate(() => (window as unknown as { __glMade: number }).__glMade);
const draws = (canvas: Locator) => canvas.evaluate((c) => (c as unknown as { __draws?: number }).__draws ?? 0);

/** Starts timing the page's frames; the returned call stops it and gives the median and p95 frame time (ms). */
async function timeFrames(app: Page) {
  await app.evaluate(() => {
    const w = window as unknown as { __frames: number[]; __timing: boolean };
    w.__frames = [];
    w.__timing = true;
    let last = performance.now();
    const tick = (t: number) => {
      w.__frames.push(t - last);
      last = t;
      if (w.__timing) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  return () =>
    app.evaluate(() => {
      const w = window as unknown as { __frames: number[]; __timing: boolean };
      w.__timing = false;
      const sorted = [...w.__frames].sort((a, b) => a - b);
      return { median: sorted[Math.floor(sorted.length / 2)] ?? 0, p95: sorted[Math.floor(sorted.length * 0.95)] ?? 0 };
    });
}

test("the board's 3D view keeps one WebGL context while its motion stream pauses, shown stale", async ({ app, bridge }) => {
  await demoSettled(app);
  await watchGl(app);
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  // The overview's orientation view is kept alive behind the other pages.
  const overviewCanvas = app.locator('[data-keepalive="overview"] [data-imu-viewer] canvas');
  await expect(overviewCanvas).toBeVisible(SETTLE);
  const kept = await overviewCanvas.elementHandle();
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="hardware"]').click();
  const view = app.locator("[data-panel-hardware] [data-imu-viewer]");
  const canvas = view.locator(".three-host canvas");
  await expect(canvas).toBeVisible(SETTLE);
  await app.waitForTimeout(1000);
  const before = await made(app);
  const first = await canvas.elementHandle();
  const stopTiming = await timeFrames(app);
  // Ten pauses, each shown stale (past the view's 2 s live window; how soon is the held test's measure below), each
  // followed by samples again until the view is live. A page short of CPU handles the samples sent before a pause up
  // to a second late, and the window counts from when the page has them: with its CPU slowed 12 times a pause went
  // stale after 2.5 to 3.1 s, so a look at a fixed 3 s missed half (as on d77fa0e9's CI runner). Each pause is given
  // 6 s.
  const staleShown: boolean[] = [];
  for (let pause = 0; pause < 10; pause += 1) {
    await bridge.call("sim.node", { imu_quiet: true });
    staleShown.push(
      await view
        .locator('.three-host[data-stale="true"]')
        .waitFor({ timeout: 6000 })
        .then(
          () => true,
          () => false,
        ),
    );
    await bridge.call("sim.node", { imu_quiet: false });
    await expect(view.locator(".three-host canvas")).toBeVisible(SETTLE);
    await expect(view.locator('[data-imu-unavailable]')).toHaveCount(0, SETTLE);
    await expect(view.locator(".three-host")).toHaveAttribute("data-stale", "false", SETTLE);
  }
  const frames = await stopTiming();
  const contexts = (await made(app)) - before;
  console.log(`BOARD PAUSES contexts made ${contexts} stale shown ${staleShown.filter(Boolean).length}/10 frame median ${frames.median.toFixed(1)} p95 ${frames.p95.toFixed(1)}`);
  expect(contexts, "WebGL contexts made over ten pauses").toBe(0);
  expect(await first!.evaluate((c) => c.isConnected), "the view's first canvas is still the one shown").toBe(true);
  expect(staleShown, "each pause shows the view stale").toEqual(Array(10).fill(true));
  await expect(view.locator(".three-host")).toHaveAttribute("data-stale", "false");

  // The overview's view, kept alive behind this page, draws nothing while hidden, though samples keep coming.
  const drawn = () => kept!.evaluate((c) => (c as unknown as { __draws?: number }).__draws ?? 0);
  const hidden = await drawn();
  await app.waitForTimeout(2000);
  expect(await kept!.evaluate((c) => c.isConnected), "the overview's view is kept").toBe(true);
  expect(await drawn(), "the hidden overview view's draws").toBe(hidden);
});

// Live is new samples, told by each sample's own time (the board's clock), never by its values changing: a board at
// rest with a coarse output, or a filtered reading, holds the very same values for seconds while live. Atlas sends
// the last reading again between samples with its old time, and those are no news.
test("the board's 3D view stays live while samples hold the same values, and goes stale once they stop", async ({ app, bridge }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="hardware"]').click();
  const host = app.locator("[data-panel-hardware] [data-imu-viewer] .three-host");
  await expect(host).toHaveAttribute("data-stale", "false", SETTLE);
  const stale = async () => (await host.getAttribute("data-stale")) === "true";

  // The same values, a new sample each tick, for 5 s.
  await bridge.call("sim.node", { imu_hold: true });
  const held: boolean[] = [];
  for (let i = 0; i < 10; i += 1) {
    await app.waitForTimeout(500);
    held.push(await stale());
  }
  // No samples: Atlas still sends the last one again, with its old time.
  await bridge.call("sim.node", { imu_quiet: true });
  const stopped = Date.now();
  await expect.poll(stale, { timeout: 4000, intervals: [100] }).toBe(true);
  const after = Date.now() - stopped;
  await bridge.call("sim.node", { imu_quiet: false, imu_hold: false });
  console.log(`HELD stale ${held.filter(Boolean).length}/10; stopped -> stale after ${after} ms`);
  expect(held, "stale while samples come with the same values").toEqual(Array(10).fill(false));
  expect(after, "stale once samples stop: after the 2 s window").toBeGreaterThanOrEqual(1900);
  expect(after, "stale once samples stop: soon after the 2 s window").toBeLessThan(3200);
  await expect(host).toHaveAttribute("data-stale", "false", SETTLE);
});

test("the field view draws again after its WebGL context is lost, untouched", async ({ app, bridge }) => {
  await demoSettled(app);
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  await app.locator('[data-results-mode="field"]').click();
  const field = app.locator('[data-workspace="field"]');
  const host = field.locator(".three-host");
  const canvas = host.locator("canvas");
  await expect(canvas).toBeVisible(SETTLE);
  await app.waitForTimeout(1500);
  await watchGl(app);
  const first = await canvas.elementHandle();
  // Taking the view's context to lose it (getContext gives the one it has) is not one more.
  await canvas.evaluate((c) => {
    (c as HTMLCanvasElement & { __gl?: boolean }).__gl = true;
    const gl = (c as HTMLCanvasElement).getContext("webgl2") ?? (c as HTMLCanvasElement).getContext("webgl");
    const lose = gl!.getExtension("WEBGL_lose_context")!;
    (window as unknown as { __lose: WEBGL_lose_context }).__lose = lose;
    lose.loseContext();
  });
  await app.waitForTimeout(1000);
  const lostState = await host.getAttribute("data-gl");
  const lost = await draws(canvas);
  await app.evaluate(() => (window as unknown as { __lose: WEBGL_lose_context }).__lose.restoreContext());
  // Drawn again with nothing touched: a restored context starts blank.
  await expect.poll(() => draws(canvas), { message: "draws after the context is back", timeout: 3000 }).toBeGreaterThan(lost);
  expect(lostState, "the view knew its context was lost").toBe("lost");
  await expect(host).toHaveAttribute("data-gl", "live");
  // No new context: the same one is restored. A new one would need a new canvas (getContext on a canvas gives the one
  // it has), so the view still holds its first canvas and no other. Counted on the field view, not the page: the
  // board's Overview, kept mounted behind Results, makes its motion view's context once the board's first read says
  // it has one, which a slow runner put after this test began counting (413b2d98's CI; 3.6 s into the test here).
  expect(await host.locator("canvas").count(), "the field view's canvases").toBe(1);
  expect(await first!.evaluate((c, h) => c.isConnected && h.querySelector("canvas") === c, await host.elementHandle()), "no new context: the same one is restored").toBe(true);

  // Kept alive behind the depth view, it draws nothing.
  const kept = await canvas.elementHandle();
  await app.locator('[data-results-mode="depth"]').click();
  await expect(app.locator('[data-workspace="depth3d"]')).toBeVisible(SETTLE);
  await app.waitForTimeout(300);
  const hidden = await kept!.evaluate((c) => (c as unknown as { __draws?: number }).__draws ?? 0);
  await app.waitForTimeout(2000);
  expect(await kept!.evaluate((c) => c.isConnected), "the field view is kept").toBe(true);
  expect(await kept!.evaluate((c) => (c as unknown as { __draws?: number }).__draws ?? 0), "the hidden field view's draws").toBe(hidden);
});
