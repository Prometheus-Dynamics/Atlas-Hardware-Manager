// A 3D view draws at most once a frame while it is orbited and while its camera glides to rest: one pass of its loop
// asks for the next frame once. Before, the loop cleared its request at its start and the orbit controls' "change"
// (fired by controls.update() inside the pass while the camera glides) asked for a frame, then the pass's own tail
// asked again: two loops from one pass, one more after every pass the camera moved. On the film's rig (c95a49f1) a
// 2 s drag of the depth cloud drew it 17,400 times in its first 30 moves, and in a long hold the driver dropped every
// WebGL context on the page.
//
// The field view caps its draws at the display rate, so there the extra loops showed as frame requests, not draws.
//
// A draw is counted where it reaches the screen: a clear of the canvas's own framebuffer (a view clears once per
// render; shadow maps and other targets clear their own framebuffers, not counted).
import type { Locator, Page } from "@playwright/test";
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

async function countDraws(app: Page) {
  await app.evaluate(() => {
    const w = window as unknown as { __drawsCounted?: boolean };
    if (w.__drawsCounted) return;
    w.__drawsCounted = true;
    // Every frame the page asks for: one more loop alive is one more request a frame.
    const raf = window.requestAnimationFrame.bind(window);
    const counted = window as unknown as { __rafs: number };
    counted.__rafs = 0;
    window.requestAnimationFrame = (cb) => {
      counted.__rafs += 1;
      return raf(cb);
    };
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

/** Drags across the view for 2 s at 60 moves a second, then lets go and waits 1 s. The page's display rate, the
 *  view's draws a second in each half of the drag and in the second after release, and the frame times during
 *  the drag (ms). */
async function orbit(app: Page, canvas: Locator) {
  const fps = await app.evaluate(
    () =>
      new Promise<number>((done) => {
        let n = 0;
        const t0 = performance.now();
        const tick = (t: number) => {
          n += 1;
          if (t - t0 < 1000) requestAnimationFrame(tick);
          else done((n * 1000) / (t - t0));
        };
        requestAnimationFrame(tick);
      }),
  );
  // The view's draws and the page's frames so far, read at one moment: each window's draws are bounded by the frames
  // shown in that same window (a frame rate read before the drag, on a loaded machine, was 16 against 30 in it).
  const draws = () =>
    canvas.evaluate((c) => [
      (c as unknown as { __draws?: number }).__draws ?? 0,
      (window as unknown as { __frames: number }).__frames,
    ] as [number, number]);
  const rafs = () => app.evaluate(() => (window as unknown as { __rafs: number }).__rafs);
  const rafsBefore = await rafs();
  const rafsAt = Date.now();
  await app.evaluate(() => {
    const w = window as unknown as { __ft: number[]; __ftOn: boolean; __frames: number; __framesOn: boolean };
    w.__ft = [];
    w.__ftOn = true;
    w.__frames = 0;
    w.__framesOn = true;
    let last = 0;
    const tick = (t: number) => {
      w.__frames += 1;
      if (w.__ftOn && last) w.__ft.push(t - last);
      last = t;
      if (w.__framesOn) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  const box = (await canvas.boundingBox())!;
  const cx = box.x + box.width / 2;
  const cy = box.y + box.height / 2;
  await app.mouse.move(cx, cy);
  await app.mouse.down();
  const marks: [number, [number, number]][] = [[Date.now(), await draws()]];
  // A drag of 120 moves or 4 s, whichever ends first: each move waits for the page to take it, so where the view is
  // drawn in software (a CI runner: the field view at well under a frame a second) a set count of moves ran past
  // the test's time (ddff70cc, CI).
  const dragStart = Date.now();
  let halfMarked = false;
  for (let i = 0; i < 120 && Date.now() - dragStart < 4000; i += 1) {
    await app.mouse.move(cx + Math.sin(i / 10) * box.width * 0.3, cy + Math.cos(i / 14) * box.height * 0.15);
    await app.waitForTimeout(16);
    if (!halfMarked && (i === 59 || Date.now() - dragStart >= 2000)) {
      halfMarked = true;
      marks.push([Date.now(), await draws()]);
    }
  }
  if (!halfMarked) marks.push([Date.now(), await draws()]);
  marks.push([Date.now(), await draws()]);
  await app.mouse.up();
  const ft = await app.evaluate(() => {
    const w = window as unknown as { __ft: number[]; __ftOn: boolean };
    w.__ftOn = false;
    return w.__ft;
  });
  await app.waitForTimeout(1000);
  marks.push([Date.now(), await draws()]);
  await app.evaluate(() => ((window as unknown as { __framesOn: boolean }).__framesOn = false));
  const rates = marks.slice(1).map(([t, [d]], i) => ((d - marks[i]![1][0]) * 1000) / (t - marks[i]![0]));
  const frames = marks.slice(1).map(([t, [, f]], i) => ((f - marks[i]![1][1]) * 1000) / (t - marks[i]![0]));
  const requests = ((await rafs()) - rafsBefore) * 1000 / (Date.now() - rafsAt);
  const sorted = [...ft].sort((a, b) => a - b);
  const median = sorted[Math.floor(sorted.length / 2)] ?? 0;
  const p95 = sorted[Math.floor(sorted.length * 0.95)] ?? 0;
  console.log(`ORBIT fps ${fps.toFixed(1)} draws/s ${rates.map((r) => r.toFixed(0)).join(" / ")} frames/s ${frames.map((r) => r.toFixed(0)).join(" / ")} frame requests/s ${requests.toFixed(0)} frame median ${median.toFixed(1)} p95 ${p95.toFixed(1)}`);
  return { fps, rates, frames, requests };
}

function expectOneDrawAFrame({ fps, rates, frames, requests }: { fps: number; rates: number[]; frames: number[]; requests: number }) {
  // Every loop on the page asks once a frame (the board page has a few, its charts too): a loop that is doubled
  // after every pass asks thousands of times a second, though a frame cap keeps its draws down (the field view at
  // c95a49f1: 60 draws and 9,216 requests a second).
  expect(requests, `${requests.toFixed(0)} frame requests a second at ${fps.toFixed(0)} frames/s`).toBeLessThanOrEqual(fps * 10);
  expect(rates[0], "the view drew while it was dragged").toBeGreaterThan(0);
  for (const [at, rate] of rates.entries()) {
    const shown = frames[at]!;
    expect(rate, `${["first second of the drag", "second second of the drag", "the second after release"][at]}: ${rate.toFixed(0)} draws/s at ${shown.toFixed(0)} frames/s`).toBeLessThanOrEqual(shown * 1.1 + 5);
  }
}

test("the depth cloud draws at most once a frame while orbited and after", async ({ app, bridge }) => {
  await demoSettled(app);
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  await app.locator('[data-results-mode="depth"]').click();
  const depth = app.locator('[data-workspace="depth3d"]');
  await expect(depth).toBeVisible(SETTLE);
  await depth.locator('[data-depth-preset="mapping-3d-live"]').click();
  await depth.locator('[data-depth-view="cloud"]').click();
  const canvas = depth.locator(".three-host canvas");
  await expect(canvas).toBeVisible(SETTLE);
  await app.waitForTimeout(2500);
  await countDraws(app);
  expectOneDrawAFrame(await orbit(app, canvas));
  // It was the cloud that was drawn.
  expect(Number((await depth.locator(".three-host").getAttribute("data-cloud-points")) ?? 0)).toBeGreaterThan(0);
});

test("the field view draws at most once a frame while orbited and after", async ({ app, bridge }) => {
  await demoSettled(app);
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  await app.locator('[data-results-mode="field"]').click();
  const field = app.locator('[data-workspace="field"]');
  const canvas = field.locator(".three-host canvas");
  await expect(canvas).toBeVisible(SETTLE);
  await app.waitForTimeout(1500);
  await countDraws(app);
  expectOneDrawAFrame(await orbit(app, canvas));
});

test("the board's 3D orientation view draws at most once a frame while orbited and after", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="hardware"]').click();
  const canvas = app.locator("[data-panel-hardware] [data-imu-viewer] canvas");
  await expect(canvas).toBeVisible(SETTLE);
  await app.waitForTimeout(1500);
  await countDraws(app);
  expectOneDrawAFrame(await orbit(app, canvas));
});
