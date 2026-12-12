// When a 3D view's picture can be judged: drawn since a change, and then still. A view that draws only when
// something changes (a model arriving, its camera easing to a stop) has its latest frame on screen once it stops
// drawing; a fixed look-time instead guesses how long that takes, and a slow software-drawn runner takes longer
// (413b2d98..c7cc3508's CI reds were all such guesses).
import type { Locator, Page } from "@playwright/test";
import { SETTLE, expect } from "./bridge";

/** Counts each canvas's draws to the screen from now on (a clear of its default framebuffer; three clears before
 * each render), as `__screenDraws` on the canvas. Once per page. */
export async function countScreenDraws(page: Page) {
  await page.evaluate(() => {
    const w = window as unknown as { __screenDrawsOn?: boolean };
    if (w.__screenDrawsOn) return;
    w.__screenDrawsOn = true;
    for (const C of [WebGLRenderingContext, WebGL2RenderingContext]) {
      const clear = C.prototype.clear;
      C.prototype.clear = function (this: WebGLRenderingContext, bits: number) {
        if (this.getParameter(this.FRAMEBUFFER_BINDING) === null) {
          const canvas = this.canvas as unknown as { __screenDraws?: number };
          canvas.__screenDraws = (canvas.__screenDraws ?? 0) + 1;
        }
        return clear.call(this, bits);
      };
    }
  });
}

/** How many times `canvas` has drawn to the screen since {@link countScreenDraws}. */
export const screenDraws = (canvas: Locator) =>
  canvas.evaluate((c) => (c as unknown as { __screenDraws?: number }).__screenDraws ?? 0);

/** Waits until `canvas` has drawn past `since` and then drawn nothing for `quietMs`: what it shows is its latest
 * frame, at rest. */
export async function drawnAtRest(page: Page, canvas: Locator, since: number, quietMs = 500) {
  await expect
    .poll(
      async () => {
        const a = await screenDraws(canvas);
        await page.waitForTimeout(quietMs);
        const b = await screenDraws(canvas);
        return b > since && a === b;
      },
      { ...SETTLE, intervals: [0], message: "the view drew, then came to rest" },
    )
    .toBe(true);
}
